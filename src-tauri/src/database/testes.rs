//! Testes do núcleo SQLite. Usam sempre bases de dados em pastas temporárias (`TempDir`):
//! nunca a base de dados real nem variáveis de ambiente.

use super::autorizacao::com_autorizacao_administrativa;
use super::migrations::{Migracao, APPLICATION_ID, MIGRACOES};
use super::validacao::Data;
use super::*;
use rusqlite::params;
use std::path::PathBuf;
use tempfile::TempDir;

// ---------------------------------------------------------------- utilitários

fn raiz_nova() -> TempDir {
    TempDir::new().unwrap()
}

fn bd_migrada(raiz: &Path) -> Connection {
    let mut c = connection::abrir(raiz, migrations::ULTIMA_VERSAO).unwrap();
    migrations::aplicar(&mut c, MIGRACOES).unwrap();
    c
}

fn ficheiro(raiz: &Path) -> PathBuf {
    connection::caminho_bd(raiz)
}

fn bytes(raiz: &Path) -> Vec<u8> {
    std::fs::read(ficheiro(raiz)).unwrap()
}

fn codigo<T>(r: Result<T, ErroBd>) -> &'static str {
    match r {
        Ok(_) => "OK",
        Err(e) => e.codigo(),
    }
}

/// Afirma que a instrução falhou e que a mensagem contém `esperado`.
fn falha<T>(r: rusqlite::Result<T>, esperado: &str) {
    match r {
        Ok(_) => panic!("devia falhar com '{esperado}', mas foi aceite"),
        Err(e) => assert!(
            e.to_string().contains(esperado),
            "esperado '{esperado}', obtido '{e}'"
        ),
    }
}

struct Ins {
    seq: u32,
    nasc: &'static str,
    registo: &'static str,
    estudante: &'static str,
    classe: &'static str,
    escola: &'static str,
    resp: &'static str,
}

fn adulto(seq: u32) -> Ins {
    Ins {
        seq,
        nasc: "1990-05-10",
        registo: "2026-03-10",
        estudante: "nao",
        classe: "",
        escola: "",
        resp: "",
    }
}

fn numero(i: &Ins) -> String {
    format!("CAP0001/{}/{:05}", &i.registo[..4], i.seq)
}

fn inserir(c: &Connection, i: &Ins) -> rusqlite::Result<usize> {
    let ano: i32 = i.registo[..4].parse().unwrap();
    c.execute(
        "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia, nome_completo,
             data_nascimento, estudante, classe_escolar, escola, telefone_principal, telefone_responsavel,
             data_registo, registado_em)
         VALUES (?1, 'CAP0001', ?2, ?3, 'Nome Teste', ?4, ?5, ?6, ?7, '923000000', ?8, ?9, ?10)",
        params![numero(i), ano, i.seq, i.nasc, i.estudante, i.classe, i.escola, i.resp, i.registo, format!("{} 09:00:00", i.registo)],
    )
}

fn contar(c: &Connection, tabela: &str) -> i64 {
    c.query_row(&format!("SELECT count(*) FROM {tabela}"), [], |r| r.get(0))
        .unwrap()
}

