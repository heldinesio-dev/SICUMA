//! Política contextual de conteúdo activo (A1–A9) e resolução das referências indirectas.
//!
//! Um nome só conta pelo papel estrutural do dicionário onde aparece. Cada objecto (corpo e ObjStm,
//! todas as revisões) deixa um `Resumo` de tamanho fixo e as suas referências de contexto:
//! - absolutas: o papel do alvo é certo (`/A 9 0 R` → acção), processadas sempre;
//! - condicionais: só valem se o próprio objecto vier a ter um papel (catálogo, acção, gatilhos,
//!   lista `/Annots` ou cadeia `/Next`), processadas quando isso se confirma.
//!
//! Uma referência numa posição relevante tem de existir (pelo menos uma versão com o mesmo número
//! e geração); caso contrário o resultado é `NaoVerificavel`. Um objecto `null` explícito vale null.
//! Todas as versões de `(n, g)` são avaliadas, incluindo as substituídas em revisões posteriores.

use super::lexico::Nome;
use super::objectos::{Info, InfoDic, InfoLista};
use super::{limites, Falha, Orcamento};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Papel {
    // absolutos
    Root,
    Names,
    AcroForm,
    Accao,
    /// Alvo de `/Next`: dicionário de acção ou array de acções.
    AccaoNext,
    Gatilhos,
    AccaoGatilho,
    Annots,
    MembroAnnots,
    Fs,
    SAccao,
    TipoIndirecto,
    SubtipoIndirecto,
    // condicionais
    SeAccaoS,
    SeAccaoNext,
    SeCatalogoNames,
    SeCatalogoAcroForm,
    SeGatilhosValor,
    SeListaMembro,
}

impl Papel {
    fn absoluto(self) -> bool {
        (self as u8) < (Papel::SeAccaoS as u8)
    }
}

/// Referência de contexto: 8 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RefContexto {
    pub alvo: u32,
    pub ger: u16,
    pub papel: Papel,
}

impl RefContexto {
    /// Uma referência condicional de acção passa a absoluta quando o dicionário é acção.
    pub fn confirmar_accao(self) -> Self {
        let papel = match self.papel {
            Papel::SeAccaoS => Papel::SAccao,
            Papel::SeAccaoNext => Papel::AccaoNext,
            p => p,
        };
        Self { papel, ..self }
    }

    pub fn confirmar_gatilho(self) -> Self {
        let papel = match self.papel {
            Papel::SeGatilhosValor => Papel::AccaoGatilho,
            p => p,
        };
        Self { papel, ..self }
    }
}

/// Motivos guardados nos resumos como índice (u8) nesta tabela; 0 = nenhum.
const MOTIVOS: [Falha; 17] = [
    "",
    "acção /S /JavaScript",
    "acção /S /Launch",
    "acção /S /SubmitForm",
    "acção /S /ImportData",
    "acção /S /GoToE",
    "acção /S /GoToR",
    "acção /S /Rendition",
    "acção /S /RichMediaExecute",
    "acção /S /Movie",
    "acção /S /Sound",
    "/JS num dicionário de acção",
    "anotação /FileAttachment",
    "anotação /RichMedia",
    "anotação /3D",
    "anotação /Movie",
    "anotação /Sound",
];

/// "/JS num dicionário de acção" (A2).
pub(super) const MOTIVO_JS: Falha = MOTIVOS[11];

fn codigo(m: Option<Falha>) -> u8 {
    m.and_then(|m| MOTIVOS.iter().position(|&x| x == m))
        .map_or(0, |i| i as u8)
}

fn motivo(c: u8) -> Option<Falha> {
    (c != 0).then(|| MOTIVOS[c as usize])
}

/// A1: acções proibidas.
pub(super) fn motivo_accao(s: Nome) -> Option<Falha> {
    let i = match s {
        Nome::JavaScript => 1,
        Nome::Launch => 2,
        Nome::SubmitForm => 3,
        Nome::ImportData => 4,
        Nome::GoToE => 5,
        Nome::GoToR => 6,
        Nome::Rendition => 7,
        Nome::RichMediaExecute => 8,
        Nome::Movie => 9,
        Nome::Sound => 10,
        _ => return None,
    };
    Some(MOTIVOS[i])
}

