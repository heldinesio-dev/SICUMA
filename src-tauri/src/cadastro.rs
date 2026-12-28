//! Cadastro e consulta de um inscrito (Etapa 04). O cadastro regista dados, fotografia e BI numa
//! ÚNICA operação.
//!
//! Ou fica tudo registado, ou nada: o INSERT do inscrito corre dentro da transacção de
//! `escrita::gravar_com`, que grava os dois documentos, faz um só COMMIT e compensa as falhas.
//! Os registos são imutáveis, por isso um inscrito incompleto não se poderia corrigir depois.
//!
//! O Command está em `commands::cadastro`.

use crate::database::validacao::{validar_datas_inscricao, Data};
use crate::database::{configuracao, BaseDados};
use crate::documentos::caminhos::{self, NumeroInscricao};
use crate::documentos::escrita::{self, Ganchos, SemGanchos};
use crate::documentos::leitura::{self, EstadoDocumento};
use crate::documentos::{DocumentoGuardado, TipoDocumento};
use crate::errors::{registar, ErroBd};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::Path;

const SEQUENCIA_MAXIMA: u32 = 99_999;

/// Dados do formulário e da ficha de consulta. Sem `Debug`, para nunca acabarem num registo de diagnóstico.
/// Os campos opcionais vão vazios. A idade, o número e as datas do registo não se recebem.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DadosInscrito {
    pub nome_completo: String,
    /// `AAAA-MM-DD`.
    pub data_nascimento: String,
    pub estudante: bool,
    /// Só para estudantes; ignorados nos restantes.
    pub classe_escolar: String,
    pub escola: String,
    pub profissao: String,
    pub morada: String,
    pub telefone_principal: String,
    pub telefone_alternativo: String,
    /// Obrigatório para menores.
    pub telefone_responsavel: String,
}

/// Cadastro confirmado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cadastro {
    pub inscrito_id: i64,
    /// `CAP0001/2026/00001`.
    pub numero_inscricao: String,
    /// `AAAA-MM-DD`.
    pub data_registo: String,
    /// Fotografia e BI, por esta ordem.
    pub documentos: Vec<DocumentoGuardado>,
}

/// Regista o inscrito com a fotografia e o BI (ambos obrigatórios).
pub fn cadastrar(
    bd: &BaseDados,
    dados: &DadosInscrito,
    fotografia: &[u8],
    bi: &[u8],
) -> Result<Cadastro, ErroBd> {
    cadastrar_com(bd, dados, fotografia, bi, &SemGanchos)
}

fn cadastrar_com<G: Ganchos>(
    bd: &BaseDados,
    dados: &DadosInscrito,
    fotografia: &[u8],
    bi: &[u8],
    g: &G,
) -> Result<Cadastro, ErroBd> {
    // Fora do Mutex: a BD não fica bloqueada durante a análise dos ficheiros.
    let dados = normalizar(dados)?;
    let documentos = [
        (TipoDocumento::Fotografia, fotografia),
        (TipoDocumento::Bi, bi),
    ]
    .into_iter()
    .map(|(tipo, bytes)| Ok((tipo, escrita::validar(tipo, bytes)?, bytes)))
    .collect::<Result<Vec<_>, ErroBd>>()?;

    let mut registo = (0, String::new(), String::new());
    let documentos = escrita::gravar_com(
        bd,
        |conn| {
            registo = inserir(conn, &caminhos::pasta_documentos(bd), &dados)?;
            Ok(registo.0)
        },
        &documentos,
        g,
    )?;
    let (inscrito_id, numero_inscricao, data_registo) = registo;
    Ok(Cadastro {
        inscrito_id,
        numero_inscricao,
        data_registo,
        documentos,
    })
}

fn invalido(codigo: &'static str, mensagem: &str) -> ErroBd {
    ErroBd::Validacao {
        codigo,
        mensagem: mensagem.into(),
    }
}

/// Mesma regra de `validarTelefone` (validacoes.js): 9 ou mais dígitos, começa por `+` ou dígito e
/// só admite espaço, `-`, `(` e `)` como separadores.
fn telefone_valido(t: &str) -> bool {
    t.starts_with(|c: char| c == '+' || c.is_ascii_digit())
        && t.chars()
            .skip(1)
            .all(|c| c.is_ascii_digit() || c.is_whitespace() || "-()".contains(c))
        && t.chars().filter(char::is_ascii_digit).count() >= 9
}

