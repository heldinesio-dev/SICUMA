//! Leitura verificada de um documento registado (F5).
//!
//! O ficheiro só é devolvido se: o caminho registado é o derivado do número de inscrição; a pasta
//! existe, é real e está contida na raiz; o ficheiro é regular e foi aberto sem seguir symlinks ou
//! reparse points; o tamanho é o registado; o conteúdo volta a passar a validação completa (R1);
//! e o SHA-256 é o registado, para que um ficheiro alterado ou trocado no disco depois de gravado
//! nunca chegue ao preview. Documentos anteriores à migração 0002 não têm SHA-256: são lidos na
//! mesma e o relatório de integridade assinala-os.
//! A mesma verificação (`examinar`) serve o relatório de integridade.

use super::caminhos::{self, NumeroInscricao};
use super::plataforma::{self, Abertura};
use super::{imagens, pdf, DocumentoLido, Formato, TipoDocumento};
use crate::database::BaseDados;
use crate::errors::{registar, ErroBd};
use rusqlite::{params, OptionalExtension};
use std::io::{self, Read};

/// Metadados de um documento registado, tal como estão na BD.
#[derive(Debug, Clone)]
pub(super) struct Registo {
    pub inscrito_id: i64,
    pub tipo: TipoDocumento,
    pub numero: String,
    pub nome_arquivo: String,
    pub caminho_relativo: String,
    pub formato: String,
    pub tamanho: i64,
    /// `None`: gravado antes da migração 0002.
    pub sha256: Option<String>,
}

/// O que impede a leitura (ou o que o relatório de integridade reporta).
#[derive(Debug)]
pub(super) enum Problema {
    /// Os metadados não são coerentes com o número de inscrição (caminho, nome ou formato).
    RegistoIncoerente,
    /// A pasta existe mas não é uma pasta real ou está fora da raiz.
    PastaInvalida,
    EmFalta,
    NaoRegular,
    Tamanho,
    Formato,
    Estrutura,
    /// Conteúdo válido, mas diferente do que foi gravado (SHA-256).
    Conteudo,
    Leitura(io::Error),
}

/// Metadados do documento `tipo` do inscrito, se estiver registado.
fn obter_registo(
    bd: &BaseDados,
    inscrito_id: i64,
    tipo: TipoDocumento,
) -> Result<Option<Registo>, ErroBd> {
    // Mutex só durante a consulta; a leitura do ficheiro não precisa da BD.
    bd.com_ligacao(|c| {
        Ok(c.query_row(
            "SELECT i.numero_inscricao, d.nome_arquivo, d.caminho_relativo, d.formato,
                    d.tamanho_original, d.sha256
               FROM documentos d JOIN inscritos i ON i.id = d.inscrito_id
              WHERE d.inscrito_id = ?1 AND d.tipo_documento = ?2",
            params![inscrito_id, tipo.valor_bd()],
            |r| {
                Ok(Registo {
                    inscrito_id,
                    tipo,
                    numero: r.get(0)?,
                    nome_arquivo: r.get(1)?,
                    caminho_relativo: r.get(2)?,
                    formato: r.get(3)?,
                    tamanho: r.get(4)?,
                    sha256: r.get(5)?,
                })
            },
        )
        .optional()?)
    })
}

/// Lê o documento `tipo` do inscrito, com todas as verificações.
pub fn ler(bd: &BaseDados, inscrito_id: i64, tipo: TipoDocumento) -> Result<DocumentoLido, ErroBd> {
    let registo = obter_registo(bd, inscrito_id, tipo)?.ok_or_else(|| ErroBd::Validacao {
        codigo: "DOC_INEXISTENTE",
        mensagem: "Este inscrito não tem este documento.".into(),
    })?;
    match examinar(bd, &registo, true) {
        Ok(Some((formato, bytes))) => Ok(DocumentoLido { formato, bytes }),
        Ok(None) => Err(ErroBd::DocInconsistente("leitura sem conteúdo")),
        Err(p) => Err(erro_de(p)),
    }
}

/// Estado de um documento para consulta. Verificação rápida (metadados, tamanho e assinatura):
/// `Disponivel` não garante o conteúdo, que só `ler` e o relatório `Completa` confirmam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoDocumento {
    Disponivel {
        formato: Formato,
        tamanho: u64,
    },
    /// A BD não tem este documento.
    NaoRegistado,
    /// Registado, mas o ficheiro ou a pasta não existem.
    EmFalta,
    /// O que está no disco não corresponde ao registo.
    Divergente,
    /// Existe, mas não foi possível lê-lo (permissões, disco).
    Ilegivel,
}