fn autorizado(c: &Connection) -> i64 {
    c.query_row(
        "SELECT autorizado FROM controlo_administrativo WHERE id = 1",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

fn id_de(c: &Connection, n: &str) -> i64 {
    c.query_row(
        "SELECT id FROM inscritos WHERE numero_inscricao = ?1",
        [n],
        |r| r.get(0),
    )
    .unwrap()
}

/// Insere os metadados de um documento com pasta e nome derivados do número do inscrito.
fn doc(
    c: &Connection,
    inscrito_id: i64,
    tipo: &str,
    formato: &str,
    tamanho: i64,
) -> rusqlite::Result<usize> {
    let numero: String = c
        .query_row(
            "SELECT numero_inscricao FROM inscritos WHERE id = ?1",
            [inscrito_id],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| "CAP0001/2026/00001".into());
    let pasta = numero.replace('/', "_");
    let prefixo = if tipo == "fotografia" { "ft_" } else { "pdf_" };
    let nome = format!("{prefixo}{}.{formato}", pasta.to_lowercase());
    doc_bruto(
        c,
        inscrito_id,
        tipo,
        &nome,
        &format!("{pasta}/{nome}"),
        formato,
        tamanho,
    )
}

fn doc_bruto(
    c: &Connection,
    inscrito_id: i64,
    tipo: &str,
    nome: &str,
    caminho: &str,
    formato: &str,
    tamanho: i64,
) -> rusqlite::Result<usize> {
    c.execute(
        "INSERT INTO documentos (inscrito_id, tipo_documento, nome_arquivo, caminho_relativo, formato, tamanho_original, sha256)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, printf('%064d', 0))",
        params![inscrito_id, tipo, nome, caminho, formato, tamanho],
    )
}

// ------------------------------------------------- criação, migrações, reabertura

#[test]
fn criacao_da_base_de_dados() {
    let raiz = raiz_nova();
    let c = connection::abrir(raiz.path(), migrations::ULTIMA_VERSAO).unwrap();
    assert!(ficheiro(raiz.path()).is_file());
    assert_eq!(
        migrations::versao_actual(&c).unwrap(),
        0,
        "ainda sem migrações"
    );
    let modo: String = c
        .pragma_query_value(None, "journal_mode", |r| r.get(0))
        .unwrap();
    assert_eq!(modo, "wal");
    assert!(
        !raiz.path().join("documentos").exists(),
        "a pasta documentos pertence à Etapa 03"
    );
}

#[cfg(unix)]
#[test]
fn permissoes_privadas() {
    use std::os::unix::fs::PermissionsExt;
    let raiz = raiz_nova();
    drop(connection::abrir(raiz.path(), 1).unwrap());
    let modo = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(modo(&ficheiro(raiz.path())), 0o600);
    assert_eq!(modo(&raiz.path().join("database")), 0o700);
}

#[test]
fn migracao_inicial_cria_o_esquema_completo() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    assert_eq!(migrations::versao_actual(&c).unwrap(), 3);
    let app_id: i32 = c
        .pragma_query_value(None, "application_id", |r| r.get(0))
        .unwrap();
    assert_eq!(app_id, APPLICATION_ID);
    schema::verificar(&c).unwrap();
    assert_eq!(
        configuracao::ler_todas(&c).unwrap().len(),
        1,
        "só cap.codigo é semeado"
    );
    assert_eq!(
        configuracao::ler(&c, "cap.codigo").unwrap().as_deref(),
        Some("CAP0001")
    );
}

#[test]
fn restricoes_unique_existem_nas_tabelas() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    let unicos = |t: &str| -> i64 {
        c.query_row(
            &format!("SELECT count(*) FROM pragma_index_list('{t}') WHERE \"unique\" = 1"),
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(
        unicos("inscritos"),
        2,
        "numero_inscricao e (cap, ano, sequencia)"
    );
    assert_eq!(
        unicos("documentos"),
        2,
        "caminho_relativo e (inscrito, tipo)"
    );
}

/// As migrações reais seguidas de uma de teste.
fn migracoes_com(sql: &'static str) -> Vec<Migracao> {
    let mut lista: Vec<Migracao> = MIGRACOES
        .iter()
        .map(|m| Migracao {
            versao: m.versao,
            nome: m.nome,
            sql: m.sql,
        })
        .collect();
    lista.push(Migracao {
        versao: migrations::ULTIMA_VERSAO + 1,
        nome: "teste",
        sql,
    });
    lista
}

#[test]
fn actualizacao_de_versao_aplica_so_o_pendente_e_preserva_dados() {
    let raiz = raiz_nova();
    let mut c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();

    let lista =
        migracoes_com("CREATE TABLE teste_v2 (x INTEGER); INSERT INTO teste_v2 VALUES (7);");
    assert_eq!(migrations::aplicar(&mut c, &lista).unwrap(), 4);
    assert_eq!(contar(&c, "inscritos"), 1, "dados preservados");
    assert_eq!(contar(&c, "teste_v2"), 1);

    // Reaplicar não executa de novo (se executasse, o CREATE TABLE falharia).
    assert_eq!(migrations::aplicar(&mut c, &lista).unwrap(), 4);
    assert_eq!(contar(&c, "teste_v2"), 1);
}

#[test]
fn migracao_falhada_faz_rollback_e_mantem_a_versao() {
    let raiz = raiz_nova();
    let mut c = bd_migrada(raiz.path());
    let lista =
        migracoes_com("CREATE TABLE parcial (x INTEGER); SELECT * FROM tabela_inexistente;");
    assert_eq!(codigo(migrations::aplicar(&mut c, &lista)), "BD_MIGRACAO");
    assert_eq!(migrations::versao_actual(&c).unwrap(), 3);
    let existe: i64 = c
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE name = 'parcial'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(existe, 0, "nada ficou a meio");
}

#[test]
fn sha256_e_obrigatorio_e_tem_formato_fixo() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();
    let com = |sha: Option<&str>| {
        c.execute(
            "INSERT INTO documentos (inscrito_id, tipo_documento, nome_arquivo, caminho_relativo, formato, tamanho_original, sha256)
             VALUES (1, 'BI', 'pdf_cap0001_2026_00001.pdf', 'CAP0001_2026_00001/pdf_cap0001_2026_00001.pdf', 'pdf', 10, ?1)",
            [sha],
        )
    };
    falha(com(None), "SICUMA:SHA256_OBRIGATORIO");
    let valido = "0123456789abcdef".repeat(4);
    for mau in [
        String::new(),
        valido[1..].to_string(),
        format!("{valido}0"),
        valido.to_uppercase(),
        valido.replace('f', "g"),
    ] {
        falha(com(Some(&mau)), "CHECK constraint failed");
    }
    com(Some(&valido)).unwrap();
    falha(
        c.execute("UPDATE documentos SET sha256 = NULL", []),
        "SICUMA:IMUTAVEL",
    );
}

#[test]
fn reabertura_preserva_dados_e_nao_repete_migracoes() {
    let raiz = raiz_nova();
    {
        let c = bd_migrada(raiz.path());
        inserir(&c, &adulto(1)).unwrap();
        configuracao::definir(&c, "cap.nome", "CAP de teste").unwrap();
    } // ligação fechada
    let bd = BaseDados::abrir(raiz.path()).unwrap();
    bd.com_ligacao(|c| {
        assert_eq!(migrations::versao_actual(c).unwrap(), 3);
        assert_eq!(contar(c, "inscritos"), 1);
        assert_eq!(
            configuracao::ler(c, "cap.nome").unwrap().as_deref(),
            Some("CAP de teste")
        );
        assert_eq!(contar(c, "configuracao"), 2, "o seed não duplica");
        Ok(())
    })
    .unwrap();
}

#[test]
fn persistencia_apos_fechar_e_reabrir_a_ligacao() {
    let raiz = raiz_nova();
    let numero_gravado = {
        let bd = BaseDados::abrir(raiz.path()).unwrap();
        bd.com_ligacao(|c| {
            inserir(c, &adulto(7)).unwrap();
            Ok(())
        })
        .unwrap();
        bd.fechar();
        numero(&adulto(7))
    };
    let bd = BaseDados::abrir(raiz.path()).unwrap();
    let lido: String = bd
        .com_ligacao(|c| {
            Ok(c.query_row("SELECT numero_inscricao FROM inscritos", [], |r| r.get(0))?)
        })
        .unwrap();
    assert_eq!(lido, numero_gravado);
}

#[test]
fn fechar_faz_checkpoint_do_wal() {
    let raiz = raiz_nova();
    let bd = BaseDados::abrir(raiz.path()).unwrap();
    bd.com_ligacao(|c| {
        inserir(c, &adulto(1)).unwrap();
        Ok(())
    })
    .unwrap();
    bd.fechar();
    let wal = PathBuf::from(format!("{}-wal", ficheiro(raiz.path()).display()));
    assert!(
        std::fs::metadata(&wal)
            .map(|m| m.len() == 0)
            .unwrap_or(true),
        "WAL por esvaziar"
    );
}

// ------------------------------------- erros de inicialização e ficheiros alheios

#[test]
fn versao_de_esquema_superior_e_recusada_sem_tocar_no_ficheiro() {
    let raiz = raiz_nova();
    {
        let c = bd_migrada(raiz.path());
        c.pragma_update(None, "user_version", 99).unwrap();
    }
    let antes = bytes(raiz.path());
    assert_eq!(
        codigo(connection::abrir(raiz.path(), 1)),
        "BD_VERSAO_FUTURA"
    );
    assert_eq!(codigo(BaseDados::abrir(raiz.path())), "BD_VERSAO_FUTURA");
    assert_eq!(bytes(raiz.path()), antes, "ficheiro intacto");
}

#[test]
fn base_de_dados_sqlite_alheia_e_recusada_sem_tocar_no_ficheiro() {
    for preparar in [
        "CREATE TABLE outra (x INTEGER);",
        "PRAGMA user_version = 5;",
    ] {
        let raiz = raiz_nova();
        std::fs::create_dir_all(raiz.path().join("database")).unwrap();
        Connection::open(ficheiro(raiz.path()))
            .unwrap()
            .execute_batch(preparar)
            .unwrap();
        let antes = bytes(raiz.path());
        assert_eq!(
            codigo(BaseDados::abrir(raiz.path())),
            "BD_ESTRANHA",
            "{preparar}"
        );
        assert_eq!(bytes(raiz.path()), antes, "ficheiro alheio intacto");
    }
}

#[test]
fn ficheiro_que_nao_e_sqlite_e_recusado_sem_tocar_no_ficheiro() {
    for conteudo in [
        &b"isto nao e uma base de dados SQLite, apenas texto qualquer com mais de 16 bytes"[..],
        &b"curto"[..],
    ] {
        let raiz = raiz_nova();
        std::fs::create_dir_all(raiz.path().join("database")).unwrap();
        std::fs::write(ficheiro(raiz.path()), conteudo).unwrap();
        assert_eq!(codigo(BaseDados::abrir(raiz.path())), "BD_INVALIDA");
        assert_eq!(
            bytes(raiz.path()),
            conteudo,
            "ficheiro inválido nunca é apagado nem recriado"
        );
    }
}

#[test]
fn caminho_que_e_uma_pasta_e_recusado() {
    let raiz = raiz_nova();
    std::fs::create_dir_all(ficheiro(raiz.path())).unwrap();
    assert_eq!(codigo(BaseDados::abrir(raiz.path())), "BD_CAMINHO_INVALIDO");
    assert!(ficheiro(raiz.path()).is_dir());
}

#[test]
fn ficheiro_vazio_e_tratado_como_novo() {
    let raiz = raiz_nova();
    std::fs::create_dir_all(raiz.path().join("database")).unwrap();
    std::fs::write(ficheiro(raiz.path()), b"").unwrap();
    assert_eq!(codigo(BaseDados::abrir(raiz.path())), "OK");
}

#[test]
fn corrupcao_detectavel_e_recusada_sem_alterar_o_ficheiro() {
    let raiz = raiz_nova();
    {
        let c = bd_migrada(raiz.path());
        for n in 1..=300 {
            inserir(&c, &adulto(n)).unwrap();
        }
    }
    // Destrói a página 2 (raiz de uma tabela) com 0xFF.
    let mut dados = bytes(raiz.path());
    assert!(dados.len() > 8192);
    dados[4096..8192].fill(0xFF);
    std::fs::write(ficheiro(raiz.path()), &dados).unwrap();
    let antes = bytes(raiz.path());

    let c = codigo(BaseDados::abrir(raiz.path()));
    assert!(c == "BD_CORROMPIDA" || c == "BD_INVALIDA", "obtido {c}");
    assert_eq!(
        bytes(raiz.path()),
        antes,
        "ficheiro corrompido nunca é reparado nem recriado"
    );

    match iniciar(Ok(raiz.path().to_path_buf())) {
        Estado::Indisponivel(motivo) => {
            assert!(motivo == "BD_CORROMPIDA" || motivo == "BD_INVALIDA")
        }
        Estado::Disponivel(_) => panic!("base de dados corrompida não pode ficar disponível"),
    }
}

#[test]
fn inicializacao_falhada_deixa_a_base_de_dados_indisponivel() {
    match iniciar(Err(ErroBd::CaminhoInvalido("teste"))) {
        Estado::Indisponivel(m) => assert_eq!(m, "BD_CAMINHO_INVALIDO"),
        Estado::Disponivel(_) => panic!(),
    }
}

#[test]
fn mutex_envenenado_devolve_erro_controlado() {
    let raiz = raiz_nova();
    let bd = BaseDados::abrir(raiz.path()).unwrap();
    let outra = bd.clone();
    let _ = std::thread::spawn(move || {
        let _guarda = outra.ligacao.lock().unwrap();
        panic!("pânico simulado com a ligação bloqueada");
    })
    .join();
    assert_eq!(codigo(bd.com_ligacao(|_| Ok(()))), "BD_BLOQUEADA");
}

#[test]
fn estado_de_diagnostico_nao_expoe_caminhos() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();
    let e = estado_da_ligacao(&c).unwrap();
    assert_eq!(
        (
            e.disponivel,
            e.versao_esquema,
            e.integridade,
            e.total_inscritos,
            e.motivo
        ),
        (true, Some(3), "ok", Some(1), None)
    );
    let json = serde_json::to_string(&e).unwrap();
    assert_eq!(
        json,
        r#"{"disponivel":true,"versaoEsquema":3,"integridade":"ok","totalInscritos":1,"motivo":null}"#
    );
    assert!(!json.contains('/'));
}

