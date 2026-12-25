//! Configuração local da instalação (pares chave/valor). A leitura é exposta ao frontend;
//! a escrita existe só em Rust (sem Command) até haver um ecrã de definições com autorização.

use crate::errors::ErroBd;
use crate::models::ItemConfiguracao;
use rusqlite::Connection;

pub const CHAVES: &[&str] = &[
    "cap.codigo",
    "cap.nome",
    "cap.provincia",
    "cap.municipio",
    "cap.divisao",
    "cap.responsavel",
    "cap.unidade",
];
const MAX_VALOR: usize = 200;

fn invalida(codigo: &'static str, mensagem: &str) -> ErroBd {
    ErroBd::Validacao {
        codigo,
        mensagem: mensagem.into(),
    }
}

fn codigo_cap_valido(valor: &str) -> bool {
    valor.len() == 7 && valor.starts_with("CAP") && valor[3..].bytes().all(|b| b.is_ascii_digit())
}

pub fn ler_todas(conn: &Connection) -> Result<Vec<ItemConfiguracao>, ErroBd> {
    let mut st = conn.prepare("SELECT chave, valor FROM configuracao ORDER BY chave")?;
    let linhas = st.query_map([], |r| {
        Ok(ItemConfiguracao {
            chave: r.get(0)?,
            valor: r.get(1)?,
        })
    })?;
    Ok(linhas.collect::<Result<_, _>>()?)
}

pub fn ler(conn: &Connection, chave: &str) -> Result<Option<String>, ErroBd> {
    match conn.query_row(
        "SELECT valor FROM configuracao WHERE chave = ?1",
        [chave],
        |r| r.get(0),
    ) {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// Cria ou actualiza uma configuração conhecida. O código da CAP não muda depois de existirem
/// inscritos associados ao código anterior (garantido também por trigger).
pub fn definir(conn: &Connection, chave: &str, valor: &str) -> Result<(), ErroBd> {
    if !CHAVES.contains(&chave) {
        return Err(invalida(
            "CONFIGURACAO_CHAVE_DESCONHECIDA",
            "Configuração desconhecida.",
        ));
    }
    let valor = valor.trim();
    if valor.is_empty() || valor.chars().count() > MAX_VALOR {
        return Err(invalida(
            "CONFIGURACAO_VALOR_INVALIDO",
            "Valor de configuração inválido.",
        ));
    }
    if chave == "cap.codigo" && !codigo_cap_valido(valor) {
        return Err(invalida(
            "CAP_CODIGO_INVALIDO",
            "O código da CAP deve ter o formato CAP0001.",
        ));
    }
    conn.execute(
        "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
         ON CONFLICT (chave) DO UPDATE SET valor = excluded.valor, actualizado_em = datetime('now', 'localtime')",
        [chave, valor],
    )
    .map_err(|e| {
        if e.to_string().contains("SICUMA:CAP_CODIGO_BLOQUEADO") {
            invalida("CAP_CODIGO_BLOQUEADO", "O código da CAP não pode ser alterado depois de existirem inscritos associados.")
        } else {
            e.into()
        }
    })?;
    Ok(())
}
