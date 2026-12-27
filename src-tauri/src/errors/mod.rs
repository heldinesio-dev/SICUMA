//! Erros devolvidos ao frontend e registo de diagnóstico.
//!
//! O frontend recebe sempre uma mensagem legível; o detalhe técnico fica só no registo,
//! que nunca deve conter dados pessoais nem o conteúdo de documentos.

use serde::Serialize;
use std::fmt::Display;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoErro {
    /// Dados recebidos inválidos; a mensagem diz ao utilizador o que corrigir.
    Validacao,
    /// Falha interna ao executar a operação; a mensagem é genérica.
    Execucao,
    /// Operação não disponível neste momento ou neste ambiente.
    Indisponivel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErroApp {
    pub tipo: TipoErro,
    pub codigo: &'static str,
    pub mensagem: String,
}

impl ErroApp {
    pub fn validacao(codigo: &'static str, mensagem: impl Into<String>) -> Self {
        Self {
            tipo: TipoErro::Validacao,
            codigo,
            mensagem: mensagem.into(),
        }
    }

    /// `detalhe` vai só para o registo de diagnóstico, nunca para o frontend.
    pub fn execucao(codigo: &'static str, detalhe: impl Display) -> Self {
        registar(&format!("erro {codigo}: {detalhe}"));
        Self {
            tipo: TipoErro::Execucao,
            codigo,
            mensagem: "Não foi possível concluir a operação. Tente novamente.".into(),
        }
    }

    pub fn indisponivel(codigo: &'static str, mensagem: impl Into<String>) -> Self {
        Self {
            tipo: TipoErro::Indisponivel,
            codigo,
            mensagem: mensagem.into(),
        }
    }
}

/// Erros internos da base de dados. Nunca chegam ao frontend tal como são: convertem-se em `ErroApp`
/// (mensagem genérica) e o detalhe fica só no registo, sem caminhos nem dados pessoais.
#[derive(Debug)]
pub enum ErroBd {
    CaminhoInvalido(&'static str),
    Io(String),
    /// O ficheiro existe mas não é uma base de dados SQLite.
    Invalida,
    /// É uma base de dados SQLite, mas não é do SICUMA.
    Estranha,
    VersaoFutura {
        encontrada: u32,
        suportada: u32,
    },
    Corrompida(String),
    Migracao {
        versao: u32,
        detalhe: String,
    },
    Esquema(String),
    Bloqueada,
    Sql(String),
    Validacao {
        codigo: &'static str,
        mensagem: String,
    },
    Indisponivel,
    /// Caminho dos documentos recusado (componente que não é pasta real, fora da raiz).
    DocCaminhoInvalido(&'static str),
    /// O destino definitivo de um documento já existe no disco (nunca é sobrescrito).
    DocConflito,
    /// A raiz de dados está num armazenamento remoto, indeterminado ou sem suporte de hard links.
    DocFsNaoSuportado(&'static str),
    /// Não foi possível determinar se a operação ficou registada: nada foi apagado.
    DocEstadoIncerto(&'static str),
    /// O ficheiro definitivo não corresponde ao que esta operação escreveu.
    DocInconsistente(&'static str),
    /// O documento está registado mas o ficheiro (ou a sua pasta) não existe no disco.
    DocEmFalta(&'static str),
}

impl ErroBd {
    pub fn codigo(&self) -> &'static str {
        match self {
            Self::CaminhoInvalido(_) => "BD_CAMINHO_INVALIDO",
            Self::Io(_) => "BD_ERRO_IO",
            Self::Invalida => "BD_INVALIDA",
            Self::Estranha => "BD_ESTRANHA",
            Self::VersaoFutura { .. } => "BD_VERSAO_FUTURA",
            Self::Corrompida(_) => "BD_CORROMPIDA",
            Self::Migracao { .. } => "BD_MIGRACAO",
            Self::Esquema(_) => "BD_ESQUEMA",
            Self::Bloqueada => "BD_BLOQUEADA",
            Self::Sql(_) => "BD_ERRO",
            Self::Validacao { codigo, .. } => codigo,
            Self::Indisponivel => "BD_INDISPONIVEL",
            Self::DocCaminhoInvalido(_) => "DOC_CAMINHO_INVALIDO",
            Self::DocConflito => "DOC_CONFLITO",
            Self::DocFsNaoSuportado(_) => "DOC_FS_NAO_SUPORTADO",
            Self::DocEstadoIncerto(_) => "DOC_ESTADO_INCERTO",
            Self::DocInconsistente(_) => "DOC_INCONSISTENTE",
            Self::DocEmFalta(_) => "DOC_EM_FALTA",
        }
    }
}

impl Display for ErroBd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CaminhoInvalido(m) => write!(f, "caminho inválido: {m}"),
            Self::Io(d) | Self::Corrompida(d) | Self::Esquema(d) | Self::Sql(d) => write!(f, "{d}"),
            Self::Invalida => write!(f, "o ficheiro não é uma base de dados SQLite"),
            Self::Estranha => write!(f, "base de dados SQLite que não pertence ao SICUMA"),
            Self::VersaoFutura {
                encontrada,
                suportada,
            } => {
                write!(
                    f,
                    "esquema v{encontrada} é superior ao suportado (v{suportada})"
                )
            }
            Self::Migracao { versao, detalhe } => write!(f, "migração {versao}: {detalhe}"),
            Self::Bloqueada => write!(f, "ligação bloqueada ou ocupada"),
            Self::Validacao { codigo, mensagem } => write!(f, "{codigo}: {mensagem}"),
            Self::Indisponivel => write!(f, "base de dados indisponível"),
            Self::DocCaminhoInvalido(m) => write!(f, "caminho de documento inválido: {m}"),
            Self::DocConflito => write!(f, "o ficheiro definitivo do documento já existe"),
            Self::DocFsNaoSuportado(m)
            | Self::DocEstadoIncerto(m)
            | Self::DocInconsistente(m)
            | Self::DocEmFalta(m) => {
                write!(f, "{m}")
            }
        }
    }
}

impl From<rusqlite::Error> for ErroBd {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::{DatabaseBusy, DatabaseCorrupt, DatabaseLocked, NotADatabase};
        match &e {
            rusqlite::Error::SqliteFailure(f, _) => match f.code {
                NotADatabase => Self::Invalida,
                DatabaseCorrupt => Self::Corrompida(e.to_string()),
                DatabaseBusy | DatabaseLocked => Self::Bloqueada,
                _ => Self::Sql(e.to_string()),
            },
            _ => Self::Sql(e.to_string()),
        }
    }
}

impl From<std::io::Error> for ErroBd {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

impl From<ErroBd> for ErroApp {
    fn from(e: ErroBd) -> Self {
        match e {
            ErroBd::Validacao { codigo, mensagem } => ErroApp::validacao(codigo, mensagem),
            ErroBd::Indisponivel => ErroApp::indisponivel(
                "BD_INDISPONIVEL",
                "A base de dados não está disponível. Reinicie a aplicação; se persistir, contacte o suporte.",
            ),
            ErroBd::DocFsNaoSuportado(m) => {
                registar(&format!("erro DOC_FS_NAO_SUPORTADO: {m}"));
                ErroApp::indisponivel(
                    "DOC_FS_NAO_SUPORTADO",
                    "A pasta de dados do SICUMA está numa localização não suportada (rede ou disco amovível). Contacte o suporte.",
                )
            }
            ErroBd::DocConflito => {
                registar("erro DOC_CONFLITO: o ficheiro definitivo já existe");
                ErroApp {
                    tipo: TipoErro::Execucao,
                    codigo: "DOC_CONFLITO",
                    mensagem: "Já existe um ficheiro no lugar deste documento. Contacte o suporte."
                        .into(),
                }
            }
            ErroBd::DocEstadoIncerto(m) => {
                registar(&format!("erro DOC_ESTADO_INCERTO: {m}"));
                ErroApp {
                    tipo: TipoErro::Execucao,
                    codigo: "DOC_ESTADO_INCERTO",
                    // Nunca sugerir repetir: a operação pode ter ficado registada (duplicação).
                    mensagem: "Não foi possível confirmar se a operação ficou registada. Não a repita: reinicie a aplicação e consulte o registo antes de continuar."
                        .into(),
                }
            }
            outro => ErroApp::execucao(outro.codigo(), &outro),
        }
    }
}

/// Registo de diagnóstico (stderr) apenas em builds de desenvolvimento.
pub fn registar(texto: &str) {
    if cfg!(debug_assertions) {
        eprintln!("[SICUMA] {texto}");
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn execucao_nao_expoe_o_detalhe_interno() {
        let e = ErroApp::execucao("X", "caminho/interno/secreto");
        assert_eq!(e.tipo, TipoErro::Execucao);
        assert!(!e.mensagem.contains("secreto"));
    }

    #[test]
    fn serializa_com_tipo_em_snake_case() {
        let json = serde_json::to_string(&ErroApp::indisponivel("C", "m")).unwrap();
        assert_eq!(
            json,
            r#"{"tipo":"indisponivel","codigo":"C","mensagem":"m"}"#
        );
    }

    #[test]
    fn erro_bd_converte_para_erro_app_sem_expor_detalhe() {
        let e: ErroApp = ErroBd::Corrompida("página 7 /caminho/secreto".into()).into();
        assert_eq!((e.tipo, e.codigo), (TipoErro::Execucao, "BD_CORROMPIDA"));
        assert!(!e.mensagem.contains("secreto"));
        let e: ErroApp = ErroBd::Indisponivel.into();
        assert_eq!(
            (e.tipo, e.codigo),
            (TipoErro::Indisponivel, "BD_INDISPONIVEL")
        );
        let e: ErroApp = ErroBd::Validacao {
            codigo: "X",
            mensagem: "m".into(),
        }
        .into();
        assert_eq!(e.tipo, TipoErro::Validacao);
    }

    #[test]
    fn estado_incerto_nao_sugere_repetir() {
        let e: ErroApp = ErroBd::DocEstadoIncerto("detalhe interno").into();
        assert_eq!(
            (e.tipo, e.codigo),
            (TipoErro::Execucao, "DOC_ESTADO_INCERTO")
        );
        assert!(e.mensagem.contains("Não a repita"));
        assert!(!e.mensagem.contains("Tente novamente") && !e.mensagem.contains("detalhe"));
    }
}