#[test]
fn os_testes_usam_apenas_pastas_temporarias() {
    let raiz = raiz_nova();
    assert!(
        ficheiro(raiz.path()).starts_with(
            std::env::temp_dir()
                .canonicalize()
                .unwrap_or_else(|_| std::env::temp_dir())
        ) || raiz.path().starts_with(std::env::temp_dir())
    );
}

// ------------------------------------------------------- tabela inscritos

#[test]
fn inscrito_valido_e_aceite() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    assert_eq!(inserir(&c, &adulto(1)).unwrap(), 1);
    let (estado, cap): (String, String) = c
        .query_row("SELECT estado, cap_codigo FROM inscritos", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((estado.as_str(), cap.as_str()), ("Registado", "CAP0001"));
}

#[test]
fn unique_do_numero_de_inscricao() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();
    falha(inserir(&c, &adulto(1)), "UNIQUE constraint failed");
    assert_eq!(contar(&c, "inscritos"), 1);
}

#[test]
fn formato_e_coerencia_do_numero_de_inscricao() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    let base = "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia, nome_completo, data_nascimento, estudante, telefone_principal, data_registo, registado_em)
                VALUES (?1, ?2, ?3, ?4, 'X', '1990-05-10', 'nao', '9', '2026-03-10', '2026-03-10 09:00:00')";
    // Formato errado.
    falha(
        c.execute(base, params!["CAP001/2026/00001", "CAP0001", 2026, 1]),
        "CHECK constraint failed",
    );
    falha(
        c.execute(base, params!["CAP0001/2026/0001", "CAP0001", 2026, 1]),
        "CHECK constraint failed",
    );
    // Número que diverge das colunas.
    falha(
        c.execute(base, params!["CAP0001/2026/00002", "CAP0001", 2026, 1]),
        "CHECK constraint failed",
    );
    falha(
        c.execute(base, params!["CAP0001/2025/00001", "CAP0001", 2026, 1]),
        "CHECK constraint failed",
    );
    falha(
        c.execute(base, params!["CAP0002/2026/00001", "CAP0001", 2026, 1]),
        "CHECK constraint failed",
    );
    // Sequência fora do intervalo.
    falha(
        c.execute(base, params!["CAP0001/2026/00000", "CAP0001", 2026, 0]),
        "CHECK constraint failed",
    );
    c.execute(base, params!["CAP0001/2026/99999", "CAP0001", 2026, 99999])
        .unwrap();
}

