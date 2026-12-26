//! Tabelas de referências cruzadas e verificação cruzada com os objectos do corpo (X1–X6, P5).
//!
//! A cadeia parte de `startxref` e segue, por esta ordem, cada tabela clássica, o seu `/XRefStm`
//! (ficheiros híbridos) e o `/Prev` (revisões anteriores). Qualquer secção ilegível torna o
//! documento não verificável (P5). Só as entradas em uso são guardadas (G4); as livres são contadas
//! uma vez por secção da cadeia (o varrimento volta a validar as tabelas sem as contar).
//! O mapa efectivo é a entrada em uso mais recente de cada número (ordem de prioridade da cadeia).
//! Uma entrada efectiva fica `liberada` se uma secção MAIS RECENTE tiver uma entrada livre para o
//! mesmo número: na semântica de cada revisão esse objecto já não existe (referência a null).
//! As livres não são guardadas: no fim da cadeia, cada secção é percorrida outra vez (as tabelas
//! clássicas a partir do offset; as XRef streams a partir dos dados já descodificados e cobrados).

use super::lexico::{Lexico, Token};
use super::objectos::{Campos, Info, Parser};
use super::politica::Papel;
use super::{fluxos, limites, Analise, Falha};

/// Entrada em uso: tipo 1 (`a` = offset, `b` = geração) ou tipo 2 (`a` = ObjStm, `b` = índice).
#[derive(Debug, Clone, Copy)]
pub(super) struct Entrada {
    pub num: u32,
    pub tipo: u8,
    pub a: u64,
    pub b: u32,
    prioridade: u16,
    /// Libertada numa secção mais recente (só faz sentido no mapa efectivo).
    pub liberada: bool,
}

/// Entrada lida de uma secção.
#[derive(Debug, Clone, Copy)]
enum Lida {
    EmUso {
        tipo: u8,
        a: u64,
        b: u32,
    },
    /// Tipo 0, `f` ou tipo desconhecido (referência a null, ISO 32000-1 7.5.8.3).
    Livre,
}

/// O que é preciso para voltar a percorrer uma secção da cadeia (marcação das libertadas).
enum Seccao {
    Classica {
        offset: usize,
        prioridade: u16,
    },
    Stream {
        prioridade: u16,
        linhas: LinhasStream,
    },
}

/// Dados descodificados de uma XRef stream (já cobrados ao orçamento) e a sua geometria.
struct LinhasStream {
    dados: Vec<u8>,
    w: [usize; 3],
    index: Vec<(u32, u32)>,
}

/// Lê toda a cadeia de secções a partir de `startxref` e constrói o mapa efectivo.
pub(super) fn ler_cadeia(an: &mut Analise, inicio: usize) -> Result<(), Falha> {
    let mut visitados: Vec<usize> = Vec::new();
    let mut seccoes: Vec<Seccao> = Vec::new();
    let mut prioridade: u16 = 0;
    let mut proximo = Some(inicio);
    while let Some(off) = proximo {
        let off = an.saltar_espacos(off);
        let mut seccao = |an: &mut Analise, off: usize, prioridade: &mut u16| {
            if visitados.contains(&off) {
                return Err("ciclo na cadeia de XRef");
            }
            visitados.push(off);
            if visitados.len() > limites::SECCOES_XREF {
                return Err("demasiadas secções de XRef");
            }
            let campos = if comeca_por_xref(an.b, off) {
                an.tabelas_cadeia.push(off);
                seccoes.push(Seccao::Classica {
                    offset: off,
                    prioridade: *prioridade,
                });
                ler_classica(an, off, *prioridade, true)?.0
            } else {
                let (campos, linhas) = ler_stream(an, off, *prioridade)?;
                seccoes.push(Seccao::Stream {
                    prioridade: *prioridade,
                    linhas,
                });
                campos
            };
            *prioridade += 1;
            if let Some(root) = campos.root {
                let r = an.orc.nova_ref(Papel::Root, root.0, root.1)?;
                an.refs.push(r);
            }
            if campos.encrypt {
                an.encriptado = true;
            }
            Ok(campos)
        };
        let campos = seccao(an, off, &mut prioridade)?;
        // Ficheiro híbrido: a stream /XRefStm vem logo a seguir à tabela clássica.
        if let Some(x) = campos.xrefstm {
            let x = posicao(an, x)?;
            let x = an.saltar_espacos(x);
            if comeca_por_xref(an.b, x) {
                return Err("/XRefStm não aponta para uma XRef stream");
            }
            seccao(an, x, &mut prioridade)?;
        }
        proximo = campos.prev.map(|p| posicao(an, p)).transpose()?;
    }
    // Mapa efectivo: a secção mais recente (menor prioridade) ganha.
    let mut efectivo = an.entradas.clone();
    efectivo.sort_by_key(|e| (e.num, e.prioridade));
    efectivo.dedup_by_key(|e| e.num);
    marcar_libertadas(an, &mut efectivo, &seccoes)?;
    an.efectivo = efectivo;
    Ok(()) // `seccoes` (e os dados das XRef streams) são libertadas aqui
}

