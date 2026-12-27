//! Armazenamento dos documentos binários originais (Etapa 03): fotografia e BI em PDF.
//!
//! Os ficheiros ficam em `<raiz>/documentos/CAP0001_2026_00001/`, com a raiz obtida apenas através
//! de `BaseDados::raiz()`; o SQLite guarda só os metadados (tabela `documentos`). Nesta etapa não há
//! Commands: a infraestrutura é usada pelo cadastro e pela consulta em etapas posteriores.
//!
//! Código inseguro: o módulo nega `unsafe`. As ÚNICAS excepções, ambas em Windows e aprovadas,
//! são `plataforma::identidade` (U5) e `plataforma::protocolo_remoto` (Q1, F4): chamadas Win32
//! sem equivalente estável na `std`. Não acrescentar outras: qualquer nova necessidade tem de ser
//! justificada e aprovada antes de alargar esta superfície.
#![deny(unsafe_code)]

pub mod caminhos;
pub mod escrita;
pub mod imagens;
pub mod integridade;
pub mod leitura;
pub mod pdf;
pub mod plataforma;

#[cfg(test)]
mod testes;

/// 3 MiB: tamanho máximo da fotografia (igual ao CHECK da tabela `documentos`).
pub const LIMITE_FOTOGRAFIA: u64 = 3 * 1024 * 1024;
/// 4 MiB: tamanho máximo do BI em PDF (igual ao CHECK da tabela `documentos`).
pub const LIMITE_BI: u64 = 4 * 1024 * 1024;

/// SHA-256 em hexadecimal minúsculo (valor da coluna `sha256`).
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Documento gravado e registado (resultado de `escrita::guardar`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentoGuardado {
    pub id: i64,
    pub tipo: TipoDocumento,
    pub formato: Formato,
    pub nome_arquivo: String,
    pub caminho_relativo: String,
    pub tamanho: u64,
}

/// Documento lido e verificado (resultado de `leitura::ler`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentoLido {
    pub formato: Formato,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoDocumento {
    Fotografia,
    Bi,
}

/// Formato real do ficheiro, detectado pelo conteúdo (nunca pela extensão ou pelo MIME recebidos).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    Jpg,
    Png,
    Webp,
    Pdf,
}

impl Formato {
    /// Inverso de `extensao` (valor da coluna `formato`).
    pub fn de_texto(t: &str) -> Option<Self> {
        Some(match t {
            "jpg" => Self::Jpg,
            "png" => Self::Png,
            "webp" => Self::Webp,
            "pdf" => Self::Pdf,
            _ => return None,
        })
    }

    /// Extensão do ficheiro e valor da coluna `formato`.
    pub fn extensao(self) -> &'static str {
        match self {
            Self::Jpg => "jpg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Pdf => "pdf",
        }
    }
}

impl TipoDocumento {
    pub fn limite(self) -> u64 {
        match self {
            Self::Fotografia => LIMITE_FOTOGRAFIA,
            Self::Bi => LIMITE_BI,
        }
    }

    /// Prefixo do nome do ficheiro (`ft_cap0001_2026_00001.jpg`, `pdf_cap0001_2026_00001.pdf`).
    pub fn prefixo(self) -> &'static str {
        match self {
            Self::Fotografia => "ft_",
            Self::Bi => "pdf_",
        }
    }

    /// Valor da coluna `tipo_documento`.
    pub fn valor_bd(self) -> &'static str {
        match self {
            Self::Fotografia => "fotografia",
            Self::Bi => "BI",
        }
    }

    pub fn aceita(self, formato: Formato) -> bool {
        match self {
            Self::Fotografia => matches!(formato, Formato::Jpg | Formato::Png | Formato::Webp),
            Self::Bi => formato == Formato::Pdf,
        }
    }
}