#[test]
fn regras_de_estudante() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    let mut i = adulto(1);
    i.estudante = "sim";
    falha(inserir(&c, &i), "CHECK constraint failed"); // estudante sem classe e escola
    i.classe = "12.ª classe";
    falha(inserir(&c, &i), "CHECK constraint failed"); // falta a escola
    i.escola = "Liceu";
    inserir(&c, &i).unwrap();
    let mut n = adulto(2);
    n.classe = "12.ª classe";
    falha(inserir(&c, &n), "CHECK constraint failed"); // não estudante com classe
    n.estudante = "talvez";
    n.classe = "";
    falha(inserir(&c, &n), "CHECK constraint failed");
}

#[test]
fn menor_exige_telefone_do_responsavel_e_coincide_com_o_rust() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    let registo = "2026-03-10";
    let casos = [
        ("2008-03-10", false), // faz 18 anos no próprio dia
        ("2008-03-11", true),  // 17 anos
        ("2008-02-29", false), // 29/02 em ano não bissexto: 18 a partir de 01/03
        ("2010-06-15", true),
        ("1990-05-10", false),
    ];
    for (n, (nasc, menor)) in casos.into_iter().enumerate() {
        assert_eq!(
            Data::analisar(nasc)
                .unwrap()
                .e_menor_em(Data::analisar(registo).unwrap()),
            menor,
            "Rust {nasc}"
        );
        let mut i = adulto(n as u32 + 1);
        i.nasc = nasc;
        let sem = inserir(&c, &i);
        if menor {
            falha(sem, "CHECK constraint failed");
            i.resp = "912000111";
            inserir(&c, &i).unwrap();
        } else {
            sem.unwrap();
        }
    }
    // 29/02 com registo a 28/02: ainda menor.
    let mut i = adulto(50);
    i.nasc = "2008-02-29";
    i.registo = "2026-02-28";
    falha(inserir(&c, &i), "CHECK constraint failed");
}

#[test]
fn estado_so_pode_ser_registado() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();
    falha(
        c.execute(
            "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia, nome_completo, data_nascimento, estudante, telefone_principal, data_registo, registado_em, estado)
             VALUES ('CAP0001/2026/00002', 'CAP0001', 2026, 2, 'X', '1990-05-10', 'nao', '9', '2026-03-10', '2026-03-10 09:00:00', 'Pendente')",
            [],
        ),
        "CHECK constraint failed",
    );
}

#[test]
fn datas_no_calendario_real_na_base_de_dados_e_no_rust() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    let nascimentos = [
        "1990-05-10",
        "2024-02-29",
        "2000-02-29",
        "1900-01-01",
        "2026-03-10", // válidas
        "2026-02-29",
        "2023-02-29",
        "2026-02-30",
        "2026-04-31",
        "2026-13-01",
        "2026-00-10", // inexistentes
        "1900-02-29",
        "1899-12-31",
        "2026-1-5",
        "abcd-ef-gh",
        "2026-06-31",
        "",
        "2026-03-10 ", // inexistentes / formato / intervalo
    ];
    for (n, nasc) in nascimentos.into_iter().enumerate() {
        let mut i = adulto(n as u32 + 1);
        i.nasc = nasc;
        i.resp = "912000111"; // alguns nascimentos válidos são menores: só o calendário está em teste
        let rust_ok = Data::analisar(nasc).is_ok();
        let bd_ok = inserir(&c, &i).is_ok();
        assert_eq!(
            bd_ok, rust_ok,
            "nascimento {nasc:?}: BD={bd_ok}, Rust={rust_ok}"
        );
    }
    // Data de registo inexistente.
    for registo in ["2026-02-29", "2026-04-31", "2026-13-10"] {
        let mut i = adulto(100);
        i.registo = registo;
        assert!(inserir(&c, &i).is_err(), "registo {registo}");
    }
}

#[test]
fn datas_futuras_e_coerencia_entre_nascimento_e_registo() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    let mut i = adulto(1);
    i.nasc = "2999-01-01";
    i.registo = "2999-06-01";
    falha(inserir(&c, &i), "SICUMA:DATA_FUTURA");
    let mut i = adulto(2);
    i.registo = "2999-01-01";
    falha(inserir(&c, &i), "SICUMA:DATA_FUTURA");
    let mut i = adulto(3);
    i.nasc = "2026-03-11";
    falha(inserir(&c, &i), "CHECK constraint failed"); // registo anterior ao nascimento
    let mut i = adulto(4);
    i.nasc = "2026-03-10"; // nascer e registar no mesmo dia (menor, com responsável)
    i.resp = "912000111";
    inserir(&c, &i).unwrap();
    assert_eq!(contar(&c, "inscritos"), 1);
}

#[test]
fn registado_em_tem_de_ser_coerente_com_data_registo() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    falha(
        c.execute(
            "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia, nome_completo, data_nascimento, estudante, telefone_principal, data_registo, registado_em)
             VALUES ('CAP0001/2026/00001', 'CAP0001', 2026, 1, 'X', '1990-05-10', 'nao', '9', '2026-03-10', '2026-03-11 09:00:00')",
            [],
        ),
        "CHECK constraint failed",
    );
    // Sem indicar data e hora: usa o momento actual, coerente consigo próprio.
    let hoje = validacao::hoje(&c).unwrap();
    let numero = format!("CAP0001/{}/00001", hoje.ano);
    c.execute(
        "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia, nome_completo, data_nascimento, estudante, telefone_principal)
         VALUES (?1, 'CAP0001', ?2, 1, 'X', '1990-05-10', 'nao', '9')",
        params![numero, hoje.ano],
    )
    .unwrap();
}

