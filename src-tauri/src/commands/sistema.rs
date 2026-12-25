//! Commands de diagnóstico da fundação: provam o canal JavaScript ⇄ Rust, os valores de retorno,
//! a execução assíncrona e o tratamento de erros. Não tocam em dados de inscritos nem em ficheiros.

use crate::errors::{registar, ErroApp};
use crate::models::{EcoComunicacao, EstadoSistema};

pub const MAX_MENSAGEM: usize = 200;

fn estado_sistema() -> EstadoSistema {
    EstadoSistema {
        estado: "operacional",
        versao: env!("CARGO_PKG_VERSION"),
        plataforma: std::env::consts::OS,
        arquitectura: std::env::consts::ARCH,
    }
}

/// `simular` só tem efeito em builds de desenvolvimento, para demonstrar cada tipo de erro.
fn eco(mensagem: &str, simular: Option<&str>) -> Result<EcoComunicacao, ErroApp> {
    if cfg!(debug_assertions) {
        match simular {
            None => {}
            Some("validacao") => {
                return Err(ErroApp::validacao(
                    "SIMULADO",
                    "Erro de validação simulado.",
                ))
            }
            Some("execucao") => {
                return Err(ErroApp::execucao("SIMULADO", "falha de execução simulada"))
            }
            Some("indisponivel") => {
                return Err(ErroApp::indisponivel(
                    "SIMULADO",
                    "Operação indisponível (simulada).",
                ))
            }
            Some(_) => {
                return Err(ErroApp::validacao(
                    "SIMULACAO_DESCONHECIDA",
                    "Tipo de simulação desconhecido.",
                ))
            }
        }
    }
    let texto = mensagem.trim();
    if texto.is_empty() {
        return Err(ErroApp::validacao(
            "MENSAGEM_VAZIA",
            "Indique uma mensagem.",
        ));
    }
    let comprimento = texto.chars().count();
    if comprimento > MAX_MENSAGEM {
        return Err(ErroApp::validacao(
            "MENSAGEM_LONGA",
            format!("A mensagem não pode exceder {MAX_MENSAGEM} caracteres."),
        ));
    }
    Ok(EcoComunicacao {
        mensagem: texto.to_string(),
        comprimento,
    })
}

#[tauri::command]
pub async fn obter_estado_sistema() -> EstadoSistema {
    registar("IPC: obter_estado_sistema");
    estado_sistema()
}

#[tauri::command]
pub async fn obter_versao_sistema() -> String {
    registar("IPC: obter_versao_sistema");
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub async fn testar_comunicacao(
    mensagem: String,
    simular_erro: Option<String>,
) -> Result<EcoComunicacao, ErroApp> {
    registar("IPC: testar_comunicacao"); // o texto recebido não é registado
    eco(&mensagem, simular_erro.as_deref())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::errors::TipoErro;

    #[test]
    fn estado_e_operacional_e_traz_versao_do_pacote() {
        let e = estado_sistema();
        assert_eq!(e.estado, "operacional");
        assert_eq!(e.versao, env!("CARGO_PKG_VERSION"));
        assert!(!e.plataforma.is_empty() && !e.arquitectura.is_empty());
    }

    #[test]
    fn eco_devolve_mensagem_aparada_e_comprimento_em_caracteres() {
        let r = eco("  olá  ", None).unwrap();
        assert_eq!(
            r,
            EcoComunicacao {
                mensagem: "olá".into(),
                comprimento: 3
            }
        );
    }

    #[test]
    fn eco_rejeita_vazia_e_demasiado_longa() {
        assert_eq!(eco("   ", None).unwrap_err().codigo, "MENSAGEM_VAZIA");
        assert!(eco(&"a".repeat(MAX_MENSAGEM), None).is_ok());
        let e = eco(&"a".repeat(MAX_MENSAGEM + 1), None).unwrap_err();
        assert_eq!((e.tipo, e.codigo), (TipoErro::Validacao, "MENSAGEM_LONGA"));
    }

    #[test]
    fn simulacoes_geram_cada_tipo_de_erro_em_debug() {
        if !cfg!(debug_assertions) {
            return;
        }
        assert_eq!(
            eco("x", Some("validacao")).unwrap_err().tipo,
            TipoErro::Validacao
        );
        assert_eq!(
            eco("x", Some("execucao")).unwrap_err().tipo,
            TipoErro::Execucao
        );
        assert_eq!(
            eco("x", Some("indisponivel")).unwrap_err().tipo,
            TipoErro::Indisponivel
        );
        assert_eq!(
            eco("x", Some("outra")).unwrap_err().codigo,
            "SIMULACAO_DESCONHECIDA"
        );
    }
}