/// Apara os textos e confirma os campos obrigatórios que não dependem da data de hoje.
fn normalizar(d: &DadosInscrito) -> Result<DadosInscrito, ErroBd> {
    let t = |s: &str| s.trim().to_owned();
    let escolar = |s: &str| if d.estudante { t(s) } else { String::new() };
    let d = DadosInscrito {
        nome_completo: t(&d.nome_completo),
        data_nascimento: t(&d.data_nascimento),
        estudante: d.estudante,
        classe_escolar: escolar(&d.classe_escolar),
        escola: escolar(&d.escola),
        profissao: t(&d.profissao),
        morada: t(&d.morada),
        telefone_principal: t(&d.telefone_principal),
        telefone_alternativo: t(&d.telefone_alternativo),
        telefone_responsavel: t(&d.telefone_responsavel),
    };
    if d.nome_completo.is_empty() {
        return Err(invalido("NOME_OBRIGATORIO", "Indique o nome completo."));
    }
    if d.estudante && d.classe_escolar.is_empty() {
        return Err(invalido("CLASSE_OBRIGATORIA", "Indique a classe escolar."));
    }
    if d.estudante && d.escola.is_empty() {
        return Err(invalido("ESCOLA_OBRIGATORIA", "Indique a escola."));
    }
    if d.telefone_principal.is_empty() {
        return Err(invalido(
            "TELEFONE_OBRIGATORIO",
            "Indique o telefone principal.",
        ));
    }
    for (codigo, telefone) in [
        ("TELEFONE_INVALIDO", &d.telefone_principal),
        ("TELEFONE_ALTERNATIVO_INVALIDO", &d.telefone_alternativo),
        ("TELEFONE_RESPONSAVEL_INVALIDO", &d.telefone_responsavel),
    ] {
        if !telefone.is_empty() && !telefone_valido(telefone) {
            return Err(invalido(codigo, "Número de telefone inválido."));
        }
    }
    Ok(d)
}

/// Dentro da transacção: valida as datas, gera o número e insere. Devolve (id, número, data).
fn inserir(
    conn: &Connection,
    documentos: &Path,
    d: &DadosInscrito,
) -> Result<(i64, String, String), ErroBd> {
    // Uma só leitura do relógio: ano, data e hora do registo nunca divergem (meia-noite, 31/12).
    let agora: String = conn.query_row("SELECT datetime('now', 'localtime')", [], |r| r.get(0))?;
    let relogio = || ErroBd::Esquema("o SQLite devolveu uma data inválida".into());
    let data = agora.get(..10).ok_or_else(relogio)?;
    let hoje = Data::analisar(data).map_err(|_| relogio())?;
    validar_datas_inscricao(&d.data_nascimento, data, hoje)?;
    let menor = Data::analisar(&d.data_nascimento).is_ok_and(|n| n.e_menor_em(hoje));
    if menor && d.telefone_responsavel.is_empty() {
        return Err(invalido(
            "RESPONSAVEL_OBRIGATORIO",
            "Indique o telefone do responsável.",
        ));
    }

    // O primeiro cadastro fixa o código da CAP para sempre: nunca com o valor inicial da migração.
    if !configuracao::cap_configurada(conn)? {
        return Err(invalido(
            "CAP_NAO_CONFIGURADA",
            "Configure os dados da CAP em Definições antes de registar inscritos.",
        ));
    }
    let cap = configuracao::ler(conn, "cap.codigo")?
        .ok_or_else(|| ErroBd::Esquema("cap.codigo em falta".into()))?;
    let (sequencia, numero) = proximo_numero(conn, documentos, &cap, hoje.ano)?;
    conn.execute(
        "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia,
             nome_completo, data_nascimento, estudante, classe_escolar, escola, profissao, morada,
             telefone_principal, telefone_alternativo, telefone_responsavel,
             data_registo, registado_em)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            numero.como_str(),
            cap,
            hoje.ano,
            sequencia,
            d.nome_completo,
            d.data_nascimento,
            if d.estudante { "sim" } else { "nao" },
            d.classe_escolar,
            d.escola,
            d.profissao,
            d.morada,
            d.telefone_principal,
            d.telefone_alternativo,
            d.telefone_responsavel,
            data,
            agora
        ],
    )?;
    Ok((
        conn.last_insert_rowid(),
        numero.como_str().to_owned(),
        data.to_owned(),
    ))
}

