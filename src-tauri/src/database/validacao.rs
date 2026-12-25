//! Validação de datas na camada Rust (o calendário real, não só o formato).
//! Espelha as restrições da base de dados e do frontend (`calcularIdade`): a idade nunca é guardada.

use crate::errors::ErroBd;
use rusqlite::Connection;

pub const ANO_MINIMO: i32 = 1900;
pub const ANO_MAXIMO: i32 = 2999;
pub const MAIORIDADE: i32 = 18;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Data {
    pub ano: i32,
    pub mes: u32,
    pub dia: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroData {
    /// Não é `AAAA-MM-DD` (só dígitos ASCII e hífenes nas posições certas).
    Formato,
    /// Não existe no calendário (30/02, 31/04, 29/02 de ano não bissexto, mês 13...).
    Inexistente,
    /// Fora do intervalo aceite (1900 a 2999).
    ForaDoIntervalo,
}

pub fn e_bissexto(ano: i32) -> bool {
    (ano % 4 == 0 && ano % 100 != 0) || ano % 400 == 0
}

fn dias_no_mes(ano: i32, mes: u32) -> u32 {
    match mes {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if e_bissexto(ano) => 29,
        _ => 28,
    }
}

impl Data {
    pub fn analisar(texto: &str) -> Result<Data, ErroData> {
        let b = texto.as_bytes();
        let forma = b.len() == 10
            && b[4] == b'-'
            && b[7] == b'-'
            && b.iter()
                .enumerate()
                .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit());
        if !forma {
            return Err(ErroData::Formato);
        }
        // Só dígitos ASCII: estes parse não falham nem aceitam sinais.
        let ano: i32 = texto[0..4].parse().map_err(|_| ErroData::Formato)?;
        let mes: u32 = texto[5..7].parse().map_err(|_| ErroData::Formato)?;
        let dia: u32 = texto[8..10].parse().map_err(|_| ErroData::Formato)?;
        if !(ANO_MINIMO..=ANO_MAXIMO).contains(&ano) {
            return Err(ErroData::ForaDoIntervalo);
        }
        if !(1..=12).contains(&mes) || dia < 1 || dia > dias_no_mes(ano, mes) {
            return Err(ErroData::Inexistente);
        }
        Ok(Data { ano, mes, dia })
    }

    /// Anos completos em `referencia`. Quem nasce a 29/02 faz anos a 01/03 nos anos não bissextos.
    pub fn idade_em(self, referencia: Data) -> i32 {
        let antes_do_aniversario = (referencia.mes, referencia.dia) < (self.mes, self.dia);
        referencia.ano - self.ano - i32::from(antes_do_aniversario)
    }

    pub fn e_menor_em(self, referencia: Data) -> bool {
        self.idade_em(referencia) < MAIORIDADE
    }
}

fn invalida(codigo: &'static str, mensagem: &str) -> ErroBd {
    ErroBd::Validacao {
        codigo,
        mensagem: mensagem.into(),
    }
}

/// Valida as datas de uma inscrição: existem no calendário, não são futuras e o registo
/// não é anterior ao nascimento. `hoje` vem de fora para ser testável.
pub fn validar_datas_inscricao(nascimento: &str, registo: &str, hoje: Data) -> Result<(), ErroBd> {
    let nasc = Data::analisar(nascimento)
        .map_err(|_| invalida("DATA_NASCIMENTO_INVALIDA", "Data de nascimento inválida."))?;
    let reg = Data::analisar(registo)
        .map_err(|_| invalida("DATA_REGISTO_INVALIDA", "Data de registo inválida."))?;
    if nasc > hoje {
        return Err(invalida(
            "DATA_NASCIMENTO_FUTURA",
            "A data de nascimento não pode ser futura.",
        ));
    }
    if reg > hoje {
        return Err(invalida(
            "DATA_REGISTO_FUTURA",
            "A data de registo não pode ser futura.",
        ));
    }
    if reg < nasc {
        return Err(invalida(
            "REGISTO_ANTES_NASCIMENTO",
            "A data de registo não pode ser anterior ao nascimento.",
        ));
    }
    Ok(())
}

