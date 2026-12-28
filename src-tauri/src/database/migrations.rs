//! Migrações versionadas. Os ficheiros `.sql` vão embebidos no binário (funciona offline).
//! A versão aplicada fica em `PRAGMA user_version`. Uma migração aplicada nunca se edita.

use crate::errors::ErroBd;
use rusqlite::{Connection, TransactionBehavior};

/// "SCMA": identifica um ficheiro SQLite como base de dados do SICUMA.
pub const APPLICATION_ID: i32 = 0x5343_4D41;

pub struct Migracao {
    pub versao: u32,
    pub nome: &'static str,
    pub sql: &'static str,
}

pub const MIGRACOES: &[Migracao] = &[
    Migracao {
        versao: 1,
        nome: "nucleo",
        sql: include_str!("../../migrations/0001_nucleo.sql"),
    },
    Migracao {
        versao: 2,
        nome: "sha256",
        sql: include_str!("../../migrations/0002_sha256.sql"),
    },
    Migracao {
        versao: 3,
        nome: "historico_cap",
        sql: include_str!("../../migrations/0003_historico_cap.sql"),
    },
];

pub const ULTIMA_VERSAO: u32 = 3;

pub fn versao_actual(conn: &Connection) -> Result<u32, ErroBd> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

/// Aplica, por ordem, as migrações pendentes. Cada uma corre numa transacção própria:
/// se falhar, a base de dados fica exactamente na versão anterior.
pub fn aplicar(conn: &mut Connection, migracoes: &[Migracao]) -> Result<u32, ErroBd> {
    let ultima = migracoes.last().map_or(0, |m| m.versao);
    debug_assert!(
        migracoes
            .iter()
            .enumerate()
            .all(|(i, m)| m.versao as usize == i + 1),
        "as migrações têm de ser consecutivas a partir de 1"
    );

    let inicial = versao_actual(conn)?;
    let mut actual = inicial;
    if actual > ultima {
        return Err(ErroBd::VersaoFutura {
            encontrada: actual,
            suportada: ultima,
        });
    }
    for m in migracoes.iter().filter(|m| m.versao > inicial) {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let falha = |e: rusqlite::Error| ErroBd::Migracao {
            versao: m.versao,
            detalhe: format!("{}: {e}", m.nome),
        };
        tx.execute_batch(m.sql).map_err(falha)?;
        tx.pragma_update(None, "user_version", m.versao)
            .map_err(falha)?;
        tx.commit().map_err(falha)?;
        actual = m.versao;
    }
    Ok(actual)
}