/// Marca cada entrada efectiva que tenha uma entrada livre numa secção mais recente (prioridade
/// menor). Uma secção mais antiga do que a entrada efectiva não a afecta: essa entrada já a
/// substituiu. As tabelas clássicas são relidas a partir do offset (cada valor conta em G1).
fn marcar_libertadas(
    an: &mut Analise,
    efectivo: &mut [Entrada],
    seccoes: &[Seccao],
) -> Result<(), Falha> {
    let mut marcar = |num: u32, prioridade: u16| {
        if let Ok(i) = efectivo.binary_search_by_key(&num, |e| e.num) {
            if efectivo[i].prioridade > prioridade {
                efectivo[i].liberada = true;
            }
        }
    };
    for s in seccoes {
        match s {
            Seccao::Classica { offset, prioridade } => {
                let orc = &mut an.orc;
                orc.novo_objecto();
                percorrer_classica(an.b, *offset, |num, lida| {
                    orc.no()?;
                    if matches!(lida, Lida::Livre) {
                        marcar(num, *prioridade);
                    }
                    Ok(())
                })?;
            }
            Seccao::Stream { prioridade, linhas } => {
                percorrer_stream(linhas, |num, lida| {
                    if matches!(lida, Lida::Livre) {
                        marcar(num, *prioridade);
                    }
                    Ok(())
                })?;
            }
        }
    }
    Ok(())
}

fn posicao(an: &Analise, v: i64) -> Result<usize, Falha> {
    usize::try_from(v)
        .ok()
        .filter(|&p| p < an.b.len())
        .ok_or("offset de XRef fora do ficheiro")
}

fn comeca_por_xref(b: &[u8], off: usize) -> bool {
    let mut lex = Lexico::new(b, off);
    matches!(lex.proximo(), Ok(Some(Token::Palavra(b"xref"))))
}

fn inteiro(lex: &mut Lexico<'_>) -> Result<i64, Falha> {
    match lex.proximo()? {
        Some(Token::Inteiro(n)) => Ok(n),
        _ => Err("secção XRef clássica ilegível"),
    }
}

/// Percorre as entradas de uma tabela clássica (a partir da palavra `xref`) e devolve o léxico
/// posicionado depois de `trailer`. As validações estruturais são as mesmas em qualquer leitura.
fn percorrer_classica<'a>(
    b: &'a [u8],
    off: usize,
    mut f: impl FnMut(u32, Lida) -> Result<(), Falha>,
) -> Result<Lexico<'a>, Falha> {
    let mut lex = Lexico::new(b, off);
    if !matches!(lex.proximo()?, Some(Token::Palavra(b"xref"))) {
        return Err("secção XRef clássica ilegível");
    }
    loop {
        match lex.proximo()? {
            Some(Token::Inteiro(inicio)) => {
                let quantos = inteiro(&mut lex)?;
                if inicio < 0 || quantos < 0 {
                    return Err("subsecção XRef inválida");
                }
                for i in 0..quantos {
                    let offset = inteiro(&mut lex)?;
                    let ger = inteiro(&mut lex)?;
                    let marca = lex.proximo()?;
                    let num =
                        u32::try_from(inicio + i).map_err(|_| "número de objecto inválido")?;
                    let lida = match marca {
                        Some(Token::Palavra(b"n")) => {
                            if num == 0 {
                                return Err("objecto 0 marcado em uso na XRef");
                            }
                            let ger = u32::try_from(ger)
                                .ok()
                                .filter(|&g| g <= u32::from(u16::MAX))
                                .ok_or("geração inválida na XRef")?;
                            let offset =
                                u64::try_from(offset).map_err(|_| "offset inválido na XRef")?;
                            Lida::EmUso {
                                tipo: 1,
                                a: offset,
                                b: ger,
                            }
                        }
                        Some(Token::Palavra(b"f")) => Lida::Livre,
                        _ => return Err("secção XRef clássica ilegível"),
                    };
                    f(num, lida)?;
                }
            }
            Some(Token::Palavra(b"trailer")) => return Ok(lex),
            _ => return Err("secção XRef clássica ilegível"),
        }
    }
}

