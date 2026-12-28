//! Verificação do esquema esperado e da integridade. Só leitura: nunca repara nem recria nada.

use crate::errors::ErroBd;
use rusqlite::Connection;

const TABELAS: &[&str] = &[
    "cap_historico",
    "configuracao",
    "controlo_administrativo",
    "documentos",
    "inscritos",
];
const INDICES: &[&str] = &["idx_inscritos_data_registo", "idx_inscritos_nome"];
const TRIGGERS: &[&str] = &[
    "trg_cap_historico_imutavel",
    "trg_cap_historico_sem_delete",
    "trg_configuracao_cap_codigo_fixo",
    "trg_configuracao_cap_codigo_obrigatorio",
    "trg_controlo_sem_delete",
    "trg_controlo_sem_insert",
    "trg_documentos_caminho_do_inscrito",
    "trg_documentos_eliminacao_protegida",
    "trg_documentos_imutavel",
    "trg_documentos_sha256_obrigatorio",
    "trg_inscritos_eliminacao_protegida",
    "trg_inscritos_imutavel",
    "trg_inscritos_sem_data_futura",
];

fn nomes(conn: &Connection, tipo: &str) -> Result<Vec<String>, ErroBd> {
    let mut st = conn.prepare(
        "SELECT name FROM sqlite_master WHERE type = ?1 AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )?;
    let linhas = st.query_map([tipo], |r| r.get::<_, String>(0))?;
    Ok(linhas.collect::<Result<_, _>>()?)
}

fn pragma_i64(conn: &Connection, nome: &str) -> Result<i64, ErroBd> {
    Ok(conn.pragma_query_value(None, nome, |r| r.get(0))?)
}

/// Confirma que o esquema, as protecções e a configuração da ligação são os esperados.
pub fn verificar(conn: &Connection) -> Result<(), ErroBd> {
    for (tipo, esperados) in [
        ("table", TABELAS),
        ("index", INDICES),
        ("trigger", TRIGGERS),
    ] {
        let existentes = nomes(conn, tipo)?;
        let em_falta: Vec<&str> = esperados
            .iter()
            .copied()
            .filter(|n| !existentes.iter().any(|e| e == n))
            .collect();
        if !em_falta.is_empty() {
            return Err(ErroBd::Esquema(format!(
                "faltam objectos ({tipo}): {}",
                em_falta.join(", ")
            )));
        }
    }
    if pragma_i64(conn, "foreign_keys")? != 1 || pragma_i64(conn, "recursive_triggers")? != 1 {
        return Err(ErroBd::Esquema(
            "PRAGMAs de protecção desactivados na ligação".into(),
        ));
    }
    // A autorização administrativa só existe dentro de uma transacção: fora dela tem de estar a 0.
    let autorizado: Option<i64> = conn
        .query_row(
            "SELECT autorizado FROM controlo_administrativo WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .ok();
    if autorizado != Some(0) {
        return Err(ErroBd::Esquema(
            "estado do controlo administrativo inválido".into(),
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Integridade {
    Ok,
    Falhou,
}

/// `completa = false`: `quick_check`. `completa = true`: `integrity_check`. Em ambos os casos
/// verifica também as chaves estrangeiras.
pub fn integridade(conn: &Connection, completa: bool) -> Result<Integridade, ErroBd> {
    let pragma = if completa {
        "PRAGMA integrity_check"
    } else {
        "PRAGMA quick_check"
    };
    let resultado: String = conn.query_row(pragma, [], |r| r.get(0))?;
    let violacoes_fk: i64 =
        conn.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| {
            r.get(0)
        })?;
    Ok(if resultado == "ok" && violacoes_fk == 0 {
        Integridade::Ok
    } else {
        Integridade::Falhou
    })
}

pub fn total_inscritos(conn: &Connection) -> Result<u64, ErroBd> {
    let total: i64 = conn.query_row("SELECT count(*) FROM inscritos", [], |r| r.get(0))?;
    Ok(total as u64)
}
