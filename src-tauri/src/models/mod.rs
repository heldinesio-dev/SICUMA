//! Estruturas de dados trocadas com o frontend (serializadas em camelCase).

use crate::cadastro::DadosInscrito;
use serde::{Deserialize, Serialize};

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

/// Dados da CAP, gravados em conjunto. Todos obrigatórios.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConfiguracaoCap {
    /// `CAP0001`. Não muda depois do primeiro inscrito.
    pub codigo: String,
    pub provincia: String,
    pub municipio: String,
    pub divisao: String,
    pub responsavel: String,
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

/// Linha da lista de inscritos. Sem `Debug` (dados pessoais).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InscritoResumo {
    pub id: i64,
    pub numero_inscricao: String,
    pub nome_completo: String,
    /// `AAAA-MM-DD`.
    pub data_registo: String,
    /// `sim` ou `nao`.
    pub estudante: String,
}

/// Dados da CAP que constam do comprovativo (o código vem no número de inscrição).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnidadeEmissora {
    pub provincia: String,
    pub municipio: String,
    pub divisao: String,
    pub responsavel: String,
}

/// Ficha completa de um inscrito. Sem `Debug` (dados pessoais).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FichaInscrito {
    pub id: i64,
    pub numero_inscricao: String,
    /// `AAAA-MM-DD`.
    pub data_registo: String,
    pub dados: DadosInscrito,
    /// `disponivel`, `nao_registado`, `em_falta`, `divergente` ou `ilegivel`.
    pub fotografia: &'static str,
    pub bi: &'static str,
    /// À data do registo; vazio se a CAP nunca foi configurada.
    pub unidade: Option<UnidadeEmissora>,
}

/// Indicadores do painel principal.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Painel {
    pub total: u32,
    pub hoje: u32,
    pub mes: u32,
    /// `AAAA-MM-DD HH:MM:SS`, hora local; vazio se não houver inscritos.
    pub ultima_em: Option<String>,
    pub recentes: Vec<InscritoResumo>,
}