pub fn estado(
    bd: &BaseDados,
    inscrito_id: i64,
    tipo: TipoDocumento,
) -> Result<EstadoDocumento, ErroBd> {
    let Some(r) = obter_registo(bd, inscrito_id, tipo)? else {
        return Ok(EstadoDocumento::NaoRegistado);
    };
    Ok(match examinar(bd, &r, false) {
        Ok(_) => match (Formato::de_texto(&r.formato), u64::try_from(r.tamanho)) {
            (Some(formato), Ok(tamanho)) => EstadoDocumento::Disponivel { formato, tamanho },
            _ => EstadoDocumento::Divergente,
        },
        Err(Problema::EmFalta) => EstadoDocumento::EmFalta,
        Err(Problema::Leitura(_)) => EstadoDocumento::Ilegivel,
        Err(_) => EstadoDocumento::Divergente,
    })
}

fn erro_de(p: Problema) -> ErroBd {
    match p {
        Problema::EmFalta => ErroBd::DocEmFalta("ficheiro do documento em falta"),
        Problema::PastaInvalida => {
            ErroBd::DocCaminhoInvalido("pasta do documento não é uma pasta real")
        }
        Problema::Leitura(e) => e.into(),
        Problema::RegistoIncoerente => {
            ErroBd::DocInconsistente("metadados incoerentes com o número de inscrição")
        }
        Problema::NaoRegular => ErroBd::DocInconsistente("o documento não é um ficheiro regular"),
        Problema::Tamanho => ErroBd::DocInconsistente("tamanho diferente do registado"),
        Problema::Formato => ErroBd::DocInconsistente("formato diferente do registado"),
        Problema::Estrutura => {
            ErroBd::DocInconsistente("documento alterado no disco (validação falhou)")
        }
        Problema::Conteudo => {
            ErroBd::DocInconsistente("documento diferente do que foi gravado (SHA-256)")
        }
    }
}

/// Verifica o ficheiro de um registo. `completo`: ler tudo e validar o conteúdo (devolve os
/// bytes); senão, só metadados, tamanho e assinatura (os primeiros 16 bytes).
pub(super) fn examinar(
    bd: &BaseDados,
    r: &Registo,
    completo: bool,
) -> Result<Option<(Formato, Vec<u8>)>, Problema> {
    let formato = Formato::de_texto(&r.formato).ok_or(Problema::RegistoIncoerente)?;
    let numero = NumeroInscricao::analisar(&r.numero).map_err(|_| Problema::RegistoIncoerente)?;
    let esperado_nome = numero
        .nome_arquivo(r.tipo, formato)
        .map_err(|_| Problema::RegistoIncoerente)?;
    let esperado_caminho = numero
        .caminho_relativo(r.tipo, formato)
        .map_err(|_| Problema::RegistoIncoerente)?;
    if esperado_nome != r.nome_arquivo || esperado_caminho != r.caminho_relativo {
        return Err(Problema::RegistoIncoerente);
    }
    let pasta = caminhos::localizar_pasta_inscrito(bd, &numero).map_err(|e| match e {
        ErroBd::DocEmFalta(_) => Problema::EmFalta,
        ErroBd::DocCaminhoInvalido(_) => Problema::PastaInvalida,
        outro => Problema::Leitura(io::Error::other(outro.to_string())),
    })?;
    let mut f =
        plataforma::abrir_sem_seguir(&pasta.join(&r.nome_arquivo)).map_err(|a| match a {
            Abertura::EmFalta => Problema::EmFalta,
            Abertura::NaoRegular => Problema::NaoRegular,
            Abertura::Io(e) => Problema::Leitura(e),
        })?;
    let tamanho = f.metadata().map_err(Problema::Leitura)?.len();
    if i64::try_from(tamanho).ok() != Some(r.tamanho) {
        return Err(Problema::Tamanho);
    }
    if !completo {
        let mut inicio = [0u8; 16];
        let n = f.read(&mut inicio).map_err(Problema::Leitura)?;
        if imagens::detectar_formato(&inicio[..n]) != Some(formato) {
            return Err(Problema::Formato);
        }
        return Ok(None);
    }
    // Leitura exacta: o tamanho já foi confirmado e é ≤ ao limite do tipo (CHECK da BD).
    let mut bytes = Vec::with_capacity(tamanho as usize);
    f.take(tamanho + 1)
        .read_to_end(&mut bytes)
        .map_err(Problema::Leitura)?;
    if bytes.len() as u64 != tamanho {
        return Err(Problema::Tamanho);
    }
    if imagens::detectar_formato(&bytes) != Some(formato) {
        return Err(Problema::Formato);
    }
    // R1: validação completa do conteúdo, como na gravação.
    let valido = match r.tipo {
        TipoDocumento::Fotografia => imagens::validar_fotografia(&bytes).map(|_| ()),
        TipoDocumento::Bi => pdf::validar_bi(&bytes),
    };
    if let Err(e) = valido {
        registar(&format!(
            "documento do inscrito {} falhou a validação ao ler: {}",
            r.inscrito_id,
            e.codigo()
        ));
        return Err(Problema::Estrutura);
    }
    if r.sha256
        .as_ref()
        .is_some_and(|h| *h != super::sha256_hex(&bytes))
    {
        return Err(Problema::Conteudo);
    }
    Ok(Some((formato, bytes)))
}
