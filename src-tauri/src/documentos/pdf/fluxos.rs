//! Descodificação das únicas streams que o analisador abre: object streams (ObjStm) e XRef streams.
//!
//! - Flate (zlib) com `miniz_oxide`, limitado ao orçamento global de 16 MiB, cobrado pela
//!   capacidade do buffer depois de ajustado (o que fica realmente reservado em memória).
//! - Adler-32 inválido, dados Flate inválidos ou orçamento excedido ⇒ não verificável.
//! - Preditores 1, 2 (TIFF, 8 bits) e 10–15 (PNG, BPC 8, /Colors 1–4), aplicados no próprio buffer.
//! - Cada ObjStm é descomprimida uma só vez; o buffer é libertado depois de analisado.

use super::lexico::{Lexico, Token};
use super::objectos::{Filtro, Parametros, Parser};
use super::politica::resumir;
use super::{limites, Analise, Falha, Orcamento};
use miniz_oxide::inflate::{decompress_to_vec_zlib_with_limit, TINFLStatus};

pub(super) fn descomprimir(dados: &[u8], orc: &mut Orcamento) -> Result<Vec<u8>, Falha> {
    let restante = limites::DESCOMPRIMIDO.saturating_sub(orc.descomprimido);
    if restante == 0 {
        return Err("orçamento de descompressão excedido");
    }
    // O `miniz` limita o comprimento escrito (páginas residentes) a `restante`; o crescimento
    // amortizado do `Vec` pode reservar mais capacidade virtual, não tocada. Depois de ajustar
    // o buffer, a capacidade que fica é cobrada ao orçamento.
    let mut v = decompress_to_vec_zlib_with_limit(dados, restante).map_err(|e| match e.status {
        TINFLStatus::HasMoreOutput => "orçamento de descompressão excedido",
        TINFLStatus::Adler32Mismatch => "Adler-32 inválido em dados Flate",
        _ => "dados Flate inválidos",
    })?;
    v.shrink_to_fit();
    orc.descomprimido += v.capacity();
    if orc.descomprimido > limites::DESCOMPRIMIDO {
        return Err("orçamento de descompressão excedido");
    }
    Ok(v)
}

/// Filtro + preditor. Só `FlateDecode`; sem filtro, os dados são copiados (e contados).
pub(super) fn decodificar(
    dados: &[u8],
    filtro: Filtro,
    p: &Parametros,
    orc: &mut Orcamento,
) -> Result<Vec<u8>, Falha> {
    let mut v = match filtro {
        Filtro::Flate => descomprimir(dados, orc)?,
        Filtro::Nenhum if p.predictor == 1 && !p.invalidos => {
            orc.descomprimido += dados.len();
            if orc.descomprimido > limites::DESCOMPRIMIDO {
                return Err("orçamento de descompressão excedido");
            }
            dados.to_vec()
        }
        Filtro::Nenhum => return Err("/DecodeParms sem filtro"),
        Filtro::NaoSuportado => return Err("filtro não suportado numa stream estrutural"),
    };
    aplicar_preditor(&mut v, p)?;
    Ok(v)
}