/// Número seguinte da CAP no ano: `MAX + 1`, saltando os que já têm pasta no disco.
///
/// Uma pasta sem inscrito é o resíduo de uma operação interrompida antes do COMMIT. Reutilizar o
/// seu número daria `DOC_CONFLITO` em todos os cadastros seguintes, ou juntaria documentos de duas
/// pessoas. O resíduo não é tocado: aparece no relatório de integridade. A numeração pode por isso
/// ter falhas (decisão aprovada). Corre dentro de `BEGIN IMMEDIATE`: não há dois em simultâneo.
fn proximo_numero(
    conn: &Connection,
    documentos: &Path,
    cap: &str,
    ano: i32,
) -> Result<(u32, NumeroInscricao), ErroBd> {
    let ultima: u32 = conn.query_row(
        "SELECT coalesce(max(sequencia), 0) FROM inscritos
          WHERE cap_codigo = ?1 AND ano_inscricao = ?2",
        params![cap, ano],
        |r| r.get(0),
    )?;
    for sequencia in ultima + 1..=SEQUENCIA_MAXIMA {
        let numero = NumeroInscricao::analisar(&format!("{cap}/{ano}/{sequencia:05}"))?;
        // `symlink_metadata`: qualquer entrada com este nome conta, mesmo um symlink pendente.
        match std::fs::symlink_metadata(documentos.join(numero.pasta())) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok((sequencia, numero)),
            Err(e) => return Err(e.into()),
            Ok(_) => registar(&format!(
                "número {} saltado: já existe uma pasta residual",
                numero.como_str()
            )),
        }
    }
    Err(invalido(
        "NUMERACAO_ESGOTADA",
        "Não há mais números de inscrição disponíveis para este ano. Contacte o suporte.",
    ))
}

/// Inscrito registado e o estado dos seus documentos. Sem `Debug` (dados pessoais).
pub struct Inscrito {
    pub id: i64,
    pub numero_inscricao: String,
    /// `AAAA-MM-DD`.
    pub data_registo: String,
    pub dados: DadosInscrito,
    pub fotografia: EstadoDocumento,
    pub bi: EstadoDocumento,
}

