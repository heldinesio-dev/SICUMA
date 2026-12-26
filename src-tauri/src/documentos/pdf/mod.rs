//! Analisador ESTRUTURAL de PDF para o BI (Etapa 03, F3).
//!
//! Determina se um PDF é suportado, não encriptado, estruturalmente íntegro e sem os mecanismos de
//! conteúdo activo abrangidos pela política (A1–A9). Não é um visualizador nem um validador de
//! conformidade: a aceitação significa apenas `MENSAGEM_ACEITE`, nunca que o PDF é seguro.
//!
//! Fases: pré-condições → cadeia XRef (P5) → varrimento sequencial do corpo → verificação cruzada
//! (X1–X6) → ObjStm → X3 → resolução contextual das referências → resultado com precedência
//! Encriptado > ConteudoActivo > NaoVerificavel > SemConteudoActivoDetectado.
//! Só as ObjStm e as XRef streams são descodificadas; strings, comentários e as restantes streams
//! (páginas, imagens, fontes) nunca são inspeccionadas. Corre fora do Mutex da BD.

mod fluxos;
mod lexico;
mod objectos;
mod politica;
mod xref;

use super::{imagens, Formato, TipoDocumento};
use crate::errors::{registar, ErroBd};
use fluxos::{MetaObjStm, ObjStm};
use lexico::{Lexico, Nome, Token};
use objectos::{Comprimento, Info, Parser};
use politica::{resumir, Papel, RefContexto, Resumo};
use xref::Entrada;

pub const MENSAGEM_ACEITE: &str =
    "Não foi detectado conteúdo activo abrangido pela análise estrutural implementada.";