pub(super) fn aplicar_preditor(buf: &mut Vec<u8>, p: &Parametros) -> Result<(), Falha> {
    if p.invalidos {
        return Err("/DecodeParms inválido");
    }
    if p.predictor == 1 {
        return Ok(());
    }
    if p.bpc != 8 || !(1..=4).contains(&p.colors) || p.columns < 1 {
        return Err("parâmetros de preditor não suportados");
    }
    let bpp = p.colors as usize;
    let linha = usize::try_from(p.columns)
        .ok()
        .and_then(|c| c.checked_mul(bpp))
        .filter(|&l| l <= buf.len().max(1))
        .ok_or("parâmetros de preditor não suportados")?;
    match p.predictor {
        2 => {
            if buf.len() % linha != 0 {
                return Err("dados incoerentes com o preditor TIFF");
            }
            for l in buf.chunks_exact_mut(linha) {
                for k in bpp..linha {
                    l[k] = l[k].wrapping_add(l[k - bpp]);
                }
            }
            Ok(())
        }
        10..=15 => {
            let passo = linha + 1;
            if buf.len() % passo != 0 {
                return Err("dados incoerentes com o preditor PNG");
            }
            let linhas = buf.len() / passo;
            // No próprio buffer: a saída da linha i ocupa [i*linha, (i+1)*linha), sempre antes
            // dos bytes de entrada ainda por ler dessa linha ([i*passo+1, …)).
            for i in 0..linhas {
                let filtro = buf[i * passo];
                for k in 0..linha {
                    let x = buf[i * passo + 1 + k];
                    let a = if k >= bpp {
                        buf[i * linha + k - bpp]
                    } else {
                        0
                    };
                    let b = if i > 0 { buf[(i - 1) * linha + k] } else { 0 };
                    let c = if i > 0 && k >= bpp {
                        buf[(i - 1) * linha + k - bpp]
                    } else {
                        0
                    };
                    let v = match filtro {
                        0 => x,
                        1 => x.wrapping_add(a),
                        2 => x.wrapping_add(b),
                        3 => x.wrapping_add(((u16::from(a) + u16::from(b)) / 2) as u8),
                        4 => x.wrapping_add(paeth(a, b, c)),
                        _ => return Err("filtro de linha PNG inválido"),
                    };
                    buf[i * linha + k] = v;
                }
            }
            buf.truncate(linhas * linha);
            Ok(())
        }
        _ => Err("preditor não suportado"),
    }
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = (
        (p - i16::from(a)).abs(),
        (p - i16::from(b)).abs(),
        (p - i16::from(c)).abs(),
    );
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Metadados de uma ObjStm (dicionário e intervalo dos dados no ficheiro).
#[derive(Debug, Clone, Copy)]
pub(super) struct MetaObjStm {
    pub num: u32,
    pub offset: usize,
    pub n: i64,
    pub first: i64,
    pub filtro: Filtro,
    pub parametros: Parametros,
    pub dados: (usize, usize),
}

pub(super) struct ObjStm {
    pub meta: MetaObjStm,
    /// Encontrada no varrimento do corpo (as lidas só para /Length têm de coincidir com uma destas).
    pub varrida: bool,
    /// Buffer descodificado, guardado entre a resolução de /Length e a análise (uma só descompressão).
    pub buffer: Option<Vec<u8>>,
}

fn descodificar_objstm(a: &mut Analise, m: MetaObjStm) -> Result<Vec<u8>, Falha> {
    let bruto = &a.b[m.dados.0..m.dados.1];
    decodificar(bruto, m.filtro, &m.parametros, &mut a.orc)
}

/// Pares do cabeçalho (número, offset absoluto no buffer), com as validações de /N e /First.
fn pares(buf: &[u8], n: i64, first: i64, orc: &mut Orcamento) -> Result<Vec<(u32, usize)>, Falha> {
    let n = usize::try_from(n)
        .ok()
        .filter(|&n| n <= limites::N_OBJSTM)
        .ok_or("/N inválido ou acima do limite na ObjStm")?;
    let first = usize::try_from(first)
        .ok()
        .filter(|&f| f <= buf.len())
        .ok_or("/First fora dos dados da ObjStm")?;
    let mut lex = Lexico::new(&buf[..first], 0);
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        let (Some(Token::Inteiro(num)), Some(Token::Inteiro(off))) =
            (lex.proximo()?, lex.proximo()?)
        else {
            return Err("cabeçalho da ObjStm inválido");
        };
        orc.no()?;
        orc.no()?;
        let num = u32::try_from(num).map_err(|_| "número de objecto inválido na ObjStm")?;
        let pos = usize::try_from(off)
            .ok()
            .and_then(|o| o.checked_add(first))
            .filter(|&p| p < buf.len())
            .ok_or("offset fora dos dados da ObjStm")?;
        if v.last().is_some_and(|&(_, ant)| pos <= ant) {
            return Err("offsets da ObjStm não crescentes");
        }
        v.push((num, pos));
    }
    if lex.proximo()?.is_some() {
        return Err("cabeçalho da ObjStm incoerente com /N");
    }
    Ok(v)
}

