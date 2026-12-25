//! Autorização administrativa temporária para operações que os triggers bloqueiam (eliminação).
//!
//! O mecanismo vive na própria base de dados (`controlo_administrativo`), não em tabelas TEMP:
//! a autorização liga-se e desliga-se dentro da mesma transacção, por isso nunca fica activa
//! depois do COMMIT nem do ROLLBACK. Nesta etapa não existe nenhum Command que a use.

use crate::errors::ErroBd;
use rusqlite::{Connection, Transaction, TransactionBehavior};

/// Executa `operacao` com a autorização ligada, numa única transacção imediata.
/// Se `operacao` devolver erro, tudo é revertido. A autorização é desligada antes do COMMIT.
pub fn com_autorizacao_administrativa<T>(
    conn: &mut Connection,
    operacao: impl FnOnce(&Transaction<'_>) -> Result<T, ErroBd>,
) -> Result<T, ErroBd> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let ligadas = tx.execute(
        "UPDATE controlo_administrativo SET autorizado = 1 WHERE id = 1 AND autorizado = 0",
        [],
    )?;
    if ligadas != 1 {
        return Err(ErroBd::Esquema(
            "controlo administrativo indisponível ou já autorizado".into(),
        ));
    }
    let resultado = operacao(&tx)?; // erro: `tx` sai de âmbito e faz ROLLBACK
    tx.execute(
        "UPDATE controlo_administrativo SET autorizado = 0 WHERE id = 1",
        [],
    )?;
    let autorizado: i64 = tx.query_row(
        "SELECT autorizado FROM controlo_administrativo WHERE id = 1",
        [],
        |r| r.get(0),
    )?;
    if autorizado != 0 {
        return Err(ErroBd::Esquema(
            "a autorização administrativa não foi desligada".into(),
        ));
    }
    tx.commit()?;
    Ok(resultado)
}