/// Limites de recursos (todos produzem `NaoVerificavel` quando excedidos).
pub mod limites {
    /// Dados descomprimidos (ObjStm e XRef streams), por PDF, cobrados pela capacidade.
    pub const DESCOMPRIMIDO: usize = 16 * 1024 * 1024;
    /// L1: valores PDF analisados num único objecto.
    pub const NOS_POR_OBJECTO: usize = 500_000;
    /// G1: valores PDF analisados no documento inteiro (nunca recomeça).
    pub const NOS_TOTAIS: usize = 2_000_000;
    /// G2: resumos semânticos (versões de objectos do corpo e das ObjStm).
    pub const OBJECTOS: usize = 100_000;
    /// G3: referências de contexto.
    pub const REFS_CONTEXTO: usize = 250_000;
    /// G4: entradas XRef em uso (guardadas) e livres (só contadas).
    pub const ENTRADAS_EM_USO: usize = 100_000;
    pub const ENTRADAS_LIVRES: usize = 1_000_000;
    pub const PROFUNDIDADE: usize = 64;
    pub const N_OBJSTM: usize = 10_000;
    pub const SECCOES_XREF: usize = 64;
    pub const NOME: usize = 127;
    pub const RECURSAO_LENGTH: usize = 4;
    pub const PASSOS_RESOLUCAO: usize = 1_000_000;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultadoPdf {
    SemConteudoActivoDetectado,
    Encriptado,
    ConteudoActivo(&'static str),
    NaoVerificavel(&'static str),
}

/// Motivo interno de uma análise que não pôde ser concluída (vira `NaoVerificavel`).
type Falha = &'static str;

/// Orçamento global de um documento. Único por análise, passado por referência a todas as fases.
#[derive(Debug, Default)]
pub(super) struct Orcamento {
    pub nos_total: usize,
    nos_objecto: usize,
    pub descomprimido: usize,
    pub refs: usize,
    pub resumos: usize,
    em_uso: usize,
    livres: usize,
}

impl Orcamento {
    fn no(&mut self) -> Result<(), Falha> {
        self.nos_total += 1;
        self.nos_objecto += 1;
        if self.nos_objecto > limites::NOS_POR_OBJECTO {
            return Err("limite de nós por objecto excedido");
        }
        if self.nos_total > limites::NOS_TOTAIS {
            return Err("orçamento global de nós excedido");
        }
        Ok(())
    }

    /// L1 é por objecto; G1 continua a acumular.
    fn novo_objecto(&mut self) {
        self.nos_objecto = 0;
    }

    fn nova_ref(&mut self, papel: Papel, alvo: u32, ger: u16) -> Result<RefContexto, Falha> {
        self.refs += 1;
        if self.refs > limites::REFS_CONTEXTO {
            return Err("orçamento de referências de contexto excedido");
        }
        Ok(RefContexto { alvo, ger, papel })
    }

    fn novo_resumo(&mut self) -> Result<(), Falha> {
        self.resumos += 1;
        if self.resumos > limites::OBJECTOS {
            return Err("limite de objectos excedido");
        }
        Ok(())
    }

    fn entrada_em_uso(&mut self) -> Result<(), Falha> {
        self.em_uso += 1;
        if self.em_uso > limites::ENTRADAS_EM_USO {
            return Err("limite de entradas XRef em uso excedido");
        }
        Ok(())
    }

    fn entrada_livre(&mut self) -> Result<(), Falha> {
        self.livres += 1;
        if self.livres > limites::ENTRADAS_LIVRES {
            return Err("limite de entradas XRef livres excedido");
        }
        Ok(())
    }
}

/// Cabeçalho de um objecto do corpo encontrado no varrimento (ordenado por offset).
#[derive(Debug, Clone, Copy)]
struct Cabecalho {
    offset: usize,
    num: u32,
    ger: u16,
}

/// Objecto lido: valor do topo (resumido) e intervalo dos dados da stream, se tiver.
struct Objecto {
    num: u32,
    ger: u16,
    offset: usize,
    info: Info,
    stream: Option<(usize, usize)>,
    fim: usize,
}

struct Analise<'a> {
    b: &'a [u8],
    orc: Orcamento,
    encriptado: bool,
    achado: Option<Falha>,
    refs: Vec<RefContexto>,
    resumos: Vec<Resumo>,
    entradas: Vec<Entrada>,
    efectivo: Vec<Entrada>,
    cabecalhos: Vec<Cabecalho>,
    /// Objectos lidos pela XRef fora de ordem (XRef streams, /Length, ObjStm): têm de coincidir
    /// com o varrimento (X4, X6).
    leituras: Vec<(u32, u16, usize)>,
    tabelas_cadeia: Vec<usize>,
    tabelas_varrimento: Vec<usize>,
    objstm: Vec<ObjStm>,
    pares_objstm: Vec<(u32, usize, Vec<u32>)>,
}

/// Métricas de uma análise (orçamentos consumidos), para medições e testes.
#[derive(Debug, Clone, Copy, Default)]
pub struct Metricas {
    pub nos: usize,
    pub refs: usize,
    pub resumos: usize,
    pub descomprimido: usize,
}

pub fn analisar_pdf(bytes: &[u8]) -> ResultadoPdf {
    analisar_com(bytes, politica::PASSOS).0
}

/// Igual a `analisar_pdf`, devolvendo também os orçamentos consumidos.
pub fn analisar_com_metricas(bytes: &[u8]) -> (ResultadoPdf, Metricas) {
    analisar_com(bytes, politica::PASSOS)
}

/// Análise com o limite de passos de resolução indicado (o de produção é `PASSOS_RESOLUCAO`).
pub(super) fn analisar_com(bytes: &[u8], passos: usize) -> (ResultadoPdf, Metricas) {
    let mut a = Analise {
        b: bytes,
        orc: Orcamento::default(),
        encriptado: false,
        achado: None,
        refs: Vec::new(),
        resumos: Vec::new(),
        entradas: Vec::new(),
        efectivo: Vec::new(),
        cabecalhos: Vec::new(),
        leituras: Vec::new(),
        tabelas_cadeia: Vec::new(),
        tabelas_varrimento: Vec::new(),
        objstm: Vec::new(),
        pares_objstm: Vec::new(),
    };
    let r = a.executar(passos);
    let metricas = Metricas {
        nos: a.orc.nos_total,
        refs: a.orc.refs,
        resumos: a.orc.resumos,
        descomprimido: a.orc.descomprimido,
    };
    // Precedência: Encriptado > ConteudoActivo > NaoVerificavel > aceitação.
    let resultado = if a.encriptado {
        ResultadoPdf::Encriptado
    } else if let Some(m) = a.achado {
        ResultadoPdf::ConteudoActivo(m)
    } else if let Err(m) = r {
        ResultadoPdf::NaoVerificavel(m)
    } else {
        ResultadoPdf::SemConteudoActivoDetectado
    };
    (resultado, metricas)
}

/// Valida um BI: tamanho (≤ 4 MiB), formato PDF real e análise estrutural.
pub fn validar_bi(bytes: &[u8]) -> Result<(), ErroBd> {
    imagens::verificar_tamanho(TipoDocumento::Bi, bytes.len())?;
    match imagens::detectar_formato(bytes) {
        Some(Formato::Pdf) => {}
        Some(_) => {
            return Err(ErroBd::Validacao {
                codigo: "DOC_FORMATO_INCOMPATIVEL",
                mensagem: "O formato do ficheiro não é aceite para este documento.".into(),
            })
        }
        None => {
            return Err(ErroBd::Validacao {
                codigo: "DOC_FORMATO_DESCONHECIDO",
                mensagem: "O BI tem de ser um ficheiro PDF.".into(),
            })
        }
    }
    let (codigo, mensagem, motivo) = match analisar_pdf(bytes) {
        ResultadoPdf::SemConteudoActivoDetectado => return Ok(()),
        ResultadoPdf::Encriptado => (
            "DOC_PDF_ENCRIPTADO",
            "O PDF está encriptado ou protegido; envie uma versão sem protecção.",
            "encriptado",
        ),
        ResultadoPdf::ConteudoActivo(m) => (
            "DOC_PDF_CONTEUDO_ACTIVO",
            "O PDF contém conteúdo activo (por exemplo, JavaScript ou ficheiros anexados) e não é aceite.",
            m,
        ),
        ResultadoPdf::NaoVerificavel(m) => (
            "DOC_PDF_NAO_VERIFICAVEL",
            "Não foi possível verificar o PDF; volte a gerá-lo ou digitalizá-lo.",
            m,
        ),
    };
    registar(&format!("BI recusado ({codigo}): {motivo}"));
    Err(ErroBd::Validacao {
        codigo,
        mensagem: mensagem.into(),
    })
}

/// Cabeçalho `%PDF-1.0`…`%PDF-1.7` ou `%PDF-2.0` no offset 0, `%%EOF` nos últimos 1024 bytes e
/// `startxref` válido. Devolve o offset indicado por `startxref`.
fn precondicoes(b: &[u8]) -> Result<usize, Falha> {
    let versao_ok = b.len() > 8
        && b.starts_with(b"%PDF-")
        && (matches!(&b[5..8], [b'1', b'.', b'0'..=b'7']) || &b[5..8] == b"2.0")
        && lexico::e_espaco(b[8]);
    if !versao_ok {
        return Err("cabeçalho %PDF- inválido, fora do offset 0 ou versão não suportada");
    }
    let cauda = b.len().saturating_sub(1024);
    let eof = procurar_ultimo(&b[cauda..], b"%%EOF")
        .map(|i| cauda + i)
        .ok_or("%%EOF em falta no fim do ficheiro")?;
    let sx = procurar_ultimo(&b[..eof], b"startxref").ok_or("startxref em falta")?;
    let mut lex = Lexico::new(&b[..eof], sx + b"startxref".len());
    match (lex.proximo()?, lex.proximo()?) {
        (Some(Token::Inteiro(n)), None) => usize::try_from(n)
            .ok()
            .filter(|&o| o < b.len())
            .ok_or("startxref inválido"),
        _ => Err("startxref inválido"),
    }
}

fn procurar_ultimo(h: &[u8], agulha: &[u8]) -> Option<usize> {
    h.windows(agulha.len()).rposition(|w| w == agulha)
}

impl<'a> Analise<'a> {
    fn executar(&mut self, passos: usize) -> Result<(), Falha> {
        let startxref = precondicoes(self.b)?;
        xref::ler_cadeia(self, startxref)?;
        if self.encriptado {
            return Ok(()); // não se descomprime nada de um PDF encriptado
        }
        self.varrer()?;
        if self.encriptado {
            return Ok(());
        }
        xref::verificar_tipo1(self)?;
        fluxos::processar_objstms(self)?;
        xref::verificar_tipo2(self)?;
        if let Some(m) = politica::resolver(&self.resumos, &self.refs, passos)? {
            self.achado.get_or_insert(m);
        }
        Ok(())
    }

    fn saltar_espacos(&self, pos: usize) -> usize {
        let mut l = Lexico::new(self.b, pos);
        l.saltar_espacos();
        l.pos
    }

    fn efectiva(&self, num: u32) -> Option<Entrada> {
        self.efectivo
            .binary_search_by_key(&num, |e| e.num)
            .ok()
            .map(|i| self.efectivo[i])
    }

    /// Varrimento sequencial do corpo inteiro: objectos, tabelas clássicas e trailers.
    fn varrer(&mut self) -> Result<(), Falha> {
        let mut pos = 0;
        loop {
            let mut lex = Lexico::new(self.b, pos);
            lex.saltar_espacos();
            let ini = lex.pos;
            match lex.proximo()? {
                None => return Ok(()),
                Some(Token::Inteiro(_)) => {
                    let o = self.ler_objecto(ini, false, true, 0)?;
                    pos = o.fim;
                    self.registar_objecto(o)?;
                }
                Some(Token::Palavra(b"xref")) => {
                    self.tabelas_varrimento.push(ini);
                    let (campos, depois) = xref::ler_classica(self, ini, 0, false)?;
                    if let Some(root) = campos.root {
                        let r = self.orc.nova_ref(Papel::Root, root.0, root.1)?;
                        self.refs.push(r);
                    }
                    if campos.encrypt {
                        self.encriptado = true;
                    }
                    pos = depois;
                }
                Some(Token::Palavra(b"startxref")) => match lex.proximo()? {
                    Some(Token::Inteiro(_)) => pos = lex.pos,
                    _ => return Err("startxref inválido no corpo"),
                },
                _ => return Err("conteúdo inesperado no corpo do PDF"),
            }
        }
    }

    fn registar_objecto(&mut self, o: Objecto) -> Result<(), Falha> {
        self.cabecalhos.push(Cabecalho {
            offset: o.offset,
            num: o.num,
            ger: o.ger,
        });
        if let Info::Dic(d) = &o.info {
            if d.tipo == Some(Nome::XRef) {
                // Uma XRef stream também é um trailer.
                if let Some(root) = d.campos.root {
                    let r = self.orc.nova_ref(Papel::Root, root.0, root.1)?;
                    self.refs.push(r);
                }
                if d.campos.encrypt {
                    self.encriptado = true;
                }
            }
            if d.tipo == Some(Nome::ObjStm) {
                let stream = o.stream.ok_or("ObjStm sem dados")?;
                let meta = meta_objstm(o.num, o.offset, &d.campos, stream)?;
                match self.objstm.iter_mut().find(|s| s.meta.offset == o.offset) {
                    Some(s) => s.varrida = true,
                    None => self.objstm.push(ObjStm {
                        meta,
                        varrida: true,
                        buffer: None,
                    }),
                }
            }
        }
        let r = resumir(o.num, o.ger, o.info, &mut self.refs, &mut self.orc)?;
        self.resumos.push(r);
        Ok(())
    }

    /// Lê `n g obj … endobj` a partir de `pos`. `descartavel`: as referências e os achados não
    /// ficam (leitura fora de ordem, repetida depois no varrimento). As streams são saltadas pelo
    /// `/Length` validado, com `endstream` obrigatório.
    fn ler_objecto(
        &mut self,
        pos: usize,
        descartavel: bool,
        length_indirecto: bool,
        nivel: usize,
    ) -> Result<Objecto, Falha> {
        let mut lex = Lexico::new(self.b, pos);
        lex.saltar_espacos();
        let offset = lex.pos;
        let (num, ger) = match (lex.proximo()?, lex.proximo()?, lex.proximo()?) {
            (Some(Token::Inteiro(n)), Some(Token::Inteiro(g)), Some(Token::Palavra(b"obj"))) => (
                u32::try_from(n).map_err(|_| "número de objecto inválido")?,
                u16::try_from(g).map_err(|_| "geração de objecto inválida")?,
            ),
            _ => return Err("cabeçalho de objecto esperado"),
        };
        self.orc.novo_objecto();
        let (info, depois) = {
            let (mut refs_tmp, mut achado_tmp) = (Vec::new(), None);
            let (refs, achado) = if descartavel {
                (&mut refs_tmp, &mut achado_tmp)
            } else {
                (&mut self.refs, &mut self.achado)
            };
            let mut p = Parser::new(lex, &mut self.orc, refs, achado);
            let info = p.valor_topo()?;
            (info, p.lex.pos)
        };
        let mut lex = Lexico::new(self.b, depois);
        let stream = match lex.proximo()? {
            Some(Token::Palavra(b"endobj")) => None,
            Some(Token::Palavra(b"stream")) => {
                let Info::Dic(d) = &info else {
                    return Err("stream sem dicionário");
                };
                // EOL obrigatório depois de `stream`: CRLF ou LF.
                let ini = match (self.b.get(lex.pos), self.b.get(lex.pos + 1)) {
                    (Some(b'\r'), Some(b'\n')) => lex.pos + 2,
                    (Some(b'\n'), _) => lex.pos + 1,
                    _ => return Err("EOL em falta depois de stream"),
                };
                let tamanho = match d.campos.length {
                    Some(Comprimento::Directo(l)) if l >= 0 => l as usize,
                    Some(Comprimento::Indirecto(n, g)) if length_indirecto => {
                        self.resolver_length(n, g, nivel)?
                    }
                    Some(Comprimento::Indirecto(..)) => {
                        return Err("/Length indirecto não permitido nesta stream")
                    }
                    _ => return Err("/Length em falta ou inválido"),
                };
                let fim = ini
                    .checked_add(tamanho)
                    .filter(|&f| f <= self.b.len())
                    .ok_or("/Length além do fim do ficheiro")?;
                lex = Lexico::new(self.b, fim);
                if !matches!(lex.proximo()?, Some(Token::Palavra(b"endstream"))) {
                    return Err("endstream em falta no fim da stream");
                }
                if !matches!(lex.proximo()?, Some(Token::Palavra(b"endobj"))) {
                    return Err("endobj em falta");
                }
                Some((ini, fim))
            }
            _ => return Err("endobj em falta"),
        };
        Ok(Objecto {
            num,
            ger,
            offset,
            info,
            stream,
            fim: lex.pos,
        })
    }

    /// X6: `/Length` indirecto pelo mapa efectivo (geração, inteiro ≥ 0, offset coerente).
    fn resolver_length(&mut self, num: u32, ger: u16, nivel: usize) -> Result<usize, Falha> {
        if nivel >= limites::RECURSAO_LENGTH {
            return Err("recursão máxima na resolução de /Length");
        }
        let e = self
            .efectiva(num)
            .ok_or("/Length indirecto sem entrada na XRef")?;
        // V1: na revisão mais recente o objecto já não existe; não se usa uma versão antiga.
        if e.liberada {
            return Err(
                "/Length indirecto aponta para um objecto libertado numa revisão posterior",
            );
        }
        match e.tipo {
            1 => {
                if e.b != u32::from(ger) {
                    return Err("/Length indirecto com geração diferente da XRef");
                }
                let o = self.ler_objecto(e.a as usize, true, true, nivel + 1)?;
                if (o.num, o.ger) != (num, ger) {
                    return Err("XRef incoerente para /Length");
                }
                match o.info {
                    Info::Inteiro(v) if v >= 0 && o.stream.is_none() => {
                        self.leituras.push((num, ger, o.offset));
                        Ok(v as usize)
                    }
                    _ => Err("/Length indirecto não é um inteiro"),
                }
            }
            _ => {
                if ger != 0 {
                    return Err("/Length indirecto com geração diferente da XRef");
                }
                let stm = u32::try_from(e.a).map_err(|_| "entrada XRef tipo 2 inválida")?;
                fluxos::inteiro_em_objstm(self, stm, e.b, num, nivel + 1)
            }
        }
    }

    /// ObjStm lida pela XRef antes de o varrimento lá chegar (resolução de /Length).
    fn ler_objstm_fora_de_ordem(
        &mut self,
        offset: usize,
        num: u32,
        nivel: usize,
    ) -> Result<MetaObjStm, Falha> {
        let o = self.ler_objecto(offset, true, true, nivel)?;
        if (o.num, o.ger) != (num, 0) {
            return Err("XRef incoerente para a ObjStm");
        }
        let Info::Dic(d) = &o.info else {
            return Err("ObjStm sem dicionário");
        };
        if d.tipo != Some(Nome::ObjStm) {
            return Err("entrada tipo 2 aponta para algo que não é uma ObjStm válida");
        }
        self.leituras.push((o.num, o.ger, o.offset));
        meta_objstm(
            o.num,
            o.offset,
            &d.campos,
            o.stream.ok_or("ObjStm sem dados")?,
        )
    }
}

fn meta_objstm(
    num: u32,
    offset: usize,
    c: &objectos::Campos,
    dados: (usize, usize),
) -> Result<MetaObjStm, Falha> {
    Ok(MetaObjStm {
        num,
        offset,
        n: c.n.ok_or("ObjStm sem /N")?,
        first: c.first.ok_or("ObjStm sem /First")?,
        filtro: c.filtro,
        parametros: c.parametros,
        dados,
    })
}
