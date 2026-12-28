//! Estruturas de dados trocadas com o frontend (serializadas em camelCase).

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstadoSistema {
    pub estado: &'static str,
    pub versao: &'static str,
    pub plataforma: &'static str,
    pub arquitectura: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EcoComunicacao {
    pub mensagem: String,
    pub comprimento: usize,
}

/// Estado da base de dados para diagnóstico. Não contém caminhos nem dados pessoais.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstadoBaseDados {
    pub disponivel: bool,
    pub versao_esquema: Option<u32>,
    /// `ok`, `falhou` ou `nao_verificada`.
    pub integridade: &'static str,
    pub total_inscritos: Option<u64>,
    /// Código do motivo quando a base de dados não está disponível.
    pub motivo: Option<&'static str>,
}

impl EstadoBaseDados {
    pub fn indisponivel(motivo: &'static str) -> Self {
        Self {
            disponivel: false,
            versao_esquema: None,
            integridade: "nao_verificada",
            total_inscritos: None,
            motivo: Some(motivo),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemConfiguracao {
    pub chave: String,
    pub valor: String,
}

/// Cadastro confirmado: o que o comprovativo precisa e só a camada nativa sabe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CadastroConfirmado {
    pub inscrito_id: i64,
    pub numero_inscricao: String,
    /// `AAAA-MM-DD`.
    pub data_registo: String,
}
