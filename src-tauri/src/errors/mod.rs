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
        Self { tipo: TipoErro::Validacao, codigo, mensagem: mensagem.into() }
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
        Self { tipo: TipoErro::Indisponivel, codigo, mensagem: mensagem.into() }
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
        assert_eq!(json, r#"{"tipo":"indisponivel","codigo":"C","mensagem":"m"}"#);
    }
}
