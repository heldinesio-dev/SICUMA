//! Leituras para a lista de inscritos e o painel (Etapa 06). Só `SELECT`, e só os campos que esses
//! ecrãs mostram: os contactos e a morada ficam em `cadastro::consultar`, um inscrito de cada vez.

use crate::database::BaseDados;
use crate::errors::ErroBd;
use crate::models::{InscritoResumo, Painel};
use rusqlite::{Connection, Params};

const RECENTES: u32 = 5;

fn resumos(
    conn: &Connection,
    fim_sql: &str,
    p: impl Params,
) -> Result<Vec<InscritoResumo>, ErroBd> {
    let mut st = conn.prepare(&format!(
        "SELECT id, numero_inscricao, nome_completo, data_registo, estudante FROM inscritos {fim_sql}"
    ))?;
    let linhas = st.query_map(p, |r| {
        Ok(InscritoResumo {
            id: r.get(0)?,
            numero_inscricao: r.get(1)?,
            nome_completo: r.get(2)?,
            data_registo: r.get(3)?,
            estudante: r.get(4)?,
        })
    })?;
    Ok(linhas.collect::<Result<_, _>>()?)
}

/// Todos os inscritos, do mais recente para o mais antigo. O filtro é feito no ecrã.
pub fn listar(bd: &BaseDados) -> Result<Vec<InscritoResumo>, ErroBd> {
    bd.com_ligacao(|c| resumos(c, "ORDER BY id DESC", []))
}

/// Indicadores do painel. "Hoje" e "mês" usam o relógio do SQLite em hora local, como o cadastro.
pub fn painel(bd: &BaseDados) -> Result<Painel, ErroBd> {
    bd.com_ligacao(|c| {
        let (total, hoje, mes) = c.query_row(
            "SELECT count(*),
                    count(*) FILTER (WHERE data_registo = date('now', 'localtime')),
                    count(*) FILTER (WHERE data_registo >= date('now', 'localtime', 'start of month'))
               FROM inscritos",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let ultima_em = c.query_row(
            "SELECT (SELECT registado_em FROM inscritos ORDER BY id DESC LIMIT 1)",
            [],
            |r| r.get(0),
        )?;
        Ok(Painel {
            total,
            hoje,
            mes,
            ultima_em,
            recentes: resumos(c, "ORDER BY id DESC LIMIT ?1", [RECENTES])?,
        })
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use tempfile::TempDir;

    /// Insere `n` inscritos com o registo em `dia` (expressão de data do SQLite).
    fn inserir(bd: &BaseDados, dia: &str, n: u32) {
        bd.com_ligacao(|c| {
            for _ in 0..n {
                c.execute(
                    &format!(
                        "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia,
                             nome_completo, data_nascimento, estudante, telefone_principal,
                             data_registo, registado_em)
                         SELECT 'CAP0001/2026/' || printf('%05d', s), 'CAP0001', 2026, s,
                                'Pessoa ' || s, '1990-05-10', 'nao', '900000000', {dia}, {dia} || ' 08:30:00'
                           FROM (SELECT count(*) + 1 AS s FROM inscritos)"
                    ),
                    [],
                )?;
            }
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn base_vazia_da_lista_vazia_e_painel_a_zeros() {
        let t = TempDir::new().unwrap();
        let bd = BaseDados::abrir(t.path()).unwrap();
        assert!(listar(&bd).unwrap().is_empty());
        let p = painel(&bd).unwrap();
        assert_eq!((p.total, p.hoje, p.mes, p.ultima_em), (0, 0, 0, None));
        assert!(p.recentes.is_empty());
    }

    #[test]
    fn painel_separa_hoje_mes_e_total_e_lista_vem_do_mais_recente() {
        let t = TempDir::new().unwrap();
        let bd = BaseDados::abrir(t.path()).unwrap();
        // Último dia do mês anterior, primeiro dia deste mês e hoje.
        inserir(
            &bd,
            "date('now', 'localtime', 'start of month', '-1 day')",
            3,
        );
        inserir(&bd, "date('now', 'localtime', 'start of month')", 2);
        inserir(&bd, "date('now', 'localtime')", 4);
        let dia: i64 = bd
            .com_ligacao(|c| {
                Ok(c.query_row(
                    "SELECT CAST(strftime('%d', 'now', 'localtime') AS INTEGER)",
                    [],
                    |r| r.get(0),
                )?)
            })
            .unwrap();
        let p = painel(&bd).unwrap();
        // No dia 1, "primeiro dia deste mês" também é hoje.
        let hoje = if dia == 1 { 6 } else { 4 };
        assert_eq!((p.total, p.hoje, p.mes), (9, hoje, 6));
        assert!(p.ultima_em.unwrap().ends_with(" 08:30:00"));
        let ids = |v: &[InscritoResumo]| v.iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(ids(&p.recentes), [9, 8, 7, 6, 5]);
        let lista = listar(&bd).unwrap();
        assert_eq!(ids(&lista), [9, 8, 7, 6, 5, 4, 3, 2, 1]);
        assert_eq!(lista[8].numero_inscricao, "CAP0001/2026/00001");
        assert_eq!(lista[8].nome_completo, "Pessoa 1");
    }
}
