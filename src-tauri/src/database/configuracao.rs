//! Configuração local da instalação (pares chave/valor). O frontend lê todos os pares e só grava os
//! dados da CAP, em conjunto (`guardar_cap`). O Command exige o código de autorização.

use crate::errors::ErroBd;
use crate::models::{ConfiguracaoCap, ItemConfiguracao, UnidadeEmissora};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior};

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

/// Impressão digital do ficheiro de autorização (ver `codigo_autorizacao`). Não é uma das `CHAVES`,
/// por isso `definir` recusa-a, e nunca sai para o frontend.
pub(crate) const CHAVE_AUTORIZACAO: &str = "seguranca.autorizacao_sha256";

/// Pares que o frontend pode ver.
pub fn ler_todas(conn: &Connection) -> Result<Vec<ItemConfiguracao>, ErroBd> {
    let mut st =
        conn.prepare("SELECT chave, valor FROM configuracao WHERE chave <> ?1 ORDER BY chave")?;
    let linhas = st.query_map([CHAVE_AUTORIZACAO], |r| {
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

/// Grava os dados da CAP: ficam os cinco, ou nenhum. Se mudarem, acrescenta-os ao histórico.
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
    // Lidos da BD: já aparados. `sqlite_sequence` guarda o maior id alguma vez usado.
    tx.execute(
        "INSERT INTO cap_historico (ultimo_inscrito_id, provincia, municipio, divisao, responsavel)
         SELECT coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'inscritos'), 0),
                p.valor, m.valor, d.valor, r.valor
           FROM configuracao p, configuracao m, configuracao d, configuracao r
          WHERE p.chave = 'cap.provincia' AND m.chave = 'cap.municipio'
            AND d.chave = 'cap.divisao'   AND r.chave = 'cap.responsavel'
            AND (p.valor, m.valor, d.valor, r.valor) IS NOT
                (SELECT provincia, municipio, divisao, responsavel
                   FROM cap_historico ORDER BY id DESC LIMIT 1)",
        [],
    )?;
    Ok(tx.commit()?)
}

/// Dados da CAP que valiam quando o inscrito foi registado. Um inscrito anterior à primeira
/// configuração usa a primeira que houve. `None`: a CAP nunca foi configurada.
pub fn unidade_do_inscrito(
    conn: &Connection,
    inscrito_id: i64,
) -> Result<Option<UnidadeEmissora>, ErroBd> {
    Ok(conn
        .query_row(
            "SELECT provincia, municipio, divisao, responsavel FROM cap_historico
              ORDER BY ultimo_inscrito_id < ?1 DESC,
                       CASE WHEN ultimo_inscrito_id < ?1 THEN -id ELSE id END
              LIMIT 1",
            [inscrito_id],
            |r| {
                Ok(UnidadeEmissora {
                    provincia: r.get(0)?,
                    municipio: r.get(1)?,
                    divisao: r.get(2)?,
                    responsavel: r.get(3)?,
                })
            },
        )
        .optional()?)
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
