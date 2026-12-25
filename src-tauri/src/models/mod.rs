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