/// Consulta um inscrito. Só de leitura; não devolve o conteúdo dos documentos (ver
/// `leitura::ler`). Um documento com problemas não impede a consulta dos dados.
pub fn consultar(bd: &BaseDados, inscrito_id: i64) -> Result<Inscrito, ErroBd> {
    let (numero_inscricao, data_registo, dados) = bd
        .com_ligacao(|c| {
            Ok(c.query_row(
                "SELECT numero_inscricao, data_registo, nome_completo, data_nascimento, estudante,
                        classe_escolar, escola, profissao, morada, telefone_principal,
                        telefone_alternativo, telefone_responsavel
                   FROM inscritos WHERE id = ?1",
                [inscrito_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        DadosInscrito {
                            nome_completo: r.get(2)?,
                            data_nascimento: r.get(3)?,
                            estudante: r.get::<_, String>(4)? == "sim",
                            classe_escolar: r.get(5)?,
                            escola: r.get(6)?,
                            profissao: r.get(7)?,
                            morada: r.get(8)?,
                            telefone_principal: r.get(9)?,
                            telefone_alternativo: r.get(10)?,
                            telefone_responsavel: r.get(11)?,
                        },
                    ))
                },
            )
            .optional()?)
        })?
        .ok_or_else(|| invalido("INSCRITO_INEXISTENTE", "O inscrito indicado não existe."))?;
    Ok(Inscrito {
        id: inscrito_id,
        numero_inscricao,
        data_registo,
        dados,
        fotografia: leitura::estado(bd, inscrito_id, TipoDocumento::Fotografia)?,
        bi: leitura::estado(bd, inscrito_id, TipoDocumento::Bi)?,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::documentos::escrita::{ModoCommit, Ponto};
    use crate::documentos::integridade::{verificar, Profundidade, TipoAnomalia};
    use crate::documentos::plataforma::{identidade, Identidade};
    use crate::documentos::Formato;
    use std::cell::Cell;
    use std::fs;
    use std::io;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn bd_nova() -> (TempDir, BaseDados) {
        let t = TempDir::new().unwrap();
        let bd = BaseDados::abrir(t.path()).unwrap();
        bd.com_ligacao(|c| configuracao::guardar_cap(c, &configuracao::cap_de_teste("CAP0001")))
            .unwrap();
        (t, bd)
    }

    fn fixture(nome: &str) -> Vec<u8> {
        fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(nome),
        )
        .unwrap()
    }
    fn png() -> Vec<u8> {
        fixture("imagens/rgb8.png")
    }
    fn jpg() -> Vec<u8> {
        fixture("imagens/rgb8.jpg")
    }
    fn pdf() -> Vec<u8> {
        fixture("pdf/quartz_texto.pdf")
    }

    fn adulto() -> DadosInscrito {
        DadosInscrito {
            nome_completo: "Pessoa Fictícia".into(),
            data_nascimento: "1990-05-10".into(),
            telefone_principal: "900000000".into(),
            ..Default::default()
        }
    }

    fn contar(bd: &BaseDados, tabela: &str) -> i64 {
        bd.com_ligacao(|c| {
            Ok(c.query_row(&format!("SELECT count(*) FROM {tabela}"), [], |r| r.get(0))?)
        })
        .unwrap()
    }

    /// Todos os ficheiros de `documentos/`, com conteúdo e identidade física.
    fn instantaneo(bd: &BaseDados) -> Vec<(PathBuf, Vec<u8>, Identidade)> {
        let mut v = Vec::new();
        let Ok(pastas) = fs::read_dir(caminhos::pasta_documentos(bd)) else {
            return v;
        };
        for p in pastas {
            for f in fs::read_dir(p.unwrap().path()).unwrap() {
                let f = f.unwrap().path();
                let id = identidade(&fs::File::open(&f).unwrap()).unwrap();
                v.push((f.clone(), fs::read(&f).unwrap(), id));
            }
        }
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    fn sequencia(c: &Cadastro) -> u32 {
        c.numero_inscricao[13..].parse().unwrap()
    }

    #[test]
    fn cadastro_completo_nos_tres_formatos() {
        let (_t, bd) = bd_nova();
        let casos = [
            (jpg(), Formato::Jpg),
            (png(), Formato::Png),
            (fixture("imagens/sem_perdas.webp"), Formato::Webp),
        ];
        for (i, (foto, formato)) in casos.iter().enumerate() {
            let c = cadastrar(&bd, &adulto(), foto, &pdf()).unwrap();
            assert_eq!(sequencia(&c), i as u32 + 1, "números consecutivos");
            assert_eq!(c.numero_inscricao[8..12], c.data_registo[..4], "ano");
            assert_eq!(c.documentos.len(), 2);
            assert_eq!(c.documentos[0].formato, *formato);
            let ler = |t| leitura::ler(&bd, c.inscrito_id, t).unwrap().bytes;
            assert_eq!(&ler(TipoDocumento::Fotografia), foto);
            assert_eq!(ler(TipoDocumento::Bi), pdf());
        }
        assert_eq!(
            (contar(&bd, "inscritos"), contar(&bd, "documentos")),
            (3, 6)
        );
        assert!(verificar(&bd, Profundidade::Completa)
            .unwrap()
            .sem_anomalias());
    }

    #[test]
    fn dados_ou_ficheiros_invalidos_nao_tem_efeitos() {
        let (_t, bd) = bd_nova();
        let com = |f: &dyn Fn(&mut DadosInscrito)| {
            let mut d = adulto();
            f(&mut d);
            d
        };
        let casos = [
            (com(&|d| d.nome_completo = "  ".into()), "NOME_OBRIGATORIO"),
            (
                com(&|d| d.telefone_principal = " ".into()),
                "TELEFONE_OBRIGATORIO",
            ),
            (com(&|d| d.estudante = true), "CLASSE_OBRIGATORIA"),
            (
                com(&|d| {
                    d.estudante = true;
                    d.classe_escolar = "9.ª".into();
                }),
                "ESCOLA_OBRIGATORIA",
            ),
            (
                com(&|d| d.data_nascimento = "2001-02-29".into()),
                "DATA_NASCIMENTO_INVALIDA",
            ),
            (
                com(&|d| d.data_nascimento = "2998-01-01".into()),
                "DATA_NASCIMENTO_FUTURA",
            ),
        ];
        for (d, codigo) in casos {
            let e = cadastrar(&bd, &d, &png(), &pdf()).unwrap_err();
            assert_eq!(e.codigo(), codigo);
        }
        // Ficheiros trocados ou irreconhecíveis.
        let e = cadastrar(&bd, &adulto(), &pdf(), &pdf()).unwrap_err();
        assert_eq!(e.codigo(), "DOC_FORMATO_INCOMPATIVEL");
        let e = cadastrar(&bd, &adulto(), &png(), b"nada").unwrap_err();
        assert_eq!(e.codigo(), "DOC_FORMATO_DESCONHECIDO");

        assert_eq!(contar(&bd, "inscritos"), 0);
        assert!(!caminhos::pasta_documentos(&bd).exists());
    }

    #[test]
    fn sem_cap_configurada_nao_ha_cadastro_e_o_numero_usa_o_codigo_gravado() {
        let t = TempDir::new().unwrap();
        let bd = BaseDados::abrir(t.path()).unwrap();
        let e = cadastrar(&bd, &adulto(), &png(), &pdf()).unwrap_err();
        assert_eq!(e.codigo(), "CAP_NAO_CONFIGURADA");
        assert_eq!(contar(&bd, "inscritos"), 0);
        assert!(instantaneo(&bd).is_empty());

        bd.com_ligacao(|c| configuracao::guardar_cap(c, &configuracao::cap_de_teste("CAP0042")))
            .unwrap();
        let c = cadastrar(&bd, &adulto(), &png(), &pdf()).unwrap();
        assert!(c.numero_inscricao.starts_with("CAP0042/"));
    }

    #[test]
    fn telefones_seguem_a_regra_do_formulario() {
        for t in [
            "900000000",
            "+244 900 000 000",
            "900-000-000",
            "9(00) 000 000",
        ] {
            assert!(telefone_valido(t), "{t}");
        }
        for t in [
            "90000000",
            "+",
            "(244) 900000000",
            "900000000a",
            "900+000000",
            "٩٠٠٠٠٠٠٠٠",
        ] {
            assert!(!telefone_valido(t), "{t}");
        }
        type Campo = fn(&mut DadosInscrito) -> &mut String;
        let campos: [(&str, Campo); 3] = [
            ("TELEFONE_INVALIDO", |d| &mut d.telefone_principal),
            ("TELEFONE_ALTERNATIVO_INVALIDO", |d| {
                &mut d.telefone_alternativo
            }),
            ("TELEFONE_RESPONSAVEL_INVALIDO", |d| {
                &mut d.telefone_responsavel
            }),
        ];
        let (_t, bd) = bd_nova();
        for (codigo, campo) in campos {
            let mut d = adulto();
            *campo(&mut d) = "123".into();
            assert_eq!(
                cadastrar(&bd, &d, &png(), &pdf()).unwrap_err().codigo(),
                codigo
            );
        }
        assert_eq!(contar(&bd, "inscritos"), 0);
    }

    #[test]
    fn menor_exige_responsavel_e_os_textos_sao_normalizados() {
        let (_t, bd) = bd_nova();
        let ano = bd
            .com_ligacao(|c| crate::database::validacao::hoje(c))
            .unwrap()
            .ano;
        let mut d = adulto();
        d.data_nascimento = format!("{}-01-01", ano - 10);
        let e = cadastrar(&bd, &d, &png(), &pdf()).unwrap_err();
        assert_eq!(e.codigo(), "RESPONSAVEL_OBRIGATORIO");

        d.telefone_responsavel = " 911111111 ".into();
        d.nome_completo = "  Pessoa Menor ".into();
        d.classe_escolar = "ignorada: não é estudante".into();
        cadastrar(&bd, &d, &png(), &pdf()).unwrap();
        let linha: (String, String, String) = bd
            .com_ligacao(|c| {
                Ok(c.query_row(
                    "SELECT nome_completo, telefone_responsavel, classe_escolar FROM inscritos",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )?)
            })
            .unwrap();
        assert_eq!(
            linha,
            ("Pessoa Menor".into(), "911111111".into(), String::new())
        );
    }

    /// Falha na n-ésima passagem por um ponto (1 = fotografia, 2 = BI).
    struct FalhaNa(Ponto, u32, Cell<u32>);
    impl Ganchos for FalhaNa {
        fn em(&self, p: Ponto) -> io::Result<()> {
            if p == self.0 {
                self.2.set(self.2.get() + 1);
                if self.2.get() == self.1 {
                    return Err(io::Error::other("falha injectada"));
                }
            }
            Ok(())
        }
    }

    #[test]
    fn falha_em_qualquer_ponto_nao_deixa_cadastro_parcial() {
        let (_t, bd) = bd_nova();
        cadastrar(&bd, &adulto(), &jpg(), &pdf()).unwrap();
        let antes = instantaneo(&bd);
        let mut casos = vec![(Ponto::SyncPastaMae, 1)];
        for p in [
            Ponto::EscritaTemp,
            Ponto::EscritaParcial,
            Ponto::SyncTemp,
            Ponto::HardLink,
            Ponto::SyncPasta,
        ] {
            casos.extend([(p, 1), (p, 2)]);
        }
        for (ponto, vez) in casos {
            let g = FalhaNa(ponto, vez, Cell::new(0));
            let e = cadastrar_com(&bd, &adulto(), &png(), &pdf(), &g).unwrap_err();
            assert_eq!(e.codigo(), "BD_ERRO_IO", "{ponto:?} {vez}");
            assert_eq!(g.2.get(), vez, "{ponto:?}: ponto atingido");
            assert_eq!(contar(&bd, "inscritos"), 1, "{ponto:?} {vez}");
            assert_eq!(contar(&bd, "documentos"), 2, "{ponto:?} {vez}");
            assert_eq!(instantaneo(&bd), antes, "{ponto:?} {vez}: resto intacto");
        }
        // Uma falha compensada não gasta números.
        let c = cadastrar(&bd, &adulto(), &png(), &pdf()).unwrap();
        assert_eq!(sequencia(&c), 2);
    }

    struct Commit(ModoCommit);
    impl Ganchos for Commit {
        fn antes_commit(&self, _: &Connection) -> ModoCommit {
            self.0
        }
    }

    /// R1: a BD reverteu, mas os ficheiros ficaram (o mesmo estado de uma interrupção entre o
    /// hard link e o COMMIT). Os cadastros seguintes não bloqueiam nem se misturam com o resíduo.
    #[test]
    fn residuo_de_uma_interrupcao_nao_bloqueia_nem_se_mistura() {
        let (_t, bd) = bd_nova();
        let r = cadastrar_com(&bd, &adulto(), &png(), &pdf(), &Commit(ModoCommit::Incerto));
        assert_eq!(r.unwrap_err().codigo(), "DOC_ESTADO_INCERTO");
        assert_eq!(contar(&bd, "inscritos"), 0);
        let residuo = instantaneo(&bd);
        assert_eq!(residuo.len(), 2, "fotografia e BI órfãos");

        // Mesmo formato (daria DOC_CONFLITO) e formato diferente (juntaria duas pessoas).
        for (i, foto) in [png(), jpg()].iter().enumerate() {
            let c = cadastrar(&bd, &adulto(), foto, &pdf()).unwrap();
            assert_eq!(sequencia(&c), i as u32 + 2, "o número 1 foi saltado");
            let pasta = caminhos::pasta_documentos(&bd).join(c.numero_inscricao.replace('/', "_"));
            assert_eq!(fs::read_dir(pasta).unwrap().count(), 2, "só os seus");
        }
        assert_eq!(instantaneo(&bd)[..2], residuo[..], "resíduo intacto");
        let r = verificar(&bd, Profundidade::Completa).unwrap();
        assert_eq!(r.contagem(TipoAnomalia::PastaDesconhecida), 1);
        assert_eq!(r.contagens.values().sum::<u64>(), 1, "só o resíduo");
    }

    #[test]
    fn numeracao_por_ano_com_saltos_e_limite() {
        let (_t, bd) = bd_nova();
        let docs = caminhos::pasta_documentos(&bd);
        bd.com_ligacao(|c| {
            let seguinte = |ano| proximo_numero(c, &docs, "CAP0001", ano).map(|(s, _)| s);
            let inscrever = |seq: u32| {
                c.execute(
                    "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia,
                         nome_completo, data_nascimento, estudante, telefone_principal,
                         data_registo, registado_em)
                     VALUES (printf('CAP0001/2025/%05d', ?1), 'CAP0001', 2025, ?1, 'Teste',
                         '1990-01-01', 'nao', '9', '2025-01-02', '2025-01-02 10:00:00')",
                    [seq],
                )
                .unwrap();
            };
            assert_eq!(seguinte(2025)?, 1);
            inscrever(7);
            assert_eq!(seguinte(2025)?, 8);
            assert_eq!(seguinte(2026)?, 1, "recomeça em cada ano");
            fs::create_dir_all(docs.join("CAP0001_2025_00008"))?;
            fs::create_dir(docs.join("CAP0001_2025_00009"))?;
            assert_eq!(seguinte(2025)?, 10, "salta vários resíduos");
            inscrever(99_998);
            assert_eq!(seguinte(2025)?, 99_999);
            fs::create_dir(docs.join("CAP0001_2025_99999"))?;
            assert_eq!(seguinte(2025).unwrap_err().codigo(), "NUMERACAO_ESGOTADA");
            fs::remove_dir(docs.join("CAP0001_2025_99999"))?;
            inscrever(99_999);
            assert_eq!(seguinte(2025).unwrap_err().codigo(), "NUMERACAO_ESGOTADA");
            Ok(())
        })
        .unwrap();
    }

    /// Duas ligações independentes à mesma raiz (como duas janelas da aplicação), cada uma usada
    /// por duas threads.
    #[test]
    fn cadastros_simultaneos_nunca_repetem_o_numero() {
        let (t, bd) = bd_nova();
        let outra = BaseDados::abrir(t.path()).unwrap();
        let (foto, bi) = (png(), pdf());
        let mut numeros: Vec<u32> = std::thread::scope(|s| {
            let threads: Vec<_> = [&bd, &bd, &outra, &outra]
                .into_iter()
                .map(|b| {
                    let (foto, bi) = (&foto, &bi);
                    s.spawn(move || {
                        (0..3)
                            .map(|_| sequencia(&cadastrar(b, &adulto(), foto, bi).unwrap()))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            threads
                .into_iter()
                .flat_map(|h| h.join().unwrap())
                .collect()
        });
        numeros.sort_unstable();
        assert_eq!(numeros, (1..=12).collect::<Vec<_>>());
        assert!(verificar(&bd, Profundidade::Completa)
            .unwrap()
            .sem_anomalias());
    }

    #[test]
    fn consulta_devolve_dados_e_estado_de_cada_documento() {
        let (_t, bd) = bd_nova();
        let mut d = adulto();
        d.estudante = true;
        d.classe_escolar = "9.ª".into();
        d.escola = "Escola Fictícia".into();
        d.profissao = "Profissão".into();
        d.morada = "Morada".into();
        d.telefone_alternativo = "922222222".into();
        d.telefone_responsavel = "911111111".into();
        let c = cadastrar(&bd, &d, &png(), &pdf()).unwrap();
        let ver = || consultar(&bd, c.inscrito_id).ok().unwrap();

        let i = ver();
        assert_eq!(i.id, c.inscrito_id);
        assert_eq!(
            (&i.numero_inscricao, &i.data_registo),
            (&c.numero_inscricao, &c.data_registo)
        );
        let campos = |d: &DadosInscrito| {
            [
                d.nome_completo.clone(),
                d.data_nascimento.clone(),
                d.estudante.to_string(),
                d.classe_escolar.clone(),
                d.escola.clone(),
                d.profissao.clone(),
                d.morada.clone(),
                d.telefone_principal.clone(),
                d.telefone_alternativo.clone(),
                d.telefone_responsavel.clone(),
            ]
        };
        assert_eq!(campos(&i.dados), campos(&d), "cada campo no seu lugar");
        assert_eq!(
            (i.fotografia, i.bi),
            (
                EstadoDocumento::Disponivel {
                    formato: Formato::Png,
                    tamanho: png().len() as u64
                },
                EstadoDocumento::Disponivel {
                    formato: Formato::Pdf,
                    tamanho: pdf().len() as u64
                }
            )
        );

        // Problemas nos documentos não impedem a consulta dos dados.
        let docs = caminhos::pasta_documentos(&bd);
        let caminho = |n: usize| docs.join(&c.documentos[n].caminho_relativo);
        fs::write(caminho(0), b"alterado").unwrap();
        fs::remove_file(caminho(1)).unwrap();
        let i = ver();
        assert_eq!(
            (i.fotografia, i.bi),
            (EstadoDocumento::Divergente, EstadoDocumento::EmFalta)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(caminho(0), fs::Permissions::from_mode(0o000)).unwrap();
            assert_eq!(ver().fotografia, EstadoDocumento::Ilegivel);
        }

        // Inscrito sem documentos (não acontece pelo cadastro) e inscrito inexistente.
        bd.com_ligacao(|c| inserir(c, &docs, &adulto()).map(|_| ()))
            .unwrap();
        let i = consultar(&bd, c.inscrito_id + 1).ok().unwrap();
        assert_eq!(
            (i.fotografia, i.bi),
            (EstadoDocumento::NaoRegistado, EstadoDocumento::NaoRegistado)
        );
        let e = consultar(&bd, 999).err().unwrap();
        assert_eq!(e.codigo(), "INSCRITO_INEXISTENTE");
    }

    // ------------------------------------------------ interrupções reais (F5)

    const ENV_RAIZ: &str = "SICUMA_TESTE_RAIZ";
    const ENV_PARAGEM: &str = "SICUMA_TESTE_PARAGEM";

    /// Avisa o processo pai (ficheiro `parado`) e espera que ele o mate.
    fn parar(raiz: &Path) -> ! {
        fs::write(raiz.join("parado"), b"").unwrap();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }

    /// Pára na passagem indicada por `EscritaTemp:2`, `Commit:1`, …
    struct Paragem {
        raiz: PathBuf,
        alvo: String,
        passagens: std::cell::RefCell<std::collections::HashMap<String, u32>>,
    }
    impl Paragem {
        fn passar(&self, ponto: String) {
            let mut p = self.passagens.borrow_mut();
            let n = p.entry(ponto.clone()).or_insert(0);
            *n += 1;
            if format!("{ponto}:{n}") == self.alvo {
                parar(&self.raiz);
            }
        }
    }
    impl Ganchos for Paragem {
        fn em(&self, p: Ponto) -> io::Result<()> {
            self.passar(format!("{p:?}"));
            Ok(())
        }
        fn antes_commit(&self, _: &Connection) -> ModoCommit {
            self.passar("Commit".into());
            ModoCommit::Real
        }
    }

    #[test]
    #[ignore = "processo filho de interrupcao_real_em_cada_ponto"]
    fn processo_filho() {
        let (Some(raiz), Ok(alvo)) = (std::env::var_os(ENV_RAIZ), std::env::var(ENV_PARAGEM))
        else {
            return;
        };
        let raiz = PathBuf::from(raiz);
        let bd = BaseDados::abrir(&raiz).unwrap();
        let g = Paragem {
            raiz: raiz.clone(),
            alvo: alvo.clone(),
            passagens: Default::default(),
        };
        cadastrar_com(&bd, &adulto(), &png(), &pdf(), &g).unwrap();
        assert_eq!(alvo, "Fim", "o ponto pedido não foi atingido");
        parar(&raiz); // depois do COMMIT, sem fechar a BD
    }

    /// O processo é morto (SIGKILL / TerminateProcess) em cada ponto da gravação. Não simula uma
    /// falha de energia: o que o sistema operativo já recebeu acaba por chegar ao disco.
    #[test]
    fn interrupcao_real_em_cada_ponto() {
        let mut alvos = vec!["SyncPastaMae:1".to_string()];
        for p in [
            "EscritaTemp",
            "EscritaParcial",
            "SyncTemp",
            "HardLink",
            "RemoverTemp",
            "SyncPasta",
        ] {
            alvos.extend([format!("{p}:1"), format!("{p}:2")]);
        }
        alvos.extend(["Commit:1".into(), "Fim".into()]);
        for alvo in alvos {
            let (t, bd) = bd_nova();
            cadastrar(&bd, &adulto(), &jpg(), &pdf()).unwrap();
            let antes = instantaneo(&bd);
            drop(bd);

            let mut filho = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "cadastro::testes::processo_filho"])
                .env(ENV_RAIZ, t.path())
                .env(ENV_PARAGEM, &alvo)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let inicio = std::time::Instant::now();
            while !t.path().join("parado").exists() {
                let terminou = filho.try_wait().unwrap();
                let demorou = inicio.elapsed() > std::time::Duration::from_secs(60);
                if terminou.is_some() || demorou {
                    let _ = filho.kill();
                    let _ = filho.wait();
                    panic!("{alvo}: o filho não chegou ao ponto ({terminou:?})");
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            filho.kill().unwrap();
            filho.wait().unwrap();

            // Reabrir: tudo ou nada, e o cadastro anterior intacto.
            let bd = BaseDados::abrir(t.path()).unwrap();
            let concluido = alvo == "Fim";
            let n = 1 + i64::from(concluido);
            assert_eq!(contar(&bd, "inscritos"), n, "{alvo}");
            assert_eq!(contar(&bd, "documentos"), 2 * n, "{alvo}");
            assert_eq!(instantaneo(&bd)[..antes.len()], antes[..], "{alvo}");
            let r = verificar(&bd, Profundidade::Completa).unwrap();
            assert_eq!(
                r.contagem(TipoAnomalia::PastaDesconhecida),
                u64::from(!concluido),
                "{alvo}: o resíduo é reportado"
            );
            assert_eq!(
                r.contagens.values().sum::<u64>(),
                u64::from(!concluido),
                "{alvo}: {:?}",
                r.anomalias
            );
            // Novo cadastro sem bloqueio; o 2 ficou no resíduo ou no cadastro concluído.
            let c = cadastrar(&bd, &adulto(), &png(), &pdf()).unwrap();
            assert_eq!(sequencia(&c), 3, "{alvo}");
        }
    }

    #[test]
    #[ignore = "medição: cargo test --release --lib -- --ignored medir_etapa04 --nocapture"]
    fn medir_etapa04() {
        let mediana = |n: usize, f: &mut dyn FnMut()| {
            let mut v: Vec<_> = (0..n)
                .map(|_| {
                    let i = std::time::Instant::now();
                    f();
                    i.elapsed()
                })
                .collect();
            v.sort();
            (v[n / 2], v[n - 1])
        };
        let (_t, bd) = bd_nova();
        let (foto, bi, d) = (png(), pdf(), adulto());
        let grande = vec![0xA5u8; crate::documentos::LIMITE_BI as usize];
        let r = mediana(20, &mut || {
            std::hint::black_box(crate::documentos::sha256_hex(&grande));
        });
        eprintln!("[medir] SHA-256 de 4 MiB: mediana e máximo {r:?}");
        let r = mediana(200, &mut || {
            cadastrar(&bd, &d, &foto, &bi).unwrap();
        });
        eprintln!("[medir] cadastro (ficheiros pequenos): {r:?}");
        let r = mediana(50, &mut || {
            leitura::ler(&bd, 1, TipoDocumento::Bi).unwrap();
        });
        eprintln!("[medir] leitura do BI pequeno: {r:?}");
        for p in [Profundidade::Rapida, Profundidade::Completa] {
            let r = mediana(5, &mut || {
                assert!(verificar(&bd, p).unwrap().sem_anomalias());
            });
            eprintln!("[medir] verificação {p:?}, 200 inscritos: {r:?}");
        }
    }
}