/// A9: subtipos de anotação proibidos.
pub(super) fn motivo_anotacao(subtipo: Nome) -> Option<Falha> {
    let i = match subtipo {
        Nome::FileAttachment => 12,
        Nome::RichMedia => 13,
        Nome::TresD => 14,
        Nome::Movie => 15,
        Nome::Sound => 16,
        _ => return None,
    };
    Some(MOTIVOS[i])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum TipoValor {
    Nulo,
    Nome,
    Dic,
    Lista,
    Outro,
}

mod marca {
    pub const E_ACCAO: u16 = 1;
    pub const TEM_EF: u16 = 1 << 1;
    pub const NAMES_JS: u16 = 1 << 2;
    pub const NAMES_EF: u16 = 1 << 3;
    pub const ACROFORM_XFA: u16 = 1 << 4;
    pub const CHAVE_JAVASCRIPT: u16 = 1 << 5;
    pub const CHAVE_EMBEDDEDFILES: u16 = 1 << 6;
    pub const CHAVE_XFA: u16 = 1 << 7;
    pub const AA_COM_ACCAO: u16 = 1 << 8;
}

/// Resumo semântico de uma versão de objecto: tamanho fixo (G2).
#[derive(Debug, Clone, Copy)]
pub(super) struct Resumo {
    pub num: u32,
    pub ger: u16,
    tipo: TipoValor,
    nome: Nome,
    marcas: u16,
    perigo_accao: u8,
    perigo_anot: u8,
    /// Referências condicionais deste objecto: `refs[inicio..fim]`.
    inicio: u32,
    fim: u32,
}

/// Cria o resumo de um objecto e acrescenta as suas referências condicionais à tabela.
pub(super) fn resumir(
    num: u32,
    ger: u16,
    info: Info,
    refs: &mut Vec<RefContexto>,
    orc: &mut Orcamento,
) -> Result<Resumo, Falha> {
    orc.novo_resumo()?;
    let inicio = refs.len() as u32;
    let mut r = Resumo {
        num,
        ger,
        tipo: TipoValor::Outro,
        nome: Nome::Outro,
        marcas: 0,
        perigo_accao: 0,
        perigo_anot: 0,
        inicio,
        fim: inicio,
    };
    match info {
        Info::Nulo => r.tipo = TipoValor::Nulo,
        Info::Nome(n) => {
            r.tipo = TipoValor::Nome;
            r.nome = n;
        }
        Info::Dic(d) => resumir_dic(&mut r, *d, refs),
        Info::Lista(l) => resumir_lista(&mut r, *l, refs, orc)?,
        Info::Inteiro(_) | Info::Ref(..) | Info::Outro => {}
    }
    r.fim = refs.len() as u32;
    Ok(r)
}

fn resumir_dic(r: &mut Resumo, d: InfoDic, refs: &mut Vec<RefContexto>) {
    use marca::*;
    r.tipo = TipoValor::Dic;
    for (activa, m) in [
        (d.e_accao, E_ACCAO),
        (d.tem_ef, TEM_EF),
        (d.names_js, NAMES_JS),
        (d.names_ef, NAMES_EF),
        (d.acroform_xfa, ACROFORM_XFA),
        (d.chave_javascript, CHAVE_JAVASCRIPT),
        (d.chave_embeddedfiles, CHAVE_EMBEDDEDFILES),
        (d.chave_xfa, CHAVE_XFA),
        (d.aa_com_accao, AA_COM_ACCAO),
    ] {
        if activa {
            r.marcas |= m;
        }
    }
    r.perigo_accao = codigo(d.perigo_accao);
    r.perigo_anot = codigo(d.perigo_anot);
    // Já contadas em G3 quando foram criadas.
    refs.extend(d.refs_se_accao);
    refs.extend(d.refs_se_catalogo);
    refs.extend(d.refs_se_gatilhos);
}

fn resumir_lista(
    r: &mut Resumo,
    l: InfoLista,
    refs: &mut Vec<RefContexto>,
    orc: &mut Orcamento,
) -> Result<(), Falha> {
    r.tipo = TipoValor::Lista;
    r.perigo_accao = codigo(l.perigo_accao);
    r.perigo_anot = codigo(l.perigo_anot);
    refs.extend(l.refs_se_accao);
    for (alvo, ger) in l.membros {
        refs.push(orc.nova_ref(Papel::SeListaMembro, alvo, ger)?);
    }
    Ok(())
}

/// Resultado da resolução: o primeiro conteúdo activo encontrado, ou `Err` (não verificável).
pub(super) fn resolver(
    resumos: &[Resumo],
    refs: &[RefContexto],
    limite_passos: usize,
) -> Result<Option<Falha>, Falha> {
    use marca::*;
    // Índice ordenado por (num, ger) para pesquisa binária.
    let mut indice: Vec<u32> = (0..resumos.len() as u32).collect();
    indice.sort_unstable_by_key(|&i| (resumos[i as usize].num, resumos[i as usize].ger));
    let versoes = |num: u32, ger: u16| {
        let ini = indice.partition_point(|&i| {
            let r = &resumos[i as usize];
            (r.num, r.ger) < (num, ger)
        });
        let fim = indice.partition_point(|&i| {
            let r = &resumos[i as usize];
            (r.num, r.ger) <= (num, ger)
        });
        &indice[ini..fim]
    };

    let mut visitados: Vec<u32> = vec![0; resumos.len()];
    let mut trabalho: Vec<RefContexto> = refs
        .iter()
        .copied()
        .filter(|r| r.papel.absoluto())
        .collect();
    let mut passos = 0usize;
    let mut raizes = 0usize;
    let mut nao_verificavel: Option<Falha> = None;

    while let Some(item) = trabalho.pop() {
        let alvos = versoes(item.alvo, item.ger);
        if alvos.is_empty() {
            nao_verificavel.get_or_insert("referência inexistente numa posição relevante");
            continue;
        }
        for &i in alvos {
            passos += 1;
            if passos > limite_passos {
                return Err("limite de passos de resolução excedido");
            }
            let bit = 1u32 << (item.papel as u8);
            if visitados[i as usize] & bit != 0 {
                if item.papel == Papel::AccaoNext {
                    nao_verificavel.get_or_insert("ciclo na cadeia /Next");
                }
                continue;
            }
            visitados[i as usize] |= bit;
            let r = &resumos[i as usize];
            if r.tipo == TipoValor::Nulo {
                continue;
            }
            let condicionais = &refs[r.inicio as usize..r.fim as usize];
            let mut empilhar = |de: Papel, para: Papel| {
                trabalho.extend(
                    condicionais
                        .iter()
                        .filter(|c| c.papel == de)
                        .map(|c| RefContexto { papel: para, ..*c }),
                );
            };
            let dic = r.tipo == TipoValor::Dic;
            let lista = r.tipo == TipoValor::Lista;
            match item.papel {
                Papel::Root if dic => {
                    raizes += 1;
                    if r.marcas & NAMES_JS != 0 {
                        return Ok(Some("/Names /JavaScript no catálogo"));
                    }
                    if r.marcas & NAMES_EF != 0 {
                        return Ok(Some("/Names /EmbeddedFiles no catálogo"));
                    }
                    if r.marcas & ACROFORM_XFA != 0 {
                        return Ok(Some("/XFA no /AcroForm do catálogo"));
                    }
                    empilhar(Papel::SeCatalogoNames, Papel::Names);
                    empilhar(Papel::SeCatalogoAcroForm, Papel::AcroForm);
                }
                Papel::Names if dic => {
                    if r.marcas & CHAVE_JAVASCRIPT != 0 {
                        return Ok(Some("/Names /JavaScript no catálogo"));
                    }
                    if r.marcas & CHAVE_EMBEDDEDFILES != 0 {
                        return Ok(Some("/Names /EmbeddedFiles no catálogo"));
                    }
                }
                Papel::AcroForm if dic && r.marcas & CHAVE_XFA != 0 => {
                    return Ok(Some("/XFA no /AcroForm do catálogo"));
                }
                // /A e /OpenAction: um array é um destino, não uma acção.
                Papel::Accao | Papel::AccaoNext if dic => {
                    if let Some(m) = motivo(r.perigo_accao) {
                        return Ok(Some(m));
                    }
                    empilhar(Papel::SeAccaoS, Papel::SAccao);
                    empilhar(Papel::SeAccaoNext, Papel::AccaoNext);
                }
                Papel::AccaoNext if lista => {
                    if let Some(m) = motivo(r.perigo_accao) {
                        return Ok(Some(m));
                    }
                    empilhar(Papel::SeListaMembro, Papel::AccaoNext);
                    empilhar(Papel::SeAccaoS, Papel::SAccao);
                    empilhar(Papel::SeAccaoNext, Papel::AccaoNext);
                }
                Papel::SAccao if r.tipo == TipoValor::Nome => {
                    if let Some(m) = motivo_accao(r.nome) {
                        return Ok(Some(m));
                    }
                }
                Papel::Gatilhos if dic => {
                    if r.marcas & AA_COM_ACCAO != 0 {
                        return Ok(Some("/AA com acção automática"));
                    }
                    empilhar(Papel::SeGatilhosValor, Papel::AccaoGatilho);
                }
                Papel::AccaoGatilho if dic && r.marcas & E_ACCAO != 0 => {
                    return Ok(Some("/AA com acção automática"));
                }
                Papel::Annots if lista => {
                    if let Some(m) = motivo(r.perigo_anot) {
                        return Ok(Some(m));
                    }
                    empilhar(Papel::SeListaMembro, Papel::MembroAnnots);
                }
                Papel::MembroAnnots if dic => {
                    if let Some(m) = motivo(r.perigo_anot) {
                        return Ok(Some(m));
                    }
                }
                Papel::Fs if dic && r.marcas & TEM_EF != 0 => {
                    return Ok(Some("/EF numa especificação de ficheiro (anexo)"));
                }
                // /Type e /Subtype indirectos com valor estrutural: interpretação não verificável.
                Papel::TipoIndirecto
                    if r.tipo == TipoValor::Nome
                        && matches!(
                            r.nome,
                            Nome::Action | Nome::Annot | Nome::Filespec | Nome::EmbeddedFile
                        ) =>
                {
                    nao_verificavel.get_or_insert("/Type indirecto com valor estrutural");
                }
                Papel::SubtipoIndirecto
                    if r.tipo == TipoValor::Nome && motivo_anotacao(r.nome).is_some() =>
                {
                    nao_verificavel
                        .get_or_insert("/Subtype indirecto com valor de anotação proibido");
                }
                // Tipo inesperado numa referência existente: não é uma acção (coincidência).
                _ => {}
            }
        }
    }
    if let Some(m) = nao_verificavel {
        return Err(m);
    }
    if raizes == 0 {
        return Err("sem /Root resolúvel");
    }
    Ok(None)
}

/// Limite real usado em produção.
pub(super) const PASSOS: usize = limites::PASSOS_RESOLUCAO;

#[cfg(test)]
mod testes {
    use super::{RefContexto, Resumo};

    /// G2 e G3: registos de tamanho fixo (a estimativa de memória depende destes valores).
    #[test]
    fn resumo_e_referencia_tem_tamanho_fixo() {
        assert!(
            std::mem::size_of::<Resumo>() <= 24,
            "Resumo: {}",
            std::mem::size_of::<Resumo>()
        );
        assert_eq!(std::mem::size_of::<RefContexto>(), 8);
    }
}
