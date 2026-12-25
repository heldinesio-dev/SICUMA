//! Localização da base de dados e abertura segura da ligação SQLite.
//!
//! Princípios: nunca apagar, recriar nem modificar uma base de dados inválida, corrompida,
//! alheia ou de versão superior. Todas as verificações de identidade são só de leitura e
//! acontecem antes de qualquer PRAGMA que escreva (como o modo WAL).

use super::migrations::APPLICATION_ID;
use crate::errors::ErroBd;
use rusqlite::{Connection, OpenFlags};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

pub const NOME_BD: &str = "sicuma.db";
const PASTA_BD: &str = "database";
const CABECALHO_SQLITE: &[u8; 16] = b"SQLite format 3\0";

/// Raiz de dados: `app_data_dir()` em produção. Em builds de debug, `SICUMA_DATA_DIR` (caminho
/// absoluto, sem `..`) substitui-a. Um valor inválido é um erro (nunca se recua para a pasta real).
pub fn resolver_raiz(
    debug: bool,
    redireccao: Option<&OsStr>,
    app_data_dir: PathBuf,
) -> Result<PathBuf, ErroBd> {
    let Some(valor) = redireccao.filter(|_| debug) else {
        return Ok(app_data_dir);
    };
    let caminho = Path::new(valor);
    if valor.is_empty() || valor.as_encoded_bytes().contains(&0) {
        return Err(ErroBd::CaminhoInvalido("SICUMA_DATA_DIR vazio"));
    }
    if !caminho.is_absolute() {
        return Err(ErroBd::CaminhoInvalido(
            "SICUMA_DATA_DIR tem de ser um caminho absoluto",
        ));
    }
    if caminho
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(ErroBd::CaminhoInvalido(
            "SICUMA_DATA_DIR não pode conter '..'",
        ));
    }
    Ok(caminho.to_path_buf())
}

pub fn caminho_bd(raiz: &Path) -> PathBuf {
    raiz.join(PASTA_BD).join(NOME_BD)
}

#[cfg(unix)]
fn criar_pasta_privada(pasta: &Path) -> Result<(), ErroBd> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(pasta)?;
    Ok(())
}
#[cfg(not(unix))]
fn criar_pasta_privada(pasta: &Path) -> Result<(), ErroBd> {
    fs::create_dir_all(pasta)?;
    Ok(())
}

#[cfg(unix)]
fn criar_ficheiro_privado(caminho: &Path) -> Result<(), ErroBd> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(caminho)?;
    Ok(())
}
#[cfg(not(unix))]
fn criar_ficheiro_privado(caminho: &Path) -> Result<(), ErroBd> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(caminho)?;
    Ok(())
}

/// Garante que o ficheiro é novo (cria-o privado) ou já é um ficheiro SQLite. Não escreve em ficheiros existentes.
fn preparar_ficheiro(caminho: &Path) -> Result<(), ErroBd> {
    match fs::symlink_metadata(caminho) {
        Ok(m) if !m.is_file() => Err(ErroBd::CaminhoInvalido(
            "o ficheiro da base de dados não é um ficheiro regular",
        )),
        Ok(m) if m.len() == 0 => Ok(()),
        Ok(_) => {
            let mut cabecalho = [0u8; 16];
            let lido = File::open(caminho)?.read_exact(&mut cabecalho);
            match lido {
                Ok(()) if &cabecalho == CABECALHO_SQLITE => Ok(()),
                Ok(()) => Err(ErroBd::Invalida),
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Err(ErroBd::Invalida),
                Err(e) => Err(e.into()),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => criar_ficheiro_privado(caminho),
        Err(e) => Err(e.into()),
    }
}

/// Abre (ou cria) `<raiz>/database/sicuma.db`. Não cria a pasta `documentos/` (Etapa 03).
/// `versao_suportada` é a última migração que esta versão da aplicação conhece.
pub fn abrir(raiz: &Path, versao_suportada: u32) -> Result<Connection, ErroBd> {
    let pasta = raiz.join(PASTA_BD);
    criar_pasta_privada(&pasta)?;
    let ficheiro = pasta.join(NOME_BD);
    preparar_ficheiro(&ficheiro)?;

    let conn = Connection::open_with_flags(
        &ficheiro,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;

    // 1. Identidade (só leitura).
    let application_id: i32 = conn.pragma_query_value(None, "application_id", |r| r.get(0))?;
    let versao: u32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if application_id == APPLICATION_ID {
        if versao > versao_suportada {
            return Err(ErroBd::VersaoFutura {
                encontrada: versao,
                suportada: versao_suportada,
            });
        }
    } else {
        let objectos: i64 =
            conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
        if !(application_id == 0 && versao == 0 && objectos == 0) {
            return Err(ErroBd::Estranha);
        }
    }

    // 2. Integridade rápida (só leitura).
    let resultado: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    if resultado != "ok" {
        return Err(ErroBd::Corrompida(format!("quick_check: {resultado}")));
    }

    // 3. Configuração da ligação (a partir daqui há escrita: modo WAL).
    conn.busy_timeout(Duration::from_millis(5000))?;
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.pragma_update(None, "recursive_triggers", true)?; // faz o INSERT OR REPLACE disparar os triggers de DELETE
    conn.pragma_update(None, "synchronous", "FULL")?;
    let modo: String = conn.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get(0))?;
    if !modo.eq_ignore_ascii_case("wal") {
        return Err(ErroBd::Esquema(format!(
            "modo de journal inesperado: {modo}"
        )));
    }
    Ok(conn)
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::ffi::OsString;

    fn raiz(p: &str) -> PathBuf {
        PathBuf::from("/dados/reais").join(p)
    }

    #[test]
    fn producao_ignora_sempre_a_variavel() {
        let o = OsString::from("/tmp/outra");
        assert_eq!(
            resolver_raiz(false, Some(&o), raiz("app")).unwrap(),
            raiz("app")
        );
        assert_eq!(
            resolver_raiz(false, None, raiz("app")).unwrap(),
            raiz("app")
        );
    }

    #[test]
    fn debug_aceita_so_caminhos_absolutos_validos() {
        let ok = OsString::from("/tmp/sicuma-teste");
        assert_eq!(
            resolver_raiz(true, Some(&ok), raiz("app")).unwrap(),
            PathBuf::from("/tmp/sicuma-teste")
        );
        assert_eq!(resolver_raiz(true, None, raiz("app")).unwrap(), raiz("app"));
        for mau in ["", "relativo/pasta", "./x", "/tmp/../etc", "/tmp/a/../b"] {
            let o = OsString::from(mau);
            let e = resolver_raiz(true, Some(&o), raiz("app")).unwrap_err();
            assert_eq!(e.codigo(), "BD_CAMINHO_INVALIDO", "{mau:?}");
        }
    }
}