/// Índice (em `a.objstm`) da ObjStm `num`, lida pelo mapa efectivo se ainda não foi vista.
fn obter_objstm(a: &mut Analise, num: u32, nivel: usize) -> Result<usize, Falha> {
    let e = a
        .efectiva(num)
        .filter(|e| e.tipo == 1 && e.b == 0)
        .ok_or("ObjStm sem entrada XRef válida")?;
    // V1: a ObjStm usada para resolver um /Length não pode ter sido libertada depois.
    if e.liberada {
        return Err("/Length indirecto aponta para um objecto libertado numa revisão posterior");
    }
    let offset = a.saltar_espacos(e.a as usize);
    if let Some(i) = a.objstm.iter().position(|s| s.meta.offset == offset) {
        return Ok(i);
    }
    let meta = a.ler_objstm_fora_de_ordem(offset, num, nivel)?;
    a.objstm.push(ObjStm {
        meta,
        varrida: false,
        buffer: None,
    });
    Ok(a.objstm.len() - 1)
}

/// Valor inteiro do objecto `num` (índice `idx`) dentro da ObjStm `stm` (resolução de /Length).
pub(super) fn inteiro_em_objstm(
    a: &mut Analise,
    stm: u32,
    idx: u32,
    num: u32,
    nivel: usize,
) -> Result<usize, Falha> {
    let i = obter_objstm(a, stm, nivel)?;
    let meta = a.objstm[i].meta;
    let buf = match a.objstm[i].buffer.take() {
        Some(b) => b,
        None => descodificar_objstm(a, meta)?,
    };
    let r = inteiro_no_buffer(&buf, meta, idx, num, &mut a.orc);
    a.objstm[i].buffer = Some(buf); // fica para a análise completa, sem nova descompressão
    r
}

fn inteiro_no_buffer(
    buf: &[u8],
    meta: MetaObjStm,
    idx: u32,
    num: u32,
    orc: &mut Orcamento,
) -> Result<usize, Falha> {
    let pares = pares(buf, meta.n, meta.first, orc)?;
    let &(n, pos) = pares
        .get(idx as usize)
        .ok_or("índice fora da ObjStm (/Length)")?;
    if n != num {
        return Err("ObjStm incoerente com a XRef (/Length)");
    }
    let fim = pares.get(idx as usize + 1).map_or(buf.len(), |&(_, p)| p);
    let mut lex = Lexico::new(&buf[..fim], pos);
    orc.novo_objecto();
    orc.no()?;
    match (lex.proximo()?, lex.proximo()?) {
        (Some(Token::Inteiro(v)), None) if v >= 0 => Ok(v as usize),
        _ => Err("/Length indirecto não é um inteiro"),
    }
}

/// Analisa todas as ObjStm do corpo: resumos dos objectos contidos e pares para X3.
pub(super) fn processar_objstms(a: &mut Analise) -> Result<(), Falha> {
    for i in 0..a.objstm.len() {
        if !a.objstm[i].varrida {
            continue;
        }
        let meta = a.objstm[i].meta;
        let buf = match a.objstm[i].buffer.take() {
            Some(b) => b,
            None => descodificar_objstm(a, meta)?,
        };
        let lista = pares(&buf, meta.n, meta.first, &mut a.orc)?;
        let mut numeros = Vec::with_capacity(lista.len());
        for (k, &(obj, pos)) in lista.iter().enumerate() {
            let fim = lista.get(k + 1).map_or(buf.len(), |&(_, p)| p);
            a.orc.novo_objecto();
            let mut p = Parser::new(
                Lexico::new(&buf[..fim], pos),
                &mut a.orc,
                &mut a.refs,
                &mut a.achado,
            );
            let info = p.valor_topo()?;
            // Só espaços até ao objecto seguinte: sem sobreposição, sem `stream`, sem lixo.
            if p.lex.proximo()?.is_some() {
                return Err("objecto da ObjStm com dados extra ou sobreposto");
            }
            let r = resumir(obj, 0, info, &mut a.refs, &mut a.orc)?;
            a.resumos.push(r);
            numeros.push(obj);
        }
        a.pares_objstm.push((meta.num, meta.offset, numeros));
        // `buf` é libertado aqui, logo depois de analisado.
    }
    Ok(())
}