// ----------------------------------------------------- tabela documentos

#[test]
fn documentos_validos_e_limites_de_tamanho() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();
    let id = id_de(&c, &numero(&adulto(1)));
    doc(&c, id, "fotografia", "jpg", 3_145_728).unwrap();
    doc(&c, id, "BI", "pdf", 4_194_304).unwrap();
    assert_eq!(contar(&c, "documentos"), 2);

    inserir(&c, &adulto(2)).unwrap();
    let id2 = id_de(&c, &numero(&adulto(2)));
    falha(
        doc(&c, id2, "fotografia", "png", 3_145_729),
        "CHECK constraint failed",
    );
    falha(
        doc(&c, id2, "BI", "pdf", 4_194_305),
        "CHECK constraint failed",
    );
    falha(doc(&c, id2, "BI", "pdf", 0), "CHECK constraint failed");
}

#[test]
fn tipo_e_formato_tem_de_ser_coerentes() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();
    let id = id_de(&c, &numero(&adulto(1)));
    falha(
        doc(&c, id, "fotografia", "pdf", 10),
        "CHECK constraint failed",
    );
    falha(doc(&c, id, "BI", "jpg", 10), "CHECK constraint failed");
    falha(
        doc(&c, id, "passaporte", "pdf", 10),
        "CHECK constraint failed",
    );
    falha(
        doc(&c, id, "fotografia", "gif", 10),
        "CHECK constraint failed",
    );
    for f in ["jpg", "png", "webp"] {
        let raiz = raiz_nova();
        let c = bd_migrada(raiz.path());
        inserir(&c, &adulto(1)).unwrap();
        doc(&c, id_de(&c, &numero(&adulto(1))), "fotografia", f, 10).unwrap();
    }
}

#[test]
fn unique_por_inscrito_e_tipo_de_documento() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();
    let id = id_de(&c, &numero(&adulto(1)));
    doc(&c, id, "fotografia", "jpg", 10).unwrap();
    falha(
        doc(&c, id, "fotografia", "png", 10),
        "UNIQUE constraint failed",
    );
}

#[test]
fn integridade_referencial_dos_documentos() {
    let raiz = raiz_nova();
    let mut c = bd_migrada(raiz.path());
    falha(
        doc(&c, 999, "fotografia", "jpg", 10),
        "FOREIGN KEY constraint failed",
    );

    inserir(&c, &adulto(1)).unwrap();
    let id = id_de(&c, &numero(&adulto(1)));
    doc(&c, id, "fotografia", "jpg", 10).unwrap();
    // ON DELETE RESTRICT: mesmo autorizado, o inscrito não se apaga com documentos associados.
    let r = com_autorizacao_administrativa(&mut c, |tx| {
        tx.execute("DELETE FROM inscritos WHERE id = ?1", [id])?;
        Ok(())
    });
    assert!(r
        .unwrap_err()
        .to_string()
        .contains("FOREIGN KEY constraint failed"));
    assert_eq!(contar(&c, "inscritos"), 1);
    assert_eq!(autorizado(&c), 0);
}

#[test]
fn caminhos_perigosos_e_de_outro_inscrito_sao_recusados() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();
    inserir(&c, &adulto(2)).unwrap();
    let (id1, id2) = (
        id_de(&c, &numero(&adulto(1))),
        id_de(&c, &numero(&adulto(2))),
    );
    let pasta1 = "CAP0001_2026_00001";
    let nome1 = "ft_cap0001_2026_00001.jpg";

    for (nome, caminho) in [
        (nome1, format!("../{pasta1}/{nome1}")),
        (nome1, format!("{pasta1}/../{nome1}")),
        (nome1, format!("/{pasta1}/{nome1}")),
        (nome1, format!("{pasta1}\\{nome1}")),
        (nome1, format!("{pasta1}/sub/{nome1}")),
        (nome1, nome1.to_string()),
        ("../x.jpg", format!("{pasta1}/../x.jpg")),
        ("a/b.jpg", format!("{pasta1}/a/b.jpg")),
        ("a\\b.jpg", format!("{pasta1}/a\\b.jpg")),
        ("", format!("{pasta1}/")),
    ] {
        assert!(
            doc_bruto(&c, id1, "fotografia", nome, &caminho, "jpg", 10).is_err(),
            "{caminho:?}"
        );
    }
    assert_eq!(contar(&c, "documentos"), 0);

    // Pasta de outro registo.
    falha(
        doc_bruto(
            &c,
            id1,
            "fotografia",
            "ft_cap0001_2026_00002.jpg",
            "CAP0001_2026_00002/ft_cap0001_2026_00002.jpg",
            "jpg",
            10,
        ),
        "SICUMA:CAMINHO_DOCUMENTO",
    );
    // Nome fora da convenção aprovada.
    falha(
        doc_bruto(
            &c,
            id1,
            "fotografia",
            "foto.jpg",
            &format!("{pasta1}/foto.jpg"),
            "jpg",
            10,
        ),
        "SICUMA:CAMINHO_DOCUMENTO",
    );
    falha(
        doc_bruto(
            &c,
            id1,
            "BI",
            "ft_cap0001_2026_00001.pdf",
            &format!("{pasta1}/ft_cap0001_2026_00001.pdf"),
            "pdf",
            10,
        ),
        "SICUMA:CAMINHO_DOCUMENTO",
    );
    // O caminho correcto do próprio inscrito passa; o mesmo caminho para outro inscrito não.
    doc(&c, id1, "fotografia", "jpg", 10).unwrap();
    falha(
        doc_bruto(
            &c,
            id2,
            "fotografia",
            nome1,
            &format!("{pasta1}/{nome1}"),
            "jpg",
            10,
        ),
        "SICUMA:CAMINHO_DOCUMENTO",
    );
}

// ----------------------------------------------------------- imutabilidade

fn com_um_inscrito_e_documentos() -> (TempDir, Connection, i64) {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    inserir(&c, &adulto(1)).unwrap();
    let id = id_de(&c, &numero(&adulto(1)));
    doc(&c, id, "fotografia", "jpg", 10).unwrap();
    doc(&c, id, "BI", "pdf", 10).unwrap();
    (raiz, c, id)
}

