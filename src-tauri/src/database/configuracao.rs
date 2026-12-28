//! Configuração local da instalação (pares chave/valor). O frontend lê todos os pares e só grava os
//! dados da CAP, em conjunto (`guardar_cap`). Ainda sem autorização: depende da autenticação.

use crate::errors::ErroBd;
use crate::models::{ConfiguracaoCap, ItemConfiguracao};
use rusqlite::{Connection, TransactionBehavior};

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
/// Dados da CAP: têm de caber na página A4 do comprovativo.
const MAX_VALOR_CAP: usize = 80;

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

/// Grava os dados da CAP: ficam os cinco, ou nenhum.
pub fn guardar_cap(conn: &mut Connection, cap: &ConfiguracaoCap) -> Result<(), ErroBd> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for (chave, valor, codigo, mensagem) in [
        (
            "cap.codigo",
            &cap.codigo,
            "CAP_CODIGO_INVALIDO",
            "O código da CAP deve ter o formato CAP0001.",
        ),
        (
            "cap.provincia",
            &cap.provincia,
            "CAP_PROVINCIA_INVALIDA",
            "Indique a província (até 80 caracteres).",
        ),
        (
            "cap.municipio",
            &cap.municipio,
            "CAP_MUNICIPIO_INVALIDO",
            "Indique o município ou distrito (até 80 caracteres).",
        ),
        (
            "cap.divisao",
            &cap.divisao,
            "CAP_DIVISAO_INVALIDA",
            "Indique a divisão (até 80 caracteres).",
        ),
        (
            "cap.responsavel",
            &cap.responsavel,
            "CAP_RESPONSAVEL_INVALIDO",
            "Indique o responsável (até 80 caracteres).",
        ),
    ] {
        if valor.trim().chars().count() > MAX_VALOR_CAP {
            return Err(invalida(codigo, mensagem));
        }
        definir(&tx, chave, valor).map_err(|e| match e.codigo() {
            // O código genérico não diz ao ecrã qual é o campo.
            "CONFIGURACAO_VALOR_INVALIDO" => invalida(codigo, mensagem),
            _ => e,
        })?;
    }
    Ok(tx.commit()?)
}

/// A CAP só está configurada depois de `guardar_cap`: a migração cria apenas `cap.codigo`, com um
/// valor inicial que pode não ser o desta unidade.
pub fn cap_configurada(conn: &Connection) -> Result<bool, ErroBd> {
    Ok(conn.query_row(
        "SELECT count(*) = 5 FROM configuracao
          WHERE chave IN ('cap.codigo', 'cap.provincia', 'cap.municipio', 'cap.divisao', 'cap.responsavel')",
        [],
        |r| r.get(0),
    )?)
}

#[cfg(test)]
pub fn cap_de_teste(codigo: &str) -> ConfiguracaoCap {
    ConfiguracaoCap {
        codigo: codigo.into(),
        provincia: "Província Fictícia".into(),
        municipio: "Município Fictício".into(),
        divisao: "Divisão Fictícia".into(),
        responsavel: "Responsável Fictício".into(),
    }
}
