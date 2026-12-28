//! Núcleo SQLite do SICUMA: ligação, migrações, verificação e configuração.
//!
//! Estratégia de ligação: UMA `Connection` protegida por `Mutex`, partilhada através de `Arc`.
//! O SQLite só admite um escritor e a aplicação é de um único utilizador, por isso serializar o
//! acesso elimina a concorrência insegura sem pools nem dependências extra. Os Commands correm o
//! trabalho em `spawn_blocking` para não bloquear a interface.

pub mod autorizacao;
pub mod configuracao;
pub mod connection;
pub mod migrations;
pub mod schema;
pub mod validacao;

#[cfg(test)]
mod testes;

use crate::codigo_autorizacao::Tentativas;
use crate::errors::{registar, ErroBd};
use crate::models::EstadoBaseDados;
use rusqlite::Connection;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct BaseDados {
    ligacao: Arc<Mutex<Connection>>,
    /// Raiz de dados canónica, partilhada pela base de dados e pelos documentos (Etapa 03).
    raiz: Arc<Path>,
    /// Falhas do código de autorização, partilhadas por todos os clones.
    pub(crate) tentativas: Arc<Mutex<Tentativas>>,
}

/// Estado gerido pelo Tauri. Se a inicialização falhar a aplicação arranca na mesma, com a base
/// de dados marcada como indisponível (nunca se apaga nem se recria um ficheiro problemático).
pub enum Estado {
    Disponivel(BaseDados),
    Indisponivel(&'static str),
}

impl Estado {
    /// A base de dados, ou o erro `BD_INDISPONIVEL`.
    pub fn disponivel(&self) -> Result<BaseDados, ErroBd> {
        match self {
            Self::Disponivel(bd) => Ok(bd.clone()),
            Self::Indisponivel(_) => Err(ErroBd::Indisponivel),
        }
    }
}

impl BaseDados {
    /// Abre, migra e verifica a base de dados em `<raiz>/database/sicuma.db`.
    pub fn abrir(raiz: &Path) -> Result<Self, ErroBd> {
        let mut conn = connection::abrir(raiz, migrations::ULTIMA_VERSAO)?;
        migrations::aplicar(&mut conn, migrations::MIGRACOES)?;
        schema::verificar(&conn)?;
        if schema::integridade(&conn, false)? != schema::Integridade::Ok {
            return Err(ErroBd::Corrompida(
                "verificação de integridade falhou após a migração".into(),
            ));
        }
        // Canonicalizada uma única vez; `database/` já existe, por isso a raiz também.
        let raiz = std::fs::canonicalize(raiz)?;
        Ok(Self {
            ligacao: Arc::new(Mutex::new(conn)),
            raiz: Arc::from(raiz),
            tentativas: Arc::default(),
        })
    }

    /// Raiz de dados canónica. É a única fonte da localização de `documentos/`.
    pub fn raiz(&self) -> &Path {
        &self.raiz
    }

    /// Acesso exclusivo à ligação. Um Mutex envenenado (pânico a meio de uma operação) é recusado,
    /// tal como uma transacção que uma operação anterior não conseguiu fechar: as leituras veriam
    /// dados não confirmados. Reabrir a aplicação resolve (o SQLite reverte a transacção).
    pub fn com_ligacao<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, ErroBd>,
    ) -> Result<T, ErroBd> {
        let mut ligacao = self.ligacao.lock().map_err(|_| ErroBd::Bloqueada)?;
        if !ligacao.is_autocommit() {
            return Err(ErroBd::DocEstadoIncerto(
                "uma operação anterior deixou a transacção aberta",
            ));
        }
        f(&mut ligacao)
    }

    /// Checkpoint do WAL ao sair, para a base de dados ficar num único ficheiro consistente.
    pub fn fechar(&self) {
        let r = self
            .com_ligacao(|c| Ok(c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?));
        if let Err(e) = r {
            registar(&format!("checkpoint ao fechar falhou: {}", e.codigo()));
        }
    }
}

/// Estado de diagnóstico a partir de uma ligação aberta.
pub fn estado_da_ligacao(conn: &Connection) -> Result<EstadoBaseDados, ErroBd> {
    let integridade = match schema::integridade(conn, false)? {
        schema::Integridade::Ok => "ok",
        schema::Integridade::Falhou => "falhou",
    };
    Ok(EstadoBaseDados {
        disponivel: true,
        versao_esquema: Some(migrations::versao_actual(conn)?),
        integridade,
        total_inscritos: Some(schema::total_inscritos(conn)?),
        motivo: None,
    })
}

/// Inicialização controlada: nunca entra em pânico. Regista só o código do erro (sem caminhos).
pub fn iniciar(raiz: Result<std::path::PathBuf, ErroBd>) -> Estado {
    let resultado = raiz.and_then(|r| BaseDados::abrir(&r));
    match resultado {
        Ok(bd) => Estado::Disponivel(bd),
        Err(e) => {
            registar(&format!("base de dados indisponível: {} ({e})", e.codigo()));
            Estado::Indisponivel(e.codigo())
        }
    }
}