#[test]
fn update_de_qualquer_coluna_e_bloqueado() {
    let (_r, c, _id) = com_um_inscrito_e_documentos();
    for (coluna, valor) in [
        ("nome_completo", "'Outro'"),
        ("data_nascimento", "'1991-01-01'"),
        ("estudante", "'nao'"),
        ("profissao", "'x'"),
        ("morada", "'x'"),
        ("telefone_principal", "'1'"),
        ("telefone_responsavel", "'1'"),
        ("estado", "'Registado'"),
        ("data_registo", "'2026-03-10'"),
        ("sequencia", "1"),
        ("id", "id"),
    ] {
        for modo in ["", "OR REPLACE", "OR IGNORE", "OR ROLLBACK"] {
            let sql = format!("UPDATE {modo} inscritos SET {coluna} = {valor}");
            falha(c.execute(&sql, []), "SICUMA:IMUTAVEL");
        }
    }
    falha(
        c.execute("UPDATE documentos SET tamanho_original = 1", []),
        "SICUMA:IMUTAVEL",
    );
    falha(
        c.execute("UPDATE OR REPLACE documentos SET formato = 'pdf'", []),
        "SICUMA:IMUTAVEL",
    );
    let nome: String = c
        .query_row("SELECT nome_completo FROM inscritos", [], |r| r.get(0))
        .unwrap();
    assert_eq!(nome, "Nome Teste");
}

#[test]
fn upsert_nao_contorna_a_imutabilidade() {
    let (_r, c, _id) = com_um_inscrito_e_documentos();
    falha(
        c.execute(
            "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia, nome_completo, data_nascimento, estudante, telefone_principal, data_registo, registado_em)
             VALUES ('CAP0001/2026/00001', 'CAP0001', 2026, 1, 'Adulterado', '1990-05-10', 'nao', '9', '2026-03-10', '2026-03-10 09:00:00')
             ON CONFLICT (numero_inscricao) DO UPDATE SET nome_completo = excluded.nome_completo",
            [],
        ),
        "SICUMA:IMUTAVEL",
    );
    let nome: String = c
        .query_row("SELECT nome_completo FROM inscritos", [], |r| r.get(0))
        .unwrap();
    assert_eq!(nome, "Nome Teste");
}

#[test]
fn insert_or_replace_nao_contorna_a_imutabilidade() {
    let (_r, c, _id) = com_um_inscrito_e_documentos();
    let replace = |extra: &str| {
        c.execute(
            &format!(
                "INSERT OR REPLACE INTO inscritos (id, numero_inscricao, cap_codigo, ano_inscricao, sequencia, nome_completo, data_nascimento, estudante, telefone_principal, data_registo, registado_em)
                 VALUES ({extra}, 'CAP0001/2026/00001', 'CAP0001', 2026, 1, 'Substituido', '1990-05-10', 'nao', '9', '2026-03-10', '2026-03-10 09:00:00')"
            ),
            [],
        )
    };
    falha(replace("NULL"), "SICUMA:ELIMINACAO_NAO_AUTORIZADA");
    falha(replace("1"), "SICUMA:ELIMINACAO_NAO_AUTORIZADA");
    // Também em documentos (mesma chave única inscrito + tipo).
    falha(
        c.execute(
            "INSERT OR REPLACE INTO documentos (inscrito_id, tipo_documento, nome_arquivo, caminho_relativo, formato, tamanho_original, sha256)
             VALUES (1, 'fotografia', 'ft_cap0001_2026_00001.jpg', 'CAP0001_2026_00001/ft_cap0001_2026_00001.jpg', 'jpg', 999, printf('%064d', 0))",
            [],
        ),
        "SICUMA:ELIMINACAO_NAO_AUTORIZADA",
    );
    let (n, nome): (i64, String) = c
        .query_row(
            "SELECT count(*), max(nome_completo) FROM inscritos",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((n, nome.as_str()), (1, "Nome Teste"));
    let tam: i64 = c
        .query_row(
            "SELECT tamanho_original FROM documentos WHERE tipo_documento = 'fotografia'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tam, 10);
}

#[test]
fn delete_normal_e_bloqueado() {
    let (_r, c, _id) = com_um_inscrito_e_documentos();
    falha(
        c.execute("DELETE FROM documentos", []),
        "SICUMA:ELIMINACAO_NAO_AUTORIZADA",
    );
    falha(
        c.execute("DELETE FROM inscritos", []),
        "SICUMA:ELIMINACAO_NAO_AUTORIZADA",
    );
    falha(
        c.execute("DELETE FROM inscritos WHERE id = 1", []),
        "SICUMA:ELIMINACAO_NAO_AUTORIZADA",
    );
    assert_eq!((contar(&c, "inscritos"), contar(&c, "documentos")), (1, 2));
}

#[test]
fn eliminacao_administrativa_e_possivel_so_dentro_da_autorizacao() {
    let (_r, mut c, id) = com_um_inscrito_e_documentos();
    assert_eq!(autorizado(&c), 0);

    let visto_dentro = com_autorizacao_administrativa(&mut c, |tx| {
        let dentro: i64 = tx.query_row(
            "SELECT autorizado FROM controlo_administrativo WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        tx.execute("DELETE FROM documentos WHERE inscrito_id = ?1", [id])?;
        tx.execute("DELETE FROM inscritos WHERE id = ?1", [id])?;
        Ok(dentro)
    })
    .unwrap();
    assert_eq!(visto_dentro, 1, "autorização activa durante a operação");
    assert_eq!(autorizado(&c), 0, "desligada depois do COMMIT");
    assert_eq!((contar(&c, "inscritos"), contar(&c, "documentos")), (0, 0));

    // Depois da operação, o DELETE normal volta a estar bloqueado.
    inserir(&c, &adulto(2)).unwrap();
    falha(
        c.execute("DELETE FROM inscritos", []),
        "SICUMA:ELIMINACAO_NAO_AUTORIZADA",
    );
    assert_eq!(contar(&c, "inscritos"), 1);
}

#[test]
fn erro_na_operacao_administrativa_reverte_tudo_e_desliga_a_autorizacao() {
    let (_r, mut c, id) = com_um_inscrito_e_documentos();
    let r: Result<(), ErroBd> = com_autorizacao_administrativa(&mut c, |tx| {
        tx.execute("DELETE FROM documentos WHERE inscrito_id = ?1", [id])?;
        Err(ErroBd::Sql("falha simulada a meio".into()))
    });
    assert_eq!(r.unwrap_err().codigo(), "BD_ERRO");
    assert_eq!(
        (contar(&c, "inscritos"), contar(&c, "documentos")),
        (1, 2),
        "rollback completo"
    );
    assert_eq!(autorizado(&c), 0);
    falha(
        c.execute("DELETE FROM documentos", []),
        "SICUMA:ELIMINACAO_NAO_AUTORIZADA",
    );
}

#[test]
fn a_tabela_de_controlo_nao_aceita_insert_nem_delete() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    falha(
        c.execute(
            "INSERT INTO controlo_administrativo (id, autorizado) VALUES (2, 1)",
            [],
        ),
        "SICUMA:CONTROLO_PROTEGIDO",
    );
    falha(
        c.execute(
            "INSERT OR REPLACE INTO controlo_administrativo (id, autorizado) VALUES (1, 1)",
            [],
        ),
        "SICUMA:CONTROLO_PROTEGIDO",
    );
    falha(
        c.execute("DELETE FROM controlo_administrativo", []),
        "SICUMA:CONTROLO_PROTEGIDO",
    );
    assert_eq!(autorizado(&c), 0);
}

#[test]
fn verificacao_detecta_autorizacao_esquecida_e_triggers_em_falta() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    schema::verificar(&c).unwrap();
    c.execute("UPDATE controlo_administrativo SET autorizado = 1", [])
        .unwrap();
    assert_eq!(codigo(schema::verificar(&c)), "BD_ESQUEMA");
    c.execute("UPDATE controlo_administrativo SET autorizado = 0", [])
        .unwrap();
    c.execute_batch("DROP TRIGGER trg_inscritos_imutavel;")
        .unwrap();
    assert_eq!(codigo(schema::verificar(&c)), "BD_ESQUEMA");
}

#[test]
fn verificacao_de_integridade_detecta_chaves_estrangeiras_violadas() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    assert_eq!(
        schema::integridade(&c, true).unwrap(),
        schema::Integridade::Ok
    );
    c.pragma_update(None, "foreign_keys", false).unwrap();
    doc_bruto(
        &c,
        4242,
        "fotografia",
        "ft_cap0001_2026_00001.jpg",
        "CAP0001_2026_00001/ft_cap0001_2026_00001.jpg",
        "jpg",
        10,
    )
    .unwrap();
    assert_eq!(
        schema::integridade(&c, false).unwrap(),
        schema::Integridade::Falhou
    );
    assert_eq!(
        schema::integridade(&c, true).unwrap(),
        schema::Integridade::Falhou
    );
}