/// Tabela clássica + trailer. `registar`: guardar e contar as entradas (cadeia) ou só validar a
/// estrutura e analisar o trailer (varrimento). Cada valor lido conta em G1 nas duas leituras, mas
/// G4 e as entradas livres só são contados na leitura que regista (D-1: nunca em duplicado).
/// Devolve os campos do trailer e a posição a seguir ao dicionário do trailer.
pub(super) fn ler_classica(
    an: &mut Analise,
    off: usize,
    prioridade: u16,
    registar: bool,
) -> Result<(Campos, usize), Falha> {
    an.orc.novo_objecto();
    let orc = &mut an.orc;
    let entradas = &mut an.entradas;
    let lex = percorrer_classica(an.b, off, |num, lida| {
        orc.no()?;
        if registar {
            match lida {
                Lida::EmUso { tipo, a, b } => {
                    orc.entrada_em_uso()?;
                    entradas.push(Entrada {
                        num,
                        tipo,
                        a,
                        b,
                        prioridade,
                        liberada: false,
                    });
                }
                Lida::Livre => orc.entrada_livre()?,
            }
        }
        Ok(())
    })?;
    // Trailer: na cadeia só interessam os campos (descartável); no varrimento é analisado.
    let (mut refs_tmp, mut achado_tmp) = (Vec::new(), None);
    let (refs, achado) = if registar {
        (&mut refs_tmp, &mut achado_tmp)
    } else {
        (&mut an.refs, &mut an.achado)
    };
    let mut p = Parser::new(lex, &mut an.orc, refs, achado);
    let Info::Dic(d) = p.valor_topo()? else {
        return Err("trailer sem dicionário");
    };
    Ok((d.campos, p.lex.pos))
}

/// XRef stream: `/Length` directo, `/Type /XRef`, `/W`, `/Index`, `/Size`, filtro e preditor.
/// Devolve também os dados descodificados, para a marcação das entradas libertadas.
fn ler_stream(
    an: &mut Analise,
    off: usize,
    prioridade: u16,
) -> Result<(Campos, LinhasStream), Falha> {
    // /Length tem de ser directo. Qualquer falha aqui significa que o offset não leva a uma XRef.
    let o = an
        .ler_objecto(off, true, false, 0)
        .map_err(|_| "startxref, /Prev ou /XRefStm não aponta para uma XRef válida")?;
    let Info::Dic(d) = o.info else {
        return Err("XRef stream sem dicionário");
    };
    if d.tipo != Some(super::lexico::Nome::XRef) {
        return Err("startxref, /Prev ou /XRefStm não aponta para uma XRef");
    }
    let (ini, fim) = o.stream.ok_or("XRef stream sem dados")?;
    an.leituras.push((o.num, o.ger, o.offset));
    let c = d.campos;
    let dados = fluxos::decodificar(&an.b[ini..fim], c.filtro, &c.parametros, &mut an.orc)?;
    // /W e /Index são lidos outra vez a partir da entrada (sem cópia); cada valor conta em G1.
    let w = inteiros_em(an, c.w.ok_or("XRef stream sem /W")?)?;
    let [w0, w1, w2] = <[i64; 3]>::try_from(w).map_err(|_| "/W inválido")?;
    let larguras = [w0, w1, w2].map(|x| usize::try_from(x).ok().filter(|&x| x <= 8));
    let [Some(w0), Some(w1), Some(w2)] = larguras else {
        return Err("/W inválido");
    };
    if w0 + w1 + w2 == 0 {
        return Err("/W inválido");
    }
    let size = c
        .size
        .filter(|&s| s >= 0)
        .ok_or("XRef stream sem /Size válido")?;
    let index = match c.index {
        Some(intervalo) => inteiros_em(an, intervalo)?,
        None => vec![0, size],
    };
    if index.len() % 2 != 0 {
        return Err("/Index inválido");
    }
    let mut pares = Vec::with_capacity(index.len() / 2);
    let mut total: usize = 0;
    for par in index.chunks_exact(2) {
        let inicio = u32::try_from(par[0]).map_err(|_| "/Index inválido")?;
        let q = u32::try_from(par[1]).map_err(|_| "/Index inválido")?;
        total = total.checked_add(q as usize).ok_or("/Index inválido")?;
        pares.push((inicio, q));
    }
    if total.checked_mul(w0 + w1 + w2) != Some(dados.len()) {
        return Err("dados da XRef stream incoerentes com /W e /Index");
    }
    let linhas = LinhasStream {
        dados,
        w: [w0, w1, w2],
        index: pares,
    };
    let orc = &mut an.orc;
    let entradas = &mut an.entradas;
    percorrer_stream(&linhas, |num, lida| {
        match lida {
            Lida::EmUso { tipo, a, b } => {
                orc.entrada_em_uso()?;
                entradas.push(Entrada {
                    num,
                    tipo,
                    a,
                    b,
                    prioridade,
                    liberada: false,
                });
            }
            Lida::Livre => orc.entrada_livre()?,
        }
        Ok(())
    })?;
    Ok((c, linhas))
}