/// "Hoje" segundo o SQLite (a mesma fonte dos triggers), em hora local.
pub fn hoje(conn: &Connection) -> Result<Data, ErroBd> {
    let texto: String = conn.query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?;
    Data::analisar(&texto)
        .map_err(|_| ErroBd::Esquema("o SQLite devolveu uma data inválida".into()))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn d(s: &str) -> Data {
        Data::analisar(s).unwrap()
    }

    #[test]
    fn datas_validas() {
        for s in [
            "1900-01-01",
            "2026-12-25",
            "2999-12-31",
            "2024-02-29",
            "2000-02-29",
            "2026-04-30",
        ] {
            assert!(Data::analisar(s).is_ok(), "{s}");
        }
    }

    #[test]
    fn datas_inexistentes() {
        for s in [
            "2026-02-30",
            "2026-04-31",
            "2026-13-01",
            "2026-00-10",
            "2026-01-00",
            "2026-01-32",
            "2026-06-31",
        ] {
            assert_eq!(Data::analisar(s), Err(ErroData::Inexistente), "{s}");
        }
    }

    #[test]
    fn anos_bissextos_e_29_de_fevereiro() {
        assert!(
            e_bissexto(2024)
                && e_bissexto(2000)
                && !e_bissexto(1900)
                && !e_bissexto(2100)
                && !e_bissexto(2026)
        );
        assert!(Data::analisar("2024-02-29").is_ok());
        assert!(Data::analisar("2000-02-29").is_ok());
        for s in ["2026-02-29", "2023-02-29", "2100-02-29"] {
            assert_eq!(Data::analisar(s), Err(ErroData::Inexistente), "{s}");
        }
        // 1900 não foi bissexto, mas 1900 é o ano mínimo aceite: 29/02/1900 não existe.
        assert_eq!(Data::analisar("1900-02-29"), Err(ErroData::Inexistente));
    }

    #[test]
    fn formato_e_intervalo() {
        for s in [
            "",
            "2026-1-5",
            "26-01-01",
            "2026/01/01",
            "2026-01-01 ",
            "+026-01-01",
            "2026-0a-01",
            "２０２６-01-01",
        ] {
            assert_eq!(Data::analisar(s), Err(ErroData::Formato), "{s:?}");
        }
        assert_eq!(Data::analisar("1899-12-31"), Err(ErroData::ForaDoIntervalo));
        assert_eq!(Data::analisar("3000-01-01"), Err(ErroData::ForaDoIntervalo));
    }

    #[test]
    fn idade_e_maioridade_incluindo_29_de_fevereiro() {
        assert_eq!(d("2000-06-15").idade_em(d("2026-06-14")), 25);
        assert_eq!(d("2000-06-15").idade_em(d("2026-06-15")), 26);
        let nasc = d("2008-02-29");
        assert!(nasc.e_menor_em(d("2026-02-28")));
        assert!(!nasc.e_menor_em(d("2026-03-01")));
        assert!(d("2008-12-26").e_menor_em(d("2026-12-25")));
        assert!(!d("2008-12-25").e_menor_em(d("2026-12-25")));
    }

    #[test]
    fn datas_de_inscricao_futuras_e_incoerentes() {
        let hoje = d("2026-12-25");
        assert!(validar_datas_inscricao("1990-05-10", "2026-12-25", hoje).is_ok());
        let cod = |n, r| validar_datas_inscricao(n, r, hoje).unwrap_err().codigo();
        assert_eq!(cod("2026-12-26", "2026-12-25"), "DATA_NASCIMENTO_FUTURA");
        assert_eq!(cod("1990-05-10", "2026-12-26"), "DATA_REGISTO_FUTURA");
        assert_eq!(cod("2026-02-30", "2026-12-25"), "DATA_NASCIMENTO_INVALIDA");
        assert_eq!(cod("1990-05-10", "2026-02-29"), "DATA_REGISTO_INVALIDA");
        assert_eq!(cod("2000-01-01", "1999-12-31"), "REGISTO_ANTES_NASCIMENTO");
        assert!(
            validar_datas_inscricao("2026-12-25", "2026-12-25", hoje).is_ok(),
            "nascer e registar no mesmo dia"
        );
    }
}