// ------------------------------------------------------------ configuração

#[test]
fn configuracao_escrita_validada() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    configuracao::definir(&c, "cap.nome", "  CAP de Teste  ").unwrap();
    assert_eq!(
        configuracao::ler(&c, "cap.nome").unwrap().as_deref(),
        Some("CAP de Teste")
    );
    configuracao::definir(&c, "cap.nome", "Outro nome").unwrap(); // actualiza
    assert_eq!(
        configuracao::ler(&c, "cap.nome").unwrap().as_deref(),
        Some("Outro nome")
    );
    assert_eq!(configuracao::ler(&c, "cap.divisao").unwrap(), None);

    assert_eq!(
        codigo(configuracao::definir(&c, "chave.desconhecida", "x")),
        "CONFIGURACAO_CHAVE_DESCONHECIDA"
    );
    assert_eq!(
        codigo(configuracao::definir(&c, "cap.nome", "   ")),
        "CONFIGURACAO_VALOR_INVALIDO"
    );
    assert_eq!(
        codigo(configuracao::definir(&c, "cap.nome", &"a".repeat(201))),
        "CONFIGURACAO_VALOR_INVALIDO"
    );
    for mau in [
        "CAP1", "cap0001", "CAP00012", "CAPABCD", "XXX0001", "CAP000 ",
    ] {
        let r = configuracao::definir(&c, "cap.codigo", mau);
        // "CAP000 " perde o espaço no trim e fica "CAP000": também inválido.
        assert_eq!(codigo(r), "CAP_CODIGO_INVALIDO", "{mau:?}");
    }
    let chaves: Vec<_> = configuracao::ler_todas(&c)
        .unwrap()
        .into_iter()
        .map(|i| i.chave)
        .collect();
    assert_eq!(chaves, ["cap.codigo", "cap.nome"]);
}

#[test]
fn dados_da_cap_gravam_se_todos_ou_nenhum() {
    use configuracao::{cap_configurada, cap_de_teste, guardar_cap, ler};
    let raiz = raiz_nova();
    let mut c = bd_migrada(raiz.path());
    assert!(!cap_configurada(&c).unwrap(), "a migração só cria o código");

    type Campo = fn(&mut crate::models::ConfiguracaoCap) -> &mut String;
    let campos: [(&str, Campo); 5] = [
        ("CAP_CODIGO_INVALIDO", |d| &mut d.codigo),
        ("CAP_PROVINCIA_INVALIDA", |d| &mut d.provincia),
        ("CAP_MUNICIPIO_INVALIDO", |d| &mut d.municipio),
        ("CAP_DIVISAO_INVALIDA", |d| &mut d.divisao),
        ("CAP_RESPONSAVEL_INVALIDO", |d| &mut d.responsavel),
    ];
    for (esperado, campo) in campos {
        for mau in [" ".to_string(), "a".repeat(81)] {
            let mut cap = cap_de_teste("CAP0002");
            *campo(&mut cap) = mau;
            assert_eq!(codigo(guardar_cap(&mut c, &cap)), esperado);
        }
    }
    assert_eq!(configuracao::ler_todas(&c).unwrap().len(), 1);
    assert_eq!(ler(&c, "cap.codigo").unwrap().as_deref(), Some("CAP0001"));

    guardar_cap(&mut c, &cap_de_teste("CAP0001")).unwrap();
    assert!(cap_configurada(&c).unwrap());

    // Depois do primeiro inscrito: o código não muda (nem arrasta os outros), os restantes sim.
    inserir(&c, &adulto(1)).unwrap();
    let mut nova = cap_de_teste("CAP0002");
    nova.divisao = "ã".repeat(80); // o limite conta caracteres, não bytes
    assert_eq!(codigo(guardar_cap(&mut c, &nova)), "CAP_CODIGO_BLOQUEADO");
    assert_eq!(
        ler(&c, "cap.divisao").unwrap().as_deref(),
        Some("Divisão Fictícia")
    );
    nova.codigo = "CAP0001".into();
    guardar_cap(&mut c, &nova).unwrap();
    assert_eq!(
        ler(&c, "cap.divisao").unwrap().as_deref(),
        Some("ã".repeat(80).as_str())
    );
}