/// Percorre as linhas de uma XRef stream já validada (`/W`, `/Index` e tamanho coerentes).
fn percorrer_stream(
    l: &LinhasStream,
    mut f: impl FnMut(u32, Lida) -> Result<(), Falha>,
) -> Result<(), Falha> {
    let [w0, w1, _] = l.w;
    let largura: usize = l.w.iter().sum();
    let campo = |b: &[u8]| b.iter().fold(0u64, |acc, &x| acc << 8 | u64::from(x));
    let mut linhas = l.dados.chunks_exact(largura);
    for &(inicio, quantos) in &l.index {
        for i in 0..quantos {
            let linha = linhas.next().ok_or("XRef stream truncada")?;
            let tipo = if w0 == 0 { 1 } else { campo(&linha[..w0]) };
            let f2 = campo(&linha[w0..w0 + w1]);
            let f3 = campo(&linha[w0 + w1..]);
            let num = inicio.checked_add(i).ok_or("número de objecto inválido")?;
            let lida = match tipo {
                1 | 2 => {
                    if num == 0 {
                        return Err("objecto 0 marcado em uso na XRef");
                    }
                    if tipo == 1 && f3 > u64::from(u16::MAX) {
                        return Err("geração inválida na XRef");
                    }
                    Lida::EmUso {
                        tipo: tipo as u8,
                        a: f2,
                        b: u32::try_from(f3).map_err(|_| "entrada XRef inválida")?,
                    }
                }
                _ => Lida::Livre,
            };
            f(num, lida)?;
        }
    }
    Ok(())
}

/// Lê de novo um array de inteiros a partir do intervalo de bytes guardado (`/W`, `/Index`).
fn inteiros_em(an: &mut Analise, (ini, fim): (usize, usize)) -> Result<Vec<i64>, Falha> {
    let mut lex = Lexico::new(&an.b[..fim], ini);
    if !matches!(lex.proximo()?, Some(Token::AbreLista)) {
        return Err("array de inteiros esperado");
    }
    let mut v = Vec::new();
    loop {
        an.orc.no()?;
        match lex.proximo()? {
            Some(Token::Inteiro(n)) => v.push(n),
            Some(Token::FechaLista) => return Ok(v),
            _ => return Err("array de inteiros esperado"),
        }
    }
}

/// X1, X2, X4, X5, X6: cada entrada tipo 1 de cada secção, cada leitura fora de ordem e cada
/// tabela clássica da cadeia coincidem com o que o varrimento encontrou nessa posição.
pub(super) fn verificar_tipo1(an: &Analise) -> Result<(), Falha> {
    let corresponde = |off: usize, num: u32, ger: u32| {
        let pos = an.saltar_espacos(off);
        an.cabecalhos
            .binary_search_by_key(&pos, |c| c.offset)
            .is_ok_and(|i| an.cabecalhos[i].num == num && u32::from(an.cabecalhos[i].ger) == ger)
    };
    for e in an.entradas.iter().filter(|e| e.tipo == 1) {
        let off = usize::try_from(e.a).ok().filter(|&o| o < an.b.len());
        if !off.is_some_and(|o| corresponde(o, e.num, e.b)) {
            return Err("entrada XRef não corresponde a um objecto do corpo");
        }
    }
    for &(num, ger, off) in &an.leituras {
        if !corresponde(off, num, u32::from(ger)) {
            return Err("objecto lido pela XRef não coincide com o varrimento");
        }
    }
    for &off in &an.tabelas_cadeia {
        if an.tabelas_varrimento.binary_search(&off).is_err() {
            return Err("secção XRef fora da estrutura do corpo");
        }
    }
    Ok(())
}

/// X3: cada entrada tipo 2 aponta para uma ObjStm válida, com índice e número coerentes.
pub(super) fn verificar_tipo2(an: &Analise) -> Result<(), Falha> {
    for e in an.entradas.iter().filter(|e| e.tipo == 2) {
        let stm = u32::try_from(e.a).map_err(|_| "entrada XRef tipo 2 inválida")?;
        let ef = an
            .efectiva(stm)
            .filter(|x| x.tipo == 1 && x.b == 0)
            .ok_or("entrada tipo 2 aponta para algo que não é uma ObjStm válida")?;
        let off = an.saltar_espacos(ef.a as usize);
        let (_, _, numeros) = an
            .pares_objstm
            .iter()
            .find(|(n, o, _)| *n == stm && *o == off)
            .ok_or("entrada tipo 2 aponta para algo que não é uma ObjStm válida")?;
        if numeros.get(e.b as usize) != Some(&e.num) {
            return Err("entrada tipo 2 incoerente com a ObjStm");
        }
    }
    Ok(())
}