fn divisao_de(c: &Connection, id: i64) -> Option<String> {
    configuracao::unidade_do_inscrito(c, id)
        .unwrap()
        .map(|u| u.divisao)
}

#[test]
fn cada_inscrito_mantem_os_dados_da_cap_da_sua_altura() {
    let raiz = raiz_nova();
    let mut c = bd_migrada(raiz.path());
    let guardar = |c: &mut Connection, divisao: &str| {
        let mut cap = configuracao::cap_de_teste("CAP0001");
        cap.divisao = divisao.into();
        configuracao::guardar_cap(c, &cap).unwrap();
    };
    // Inscrito 1: registado antes de haver configuração.
    inserir(&c, &adulto(1)).unwrap();
    assert_eq!(divisao_de(&c, 1), None);
    guardar(&mut c, "  A  ");
    inserir(&c, &adulto(2)).unwrap();
    inserir(&c, &adulto(3)).unwrap();
    guardar(&mut c, "A"); // sem alterações: não cria versão
    assert_eq!(contar(&c, "cap_historico"), 1);
    // Duas mudanças seguidas: vale a última.
    guardar(&mut c, "B");
    guardar(&mut c, "C");
    inserir(&c, &adulto(4)).unwrap();
    guardar(&mut c, "A"); // voltar a um valor antigo é uma versão nova
    inserir(&c, &adulto(5)).unwrap();
    let todas: Vec<_> = (1..=5).map(|id| divisao_de(&c, id).unwrap()).collect();
    assert_eq!(todas, ["A", "A", "A", "C", "A"]);
    assert_eq!(contar(&c, "cap_historico"), 4);

    // Uma gravação recusada não deixa rasto.
    let mut ma = configuracao::cap_de_teste("CAP0002");
    ma.divisao = "D".into();
    assert_eq!(
        codigo(configuracao::guardar_cap(&mut c, &ma)),
        "CAP_CODIGO_BLOQUEADO"
    );
    assert_eq!(contar(&c, "cap_historico"), 4);
    for sql in [
        "UPDATE cap_historico SET divisao = 'X'",
        "DELETE FROM cap_historico",
        "INSERT OR REPLACE INTO cap_historico SELECT * FROM cap_historico WHERE id = 1",
    ] {
        falha(c.execute(sql, []), "SICUMA:IMUTAVEL");
    }
}

#[test]
fn migracao_0003_aproveita_a_configuracao_existente() {
    for configurada in [true, false] {
        let raiz = raiz_nova();
        let mut c = connection::abrir(raiz.path(), migrations::ULTIMA_VERSAO).unwrap();
        migrations::aplicar(&mut c, &migrations::MIGRACOES[..2]).unwrap();
        inserir(&c, &adulto(1)).unwrap();
        if configurada {
            for chave in ["provincia", "municipio", "divisao", "responsavel"] {
                configuracao::definir(&c, &format!("cap.{chave}"), "Antiga").unwrap();
            }
        }
        assert_eq!(
            migrations::aplicar(&mut c, migrations::MIGRACOES).unwrap(),
            3
        );
        schema::verificar(&c).unwrap();
        assert_eq!(contar(&c, "inscritos"), 1);
        let esperada = configurada.then(|| "Antiga".to_string());
        assert_eq!(divisao_de(&c, 1), esperada);
        // A mudança seguinte já não altera o inscrito antigo.
        configuracao::guardar_cap(&mut c, &configuracao::cap_de_teste("CAP0001")).unwrap();
        let esperada = if configurada {
            "Antiga"
        } else {
            "Divisão Fictícia"
        };
        assert_eq!(divisao_de(&c, 1).as_deref(), Some(esperada));
    }
}

#[test]
fn formato_das_chaves_e_do_codigo_da_cap_na_base_de_dados() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    for chave in ["Chave", "a b", "ab", "1abc", "cap/nome", "cap-nome"] {
        falha(
            c.execute(
                "INSERT INTO configuracao (chave, valor) VALUES (?1, 'x')",
                [chave],
            ),
            "CHECK constraint failed",
        );
    }
    falha(
        c.execute(
            "UPDATE configuracao SET valor = 'CAP1' WHERE chave = 'cap.codigo'",
            [],
        ),
        "CHECK constraint failed",
    );
}

#[test]
fn codigo_da_cap_muda_ate_existirem_inscritos_associados() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    configuracao::definir(&c, "cap.codigo", "CAP0002").unwrap(); // sem inscritos: permitido
    configuracao::definir(&c, "cap.codigo", "CAP0001").unwrap();
    inserir(&c, &adulto(1)).unwrap(); // inscrito com CAP0001

    configuracao::definir(&c, "cap.codigo", "CAP0001").unwrap(); // mesmo valor: sem alteração
    assert_eq!(
        codigo(configuracao::definir(&c, "cap.codigo", "CAP0002")),
        "CAP_CODIGO_BLOQUEADO"
    );
    falha(
        c.execute(
            "UPDATE configuracao SET valor = 'CAP0002' WHERE chave = 'cap.codigo'",
            [],
        ),
        "SICUMA:CAP_CODIGO_BLOQUEADO",
    );
    falha(
        c.execute(
            "UPDATE configuracao SET chave = 'cap.outro' WHERE chave = 'cap.codigo'",
            [],
        ),
        "SICUMA:CAP_CODIGO_BLOQUEADO",
    );
    assert_eq!(
        configuracao::ler(&c, "cap.codigo").unwrap().as_deref(),
        Some("CAP0001")
    );
}

#[test]
fn codigo_da_cap_e_obrigatorio_e_nao_se_contorna_com_replace() {
    let raiz = raiz_nova();
    let c = bd_migrada(raiz.path());
    falha(
        c.execute("DELETE FROM configuracao WHERE chave = 'cap.codigo'", []),
        "SICUMA:CAP_CODIGO_OBRIGATORIO",
    );
    falha(
        c.execute(
            "INSERT OR REPLACE INTO configuracao (chave, valor) VALUES ('cap.codigo', 'CAP0009')",
            [],
        ),
        "SICUMA:CAP_CODIGO_OBRIGATORIO",
    );
    assert_eq!(
        configuracao::ler(&c, "cap.codigo").unwrap().as_deref(),
        Some("CAP0001")
    );
    configuracao::definir(&c, "cap.nome", "x").unwrap();
    c.execute("DELETE FROM configuracao WHERE chave = 'cap.nome'", [])
        .unwrap(); // as outras chaves podem ser removidas
}
