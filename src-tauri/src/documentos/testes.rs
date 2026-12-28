//! Testes da infraestrutura de documentos. Usam sempre pastas temporárias (`TempDir`):
//! nunca a pasta real da aplicação nem variáveis de ambiente.

use super::caminhos::{self, NumeroInscricao, PASTA_DOCUMENTOS};
use super::plataforma;
use super::{Formato, TipoDocumento, LIMITE_BI, LIMITE_FOTOGRAFIA};
use crate::database::{self, connection, BaseDados, Estado};
use crate::errors::ErroBd;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn bd_nova() -> (TempDir, BaseDados) {
    let raiz = TempDir::new().unwrap();
    let bd = BaseDados::abrir(raiz.path()).unwrap();
    (raiz, bd)
}

fn numero(texto: &str) -> NumeroInscricao {
    NumeroInscricao::analisar(texto).unwrap()
}

fn codigo<T: std::fmt::Debug>(r: Result<T, ErroBd>) -> &'static str {
    r.map(|_| "OK").unwrap_or_else(|e| e.codigo())
}

/// Lista (ordenada) do conteúdo de uma pasta, para confirmar que nada foi criado nem apagado.
fn conteudo(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(p)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

// ---------------------------------------------------------------- raiz única

#[test]
fn raiz_e_canonica_e_partilhada_pela_bd_e_pelos_documentos() {
    let (tmp, bd) = bd_nova();
    let canonica = fs::canonicalize(tmp.path()).unwrap();
    assert_eq!(bd.raiz(), canonica);
    // A BD está dentro da mesma raiz (o caminho de abertura e o canónico coincidem no disco).
    assert_eq!(
        fs::canonicalize(connection::caminho_bd(tmp.path())).unwrap(),
        connection::caminho_bd(bd.raiz())
    );
    assert_eq!(
        caminhos::pasta_documentos(&bd),
        canonica.join(PASTA_DOCUMENTOS)
    );
}

#[test]
fn abrir_a_bd_nao_cria_a_pasta_documentos() {
    let (tmp, _bd) = bd_nova();
    assert_eq!(conteudo(tmp.path()), ["database"]);
}

#[test]
fn bd_indisponivel_nao_da_acesso_aos_documentos_nem_recua_para_outra_pasta() {
    // Raiz inválida: sem `BaseDados` não há forma de chegar à pasta dos documentos.
    let estado = database::iniciar(Err(ErroBd::CaminhoInvalido("teste")));
    assert!(matches!(
        estado,
        Estado::Indisponivel("BD_CAMINHO_INVALIDO")
    ));

    // BD presente mas inválida: indisponível e nenhuma pasta `documentos/` criada em lado nenhum.
    let tmp = TempDir::new().unwrap();
    fs::create_dir(tmp.path().join("database")).unwrap();
    fs::write(connection::caminho_bd(tmp.path()), b"isto nao e sqlite").unwrap();
    let estado = database::iniciar(Ok(tmp.path().to_path_buf()));
    assert!(matches!(estado, Estado::Indisponivel("BD_INVALIDA")));
    assert_eq!(conteudo(tmp.path()), ["database"]);
}

// ---------------------------------------------------------------- tipos e limites

#[test]
fn limites_e_correspondencia_com_a_bd() {
    assert_eq!(LIMITE_FOTOGRAFIA, 3_145_728);
    assert_eq!(LIMITE_BI, 4_194_304);
    assert_eq!(TipoDocumento::Fotografia.limite(), LIMITE_FOTOGRAFIA);
    assert_eq!(TipoDocumento::Bi.limite(), LIMITE_BI);
    assert_eq!(TipoDocumento::Fotografia.valor_bd(), "fotografia");
    assert_eq!(TipoDocumento::Bi.valor_bd(), "BI");
    for f in [Formato::Jpg, Formato::Png, Formato::Webp] {
        assert!(TipoDocumento::Fotografia.aceita(f));
        assert!(!TipoDocumento::Bi.aceita(f));
    }
    assert!(TipoDocumento::Bi.aceita(Formato::Pdf));
    assert!(!TipoDocumento::Fotografia.aceita(Formato::Pdf));
}

// ---------------------------------------------------------------- números e nomes

#[test]
fn numeros_validos() {
    for n in [
        "CAP0001/2026/00001",
        "CAP9999/2999/99999",
        "CAP0000/2000/00001",
    ] {
        assert_eq!(numero(n).como_str(), n);
    }
}

#[test]
fn numeros_invalidos_sao_recusados() {
    for n in [
        "",
        "CAP0001/2026/0000",
        "CAP0001/2026/000001",
        "cap0001/2026/00001",
        "CAP0001_2026_00001",
        "CAP0001/2026/00000",
        "CAP0001/1999/00001",
        "CAP0001/3000/00001",
        "CAP000A/2026/00001",
        "CAP0001/2026/0000\0",
        "../../../etc/passwd",
        "CAP0001/../../00001",
        "CAP0001\\2026\\00001",
        "CAP0001/2026/0000١", // dígito árabe (Unicode)
        " CAP0001/2026/00001",
        "CAP0001/2026/00001 ",
    ] {
        assert_eq!(
            codigo(NumeroInscricao::analisar(n)),
            "DOC_NUMERO_INVALIDO",
            "{n:?}"
        );
    }
}

#[test]
fn pasta_nomes_e_caminho_relativo() {
    let n = numero("CAP0001/2026/00001");
    assert_eq!(n.pasta(), "CAP0001_2026_00001");
    assert_eq!(
        n.nome_arquivo(TipoDocumento::Fotografia, Formato::Jpg)
            .unwrap(),
        "ft_cap0001_2026_00001.jpg"
    );
    assert_eq!(
        n.nome_arquivo(TipoDocumento::Fotografia, Formato::Png)
            .unwrap(),
        "ft_cap0001_2026_00001.png"
    );
    assert_eq!(
        n.nome_arquivo(TipoDocumento::Fotografia, Formato::Webp)
            .unwrap(),
        "ft_cap0001_2026_00001.webp"
    );
    assert_eq!(
        n.caminho_relativo(TipoDocumento::Bi, Formato::Pdf).unwrap(),
        "CAP0001_2026_00001/pdf_cap0001_2026_00001.pdf"
    );
    assert_eq!(
        codigo(n.nome_arquivo(TipoDocumento::Bi, Formato::Jpg)),
        "DOC_FORMATO_INCOMPATIVEL"
    );
    assert_eq!(
        codigo(n.nome_arquivo(TipoDocumento::Fotografia, Formato::Pdf)),
        "DOC_FORMATO_INCOMPATIVEL"
    );
}

/// O caminho gerado em Rust tem de passar o CHECK e o trigger da tabela `documentos`.
#[test]
fn caminho_gerado_e_aceite_pelas_restricoes_da_bd() {
    let (_tmp, bd) = bd_nova();
    bd.com_ligacao(|c| {
        c.execute(
            "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia,
                 nome_completo, data_nascimento, estudante, telefone_principal,
                 data_registo, registado_em)
             VALUES ('CAP0001/2026/00001', 'CAP0001', 2026, 1, 'Teste', '2000-01-01', 'nao',
                 '900000000', '2026-01-02', '2026-01-02 10:00:00')",
            [],
        )?;
        let n = numero("CAP0001/2026/00001");
        let tipo = TipoDocumento::Fotografia;
        let formato = Formato::Png;
        c.execute(
            "INSERT INTO documentos (inscrito_id, tipo_documento, nome_arquivo, caminho_relativo,
                 formato, tamanho_original, sha256)
             VALUES (1, ?1, ?2, ?3, ?4, 10, printf('%064d', 0))",
            rusqlite::params![
                tipo.valor_bd(),
                n.nome_arquivo(tipo, formato)?,
                n.caminho_relativo(tipo, formato)?,
                formato.extensao()
            ],
        )?;
        Ok(())
    })
    .unwrap();
}

// ---------------------------------------------------------------- preparação de pastas

#[test]
fn prepara_a_pasta_do_inscrito_dentro_da_raiz() {
    let (_tmp, bd) = bd_nova();
    let n = numero("CAP0001/2026/00001");
    let p = caminhos::preparar_pasta_inscrito(&bd, &n).unwrap();
    assert!(p.criada_agora);
    assert_eq!(
        p.caminho,
        bd.raiz().join("documentos").join("CAP0001_2026_00001")
    );
    assert!(plataforma::e_pasta_real(&p.caminho).unwrap());

    // Segunda chamada: reutiliza sem alterar nada e diz que não a criou.
    fs::write(p.caminho.join("existente.txt"), b"x").unwrap();
    let p2 = caminhos::preparar_pasta_inscrito(&bd, &n).unwrap();
    assert!(!p2.criada_agora);
    assert_eq!(p2.caminho, p.caminho);
    assert_eq!(conteudo(&p.caminho), ["existente.txt"]);
}

#[cfg(unix)]
#[test]
fn pastas_privadas_em_unix() {
    use std::os::unix::fs::PermissionsExt;
    let (_tmp, bd) = bd_nova();
    let p = caminhos::preparar_pasta_inscrito(&bd, &numero("CAP0001/2026/00001")).unwrap();
    for pasta in [caminhos::pasta_documentos(&bd), p.caminho] {
        let modo = fs::metadata(&pasta).unwrap().permissions().mode() & 0o777;
        assert_eq!(modo, 0o700, "{pasta:?}");
    }
}

#[test]
fn ficheiro_no_lugar_de_uma_pasta_e_recusado_e_preservado() {
    let (_tmp, bd) = bd_nova();
    let n = numero("CAP0001/2026/00001");

    // `documentos` é um ficheiro.
    let docs = caminhos::pasta_documentos(&bd);
    fs::write(&docs, b"conteudo original").unwrap();
    assert_eq!(
        codigo(caminhos::preparar_pasta_inscrito(&bd, &n)),
        "DOC_CAMINHO_INVALIDO"
    );
    assert_eq!(fs::read(&docs).unwrap(), b"conteudo original");
    fs::remove_file(&docs).unwrap();

    // A pasta do inscrito é um ficheiro.
    fs::create_dir(&docs).unwrap();
    let alvo = docs.join("CAP0001_2026_00001");
    fs::write(&alvo, b"outro").unwrap();
    assert_eq!(
        codigo(caminhos::preparar_pasta_inscrito(&bd, &n)),
        "DOC_CAMINHO_INVALIDO"
    );
    assert_eq!(fs::read(&alvo).unwrap(), b"outro");
}

#[cfg(unix)]
#[test]
fn symlinks_sao_recusados_e_o_destino_fica_intacto() {
    use std::os::unix::fs::symlink;
    let (_tmp, bd) = bd_nova();
    let fora = TempDir::new().unwrap();
    let n = numero("CAP0001/2026/00001");
    let docs = caminhos::pasta_documentos(&bd);

    // `documentos` -> pasta fora da raiz.
    symlink(fora.path(), &docs).unwrap();
    assert_eq!(
        codigo(caminhos::preparar_pasta_inscrito(&bd, &n)),
        "DOC_CAMINHO_INVALIDO"
    );
    assert!(conteudo(fora.path()).is_empty(), "nada criado fora da raiz");
    fs::remove_file(&docs).unwrap();

    // `documentos` -> symlink pendente.
    symlink(fora.path().join("nao-existe"), &docs).unwrap();
    assert_eq!(
        codigo(caminhos::preparar_pasta_inscrito(&bd, &n)),
        "DOC_CAMINHO_INVALIDO"
    );
    assert!(!fora.path().join("nao-existe").exists());
    fs::remove_file(&docs).unwrap();

    // Pasta do inscrito -> pasta fora da raiz.
    fs::create_dir(&docs).unwrap();
    symlink(fora.path(), docs.join("CAP0001_2026_00001")).unwrap();
    assert_eq!(
        codigo(caminhos::preparar_pasta_inscrito(&bd, &n)),
        "DOC_CAMINHO_INVALIDO"
    );
    assert!(conteudo(fora.path()).is_empty());
}

#[cfg(unix)]
#[test]
fn raiz_aberta_por_um_symlink_fica_canonica_e_contida() {
    use std::os::unix::fs::symlink;
    let real = TempDir::new().unwrap();
    let ligacoes = TempDir::new().unwrap();
    let atalho = ligacoes.path().join("atalho");
    symlink(real.path(), &atalho).unwrap();
    let bd = BaseDados::abrir(&atalho).unwrap();
    assert_eq!(bd.raiz(), fs::canonicalize(real.path()).unwrap());
    let p = caminhos::preparar_pasta_inscrito(&bd, &numero("CAP0001/2026/00001")).unwrap();
    assert!(p
        .caminho
        .starts_with(fs::canonicalize(real.path()).unwrap()));
}

// ---------------------------------------------------------------- plataforma

#[test]
fn criar_pasta_nao_e_recursiva_e_nao_reutiliza() {
    let tmp = TempDir::new().unwrap();
    let em_falta = tmp.path().join("a").join("b");
    assert_eq!(
        plataforma::criar_pasta(&em_falta).unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    let p = tmp.path().join("a");
    plataforma::criar_pasta(&p).unwrap();
    assert_eq!(
        plataforma::criar_pasta(&p).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
}

#[test]
fn criar_temporario_nunca_reutiliza_um_ficheiro() {
    let tmp = TempDir::new().unwrap();
    let p = tmp.path().join(".tmp_x");
    fs::write(&p, b"original").unwrap();
    assert_eq!(
        plataforma::criar_temporario(&p).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&p).unwrap(), b"original");
}

#[cfg(unix)]
#[test]
fn criar_temporario_nao_segue_symlinks_e_e_privado() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let tmp = TempDir::new().unwrap();
    let alvo = tmp.path().join("alvo");
    let ligacao = tmp.path().join(".tmp_ligacao");
    symlink(&alvo, &ligacao).unwrap(); // symlink pendente
    assert_eq!(
        plataforma::criar_temporario(&ligacao).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert!(!alvo.exists(), "o destino do symlink não pode ser criado");

    let novo = tmp.path().join(".tmp_novo");
    plataforma::criar_temporario(&novo).unwrap();
    let modo = fs::metadata(&novo).unwrap().permissions().mode() & 0o777;
    assert_eq!(modo, 0o600);
}

#[test]
fn e_pasta_real_distingue_pastas_de_ficheiros() {
    let tmp = TempDir::new().unwrap();
    assert!(plataforma::e_pasta_real(tmp.path()).unwrap());
    let f = tmp.path().join("f");
    fs::write(&f, b"").unwrap();
    assert!(!plataforma::e_pasta_real(&f).unwrap());
    assert!(plataforma::e_pasta_real(&tmp.path().join("nao-existe")).is_err());
}

#[cfg(unix)]
#[test]
fn e_pasta_real_recusa_symlink_para_pasta() {
    let tmp = TempDir::new().unwrap();
    let l = tmp.path().join("l");
    std::os::unix::fs::symlink(tmp.path(), &l).unwrap();
    assert!(!plataforma::e_pasta_real(&l).unwrap());
}

#[test]
fn identidade_igual_para_hard_link_e_diferente_entre_ficheiros() {
    let tmp = TempDir::new().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    let c = tmp.path().join("c");
    let fa = plataforma::criar_temporario(&a).unwrap();
    fs::hard_link(&a, &b).unwrap();
    fs::write(&c, b"").unwrap();
    let id_a = plataforma::identidade(&fa).unwrap();
    let id_b = plataforma::identidade(&fs::File::open(&b).unwrap()).unwrap();
    let id_c = plataforma::identidade(&fs::File::open(&c).unwrap()).unwrap();
    assert_eq!(id_a, id_b);
    assert_ne!(id_a, id_c);
}

#[test]
fn hard_link_nunca_sobrescreve_o_destino() {
    let tmp = TempDir::new().unwrap();
    let origem = tmp.path().join("origem");
    let destino = tmp.path().join("destino");
    fs::write(&origem, b"novo").unwrap();
    fs::write(&destino, b"preexistente").unwrap();
    assert_eq!(
        fs::hard_link(&origem, &destino).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&destino).unwrap(), b"preexistente");
}

#[cfg(unix)]
#[test]
fn hard_link_nao_sobrescreve_nem_segue_symlinks_no_destino() {
    use std::os::unix::fs::symlink;
    let tmp = TempDir::new().unwrap();
    let origem = tmp.path().join("origem");
    fs::write(&origem, b"novo").unwrap();
    let alvo = tmp.path().join("alvo");
    fs::write(&alvo, b"alvo original").unwrap();
    let ligacao = tmp.path().join("ligacao");
    symlink(&alvo, &ligacao).unwrap();
    let pendente = tmp.path().join("pendente");
    symlink(tmp.path().join("nada"), &pendente).unwrap();
    for destino in [&ligacao, &pendente] {
        assert_eq!(
            fs::hard_link(&origem, destino).unwrap_err().kind(),
            std::io::ErrorKind::AlreadyExists
        );
    }
    assert_eq!(fs::read(&alvo).unwrap(), b"alvo original");
    assert!(!tmp.path().join("nada").exists());
}

/// Regista (sem falhar) o sistema de ficheiros onde os testes correm, para o relatório.
#[cfg(target_os = "macos")]
#[test]
fn regista_o_sistema_de_ficheiros_dos_testes() {
    let tmp = TempDir::new().unwrap();
    // `diskutil` só aceita pontos de montagem: obtê-lo primeiro com `df -P`.
    let df = std::process::Command::new("/bin/df")
        .arg("-P")
        .arg(tmp.path())
        .output()
        .unwrap();
    let df = String::from_utf8_lossy(&df.stdout);
    let montagem = df.lines().last().and_then(|l| l.split_whitespace().last());
    let saida = montagem.map(|m| {
        std::process::Command::new("/usr/sbin/diskutil")
            .args(["info", m])
            .output()
    });
    if let Some(Ok(s)) = saida {
        let texto = String::from_utf8_lossy(&s.stdout);
        if let Some(l) = texto
            .lines()
            .find(|l| l.contains("File System Personality"))
        {
            eprintln!("[SICUMA] sistema de ficheiros dos testes: {}", l.trim());
        }
    }
}

// ---------------------------------------------------------------- só Windows (não corridos em macOS)

#[cfg(windows)]
fn criar_junction(ligacao: &Path, alvo: &Path) {
    let estado = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(ligacao)
        .arg(alvo)
        .output()
        .unwrap();
    assert!(estado.status.success(), "mklink /J falhou: {estado:?}");
}

#[cfg(windows)]
#[test]
fn windows_junctions_sao_recusadas_e_o_destino_fica_intacto() {
    let (_tmp, bd) = bd_nova();
    let fora = TempDir::new().unwrap();
    let n = numero("CAP0001/2026/00001");
    let docs = caminhos::pasta_documentos(&bd);

    criar_junction(&docs, fora.path());
    assert!(!plataforma::e_pasta_real(&docs).unwrap());
    assert_eq!(
        codigo(caminhos::preparar_pasta_inscrito(&bd, &n)),
        "DOC_CAMINHO_INVALIDO"
    );
    assert!(conteudo(fora.path()).is_empty());
    fs::remove_dir(&docs).unwrap(); // remove a junction, não o destino

    fs::create_dir(&docs).unwrap();
    criar_junction(&docs.join("CAP0001_2026_00001"), fora.path());
    assert_eq!(
        codigo(caminhos::preparar_pasta_inscrito(&bd, &n)),
        "DOC_CAMINHO_INVALIDO"
    );
    assert!(conteudo(fora.path()).is_empty());
}

#[cfg(windows)]
#[test]
fn windows_raiz_canonica_usa_o_prefixo_verbatim_e_a_contencao_funciona() {
    let (_tmp, bd) = bd_nova();
    assert!(bd.raiz().to_string_lossy().starts_with(r"\\?\"));
    let p = caminhos::preparar_pasta_inscrito(&bd, &numero("CAP0001/2026/00001")).unwrap();
    assert!(p.caminho.starts_with(bd.raiz()));
}

// ================================================================ F2: validadores de imagens

mod imagens_f2 {
    use super::super::imagens::{self, crc32, detectar_formato, validar_fotografia};
    use super::super::{Formato, TipoDocumento, LIMITE_FOTOGRAFIA};
    use crate::errors::ErroBd;
    use std::path::PathBuf;

    fn codigo<T: std::fmt::Debug>(r: Result<T, ErroBd>) -> &'static str {
        r.map(|_| "OK").unwrap_or_else(|e| e.codigo())
    }

    /// Corpus legítimo: imagens sem dados pessoais, confirmadas por um descodificador
    /// independente (ImageIO do macOS) quando foram geradas.
    fn corpus() -> Vec<(String, Vec<u8>)> {
        let pasta = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/imagens");
        let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(&pasta)
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                let nome = p.file_name().unwrap().to_string_lossy().into_owned();
                (nome, std::fs::read(&p).unwrap())
            })
            .collect();
        v.sort();
        assert!(v.len() >= 11, "corpus de imagens incompleto");
        v
    }

    fn do_corpus(nome: &str) -> Vec<u8> {
        corpus().into_iter().find(|(n, _)| n == nome).unwrap().1
    }

    // ------------------------------------------------ construtores sintéticos

    fn chunk_png(tipo: &[u8; 4], dados: &[u8]) -> Vec<u8> {
        let mut c = (dados.len() as u32).to_be_bytes().to_vec();
        c.extend_from_slice(tipo);
        c.extend_from_slice(dados);
        c.extend_from_slice(&crc32(&c[4..]).to_be_bytes());
        c
    }

    fn ihdr(largura: u32, altura: u32, profundidade: u8, tipo_cor: u8) -> Vec<u8> {
        let mut d = largura.to_be_bytes().to_vec();
        d.extend_from_slice(&altura.to_be_bytes());
        d.extend_from_slice(&[profundidade, tipo_cor, 0, 0, 0]);
        chunk_png(b"IHDR", &d)
    }

    fn png_de(chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        for c in chunks {
            b.extend_from_slice(c);
        }
        b
    }

    fn png_minimo() -> Vec<u8> {
        png_de(&[
            ihdr(1, 1, 8, 0),
            chunk_png(b"IDAT", b"dados"),
            chunk_png(b"IEND", b""),
        ])
    }

    fn segmento(marcador: u8, dados: &[u8]) -> Vec<u8> {
        let mut s = vec![0xFF, marcador];
        s.extend_from_slice(&((dados.len() + 2) as u16).to_be_bytes());
        s.extend_from_slice(dados);
        s
    }

    const DQT: [u8; 65] = [0; 65];
    const SOF0: [u8; 9] = [8, 0, 1, 0, 1, 1, 1, 0x11, 0];
    const SOS: [u8; 6] = [1, 1, 0, 0, 63, 0];
    /// Dados de entropia com um byte escapado (FF 00) e um RST (FF D0).
    const ENTROPIA: [u8; 7] = [0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD0, 0x56];

    fn jpeg_de(partes: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0xFF, 0xD8];
        for p in partes {
            b.extend_from_slice(p);
        }
        b
    }

    fn jpeg_minimo() -> Vec<u8> {
        jpeg_de(&[
            segmento(0xDB, &DQT),
            segmento(0xC0, &SOF0),
            segmento(0xC4, &[0; 17]),
            segmento(0xDA, &SOS),
            ENTROPIA.to_vec(),
            vec![0xFF, 0xD9],
        ])
    }

    // ------------------------------------------------ CRC32 e detecção

    #[test]
    fn crc32_vector_padrao() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn detecta_o_formato_pelo_conteudo() {
        for (nome, b) in corpus() {
            let esperado = match nome.rsplit('.').next().unwrap() {
                "jpg" => Formato::Jpg,
                "png" => Formato::Png,
                "webp" => Formato::Webp,
                outro => panic!("extensão inesperada no corpus: {outro}"),
            };
            assert_eq!(detectar_formato(&b), Some(esperado), "{nome}");
        }
        assert_eq!(detectar_formato(b"%PDF-1.7\n"), Some(Formato::Pdf));
        assert_eq!(detectar_formato(b"GIF89a"), None);
        assert_eq!(detectar_formato(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(detectar_formato(b""), None);
    }

    // ------------------------------------------------ corpus legítimo (falsos positivos)

    #[test]
    fn corpus_legitimo_e_todo_aceite_com_o_formato_real() {
        for (nome, b) in corpus() {
            let formato = validar_fotografia(&b).unwrap_or_else(|e| panic!("{nome}: {e}"));
            assert!(
                nome.ends_with(&format!(".{}", formato.extensao())),
                "{nome}"
            );
        }
        assert!(imagens::jpeg(&jpeg_minimo()).is_ok());
        assert!(imagens::png(&png_minimo()).is_ok());
    }

    #[test]
    fn todas_as_truncagens_do_corpus_sao_recusadas() {
        for (nome, b) in corpus() {
            for n in 0..b.len() {
                assert!(
                    validar_fotografia(&b[..n]).is_err(),
                    "{nome} truncado em {n} bytes foi aceite"
                );
            }
        }
    }

    #[test]
    fn mutacoes_aleatorias_nunca_entram_em_panico() {
        // Gerador determinístico (LCG): o resultado é reprodutível.
        let mut estado: u64 = 0x5EED_1234;
        let mut proximo = move || {
            estado = estado
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (estado >> 33) as usize
        };
        for (_, original) in corpus() {
            for _ in 0..300 {
                let mut b = original.clone();
                for _ in 0..1 + proximo() % 4 {
                    let i = proximo() % b.len();
                    b[i] = proximo() as u8;
                }
                let _ = validar_fotografia(&b); // só não pode entrar em pânico
            }
        }
    }

    // ------------------------------------------------ tamanho e formato

    #[test]
    fn limites_de_tamanho_exactos() {
        assert_eq!(codigo(validar_fotografia(b"")), "DOC_VAZIO");
        // PNG válido com exactamente 3 MiB (enchimento num chunk auxiliar).
        let base = png_minimo().len() + 12; // + cabeçalho e CRC do chunk de enchimento
        let enchimento = vec![b'x'; LIMITE_FOTOGRAFIA as usize - base];
        let mut chunks = vec![ihdr(1, 1, 8, 0), chunk_png(b"tEXt", &enchimento)];
        chunks.push(chunk_png(b"IDAT", b"dados"));
        chunks.push(chunk_png(b"IEND", b""));
        let exacto = png_de(&chunks);
        assert_eq!(exacto.len() as u64, LIMITE_FOTOGRAFIA);
        assert_eq!(validar_fotografia(&exacto).unwrap(), Formato::Png);
        let mut demais = exacto;
        demais.push(0);
        assert_eq!(codigo(validar_fotografia(&demais)), "DOC_DEMASIADO_GRANDE");
        assert_eq!(
            codigo(imagens::verificar_tamanho(TipoDocumento::Bi, 4_194_305)),
            "DOC_DEMASIADO_GRANDE"
        );
        assert!(imagens::verificar_tamanho(TipoDocumento::Bi, 4_194_304).is_ok());
    }

    #[test]
    fn formatos_trocados_e_assinaturas_falsas() {
        assert_eq!(
            codigo(validar_fotografia(b"%PDF-1.4\n%%EOF")),
            "DOC_FORMATO_INCOMPATIVEL"
        );
        assert_eq!(
            codigo(validar_fotografia(b"GIF89a....")),
            "DOC_FORMATO_DESCONHECIDO"
        );
        // Assinatura JPEG seguida de um PNG; assinatura PNG seguida de lixo; RIFF/WEBP vazio.
        let mut falso_jpeg = vec![0xFF, 0xD8, 0xFF];
        falso_jpeg.extend_from_slice(&png_minimo());
        let mut falso_png = png_minimo()[..8].to_vec();
        falso_png.extend_from_slice(b"isto nao e um png");
        for b in [falso_jpeg, falso_png, b"RIFF\x04\0\0\0WEBP".to_vec()] {
            assert_eq!(codigo(validar_fotografia(&b)), "DOC_IMAGEM_INVALIDA");
        }
    }

    // ------------------------------------------------ PNG

    #[test]
    fn png_crc_incorrecto() {
        let mut b = do_corpus("rgb8.png");
        let i = b.len() - 20; // dentro do IDAT
        b[i] ^= 0x01;
        assert_eq!(imagens::png(&b), Err("CRC de chunk PNG incorrecto"));
    }

    #[test]
    fn png_estruturas_invalidas() {
        let idat = chunk_png(b"IDAT", b"dados");
        let iend = chunk_png(b"IEND", b"");
        let casos: Vec<(Vec<Vec<u8>>, &str)> = vec![
            (
                vec![idat.clone(), iend.clone()],
                "IHDR não é o primeiro chunk",
            ),
            (
                vec![
                    ihdr(1, 1, 8, 0),
                    ihdr(1, 1, 8, 0),
                    idat.clone(),
                    iend.clone(),
                ],
                "IHDR repetido",
            ),
            (
                vec![ihdr(0, 1, 8, 0), idat.clone(), iend.clone()],
                "IHDR: dimensões inválidas",
            ),
            (
                vec![ihdr(1, 1, 3, 2), idat.clone(), iend.clone()],
                "IHDR: profundidade, tipo de cor ou métodos inválidos",
            ),
            (
                vec![
                    ihdr(1, 1, 8, 0),
                    chunk_png(b"PLTE", &[0; 3]),
                    idat.clone(),
                    iend.clone(),
                ],
                "PLTE fora do lugar ou não permitido",
            ),
            (
                vec![ihdr(1, 1, 8, 3), idat.clone(), iend.clone()],
                "imagem com paleta sem PLTE",
            ),
            (
                vec![
                    ihdr(1, 1, 8, 3),
                    chunk_png(b"PLTE", &[0; 4]),
                    idat.clone(),
                    iend.clone(),
                ],
                "PLTE com tamanho inválido",
            ),
            (
                vec![
                    ihdr(1, 1, 8, 0),
                    idat.clone(),
                    chunk_png(b"tEXt", b"a\0b"),
                    idat.clone(),
                    iend.clone(),
                ],
                "IDAT não consecutivos",
            ),
            (
                vec![ihdr(1, 1, 8, 0), iend.clone()],
                "IEND inválido ou sem IDAT",
            ),
            (
                vec![
                    ihdr(1, 1, 8, 0),
                    chunk_png(b"ABCD", b""),
                    idat.clone(),
                    iend.clone(),
                ],
                "chunk crítico PNG desconhecido",
            ),
            (
                vec![
                    ihdr(1, 1, 8, 0),
                    chunk_png(b"ab1d", b""),
                    idat.clone(),
                    iend.clone(),
                ],
                "tipo de chunk PNG inválido",
            ),
        ];
        for (chunks, motivo) in casos {
            assert_eq!(imagens::png(&png_de(&chunks)), Err(motivo));
        }
    }

    /// Indexada: PLTE com no máximo 2^profundidade entradas (1→2, 2→4, 4→16, 8→256).
    #[test]
    fn png_paleta_limitada_pela_profundidade() {
        let com_paleta = |profundidade: u8, entradas: usize| {
            png_de(&[
                ihdr(1, 1, profundidade, 3),
                chunk_png(b"PLTE", &vec![7; 3 * entradas]),
                chunk_png(b"IDAT", b"dados"),
                chunk_png(b"IEND", b""),
            ])
        };
        for (profundidade, maximo) in [(1u8, 2usize), (2, 4), (4, 16), (8, 256)] {
            for entradas in [1, maximo] {
                assert!(
                    imagens::png(&com_paleta(profundidade, entradas)).is_ok(),
                    "{profundidade} bits, {entradas} entradas"
                );
            }
            if maximo < 256 {
                assert_eq!(
                    imagens::png(&com_paleta(profundidade, maximo + 1)),
                    Err("PLTE com mais entradas do que a profundidade permite"),
                    "{profundidade} bits, {} entradas",
                    maximo + 1
                );
            }
        }
        // 8 bits: 257 entradas excede o limite absoluto de 256 (768 bytes) da PLTE.
        assert_eq!(
            imagens::png(&com_paleta(8, 257)),
            Err("PLTE com tamanho inválido")
        );
        // Em imagens truecolor a PLTE é só sugestão: não depende da profundidade.
        let rgb = png_de(&[
            ihdr(1, 1, 8, 2),
            chunk_png(b"PLTE", &[7; 3 * 256]),
            chunk_png(b"IDAT", b"dados"),
            chunk_png(b"IEND", b""),
        ]);
        assert!(imagens::png(&rgb).is_ok());
    }

    #[test]
    fn png_dados_apos_iend() {
        let mut b = png_minimo();
        b.extend_from_slice(b"PK\x03\x04 anexo");
        assert_eq!(imagens::png(&b), Err("dados após o fim da imagem"));
        let mut zeros = png_minimo();
        zeros.extend_from_slice(&[0; 16]);
        assert!(
            imagens::png(&zeros).is_ok(),
            "enchimento com zeros é aceite"
        );
    }

    // ------------------------------------------------ JPEG

    #[test]
    fn jpeg_estruturas_invalidas() {
        let dqt = segmento(0xDB, &DQT);
        let sof = segmento(0xC0, &SOF0);
        let sos = segmento(0xDA, &SOS);
        let ent = ENTROPIA.to_vec();
        let eoi = vec![0xFF, 0xD9];
        let mut sof12 = SOF0;
        sof12[0] = 12;
        let mut sof_zero = SOF0;
        sof_zero[1..3].copy_from_slice(&[0, 0]);
        let mut sof_comp = SOF0;
        sof_comp[5] = 2;
        let casos: Vec<(Vec<Vec<u8>>, &str)> = vec![
            (
                vec![dqt.clone(), eoi.clone()],
                "EOI antes dos dados da imagem",
            ),
            (
                vec![dqt.clone(), sos.clone(), ent.clone(), eoi.clone()],
                "SOS antes de SOF ou DQT",
            ),
            (
                vec![sof.clone(), sos.clone(), ent.clone(), eoi.clone()],
                "SOS antes de SOF ou DQT",
            ),
            (
                vec![
                    dqt.clone(),
                    segmento(0xC3, &SOF0),
                    sos.clone(),
                    ent.clone(),
                    eoi.clone(),
                ],
                "variante JPEG não suportada (sem perdas, hierárquica ou aritmética)",
            ),
            (
                vec![
                    dqt.clone(),
                    segmento(0xC9, &SOF0),
                    sos.clone(),
                    ent.clone(),
                    eoi.clone(),
                ],
                "variante JPEG não suportada (sem perdas, hierárquica ou aritmética)",
            ),
            (
                vec![
                    dqt.clone(),
                    segmento(0xC0, &sof12),
                    sos.clone(),
                    ent.clone(),
                    eoi.clone(),
                ],
                "SOF: precisão diferente de 8 bits",
            ),
            (
                vec![
                    dqt.clone(),
                    segmento(0xC0, &sof_zero),
                    sos.clone(),
                    ent.clone(),
                    eoi.clone(),
                ],
                "SOF: dimensões nulas",
            ),
            (
                vec![
                    dqt.clone(),
                    segmento(0xC0, &sof_comp),
                    sos.clone(),
                    ent.clone(),
                    eoi.clone(),
                ],
                "SOF: componentes incoerentes",
            ),
            (
                vec![
                    dqt.clone(),
                    sof.clone(),
                    sof.clone(),
                    sos.clone(),
                    ent.clone(),
                    eoi.clone(),
                ],
                "SOF repetido",
            ),
            (
                vec![
                    dqt.clone(),
                    segmento(0xDB, &[0x20; 65]),
                    sof.clone(),
                    sos.clone(),
                    ent.clone(),
                    eoi.clone(),
                ],
                "DQT: precisão inválida",
            ),
            (
                vec![
                    dqt.clone(),
                    sof.clone(),
                    segmento(0xDA, &[2, 1, 0]),
                    ent.clone(),
                    eoi.clone(),
                ],
                "SOS incoerente",
            ),
            (
                vec![dqt.clone(), sof.clone(), sos.clone(), ent.clone()],
                "dados da imagem JPEG truncados",
            ),
            (
                vec![vec![0xFF, 0xD0], eoi.clone()],
                "RST fora dos dados da imagem",
            ),
            (vec![vec![0xFF, 0xD8], eoi.clone()], "SOI repetido"),
            (
                vec![vec![0xFF, 0xE0, 0x00, 0x01]],
                "comprimento de segmento JPEG",
            ),
            (
                vec![vec![0xFF, 0xE0, 0x10, 0x00, 1, 2]],
                "segmento JPEG truncado",
            ),
            (vec![vec![0x00]], "marcador JPEG esperado"),
        ];
        for (partes, motivo) in casos {
            assert_eq!(imagens::jpeg(&jpeg_de(&partes)), Err(motivo), "{motivo}");
        }
    }

    #[test]
    fn jpeg_progressivo_com_varios_scans_e_aceite() {
        let b = jpeg_de(&[
            segmento(0xDB, &DQT),
            segmento(0xC2, &SOF0),
            segmento(0xDA, &SOS),
            ENTROPIA.to_vec(),
            segmento(0xC4, &[0; 17]), // nova tabela entre scans
            segmento(0xDA, &SOS),
            ENTROPIA.to_vec(),
            vec![0xFF, 0xFF, 0xD9], // marcador com enchimento 0xFF
        ]);
        assert!(imagens::jpeg(&b).is_ok());
    }

    #[test]
    fn jpeg_dados_apos_eoi() {
        let mut b = do_corpus("rgb8.jpg");
        b.extend_from_slice(b"PK\x03\x04 anexo");
        assert_eq!(imagens::jpeg(&b), Err("dados após o fim da imagem"));
        let mut zeros = do_corpus("rgb8.jpg");
        zeros.extend_from_slice(&[0; 8]);
        assert!(imagens::jpeg(&zeros).is_ok());
    }

    // ------------------------------------------------ WebP

    fn webp_de(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut corpo = b"WEBP".to_vec();
        for (fourcc, dados) in chunks {
            corpo.extend_from_slice(*fourcc);
            corpo.extend_from_slice(&(dados.len() as u32).to_le_bytes());
            corpo.extend_from_slice(dados);
            if dados.len() % 2 == 1 {
                corpo.push(0);
            }
        }
        let mut b = b"RIFF".to_vec();
        b.extend_from_slice(&(corpo.len() as u32).to_le_bytes());
        b.extend_from_slice(&corpo);
        b
    }

    /// Dados do chunk VP8 da amostra `com_perdas.webp` (1×1).
    fn vp8_1x1() -> Vec<u8> {
        do_corpus("com_perdas.webp")[20..42].to_vec()
    }

    fn vp8x(flags: u8, largura: u32, altura: u32) -> Vec<u8> {
        let mut d = vec![flags, 0, 0, 0];
        d.extend_from_slice(&(largura - 1).to_le_bytes()[..3]);
        d.extend_from_slice(&(altura - 1).to_le_bytes()[..3]);
        d
    }

    #[test]
    fn webp_estruturas_validas_sinteticas() {
        assert!(imagens::webp(&webp_de(&[(b"VP8 ", vp8_1x1())])).is_ok());
        assert!(imagens::webp(&webp_de(&[
            (b"VP8X", vp8x(0x08, 1, 1)),
            (b"VP8 ", vp8_1x1()),
            (b"EXIF", b"MM\0*".to_vec()),
        ]))
        .is_ok());
    }

    #[test]
    fn webp_estruturas_invalidas() {
        let mut nao_chave = vp8_1x1();
        nao_chave[0] |= 1;
        let mut codigo_inicio = vp8_1x1();
        codigo_inicio[3] = 0;
        let mut l_versao = do_corpus("sem_perdas.webp")[20..33].to_vec();
        l_versao[4] |= 0x20;
        let casos: Vec<(Vec<u8>, &str)> = vec![
            (
                webp_de(&[(b"VP8 ", nao_chave)]),
                "VP8: cabeçalho de frame inválido",
            ),
            (
                webp_de(&[(b"VP8 ", codigo_inicio)]),
                "VP8: código de início",
            ),
            (
                webp_de(&[(b"VP8L", vec![0x2E, 0, 0, 0, 0])]),
                "VP8L: assinatura",
            ),
            (webp_de(&[(b"VP8L", l_versao)]), "VP8L: versão"),
            (
                webp_de(&[(b"VP8 ", vp8_1x1()), (b"EXIF", b"x".to_vec())]),
                "chunks a mais num WebP simples",
            ),
            (
                webp_de(&[(b"VP8X", vp8x(0x02, 1, 1)), (b"VP8 ", vp8_1x1())]),
                "WebP animado não é aceite como fotografia",
            ),
            (
                webp_de(&[(b"VP8X", vp8x(0x01, 1, 1)), (b"VP8 ", vp8_1x1())]),
                "VP8X: bits reservados activos",
            ),
            (
                webp_de(&[(b"VP8X", vp8x(0, 2, 1)), (b"VP8 ", vp8_1x1())]),
                "dimensões da imagem diferentes da tela VP8X",
            ),
            (
                webp_de(&[
                    (b"VP8X", vp8x(0, 1, 1)),
                    (b"VP8 ", vp8_1x1()),
                    (b"VP8 ", vp8_1x1()),
                ]),
                "mais do que uma imagem no WebP",
            ),
            (
                webp_de(&[
                    (b"VP8X", vp8x(0, 1, 1)),
                    (b"VP8 ", vp8_1x1()),
                    (b"ALPH", vec![0]),
                ]),
                "ALPH depois da imagem",
            ),
            (webp_de(&[(b"VP8X", vp8x(0, 1, 1))]), "WebP sem imagem"),
            (
                webp_de(&[(b"ICCP", vec![0; 4])]),
                "primeiro chunk WebP inválido",
            ),
        ];
        for (b, motivo) in casos {
            assert_eq!(imagens::webp(&b), Err(motivo), "{motivo}");
        }
    }

    #[test]
    fn webp_tamanho_riff_e_enchimento() {
        let mut extra = do_corpus("sem_perdas.webp");
        extra.push(0);
        assert_eq!(
            imagens::webp(&extra),
            Err("tamanho RIFF incoerente com o ficheiro")
        );
        // Chunk de tamanho ímpar sem o byte de enchimento (tamanho RIFF corrigido).
        let mut sem_pad = do_corpus("sem_perdas.webp");
        sem_pad.pop();
        let novo = (sem_pad.len() - 8) as u32;
        sem_pad[4..8].copy_from_slice(&novo.to_le_bytes());
        assert_eq!(
            imagens::webp(&sem_pad),
            Err("enchimento de chunk WebP em falta")
        );
    }
}

// ================================================================ F3: analisador PDF

mod pdf_f3 {
    use super::super::pdf::{
        analisar_com, analisar_pdf, limites, validar_bi, ResultadoPdf, MENSAGEM_ACEITE,
    };
    use crate::errors::ErroBd;
    use std::fmt::Write as _;
    use std::path::PathBuf;

    // ------------------------------------------------ construtor de PDFs de teste

    /// PDF clássico construído objecto a objecto, com tabelas XRef calculadas (e revisões).
    struct Doc {
        b: Vec<u8>,
        pendentes: Vec<(u32, u16, usize)>,
        /// Entradas livres (número, próxima geração) da revisão em curso.
        livres: Vec<(u32, u16)>,
        maior: u32,
        ultima_xref: Option<usize>,
    }

    impl Doc {
        fn new() -> Self {
            Self::versao("1.7")
        }

        fn versao(v: &str) -> Self {
            let mut b = format!("%PDF-{v}\n").into_bytes();
            b.extend_from_slice(b"%\xE2\xE3\xCF\xD3\n");
            Self {
                b,
                pendentes: Vec::new(),
                livres: Vec::new(),
                maior: 0,
                ultima_xref: None,
            }
        }

        fn obj(&mut self, num: u32, corpo: &str) -> &mut Self {
            self.obj_b(num, 0, corpo.as_bytes())
        }

        fn obj_b(&mut self, num: u32, ger: u16, corpo: &[u8]) -> &mut Self {
            let off = self.b.len();
            self.b
                .extend_from_slice(format!("{num} {ger} obj\n").as_bytes());
            self.b.extend_from_slice(corpo);
            self.b.extend_from_slice(b"\nendobj\n");
            self.pendentes.push((num, ger, off));
            self.maior = self.maior.max(num);
            self
        }

        /// Objecto no corpo, mas fora de qualquer XRef (órfão).
        fn orfao(&mut self, num: u32, corpo: &str) -> &mut Self {
            self.b
                .extend_from_slice(format!("{num} 0 obj\n{corpo}\nendobj\n").as_bytes());
            self
        }

        /// Fecha uma revisão: tabela clássica com as entradas dos objectos desta revisão.
        fn xref(&mut self, trailer: &str) -> &mut Self {
            let off = self.b.len();
            let mut t = String::from("xref\n0 1\n0000000000 65535 f \n");
            let mut linhas: Vec<(u32, String)> = self
                .pendentes
                .iter()
                .map(|&(n, g, o)| (n, format!("{o:010} {g:05} n \n")))
                .chain(
                    self.livres
                        .iter()
                        .map(|&(n, g)| (n, format!("0000000000 {g:05} f \n"))),
                )
                .collect();
            linhas.sort_by_key(|l| l.0);
            for (n, l) in linhas {
                write!(t, "{n} 1\n{l}").unwrap();
            }
            let prev = self
                .ultima_xref
                .map(|p| format!(" /Prev {p}"))
                .unwrap_or_default();
            write!(
                t,
                "trailer\n<< /Size {} {trailer}{prev} >>\nstartxref\n{off}\n%%EOF\n",
                self.maior + 1
            )
            .unwrap();
            self.b.extend_from_slice(t.as_bytes());
            self.pendentes.clear();
            self.livres.clear();
            self.ultima_xref = Some(off);
            self
        }

        /// Marca `num` como livre na revisão em curso (próxima geração `ger`).
        fn livre(&mut self, num: u32, ger: u16) -> &mut Self {
            self.livres.push((num, ger));
            self.maior = self.maior.max(num);
            self
        }

        fn bytes(&self) -> Vec<u8> {
            self.b.clone()
        }
    }

    fn stream(dic: &str, dados: &[u8]) -> Vec<u8> {
        let mut v = format!("<< {dic} /Length {} >>\nstream\n", dados.len()).into_bytes();
        v.extend_from_slice(dados);
        v.extend_from_slice(b"\nendstream");
        v
    }

    /// Catálogo (1), páginas (2), página (3) e objectos extra; uma única revisão.
    fn doc_com(cat: &str, pagina: &str, extra: &[(u32, &str)]) -> Doc {
        let mut d = Doc::new();
        d.obj(1, &format!("<< /Type /Catalog /Pages 2 0 R {cat} >>"))
            .obj(2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
            .obj(
                3,
                &format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] {pagina} >>"),
            );
        for &(n, c) in extra {
            d.obj(n, c);
        }
        d
    }

    fn doc(cat: &str, pagina: &str, extra: &[(u32, &str)]) -> Vec<u8> {
        doc_com(cat, pagina, extra).xref("/Root 1 0 R").bytes()
    }

    fn zlib(dados: &[u8]) -> Vec<u8> {
        miniz_oxide::deflate::compress_to_vec_zlib(dados, 6)
    }

    /// Entrada de uma XRef stream: (tipo, campo 2, campo 3).
    type Linha = (u8, u64, u64);

    /// Alteração das linhas da XRef stream antes de a codificar (casos incoerentes).
    type Ajuste = Box<dyn Fn(&mut Vec<Linha>)>;

    /// PDF 1.5 com objectos normais, uma ObjStm (objectos comprimidos) e uma XRef stream.
    struct ComObjStm<'a> {
        normais: Vec<(u32, Vec<u8>)>,
        comprimidos: Vec<(u32, &'a str)>,
        preditor: bool,
        filtro_objstm: &'a str,
        dados_objstm: Option<Vec<u8>>,
        extra_xref: &'a str,
        ajustar: Option<Ajuste>,
        cabecalho_objstm: Option<String>,
    }

    impl<'a> ComObjStm<'a> {
        fn new(comprimidos: &[(u32, &'a str)]) -> Self {
            Self {
                normais: vec![
                    (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
                    (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
                ],
                comprimidos: comprimidos.to_vec(),
                preditor: false,
                filtro_objstm: "/FlateDecode",
                dados_objstm: None,
                extra_xref: "",
                ajustar: None,
                cabecalho_objstm: None,
            }
        }

        fn construir(&self) -> Vec<u8> {
            let mut b = b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec();
            let mut offs = Vec::new();
            for (n, c) in &self.normais {
                offs.push((*n, b.len()));
                b.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
                b.extend_from_slice(c);
                b.extend_from_slice(b"\nendobj\n");
            }
            let maior = self
                .normais
                .iter()
                .map(|x| x.0)
                .chain(self.comprimidos.iter().map(|x| x.0))
                .max()
                .unwrap_or(0);
            let k = maior + 1; // ObjStm
            let x = k + 1; // XRef stream
                           // ObjStm
            let mut corpo = String::new();
            let mut cab = String::new();
            for (n, c) in &self.comprimidos {
                write!(cab, "{n} {} ", corpo.len()).unwrap();
                corpo.push_str(c);
                corpo.push(' ');
            }
            let cab = self.cabecalho_objstm.clone().unwrap_or(cab);
            let first = cab.len();
            let bruto = format!("{cab}{corpo}");
            let comprimido = self
                .dados_objstm
                .clone()
                .unwrap_or_else(|| zlib(bruto.as_bytes()));
            let off_k = b.len();
            b.extend_from_slice(format!("{k} 0 obj\n").as_bytes());
            b.extend_from_slice(&stream(
                &format!(
                    "/Type /ObjStm /N {} /First {first} /Filter {}",
                    self.comprimidos.len(),
                    self.filtro_objstm
                ),
                &comprimido,
            ));
            b.extend_from_slice(b"\nendobj\n");
            // XRef stream
            let off_x = b.len();
            let mut linhas: Vec<Linha> = vec![(0, 0, 0); x as usize + 1];
            linhas[0] = (0, 0, 65535);
            for &(n, o) in &offs {
                linhas[n as usize] = (1, o as u64, 0);
            }
            for (i, (n, _)) in self.comprimidos.iter().enumerate() {
                linhas[*n as usize] = (2, k as u64, i as u64);
            }
            linhas[k as usize] = (1, off_k as u64, 0);
            linhas[x as usize] = (1, off_x as u64, 0);
            if let Some(f) = &self.ajustar {
                f(&mut linhas);
            }
            let size = linhas.len();
            let mut dados = Vec::new();
            let mut anterior = [0u8; 7];
            for &(t, f2, f3) in &linhas {
                let mut l = [0u8; 7];
                l[0] = t;
                l[1..5].copy_from_slice(&(f2 as u32).to_be_bytes());
                l[5..7].copy_from_slice(&(f3 as u16).to_be_bytes());
                if self.preditor {
                    dados.push(2); // filtro PNG "Up"
                    for i in 0..7 {
                        dados.push(l[i].wrapping_sub(anterior[i]));
                    }
                    anterior = l;
                } else {
                    dados.extend_from_slice(&l);
                }
            }
            let parms = if self.preditor {
                " /DecodeParms << /Predictor 12 /Columns 7 >>"
            } else {
                ""
            };
            b.extend_from_slice(format!("{x} 0 obj\n").as_bytes());
            b.extend_from_slice(&stream(
                &format!(
                    "/Type /XRef /Size {size} /W [1 4 2] /Root 1 0 R /Filter /FlateDecode{parms} {}",
                    self.extra_xref
                ),
                &zlib(&dados),
            ));
            b.extend_from_slice(format!("\nendobj\nstartxref\n{off_x}\n%%EOF\n").as_bytes());
            b
        }
    }

    fn com_objstm(comprimidos: &[(u32, &str)]) -> Vec<u8> {
        let mut c = ComObjStm::new(comprimidos);
        if !comprimidos.iter().any(|x| x.0 == 3) {
            c.normais.push((
                3,
                b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>".to_vec(),
            ));
        }
        c.construir()
    }

    // ------------------------------------------------ verificação

    #[derive(Debug)]
    enum Esperado {
        Aceite,
        Activo(&'static str),
        Nv(&'static str),
        Encriptado,
    }
    use Esperado::*;

    fn confirmar(nome: &str, b: &[u8], esperado: Esperado) {
        let r = analisar_pdf(b);
        let ok = match (&esperado, r) {
            (Aceite, ResultadoPdf::SemConteudoActivoDetectado) => true,
            (Activo(m), ResultadoPdf::ConteudoActivo(x)) => x.contains(m),
            (Nv(m), ResultadoPdf::NaoVerificavel(x)) => x.contains(m),
            (Encriptado, ResultadoPdf::Encriptado) => true,
            _ => false,
        };
        assert!(ok, "{nome}: esperado {esperado:?}, obtido {r:?}");
    }

    fn corpus() -> Vec<(String, Vec<u8>)> {
        let pasta = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pdf");
        let mut v: Vec<_> = std::fs::read_dir(pasta)
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                (
                    p.file_name().unwrap().to_string_lossy().into_owned(),
                    std::fs::read(&p).unwrap(),
                )
            })
            .collect();
        v.sort();
        assert!(v.len() >= 3, "corpus PDF incompleto");
        v
    }

    fn substituir(b: &[u8], de: &str, para: &str) -> Vec<u8> {
        assert_eq!(
            de.len(),
            para.len(),
            "a substituição tem de manter os offsets"
        );
        let i = b
            .windows(de.len())
            .position(|w| w == de.as_bytes())
            .unwrap_or_else(|| panic!("{de:?} não encontrado"));
        let mut v = b.to_vec();
        v[i..i + de.len()].copy_from_slice(para.as_bytes());
        v
    }

    // ------------------------------------------------ aceitação: corpus e estruturas legítimas

    #[test]
    fn mensagem_de_aceitacao() {
        assert_eq!(
            MENSAGEM_ACEITE,
            "Não foi detectado conteúdo activo abrangido pela análise estrutural implementada."
        );
    }

    #[test]
    fn corpus_legitimo_e_aceite() {
        for (nome, b) in corpus() {
            confirmar(&nome, &b, Aceite);
            assert!(validar_bi(&b).is_ok(), "{nome}");
        }
    }

    #[test]
    fn estruturas_classicas_e_objstm_limpas() {
        confirmar("clássico mínimo", &doc("", "", &[]), Aceite);
        confirmar(
            "PDF 2.0",
            &{
                let mut d = Doc::versao("2.0");
                d.obj(1, "<< /Type /Catalog /Pages 2 0 R >>")
                    .obj(2, "<< /Type /Pages /Kids [] /Count 0 >>")
                    .xref("/Root 1 0 R");
                d.bytes()
            },
            Aceite,
        );
        confirmar(
            "ObjStm sem preditor",
            &com_objstm(&[(3, "<< /Type /Page /Parent 2 0 R >>"), (4, "<< /A 1 >>")]),
            Aceite,
        );
        let mut c = ComObjStm::new(&[(3, "<< /Type /Page /Parent 2 0 R >>")]);
        c.preditor = true;
        confirmar("ObjStm com preditor PNG 12", &c.construir(), Aceite);
    }

    #[test]
    fn coincidencias_de_nomes_sao_aceites() {
        let casos: Vec<(&str, Vec<u8>)> = vec![
            ("StructElem /S /JavaScript", doc("/StructTreeRoot 4 0 R", "", &[(4, "<< /Type /StructElem /S /JavaScript >>")])),
            ("/BS /S /D e link /URI", doc("", "/Annots [4 0 R]", &[(4, "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /BS << /S /D >> /A << /S /URI /URI (http://exemplo) >> >>")])),
            ("/Trans /S /Dissolve", doc("", "/Trans << /S /Dissolve >>", &[])),
            ("/Group /S /Transparency", doc("", "/Group << /S /Transparency /CS /DeviceRGB >>", &[])),
            ("/SMask /S /Luminosity", doc("", "/Resources << /ExtGState << /G1 << /SMask << /S /Luminosity >> >> >> >>", &[])),
            ("/JavaScript em metadados", doc("/Metadados << /JavaScript (x) >>", "", &[])),
            ("/JS fora de acção", doc("", "/Extra << /JS (app.alert(1)) >>", &[])),
            ("/AA não dicionário", doc("", "/AA 5", &[])),
            ("/AA vazio", doc("", "/AA << >>", &[])),
            ("/EmbeddedFiles fora de /Names", doc("/Outro << /EmbeddedFiles 1 0 R >>", "", &[])),
            ("/XFA fora de /AcroForm", doc("/Outro << /XFA 1 0 R >>", "", &[])),
            ("stream /Type /Sound", doc("", "", &[(4, std::str::from_utf8(&stream("/Type /Sound /R 8000", b"abc")).unwrap())])),
            ("/Subtype /3D sem anotação", doc("", "/Extra << /Subtype /3D >>", &[])),
            ("link /GoTo e /Named", doc("", "/Annots [4 0 R 5 0 R]", &[
                (4, "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /GoTo /D [3 0 R /Fit] >> >>"),
                (5, "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /Named /N /NextPage >> >>"),
            ])),
            ("/OpenAction array de destino", doc("/OpenAction [3 0 R /Fit]", "", &[])),
            ("JS numa string", doc("", "/Titulo (/OpenAction << /S /JavaScript /JS \\(x\\) >>)", &[])),
            ("JS num comentário", doc("% /OpenAction << /S /JavaScript >>\n", "", &[])),
            ("JS numa content stream", doc("", "/Contents 4 0 R", &[(4, std::str::from_utf8(&stream("", b"/OpenAction << /S /JavaScript /JS (x) >>")).unwrap())])),
            ("/A para null explícito", doc("", "/Annots [4 0 R]", &[(4, "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A 5 0 R >>"), (5, "null")])),
            ("referência inexistente em posição não relevante", doc("", "/Resources 99 0 R", &[])),
        ];
        for (nome, b) in casos {
            confirmar(nome, &b, Aceite);
        }
    }

    // ------------------------------------------------ conteúdo activo

    #[test]
    fn accoes_proibidas_a1_em_links() {
        for s in [
            "JavaScript",
            "Launch",
            "SubmitForm",
            "ImportData",
            "GoToE",
            "GoToR",
            "Rendition",
            "RichMediaExecute",
            "Movie",
            "Sound",
        ] {
            let annot =
                format!("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /{s} >> >>");
            let b = doc("", "/Annots [4 0 R]", &[(4, &annot)]);
            confirmar(s, &b, Activo(s));
        }
    }

    #[test]
    fn conteudo_activo_contextual_e_recusado() {
        let js = "<< /S /JavaScript /JS (app.alert(1)) >>";
        let goto = "<< /S /GoTo /D [3 0 R /Fit] >>";
        let casos: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "/OpenAction em linha",
                doc(&format!("/OpenAction {js}"), "", &[]),
                "JavaScript",
            ),
            (
                "/OpenAction indirecto",
                doc("/OpenAction 4 0 R", "", &[(4, js)]),
                "JavaScript",
            ),
            (
                "/Next em linha",
                doc(
                    "/OpenAction << /S /GoTo /D [3 0 R /Fit] /Next << /S /JavaScript >> >>",
                    "",
                    &[],
                ),
                "JavaScript",
            ),
            (
                "/Next array",
                doc(
                    &format!("/OpenAction << /S /GoTo /D [3 0 R /Fit] /Next [{goto} 4 0 R] >>"),
                    "",
                    &[(4, js)],
                ),
                "JavaScript",
            ),
            (
                "/Next indirecto",
                doc(
                    "/OpenAction 4 0 R",
                    "",
                    &[(4, "<< /S /GoTo /D [3 0 R /Fit] /Next 5 0 R >>"), (5, js)],
                ),
                "JavaScript",
            ),
            (
                "A2 /JS numa acção",
                doc(
                    "/OpenAction << /S /GoTo /D [3 0 R /Fit] /JS (x) >>",
                    "",
                    &[],
                ),
                "/JS",
            ),
            (
                "A3 /AA em linha benigno",
                doc("", &format!("/AA << /O {goto} >>"), &[]),
                "/AA",
            ),
            (
                "A3 /AA indirecto",
                doc("", "/AA 4 0 R", &[(4, "<< /O 5 0 R >>"), (5, goto)]),
                "/AA",
            ),
            (
                "A4 /Names /JavaScript em linha",
                doc(
                    "/Names << /JavaScript 4 0 R >>",
                    "",
                    &[(4, "<< /Names [] >>")],
                ),
                "/JavaScript",
            ),
            (
                "A4 /Names indirecto",
                doc(
                    "/Names 4 0 R",
                    "",
                    &[(4, "<< /JavaScript 5 0 R >>"), (5, "<< /Names [] >>")],
                ),
                "/JavaScript",
            ),
            (
                "A5 /Names /EmbeddedFiles",
                doc(
                    "/Names << /EmbeddedFiles 4 0 R >>",
                    "",
                    &[(4, "<< /Names [] >>")],
                ),
                "EmbeddedFiles",
            ),
            (
                "A6 /AcroForm /XFA em linha",
                doc("/AcroForm << /Fields [] /XFA 4 0 R >>", "", &[(4, "[]")]),
                "XFA",
            ),
            (
                "A6 /AcroForm indirecto",
                doc(
                    "/AcroForm 4 0 R",
                    "",
                    &[(4, "<< /Fields [] /XFA 5 0 R >>"), (5, "[]")],
                ),
                "XFA",
            ),
            (
                "A7 stream /EmbeddedFile",
                doc(
                    "",
                    "",
                    &[(
                        4,
                        std::str::from_utf8(&stream("/Type /EmbeddedFile", b"MZ")).unwrap(),
                    )],
                ),
                "EmbeddedFile",
            ),
            (
                "A8 Filespec com /EF",
                doc(
                    "",
                    "",
                    &[
                        (4, "<< /Type /Filespec /F (a.txt) /EF << /F 5 0 R >> >>"),
                        (5, "null"),
                    ],
                ),
                "/EF",
            ),
            (
                "A8 /FS indirecto com /EF",
                doc(
                    "",
                    "/Annots [4 0 R]",
                    &[
                        (
                            4,
                            "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /FS 5 0 R >>",
                        ),
                        (5, "<< /F (a) /EF << /F 6 0 R >> >>"),
                        (6, "null"),
                    ],
                ),
                "/EF",
            ),
            (
                "/S indirecto (acção em linha)",
                doc(
                    "",
                    "/Annots [4 0 R]",
                    &[
                        (
                            4,
                            "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S 5 0 R >> >>",
                        ),
                        (5, "/JavaScript"),
                    ],
                ),
                "JavaScript",
            ),
            (
                "/S indirecto (acção indirecta)",
                doc(
                    "/OpenAction 4 0 R",
                    "",
                    &[(4, "<< /S 5 0 R >>"), (5, "/Launch")],
                ),
                "Launch",
            ),
            (
                "nome ofuscado #61",
                doc("/OpenAction << /S /J#61vaScript >>", "", &[]),
                "JavaScript",
            ),
            (
                "/Type /Action sem referências",
                doc("", "", &[(4, "<< /Type /Action /S /Launch /F (x) >>")]),
                "Launch",
            ),
            (
                "ordem das chaves (/S depois de /Next)",
                doc(
                    "/OpenAction << /Next << /JS (x) /S /JavaScript >> /S /GoTo >>",
                    "",
                    &[],
                ),
                "JavaScript",
            ),
        ];
        for (nome, b, m) in casos {
            confirmar(nome, &b, Activo(m));
        }
    }

    #[test]
    fn anotacoes_a9_nos_tres_contextos() {
        for sub in ["FileAttachment", "RichMedia", "3D", "Movie", "Sound"] {
            let tipo = format!("<< /Type /Annot /Subtype /{sub} >>");
            let rect = format!("<< /Subtype /{sub} /Rect [0 0 1 1] >>");
            let membro = format!("<< /Subtype /{sub} >>");
            confirmar(
                &format!("{sub} /Type /Annot"),
                &doc("", "", &[(4, &tipo)]),
                Activo(sub),
            );
            confirmar(
                &format!("{sub} /Rect"),
                &doc("", "", &[(4, &rect)]),
                Activo(sub),
            );
            confirmar(
                &format!("{sub} em /Annots"),
                &doc("", "/Annots [4 0 R]", &[(4, &membro)]),
                Activo(sub),
            );
            confirmar(
                &format!("{sub} em /Annots indirecto"),
                &doc("", "/Annots 5 0 R", &[(4, &membro), (5, "[4 0 R]")]),
                Activo(sub),
            );
            // Sem contexto de anotação: coincidência.
            confirmar(
                &format!("{sub} sem contexto"),
                &doc("", "", &[(4, &membro)]),
                Aceite,
            );
        }
    }

    #[test]
    fn revisoes_substituidas_e_objstm_sao_analisadas() {
        // Revisão 1: link com acção JS no objecto 4; revisão 2: objecto 4 substituído por algo benigno.
        let mut d = doc_com(
            "",
            "/Annots [4 0 R]",
            &[
                (
                    4,
                    "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A 5 0 R >>",
                ),
                (5, "<< /S /JavaScript >>"),
            ],
        );
        d.xref("/Root 1 0 R");
        d.obj(5, "<< /S /GoTo /D [3 0 R /Fit] >>")
            .xref("/Root 1 0 R");
        confirmar(
            "acção perigosa só na revisão antiga",
            &d.bytes(),
            Activo("JavaScript"),
        );
        // Revisão limpa substituída por outra limpa.
        let mut d = doc_com("", "", &[]);
        d.xref("/Root 1 0 R");
        d.obj(3, "<< /Type /Page /Parent 2 0 R /Rotate 90 >>")
            .xref("/Root 1 0 R");
        confirmar("actualização incremental limpa", &d.bytes(), Aceite);
        // Geração que sobe depois de uma entrada livre.
        let mut d = doc_com("", "", &[(4, "<< /X 1 >>")]);
        d.xref("/Root 1 0 R");
        d.obj_b(4, 1, b"<< /X 2 >>").xref("/Root 1 0 R");
        confirmar("geração subida", &d.bytes(), Aceite);
        // Dentro de uma ObjStm.
        confirmar(
            "acção JS numa ObjStm",
            &com_objstm(&[
                (3, "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>"),
                (
                    4,
                    "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /JavaScript >> >>",
                ),
            ]),
            Activo("JavaScript"),
        );
        // Órfão limpo e órfão perigoso.
        let mut d = doc_com("", "", &[]);
        d.orfao(9, "<< /Limpo true >>").xref("/Root 1 0 R");
        confirmar("órfão limpo", &d.bytes(), Aceite);
        let mut d = doc_com("", "", &[]);
        d.orfao(9, "<< /Type /Action /S /JavaScript >>")
            .xref("/Root 1 0 R");
        confirmar("órfão perigoso", &d.bytes(), Activo("JavaScript"));
    }

    #[test]
    fn encriptacao_tem_precedencia() {
        confirmar(
            "trailer clássico /Encrypt",
            &doc_com(
                "/OpenAction << /S /JavaScript >>",
                "",
                &[(4, "<< /Filter /Standard >>")],
            )
            .xref("/Root 1 0 R /Encrypt 4 0 R")
            .bytes(),
            Encriptado,
        );
        let mut c = ComObjStm::new(&[(3, "<< /Type /Page >>")]);
        c.extra_xref = "/Encrypt 1 0 R";
        confirmar("XRef stream /Encrypt", &c.construir(), Encriptado);
    }

    // ------------------------------------------------ referências indirectas

    #[test]
    fn referencias_inexistentes_em_posicoes_relevantes() {
        let link =
            |extra: &str| format!("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] {extra} >>");
        let casos: Vec<(&str, Vec<u8>)> = vec![
            ("/A", doc("", "/Annots [4 0 R]", &[(4, &link("/A 99 0 R"))])),
            ("/AA", doc("", "/AA 99 0 R", &[])),
            ("valor de /AA", doc("", "/AA << /O 99 0 R >>", &[])),
            ("/OpenAction", doc("/OpenAction 99 0 R", "", &[])),
            ("/Names", doc("/Names 99 0 R", "", &[])),
            ("/AcroForm", doc("/AcroForm 99 0 R", "", &[])),
            ("/Annots", doc("", "/Annots 99 0 R", &[])),
            ("membro de /Annots", doc("", "/Annots [99 0 R]", &[])),
            (
                "/FS",
                doc("", "/Annots [4 0 R]", &[(4, &link("/FS 99 0 R"))]),
            ),
            ("/S", doc("/OpenAction << /S 99 0 R >>", "", &[])),
            (
                "/Next",
                doc(
                    "/OpenAction << /S /GoTo /D [3 0 R /Fit] /Next 99 0 R >>",
                    "",
                    &[],
                ),
            ),
            ("/Type", doc("", "", &[(4, "<< /Type 99 0 R >>")])),
            ("/Root", doc_com("", "", &[]).xref("/Root 99 0 R").bytes()),
            (
                "geração diferente",
                doc("/OpenAction 4 1 R", "", &[(4, "<< /S /GoTo >>")]),
            ),
        ];
        for (nome, b) in casos {
            confirmar(nome, &b, Nv("referência inexistente"));
        }
        confirmar(
            "sem /Root",
            &doc_com("", "", &[]).xref("").bytes(),
            Nv("/Root"),
        );
        confirmar(
            "/Type indirecto estrutural",
            &doc("", "", &[(4, "<< /Type 5 0 R /S /GoTo >>"), (5, "/Action")]),
            Nv("/Type indirecto"),
        );
        confirmar(
            "/Subtype indirecto proibido",
            &doc(
                "",
                "",
                &[(4, "<< /Subtype 5 0 R >>"), (5, "/FileAttachment")],
            ),
            Nv("/Subtype indirecto"),
        );
        confirmar(
            "ciclo em /Next",
            &doc(
                "/OpenAction 4 0 R",
                "",
                &[
                    (4, "<< /S /GoTo /D [3 0 R /Fit] /Next 5 0 R >>"),
                    (5, "<< /S /GoTo /D [3 0 R /Fit] /Next 4 0 R >>"),
                ],
            ),
            Nv("ciclo"),
        );
    }

    // ------------------------------------------------ XRef e verificação cruzada

    #[test]
    fn xref_coerente_aceita_variantes_legitimas() {
        // /Length indirecto antes e depois da stream.
        let mut d = Doc::new();
        d.obj(1, "<< /Type /Catalog /Pages 2 0 R >>")
            .obj(2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
            .obj(5, "3")
            .obj(
                3,
                "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Fundo 6 0 R >>",
            )
            .obj_b(4, 0, b"<< /Length 5 0 R >>\nstream\nabc\nendstream")
            .obj_b(6, 0, b"<< /Length 7 0 R >>\nstream\nabcd\nendstream")
            .obj(7, "4")
            .xref("/Root 1 0 R");
        confirmar("/Length indirecto antes e depois", &d.bytes(), Aceite);
        // Espaços antes do cabeçalho no offset indicado pela XRef.
        let b = doc("", "", &[]);
        let alvo = b"2 0 obj";
        let i = b.windows(alvo.len()).position(|w| w == alvo).unwrap();
        let mut v = b[..i - 1].to_vec(); // remove o \n anterior
        v.extend_from_slice(b" \n"); // e põe espaço + EOL: o offset da XRef aponta agora para o espaço
        v.extend_from_slice(&b[i..]);
        // Corrigir offsets posteriores (+1) reconstruindo: mais simples usar o próprio construtor.
        let mut d = Doc::new();
        d.obj(1, "<< /Type /Catalog /Pages 2 0 R >>");
        let off = d.b.len();
        d.b.extend_from_slice(b"   ");
        d.b.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
        d.pendentes.push((2, 0, off));
        d.maior = 2;
        d.xref("/Root 1 0 R");
        confirmar("espaços antes do cabeçalho", &d.bytes(), Aceite);
        let _ = v;
        // /Length dentro de uma ObjStm.
        let mut c = ComObjStm::new(&[
            (7, "3"),
            (3, "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>"),
        ]);
        c.normais
            .push((4, b"<< /Length 7 0 R >>\nstream\nabc\nendstream".to_vec()));
        confirmar("/Length numa ObjStm", &c.construir(), Aceite);
    }

    #[test]
    fn xref_incoerente_e_nao_verificavel() {
        let base = doc(
            "",
            "",
            &[(4, std::str::from_utf8(&stream("", b"0123456789")).unwrap())],
        );
        let achar = |agulha: &str| {
            base.windows(agulha.len())
                .rposition(|w| w == agulha.as_bytes())
                .unwrap()
        };
        let off = |n: u32| achar(&format!("\n{n} 0 obj")) + 1;
        let xref = achar("xref\n0 1");
        let entrada = |n: u32| format!("{n} 1\n{:010} 00000 n", off(n));
        let casos: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "offset para outro objecto",
                substituir(&base, &entrada(2), &format!("2 1\n{:010} 00000 n", off(3))),
                "não corresponde",
            ),
            (
                "geração diferente",
                substituir(&base, &entrada(2), &format!("2 1\n{:010} 00001 n", off(2))),
                "não corresponde",
            ),
            (
                "offset dentro de stream",
                substituir(
                    &base,
                    &entrada(3),
                    &format!("3 1\n{:010} 00000 n", off(4) + 30),
                ),
                "não corresponde",
            ),
            (
                "offset além do EOF",
                substituir(&base, &entrada(3), "3 1\n9999999999 00000 n"),
                "não corresponde",
            ),
            (
                "objecto 0 em uso",
                substituir(&base, "0000000000 65535 f", "0000000000 65535 n"),
                "objecto 0",
            ),
            (
                "startxref para lixo",
                substituir(
                    &base,
                    &format!("startxref\n{xref}"),
                    &format!("startxref\n{:0w$}", 12, w = xref.to_string().len()),
                ),
                "XRef",
            ),
        ];
        for (nome, b, m) in casos {
            confirmar(nome, &b, Nv(m));
        }
        // /Prev em ciclo (aponta para a própria secção).
        let mut d = doc_com("", "", &[]);
        let off_xref = d.b.len();
        d.xref(&format!("/Root 1 0 R /Prev {off_xref}"));
        confirmar("ciclo em /Prev", &d.bytes(), Nv("ciclo"));
        // /XRefStm para lixo.
        confirmar(
            "/XRefStm inválido",
            &doc_com("", "", &[]).xref("/Root 1 0 R /XRefStm 20").bytes(),
            Nv("XRef"),
        );
        // Secção ilegível (P5).
        let b = doc("", "", &[]);
        confirmar(
            "secção XRef ilegível",
            &substituir(&b, "0000000000 65535 f", "0000000000 65535 x"),
            Nv("ilegível"),
        );
        // /Length com geração diferente e /Length que não é inteiro.
        let mut d = doc_com("", "/Contents 4 0 R", &[(5, "3")]);
        d.obj_b(4, 0, b"<< /Length 5 1 R >>\nstream\nabc\nendstream")
            .xref("/Root 1 0 R");
        confirmar("/Length com geração diferente", &d.bytes(), Nv("geração"));
        let mut d = doc_com("", "/Contents 4 0 R", &[(5, "(abc)")]);
        d.obj_b(4, 0, b"<< /Length 5 0 R >>\nstream\nabc\nendstream")
            .xref("/Root 1 0 R");
        confirmar("/Length não inteiro", &d.bytes(), Nv("não é um inteiro"));
    }

    #[test]
    fn seccoes_xref_no_limite() {
        let cadeia = |n: usize| {
            let mut d = doc_com("", "", &[]);
            d.xref("/Root 1 0 R");
            for _ in 1..n {
                d.xref("/Root 1 0 R");
            }
            d.bytes()
        };
        confirmar("64 secções", &cadeia(limites::SECCOES_XREF), Aceite);
        confirmar(
            "65 secções",
            &cadeia(limites::SECCOES_XREF + 1),
            Nv("demasiadas secções"),
        );
    }

    #[test]
    fn objstm_incoerente_e_nao_verificavel() {
        let base = [(3, "<< /Type /Page /Parent 2 0 R >>"), (4, "<< /X 1 >>")];
        let mut c = ComObjStm::new(&base);
        c.ajustar = Some(Box::new(|l: &mut Vec<Linha>| l[4] = (2, 1, 1)));
        confirmar(
            "tipo 2 para algo que não é ObjStm",
            &c.construir(),
            Nv("ObjStm"),
        );
        let mut c = ComObjStm::new(&base);
        c.ajustar = Some(Box::new(|l: &mut Vec<Linha>| l[4].2 = 7));
        confirmar("índice fora da ObjStm", &c.construir(), Nv("incoerente"));
        let mut c = ComObjStm::new(&base);
        c.ajustar = Some(Box::new(|l: &mut Vec<Linha>| l[4].2 = 0));
        confirmar(
            "par do cabeçalho diferente",
            &c.construir(),
            Nv("incoerente"),
        );
        let mut c = ComObjStm::new(&base);
        c.cabecalho_objstm = Some("3 0 4 0 ".into());
        confirmar(
            "offsets não crescentes",
            &c.construir(),
            Nv("não crescentes"),
        );
        let mut c = ComObjStm::new(&base);
        c.cabecalho_objstm = Some("3 0 4 3 ".into());
        confirmar("objectos sobrepostos", &c.construir(), Nv("truncada"));
        for f in [
            "/LZWDecode",
            "/ASCII85Decode",
            "[/ASCIIHexDecode /FlateDecode]",
        ] {
            let mut c = ComObjStm::new(&base);
            c.filtro_objstm = f;
            confirmar(f, &c.construir(), Nv("filtro"));
        }
        let bruto = zlib(b"3 0 4 32 << /Type /Page /Parent 2 0 R >> << /X 1 >> ");
        let mut corrompido = bruto.clone();
        let meio = corrompido.len() / 2;
        corrompido[meio] ^= 0xFF;
        corrompido[meio + 1] ^= 0xFF;
        let mut c = ComObjStm::new(&base);
        c.dados_objstm = Some(corrompido);
        confirmar("Flate corrompido", &c.construir(), Nv("Flate"));
        let mut adler = bruto;
        let n = adler.len();
        adler[n - 1] ^= 0x01;
        let mut c = ComObjStm::new(&base);
        c.dados_objstm = Some(adler);
        confirmar("Adler-32 errado", &c.construir(), Nv("Adler-32"));
        let mut c = ComObjStm::new(&base);
        c.dados_objstm = Some(zlib(&vec![b' '; 17 * 1024 * 1024]));
        confirmar(
            "bomba de descompressão",
            &c.construir(),
            Nv("descompressão"),
        );
    }

    /// Ficheiro híbrido: tabela clássica com /XRefStm para a XRef stream das ObjStm.
    #[test]
    fn ficheiro_hibrido_com_xrefstm() {
        let base = com_objstm(&[(4, "<< /X 1 >>")]);
        let achar = |agulha: &[u8]| {
            base.windows(agulha.len())
                .position(|w| w == agulha)
                .unwrap()
        };
        let corte = achar(b"startxref");
        let mut b = base[..corte].to_vec();
        let off = |n: u32| achar(format!("{n} 0 obj\n").as_bytes());
        let (k, x) = (5u32, 6u32); // ObjStm e XRef stream geradas pelo construtor
        let off_x = off(x);
        let off_tabela = b.len();
        let mut t = String::from("xref\n0 1\n0000000000 65535 f \n");
        for n in [1u32, 2, 3, k, x] {
            write!(t, "{n} 1\n{:010} 00000 n \n", off(n)).unwrap();
        }
        write!(
            t,
            "trailer\n<< /Size 7 /Root 1 0 R /XRefStm {off_x} >>\nstartxref\n{off_tabela}\n%%EOF\n"
        )
        .unwrap();
        b.extend_from_slice(t.as_bytes());
        confirmar("híbrido", &b, Aceite);
    }

    /// /Length indirecto encadeado por ObjStm: cada ObjStm tem o seu /Length noutra ObjStm.
    fn cadeia_de_length(niveis: usize) -> Vec<u8> {
        // Objectos inteiros: 100 + i (comprimento do nível i); ObjStm: 200 + i.
        let dados_s = b"conteudo";
        let mut conteudos: Vec<Vec<u8>> = Vec::new(); // dados comprimidos de cada ObjStm
        let mut cabecalhos: Vec<(String, usize)> = Vec::new();
        let mut comprimento_anterior = dados_s.len();
        for i in 0..niveis {
            let corpo = format!("{comprimento_anterior} ");
            let cab = format!("{} 0 ", 100 + i);
            let z = zlib(format!("{cab}{corpo}").as_bytes());
            comprimento_anterior = z.len();
            cabecalhos.push((cab.clone(), cab.len()));
            conteudos.push(z);
        }
        let mut b = b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut linhas: Vec<(u32, Linha)> = Vec::new();
        let escrever = |b: &mut Vec<u8>, n: u32, corpo: &[u8], linhas: &mut Vec<(u32, Linha)>| {
            linhas.push((n, (1, b.len() as u64, 0)));
            b.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
            b.extend_from_slice(corpo);
            b.extend_from_slice(b"\nendobj\n");
        };
        escrever(&mut b, 1, b"<< /Type /Catalog /Pages 2 0 R >>", &mut linhas);
        escrever(
            &mut b,
            2,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            &mut linhas,
        );
        escrever(
            &mut b,
            3,
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>",
            &mut linhas,
        );
        let mut s = b"<< /Length 100 0 R >>\nstream\n".to_vec();
        s.extend_from_slice(dados_s);
        s.extend_from_slice(b"\nendstream");
        escrever(&mut b, 4, &s, &mut linhas);
        for i in 0..niveis {
            let length = if i + 1 < niveis {
                format!("{} 0 R", 100 + i + 1)
            } else {
                conteudos[i].len().to_string()
            };
            let mut o = format!(
                "<< /Type /ObjStm /N 1 /First {} /Filter /FlateDecode /Length {length} >>\nstream\n",
                cabecalhos[i].1
            )
            .into_bytes();
            o.extend_from_slice(&conteudos[i]);
            o.extend_from_slice(b"\nendstream");
            escrever(&mut b, 200 + i as u32, &o, &mut linhas);
            linhas.push((100 + i as u32, (2, 200 + i as u64, 0)));
        }
        let x = 300u32;
        let off_x = b.len();
        linhas.push((x, (1, off_x as u64, 0)));
        let mut tabela = vec![(0u8, 0u64, 0u64); x as usize + 1];
        tabela[0] = (0, 0, 65535);
        for (n, l) in linhas {
            tabela[n as usize] = l;
        }
        let mut dados = Vec::new();
        for (t, f2, f3) in &tabela {
            dados.push(*t);
            dados.extend_from_slice(&(*f2 as u32).to_be_bytes());
            dados.extend_from_slice(&(*f3 as u16).to_be_bytes());
        }
        b.extend_from_slice(format!("{x} 0 obj\n").as_bytes());
        b.extend_from_slice(&stream(
            &format!(
                "/Type /XRef /Size {} /W [1 4 2] /Root 1 0 R /Filter /FlateDecode",
                x + 1
            ),
            &zlib(&dados),
        ));
        b.extend_from_slice(format!("\nendobj\nstartxref\n{off_x}\n%%EOF\n").as_bytes());
        b
    }

    #[test]
    fn recursao_de_length_no_limite() {
        confirmar(
            "/Length encadeado: 4 níveis",
            &cadeia_de_length(limites::RECURSAO_LENGTH),
            Aceite,
        );
        confirmar(
            "/Length encadeado: 5 níveis",
            &cadeia_de_length(limites::RECURSAO_LENGTH + 1),
            Nv("recursão"),
        );
    }

    #[test]
    fn objstm_perto_do_orcamento_de_descompressao_e_aceite() {
        // 15 MiB de dados reais (uma string opaca) cabem nos 16 MiB do orçamento.
        let objeto = format!("({})", "a".repeat(15 * 1024 * 1024));
        let mut c = ComObjStm::new(&[]);
        c.normais
            .push((3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()));
        c.cabecalho_objstm = Some("4 0 ".into());
        c.comprimidos = vec![(4, "")];
        c.dados_objstm = Some(zlib(format!("4 0 {objeto}").as_bytes()));
        confirmar("ObjStm de 15 MiB", &c.construir(), Aceite);
    }

    // ------------------------------------------------ regressões da auditoria (D-1, V1)

    /// D-1: G4 contado uma só vez por tabela clássica (antes: 50 001 entradas já eram recusadas).
    #[test]
    fn regressao_d1_g4_contado_uma_vez_na_tabela_classica() {
        let construir = |em_uso: usize| {
            let mut d = doc_com("", "", &[]);
            for i in 0..em_uso - 3 {
                d.obj(4 + i as u32, "null");
            }
            d.xref("/Root 1 0 R").bytes()
        };
        confirmar("50 001 entradas em uso", &construir(50_001), Aceite);
        confirmar(
            "G4 exacto (100 000)",
            &construir(limites::ENTRADAS_EM_USO),
            Aceite,
        );
        confirmar(
            "G4 + 1",
            &construir(limites::ENTRADAS_EM_USO + 1),
            Nv("entradas XRef em uso"),
        );
    }

    /// Entradas livres no limite exacto (XRef stream) e + 1.
    #[test]
    fn entradas_livres_no_limite_exacto() {
        let construir = |livres: usize| {
            let mut c = ComObjStm::new(&[(3, "<< /Type /Page /Parent 2 0 R >>")]);
            c.ajustar = Some(Box::new(move |l: &mut Vec<Linha>| {
                // O construtor já tem livres: o objecto 0. Acrescentam-se as restantes no fim.
                let ja = l.iter().filter(|x| x.0 == 0).count();
                l.extend(std::iter::repeat((0u8, 0u64, 0u64)).take(livres - ja));
            }));
            c.construir()
        };
        confirmar(
            "livres exacto",
            &construir(limites::ENTRADAS_LIVRES),
            Aceite,
        );
        confirmar(
            "livres + 1",
            &construir(limites::ENTRADAS_LIVRES + 1),
            Nv("entradas XRef livres"),
        );
    }

    /// Documento com /Length 7 0 R; `revisoes` descreve o que cada revisão faz ao objecto 7.
    fn length_com_revisoes(revisoes: &[&str]) -> Vec<u8> {
        let mut d = doc_com("", "/Contents 4 0 R", &[]);
        d.obj_b(4, 0, b"<< /Length 7 0 R >>\nstream\nabc\nendstream");
        for (i, r) in revisoes.iter().enumerate() {
            match *r {
                "3" | "999" => {
                    d.obj(7, r);
                }
                "livre" => {
                    d.livre(7, 1);
                }
                "nada" => {}
                outro => panic!("revisão desconhecida: {outro}"),
            }
            if i == 0 || !revisoes.is_empty() {
                d.xref("/Root 1 0 R");
            }
        }
        d.bytes()
    }

    /// V1: /Length cujo objecto foi libertado numa revisão posterior é recusado; a prioridade das
    /// revisões decide (uma libertação mais antiga do que a entrada efectiva não conta).
    #[test]
    fn regressao_v1_length_libertado_em_revisao_posterior() {
        confirmar("sem revisões", &length_com_revisoes(&["3"]), Aceite);
        confirmar(
            "libertado na revisão 2",
            &length_com_revisoes(&["3", "livre"]),
            Nv("libertado"),
        );
        confirmar(
            "libertado na revisão 2, revisão 3 sem alterações",
            &length_com_revisoes(&["3", "livre", "nada"]),
            Nv("libertado"),
        );
        confirmar(
            "libertado na revisão 2 e redefinido na revisão 3",
            &length_com_revisoes(&["3", "livre", "3"]),
            Aceite,
        );
        confirmar(
            "livre na revisão 1, definido na revisão 2",
            &length_com_revisoes(&["livre", "3"]),
            Aceite,
        );
        // Precedência das revisões (X5) vista pelo /Length.
        confirmar(
            "rev.1 certo, rev.2 errado",
            &length_com_revisoes(&["3", "999"]),
            Nv("/Length"),
        );
        confirmar(
            "rev.1 errado, rev.2 certo",
            &length_com_revisoes(&["999", "3"]),
            Aceite,
        );
    }

    /// V1 também quando o /Length está numa ObjStm (entrada tipo 2 libertada depois, ou a ObjStm).
    #[test]
    fn regressao_v1_length_em_objstm_libertado() {
        let construir = |libertar: u32| {
            let mut c = ComObjStm::new(&[
                (7, "3"),
                (3, "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>"),
            ]);
            c.normais
                .push((4, b"<< /Length 7 0 R >>\nstream\nabc\nendstream".to_vec()));
            let mut b = c.construir();
            // Revisão incremental clássica que liberta `libertar` (a XRef stream é a /Prev).
            let prev = b.windows(9).rposition(|w| w == b"startxref").unwrap();
            let off_prev: usize = std::str::from_utf8(&b[prev + 10..])
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap()
                .parse()
                .unwrap();
            let off = b.len();
            b.extend_from_slice(
                format!(
                    "xref\n0 1\n0000000000 65535 f \n{libertar} 1\n0000000000 00001 f \ntrailer\n<< /Size 9 /Root 1 0 R /Prev {off_prev} >>\nstartxref\n{off}\n%%EOF\n"
                )
                .as_bytes(),
            );
            b
        };
        confirmar(
            "objecto do /Length (tipo 2) libertado",
            &construir(7),
            Nv("libertado"),
        );
        confirmar(
            "ObjStm do /Length libertada",
            &construir(8),
            Nv("libertado"),
        );
        confirmar("libertado um objecto sem relação", &construir(5), Aceite);
    }

    /// Referências da política perante objectos libertados (comportamento auditado L2–L5).
    #[test]
    fn referencias_a_objectos_libertados() {
        let construir = |corpo: &str| {
            let mut d = doc_com("/OpenAction 5 0 R", "", &[(5, corpo)]);
            d.xref("/Root 1 0 R");
            d.livre(5, 1).xref("/Root 1 0 R");
            d.bytes()
        };
        // Todas as versões são avaliadas: a antiga benigna é aceite, a antiga perigosa recusada.
        confirmar(
            "libertado, versão antiga benigna",
            &construir("<< /S /GoTo /D [3 0 R /Fit] >>"),
            Aceite,
        );
        confirmar(
            "libertado, versão antiga perigosa",
            &construir("<< /S /JavaScript >>"),
            Activo("JavaScript"),
        );
        // Só existe como entrada livre: inexistente numa posição relevante.
        let mut d = doc_com("/OpenAction 5 0 R", "", &[]);
        d.livre(5, 1).xref("/Root 1 0 R");
        confirmar("só entrada livre", &d.bytes(), Nv("referência inexistente"));
        // Geração reutilizada: 5 0 R não resolve para 5 1.
        let mut d = doc_com(
            "/OpenAction 5 0 R",
            "",
            &[(5, "<< /S /GoTo /D [3 0 R /Fit] >>")],
        );
        d.xref("/Root 1 0 R");
        d.obj_b(5, 1, b"<< /S /JavaScript >>").xref("/Root 1 0 R");
        confirmar("5 0 R com 5 1 noutra revisão", &d.bytes(), Aceite);
    }

    // ------------------------------------------------ cenários X3/X7 da auditoria

    fn objstm_no_corpo(cab: &str, corpo: &str, first: Option<usize>, ger: u16) -> Vec<u8> {
        let mut d = doc_com("", "", &[]);
        let bruto = format!("{cab}{corpo}");
        let s = stream(
            &format!(
                "/Type /ObjStm /N 1 /First {} /Filter /FlateDecode",
                first.unwrap_or(cab.len())
            ),
            &zlib(bruto.as_bytes()),
        );
        d.obj_b(10, ger, &s).xref("/Root 1 0 R");
        d.bytes()
    }

    #[test]
    fn objstm_e_streams_posicoes_incompativeis() {
        confirmar(
            "/First além dos dados",
            &objstm_no_corpo("50 0 ", "<< >>", Some(9999), 0),
            Nv("/First"),
        );
        confirmar(
            "offset além dos dados",
            &objstm_no_corpo("50 999 ", "<< >>", None, 0),
            Nv("offset fora"),
        );
        confirmar(
            "stream dentro de ObjStm",
            &objstm_no_corpo("50 0 ", "<< /Length 1 >> stream\nx\nendstream", None, 0),
            Nv("dados extra"),
        );
        // V3 (documentado): ObjStm do corpo com geração 1 é analisada na mesma.
        confirmar(
            "ObjStm de geração 1 no corpo",
            &objstm_no_corpo("50 0 ", "<< >>", None, 1),
            Aceite,
        );
        for (nome, corpo, motivo) in [
            (
                "dados colados a stream",
                &b"<< /Length 3 >> streamabc\nendstream"[..],
                "endobj",
            ),
            (
                "só CR depois de stream",
                &b"<< /Length 3 >> stream\rabc\nendstream"[..],
                "EOL",
            ),
            (
                "espaço antes do EOL (V4)",
                &b"<< /Length 3 >> stream \nabc\nendstream"[..],
                "EOL",
            ),
        ] {
            let mut d = doc_com("", "", &[]);
            d.obj_b(4, 0, corpo).xref("/Root 1 0 R");
            confirmar(nome, &d.bytes(), Nv(motivo));
        }
    }

    // ------------------------------------------------ orçamento de descompressão exacto

    /// Documento clássico com ObjStm no corpo (sem entradas tipo 2): a única descompressão é a
    /// das ObjStm, cada uma com uma string opaca que completa `total` bytes descomprimidos.
    fn objstm_com_descomprimidos(totais: &[usize]) -> Vec<u8> {
        let mut d = doc_com("", "", &[]);
        for (i, &total) in totais.iter().enumerate() {
            let cab = format!("{} 0 ", 50 + i);
            let mut bruto = cab.clone().into_bytes();
            bruto.push(b'(');
            bruto.resize(total - 1, b'a');
            bruto.push(b')');
            let s = stream(
                &format!(
                    "/Type /ObjStm /N 1 /First {} /Filter /FlateDecode",
                    cab.len()
                ),
                &zlib(&bruto),
            );
            d.obj_b(10 + i as u32, 0, &s);
        }
        d.xref("/Root 1 0 R").bytes()
    }

    #[test]
    fn orcamento_de_descompressao_exacto_e_global() {
        let l = limites::DESCOMPRIMIDO;
        confirmar("16 MiB exactos", &objstm_com_descomprimidos(&[l]), Aceite);
        confirmar(
            "16 MiB + 1",
            &objstm_com_descomprimidos(&[l + 1]),
            Nv("descompressão"),
        );
        let nove = 9 * 1024 * 1024;
        confirmar(
            "9 + 9 MiB",
            &objstm_com_descomprimidos(&[nove, nove]),
            Nv("descompressão"),
        );
        let oito = 8 * 1024 * 1024 - 64;
        confirmar(
            "8 + 8 MiB − 64 B",
            &objstm_com_descomprimidos(&[oito, oito]),
            Aceite,
        );
    }

    // ------------------------------------------------ outros limites e política da auditoria

    #[test]
    fn nome_com_escapes_no_limite() {
        let nome = |n: usize| format!("/X /{}", "#61".repeat(n));
        confirmar("127 bytes com #", &doc("", &nome(127), &[]), Aceite);
        confirmar(
            "128 bytes com #",
            &doc("", &nome(128), &[]),
            Nv("nome PDF demasiado longo"),
        );
    }

    #[test]
    fn g1_exacto_com_nos_do_trailer() {
        let construir = |k: [usize; 4], trailer: &str| {
            let objs: Vec<(u32, String)> = (0..4).map(|i| (4 + i as u32, zeros(k[i]))).collect();
            let r: Vec<(u32, &str)> = objs.iter().map(|(n, s)| (*n, s.as_str())).collect();
            doc_com("", "", &r).xref(trailer).bytes()
        };
        let base = nos(&construir([1; 4], "/Root 1 0 R"));
        let falta = limites::NOS_TOTAIS - base;
        let mut k = [1 + falta / 4; 4];
        k[0] += falta - 4 * (falta / 4) - 2; // 2 nós abaixo do limite
        assert_eq!(nos(&construir(k, "/Root 1 0 R")), limites::NOS_TOTAIS - 2);
        // Um valor a mais no trailer é lido na cadeia e no varrimento: + 2 nós = limite exacto.
        confirmar(
            "G1 exacto via trailer",
            &construir(k, "/Root 1 0 R /X 1"),
            Aceite,
        );
        confirmar(
            "G1 + 2 via trailer",
            &construir(k, "/Root 1 0 R /X 1 /Y 2"),
            Nv("orçamento global"),
        );
    }

    #[test]
    fn passos_de_resolucao_com_o_limite_real() {
        let construir = |refs: usize| {
            let mut d = doc_com("", &format!("/Annots [{}]", "4 0 R ".repeat(refs)), &[]);
            for _ in 0..50 {
                d.obj(4, "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] >>");
            }
            d.xref("/Root 1 0 R").bytes()
        };
        confirmar("≈ 500 000 passos", &construir(10_000), Aceite);
        confirmar("≈ 1 250 000 passos", &construir(25_000), Nv("passos"));
    }

    #[test]
    fn politica_casos_da_auditoria() {
        confirmar(
            "A5 /Names indirecto",
            &doc(
                "/Names 4 0 R",
                "",
                &[(4, "<< /EmbeddedFiles 5 0 R >>"), (5, "<< /Names [] >>")],
            ),
            Activo("EmbeddedFiles"),
        );
        confirmar(
            "A8 /EF fora de contexto",
            &doc("", "", &[(4, "<< /EF << /F 5 0 R >> >>"), (5, "null")]),
            Aceite,
        );
        confirmar("A8 /FS em linha", &doc("", "/Annots [4 0 R]", &[(4, "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /FS << /F (a) /EF << /F 5 0 R >> >> >>"), (5, "null")]), Activo("/EF"));
        confirmar(
            "A3 gatilho /Type /Action",
            &doc(
                "",
                "/AA 4 0 R",
                &[(4, "<< /O 5 0 R >>"), (5, "<< /Type /Action >>")],
            ),
            Activo("/AA"),
        );
        confirmar(
            "ordem: /Type depois de /Subtype",
            &doc(
                "",
                "",
                &[(4, "<< /Subtype /FileAttachment /Type /Annot >>")],
            ),
            Activo("FileAttachment"),
        );
        confirmar(
            "ordem: /EF antes de /Type",
            &doc(
                "",
                "",
                &[
                    (4, "<< /EF << /F 5 0 R >> /F (a) /Type /Filespec >>"),
                    (5, "null"),
                ],
            ),
            Activo("/EF"),
        );
        // V2 (documentado): acção partilhada por duas cadeias /Next é tratada como ciclo.
        confirmar(
            "acção partilhada em duas cadeias /Next",
            &doc(
                "/OpenAction << /S /GoTo /D [3 0 R /Fit] /Next [5 0 R 6 0 R] >>",
                "",
                &[
                    (5, "<< /S /GoTo /D [3 0 R /Fit] /Next 7 0 R >>"),
                    (6, "<< /S /GoTo /D [3 0 R /Fit] /Next 7 0 R >>"),
                    (7, "<< /S /GoTo /D [3 0 R /Fit] >>"),
                ],
            ),
            Nv("ciclo"),
        );
    }

    // ------------------------------------------------ pré-condições e estrutura

    #[test]
    fn precondicoes_e_estrutura_do_corpo() {
        let b = doc("", "", &[]);
        let mut fora = b" ".to_vec();
        fora.extend_from_slice(&b);
        confirmar("cabeçalho fora do offset 0", &fora, Nv("cabeçalho"));
        confirmar(
            "versão 1.8",
            &substituir(&b, "%PDF-1.7", "%PDF-1.8"),
            Nv("versão"),
        );
        confirmar(
            "versão 3.0",
            &substituir(&b, "%PDF-1.7", "%PDF-3.0"),
            Nv("versão"),
        );
        let sem_eof = substituir(&b, "%%EOF", "%%XXX");
        confirmar("sem %%EOF", &sem_eof, Nv("%%EOF"));
        confirmar(
            "falta endobj",
            &substituir(&b, "endobj\n2 0 obj", "endobX\n2 0 obj"),
            Nv("endobj"),
        );
        let s = doc(
            "",
            "",
            &[(4, std::str::from_utf8(&stream("", b"abc")).unwrap())],
        );
        confirmar(
            "falta endstream",
            &substituir(&s, "endstream", "endstreaX"),
            Nv("endstream"),
        );
        confirmar(
            "/Length além do EOF",
            &substituir(&s, "/Length 3 >>", "/Length 9 >>"),
            Nv("endstream"),
        );
        let enorme = doc(
            "",
            "",
            &[(4, "<< /Length 99999999 >>\nstream\nabc\nendstream")],
        );
        confirmar("/Length muito além do EOF", &enorme, Nv("/Length"));
        confirmar(
            "lixo no corpo",
            &substituir(&b, "endobj\n2 0 obj", "endobj\n@ 0 obj"),
            Nv("conteúdo inesperado"),
        );
    }

    #[test]
    fn limites_de_lexico_e_profundidade() {
        let aninhado = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        confirmar(
            "profundidade 64",
            &doc("", "", &[(4, &aninhado(limites::PROFUNDIDADE))]),
            Aceite,
        );
        confirmar(
            "profundidade 65",
            &doc("", "", &[(4, &aninhado(limites::PROFUNDIDADE + 1))]),
            Nv("profundidade"),
        );
        let nome = |n: usize| format!("/X /{}", "a".repeat(n));
        confirmar("nome de 127 bytes", &doc("", &nome(127), &[]), Aceite);
        confirmar(
            "nome de 128 bytes",
            &doc("", &nome(128), &[]),
            Nv("nome PDF demasiado longo"),
        );
        confirmar("escape # inválido", &doc("", "/X /J#6", &[]), Nv("escape"));
        confirmar("escape #00", &doc("", "/X /a#00b", &[]), Nv("escape"));
    }

    // ------------------------------------------------ orçamentos

    /// Nós consumidos por um documento (para construir os casos exactamente no limite).
    fn nos(b: &[u8]) -> usize {
        analisar_com(b, limites::PASSOS_RESOLUCAO).1.nos
    }

    fn zeros(n: usize) -> String {
        let mut s = String::with_capacity(2 * n + 2);
        s.push('[');
        for _ in 0..n {
            s.push_str("0 ");
        }
        s.push(']');
        s
    }

    #[test]
    fn limite_de_nos_por_objecto_l1() {
        // Array no topo: 1 nó (o array) + n zeros.
        let max = limites::NOS_POR_OBJECTO - 1;
        confirmar("L1 exacto", &doc("", "", &[(4, &zeros(max))]), Aceite);
        confirmar(
            "L1 + 1",
            &doc("", "", &[(4, &zeros(max + 1))]),
            Nv("nós por objecto"),
        );
    }

    #[test]
    fn orcamento_global_de_nos_g1() {
        // Base: 4 arrays com um zero cada; cada zero a mais custa exactamente 1 nó.
        let construir = |k: [usize; 4]| {
            let objs: Vec<(u32, String)> = (0..4).map(|i| (4 + i as u32, zeros(k[i]))).collect();
            let refs: Vec<(u32, &str)> = objs.iter().map(|(n, s)| (*n, s.as_str())).collect();
            doc("", "", &refs)
        };
        let base = nos(&construir([1; 4]));
        let falta = limites::NOS_TOTAIS - base;
        let por = falta / 4;
        let mut k = [1 + por; 4];
        k[0] += falta - 4 * por;
        assert!(
            k.iter().all(|&x| x < limites::NOS_POR_OBJECTO),
            "repartição acima de L1"
        );
        let exacto = construir(k);
        assert_eq!(nos(&exacto), limites::NOS_TOTAIS);
        confirmar("G1 exacto", &exacto, Aceite);
        k[1] += 1;
        confirmar("G1 + 1", &construir(k), Nv("orçamento global de nós"));
    }

    #[test]
    fn g1_conta_trailers_e_objstm_e_nao_recomeca() {
        // O trailer é lido na cadeia e no varrimento: um par chave/valor a mais custa 2 × 2 nós.
        let a = nos(&doc_com("", "", &[]).xref("/Root 1 0 R").bytes());
        let b = nos(&doc_com("", "", &[]).xref("/Root 1 0 R /Extra 1").bytes());
        assert_eq!(b - a, 2);
        // Objectos dentro de uma ObjStm também contam.
        let c = nos(&com_objstm(&[
            (3, "<< /Type /Page /Parent 2 0 R >>"),
            (4, "[0]"),
        ]));
        let d = nos(&com_objstm(&[
            (3, "<< /Type /Page /Parent 2 0 R >>"),
            (4, "[0 0 0]"),
        ]));
        assert_eq!(d - c, 2);
    }

    #[test]
    fn orcamento_de_referencias_g3() {
        let construir = |k: usize| {
            let membros = "4 0 R ".repeat(k);
            doc(
                "",
                &format!("/Annots [{membros}]"),
                &[(4, "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] >>")],
            )
        };
        let base = analisar_com(&construir(1), limites::PASSOS_RESOLUCAO)
            .1
            .refs;
        let k = limites::REFS_CONTEXTO - base + 1;
        let exacto = construir(k);
        assert_eq!(
            analisar_com(&exacto, limites::PASSOS_RESOLUCAO).1.refs,
            limites::REFS_CONTEXTO
        );
        confirmar("G3 exacto", &exacto, Aceite);
        confirmar("G3 + 1", &construir(k + 1), Nv("referências de contexto"));
    }

    #[test]
    fn limite_de_objectos_g2_e_entradas_g4() {
        let construir = |orfaos: usize| {
            let mut d = doc_com("", "", &[]);
            for i in 0..orfaos {
                d.orfao(10 + i as u32, "null");
            }
            d.xref("/Root 1 0 R").bytes()
        };
        let exacto = construir(limites::OBJECTOS - 3);
        confirmar("G2 exacto", &exacto, Aceite);
        confirmar(
            "G2 + 1",
            &construir(limites::OBJECTOS - 2),
            Nv("limite de objectos"),
        );
        // Mais entradas em uso do que o limite.
        let mut t = String::from("%PDF-1.4\nxref\n0 1\n0000000000 65535 f \n");
        writeln!(t, "1 {}", limites::ENTRADAS_EM_USO + 1).unwrap();
        for _ in 0..=limites::ENTRADAS_EM_USO {
            t.push_str("0000000009 00000 n \n");
        }
        t.push_str("trailer\n<< /Size 3 /Root 1 0 R >>\nstartxref\n9\n%%EOF\n");
        confirmar("G4 em uso + 1", t.as_bytes(), Nv("entradas XRef em uso"));
        // Mais entradas livres do que o limite (XRef stream: só o campo tipo, com zeros).
        let mut c = ComObjStm::new(&[(3, "<< /Type /Page /Parent 2 0 R >>")]);
        c.ajustar = Some(Box::new(|l: &mut Vec<Linha>| {
            let extra = limites::ENTRADAS_LIVRES + 1;
            l.extend(std::iter::repeat((0u8, 0u64, 0u64)).take(extra));
        }));
        confirmar("livres + 1", &c.construir(), Nv("entradas XRef livres"));
    }

    #[test]
    fn limite_de_n_na_objstm() {
        let objs: Vec<(u32, String)> = (0..=limites::N_OBJSTM as u32)
            .map(|i| (10 + i, "null".to_string()))
            .collect();
        let todos: Vec<(u32, &str)> = objs.iter().map(|(n, s)| (*n, s.as_str())).collect();
        let mut c = ComObjStm::new(&todos[..limites::N_OBJSTM]);
        c.normais
            .push((3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()));
        confirmar("/N exacto", &c.construir(), Aceite);
        let mut c = ComObjStm::new(&todos);
        c.normais
            .push((3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()));
        confirmar("/N + 1", &c.construir(), Nv("/N"));
    }

    #[test]
    fn limite_de_passos_de_resolucao() {
        let b = doc(
            "",
            "/Annots [4 0 R 4 0 R 4 0 R]",
            &[(4, "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] >>")],
        );
        assert_eq!(
            analisar_com(&b, 1_000).0,
            ResultadoPdf::SemConteudoActivoDetectado
        );
        assert!(matches!(
            analisar_com(&b, 2).0,
            ResultadoPdf::NaoVerificavel(m) if m.contains("passos")
        ));
    }

    // ------------------------------------------------ validar_bi

    #[test]
    fn validar_bi_tamanho_formato_e_codigos() {
        let codigo = |r: Result<(), ErroBd>| r.err().map(|e| e.codigo()).unwrap_or("OK");
        // PDF válido com exactamente 4 MiB (enchimento numa stream de dados).
        let construir = |dados: usize| {
            doc(
                "",
                "/Contents 4 0 R",
                &[(
                    4,
                    std::str::from_utf8(&stream("", &vec![b'a'; dados])).unwrap(),
                )],
            )
        };
        let base = construir(0).len() + 1; // o número do /Length cresce 1 dígito… ajustar por tentativa
        let mut n = limites_bi() - base;
        let mut b = construir(n);
        while b.len() < limites_bi() {
            n += limites_bi() - b.len();
            b = construir(n);
        }
        while b.len() > limites_bi() {
            n -= b.len() - limites_bi();
            b = construir(n);
        }
        assert_eq!(b.len(), limites_bi());
        assert_eq!(codigo(validar_bi(&b)), "OK");
        let mais = construir(n + 1);
        assert_eq!(codigo(validar_bi(&mais)), "DOC_DEMASIADO_GRANDE");
        assert_eq!(codigo(validar_bi(b"")), "DOC_VAZIO");
        let png = std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/imagens/rgb8.png"),
        )
        .unwrap();
        assert_eq!(codigo(validar_bi(&png)), "DOC_FORMATO_INCOMPATIVEL");
        assert_eq!(
            codigo(validar_bi(b"isto nao e pdf")),
            "DOC_FORMATO_DESCONHECIDO"
        );
        assert_eq!(
            codigo(validar_bi(
                &doc_com("", "", &[(4, "<< >>")])
                    .xref("/Root 1 0 R /Encrypt 4 0 R")
                    .bytes()
            )),
            "DOC_PDF_ENCRIPTADO"
        );
        assert_eq!(
            codigo(validar_bi(&doc(
                "/OpenAction << /S /JavaScript >>",
                "",
                &[]
            ))),
            "DOC_PDF_CONTEUDO_ACTIVO"
        );
        let e = validar_bi(&doc("/OpenAction 99 0 R", "", &[])).unwrap_err();
        assert_eq!(e.codigo(), "DOC_PDF_NAO_VERIFICAVEL");
        assert!(e
            .to_string()
            .contains("Não foi possível verificar o PDF; volte a gerá-lo ou digitalizá-lo."));
    }

    fn limites_bi() -> usize {
        super::super::LIMITE_BI as usize
    }

    // ------------------------------------------------ medições (ignoradas; correr em release)

    /// PDF com muitos objectos pequenos (pior caso realista para o parser) e, opcionalmente,
    /// objectos em ObjStm (várias, cada uma com ≤ 10 000), completado até `alvo` bytes com uma
    /// stream de dados opaca (como a imagem de um BI digitalizado).
    fn pdf_de_medicao(alvo: usize, objstm: bool) -> Vec<u8> {
        let anotacao = "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /Border [0 0 0] /A << /S /URI /URI (http://exemplo) >> >>";
        let mut b = b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut linhas: Vec<(u32, Linha)> = Vec::new();
        let escrever = |b: &mut Vec<u8>, n: u32, corpo: &[u8], linhas: &mut Vec<(u32, Linha)>| {
            linhas.push((n, (1, b.len() as u64, 0)));
            b.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
            b.extend_from_slice(corpo);
            b.extend_from_slice(b"\nendobj\n");
        };
        escrever(&mut b, 1, b"<< /Type /Catalog /Pages 2 0 R >>", &mut linhas);
        escrever(
            &mut b,
            2,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            &mut linhas,
        );
        escrever(
            &mut b,
            3,
            b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>",
            &mut linhas,
        );
        let mut n = 10u32;
        if objstm {
            // Mesma densidade de objectos que a variante clássica do mesmo tamanho (≈ 1 objecto
            // por 123 bytes em metade do ficheiro), comprimidos em ObjStm de até 9 500.
            // `alvo` = usize::MAX: pior caso, ~85 000 objectos e ~16 MiB descomprimidos.
            let total: u32 = if alvo == usize::MAX {
                85_500
            } else {
                (alvo / 2 / 123) as u32
            };
            let mut stm = 200_000u32;
            let mut restantes = total;
            while restantes > 0 {
                let neste = restantes.min(9_500);
                restantes -= neste;
                let mut cab = String::new();
                let mut corpo = String::new();
                for i in 0..neste {
                    write!(cab, "{} {} ", n, corpo.len()).unwrap();
                    corpo.push_str(anotacao);
                    corpo.push(' ');
                    linhas.push((n, (2, stm as u64, i as u64)));
                    n += 1;
                }
                let z = zlib(format!("{cab}{corpo}").as_bytes());
                let d = stream(
                    &format!(
                        "/Type /ObjStm /N {neste} /First {} /Filter /FlateDecode",
                        cab.len()
                    ),
                    &z,
                );
                escrever(&mut b, stm, &d, &mut linhas);
                stm += 1;
            }
        } else {
            while b.len() + 200 < alvo / 2 {
                escrever(&mut b, n, anotacao.as_bytes(), &mut linhas);
                n += 1;
                if n as usize >= limites::OBJECTOS - 10 {
                    break;
                }
            }
        }
        // Stream opaca até ao tamanho pedido (não é descodificada nem inspeccionada).
        let reserva = 64 * 1024;
        let opaco = if alvo == usize::MAX {
            16
        } else {
            alvo.saturating_sub(b.len() + reserva).max(16)
        };
        escrever(
            &mut b,
            4,
            &stream("/Filter /DCTDecode", &vec![0xA5; opaco]),
            &mut linhas,
        );
        let x = 300_000u32;
        let off_x = b.len();
        linhas.push((x, (1, off_x as u64, 0)));
        linhas.sort_by_key(|l| l.0);
        // XRef stream com /Index por blocos (números não contíguos).
        let mut index = String::new();
        let mut dados = Vec::new();
        let mut i = 0;
        while i < linhas.len() {
            let ini = linhas[i].0;
            let mut j = i;
            while j + 1 < linhas.len() && linhas[j + 1].0 == linhas[j].0 + 1 {
                j += 1;
            }
            write!(index, "{ini} {} ", j - i + 1).unwrap();
            for (_, (t, f2, f3)) in &linhas[i..=j] {
                dados.push(*t);
                dados.extend_from_slice(&(*f2 as u32).to_be_bytes());
                dados.extend_from_slice(&(*f3 as u16).to_be_bytes());
            }
            i = j + 1;
        }
        b.extend_from_slice(format!("{x} 0 obj\n").as_bytes());
        b.extend_from_slice(&stream(
            &format!(
                "/Type /XRef /Size {} /W [1 4 2] /Index [{index}] /Root 1 0 R /Filter /FlateDecode",
                x + 1
            ),
            &zlib(&dados),
        ));
        b.extend_from_slice(format!("\nendobj\nstartxref\n{off_x}\n%%EOF\n").as_bytes());
        b
    }

    #[test]
    #[ignore = "medição: cargo test --release --lib -- --ignored medir_pdf --nocapture"]
    fn medir_pdf() {
        for (nome, alvo, objstm) in [
            ("100 KiB clássico", 100 * 1024, false),
            ("1 MiB clássico", 1024 * 1024, false),
            ("4 MiB clássico", 4 * 1024 * 1024 - 4096, false),
            ("100 KiB com ObjStm", 100 * 1024, true),
            ("1 MiB com ObjStm", 1024 * 1024, true),
            ("4 MiB com ObjStm", 4 * 1024 * 1024 - 4096, true),
            (
                "pior caso: ~85 000 objectos, ~16 MiB descomprimidos",
                usize::MAX,
                true,
            ),
        ] {
            let b = pdf_de_medicao(alvo, objstm);
            let (r, m) = analisar_com(&b, limites::PASSOS_RESOLUCAO);
            assert_eq!(r, ResultadoPdf::SemConteudoActivoDetectado, "{nome}");
            let mut tempos = Vec::new();
            for _ in 0..7 {
                let t = std::time::Instant::now();
                std::hint::black_box(analisar_pdf(std::hint::black_box(&b)));
                tempos.push(t.elapsed());
            }
            tempos.sort();
            eprintln!(
                "[medir_pdf] {nome}: {} B, {} objectos, {} nós, {} KiB descomprimidos — mediana {:?}, máx {:?}",
                b.len(), m.resumos, m.nos, m.descomprimido / 1024, tempos[3], tempos[6]
            );
        }
    }

    /// Entradas no limite de cada orçamento, para medir o pico de memória (RSS) de cada uma num
    /// processo próprio: /usr/bin/time -l cargo test --release --lib -- --ignored --exact <teste>.
    fn entrada_de_memoria(caso: &str) -> Vec<u8> {
        match caso {
            "g1" => {
                let k = (limites::NOS_TOTAIS - 200) / 4;
                let objs: Vec<(u32, String)> = (0..4).map(|i| (4 + i, zeros(k))).collect();
                let r: Vec<(u32, &str)> = objs.iter().map(|(n, s)| (*n, s.as_str())).collect();
                doc("", "", &r)
            }
            "l1" => doc("", "", &[(4, &zeros(limites::NOS_POR_OBJECTO - 1))]),
            "g3" => {
                let membros = "4 0 R ".repeat(limites::REFS_CONTEXTO - 10);
                doc(
                    "",
                    &format!("/Annots [{membros}]"),
                    &[(4, "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] >>")],
                )
            }
            "g2" => {
                let mut d = doc_com("", "", &[]);
                for i in 0..limites::OBJECTOS - 3 {
                    d.orfao(10 + i as u32, "<< /A 1 0 R >>");
                }
                d.xref("/Root 1 0 R").bytes()
            }
            "descompressao" => {
                // Uma string opaca de ~15 MiB dentro de uma ObjStm (perto do orçamento de 16 MiB).
                let objeto = format!("({})", "a".repeat(15 * 1024 * 1024));
                let mut c = ComObjStm::new(&[]);
                c.normais
                    .push((3, b"<< /Type /Page /Parent 2 0 R >>".to_vec()));
                let cab = "4 0 ".to_string();
                c.cabecalho_objstm = Some(cab.clone());
                c.comprimidos = vec![(4, "")];
                c.dados_objstm = Some(zlib(format!("{cab}{objeto}").as_bytes()));
                c.construir()
            }
            "profundidade" => {
                let n = limites::PROFUNDIDADE;
                doc(
                    "",
                    "",
                    &[(4, &format!("{}{}", "[".repeat(n), "]".repeat(n)))],
                )
            }
            outro => panic!("caso desconhecido: {outro}"),
        }
    }

    fn medir_memoria(caso: &str, analisar: bool) {
        let b = entrada_de_memoria(caso);
        if analisar {
            let (r, m) = analisar_com(&b, limites::PASSOS_RESOLUCAO);
            eprintln!("[medir_memoria] {caso}: {} B, {r:?}, {m:?}", b.len());
            assert_eq!(r, ResultadoPdf::SemConteudoActivoDetectado, "{caso}");
        } else {
            eprintln!("[medir_memoria] {caso} (base, sem análise): {} B", b.len());
        }
        std::hint::black_box(&b);
    }

    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_g1() {
        medir_memoria("g1", true)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_g1_base() {
        medir_memoria("g1", false)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_l1() {
        medir_memoria("l1", true)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_l1_base() {
        medir_memoria("l1", false)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_g3() {
        medir_memoria("g3", true)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_g3_base() {
        medir_memoria("g3", false)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_g2() {
        medir_memoria("g2", true)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_g2_base() {
        medir_memoria("g2", false)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_descompressao() {
        medir_memoria("descompressao", true)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_descompressao_base() {
        medir_memoria("descompressao", false)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_profundidade() {
        medir_memoria("profundidade", true)
    }
    #[test]
    #[ignore = "medição de memória"]
    fn medir_memoria_profundidade_base() {
        medir_memoria("profundidade", false)
    }

    // ------------------------------------------------ robustez

    #[test]
    fn truncagens_nunca_sao_aceites() {
        for (nome, b) in corpus() {
            // Cortar só o EOL depois de %%EOF deixa o PDF válido; qualquer corte que atinja
            // %%EOF (ou antes) tem de ser recusado.
            let fim_eof = b.windows(5).rposition(|w| w == b"%%EOF").unwrap() + 5;
            for n in 0..fim_eof {
                assert_ne!(
                    analisar_pdf(&b[..n]),
                    ResultadoPdf::SemConteudoActivoDetectado,
                    "{nome} truncado em {n} bytes foi aceite"
                );
            }
        }
    }

    #[test]
    fn mutacoes_aleatorias_nunca_entram_em_panico() {
        let mut estado: u64 = 0xC0FF_EE11;
        let mut proximo = move || {
            estado = estado
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (estado >> 33) as usize
        };
        let mut amostras: Vec<Vec<u8>> = corpus().into_iter().map(|x| x.1).collect();
        amostras.push(com_objstm(&[
            (3, "<< /Type /Page /Parent 2 0 R >>"),
            (4, "<< /A << /S /GoTo >> >>"),
        ]));
        for original in amostras {
            for _ in 0..300 {
                let mut b = original.clone();
                for _ in 0..1 + proximo() % 4 {
                    let i = proximo() % b.len();
                    b[i] = proximo() as u8;
                }
                let _ = analisar_pdf(&b);
            }
        }
    }
}

// ================================================================ F4: escrita e compensação

mod escrita_f4 {
    use super::super::escrita::{guardar, guardar_com, Ganchos, ModoCommit, Ponto};
    use super::super::plataforma::{self, Armazenamento, Identidade};
    use super::super::{caminhos, Formato, TipoDocumento};
    use super::bd_nova;
    use crate::database::BaseDados;
    use crate::errors::ErroBd;
    use rusqlite::Connection;
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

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

    fn pdf() -> Vec<u8> {
        fixture("pdf/quartz_texto.pdf")
    }

    /// Insere um inscrito CAP0001/2026/<seq> e devolve o id.
    fn inscrito(bd: &BaseDados, seq: u32) -> i64 {
        bd.com_ligacao(|c| {
            c.execute(
                "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia,
                     nome_completo, data_nascimento, estudante, telefone_principal,
                     data_registo, registado_em)
                 VALUES (?1, 'CAP0001', 2026, ?2, 'Teste', '2000-01-01', 'nao', '900000000',
                     '2026-01-02', '2026-01-02 10:00:00')",
                rusqlite::params![format!("CAP0001/2026/{seq:05}"), seq],
            )?;
            Ok(c.last_insert_rowid())
        })
        .unwrap()
    }

    fn codigo<T: std::fmt::Debug>(r: Result<T, ErroBd>) -> &'static str {
        r.map(|_| "OK").unwrap_or_else(|e| e.codigo())
    }

    fn linhas(bd: &BaseDados) -> i64 {
        bd.com_ligacao(|c| Ok(c.query_row("SELECT count(*) FROM documentos", [], |r| r.get(0))?))
            .unwrap()
    }

    fn integridade_ok(bd: &BaseDados) {
        let r: String = bd
            .com_ligacao(|c| Ok(c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?))
            .unwrap();
        assert_eq!(r, "ok");
        // A ligação ficou utilizável (sem transacção pendurada).
        bd.com_ligacao(|c| {
            assert!(c.is_autocommit());
            Ok(())
        })
        .unwrap();
    }

    fn pasta_do(bd: &BaseDados, seq: u32) -> PathBuf {
        caminhos::pasta_documentos(bd).join(format!("CAP0001_2026_{seq:05}"))
    }

    /// Todos os ficheiros debaixo de `documentos/`, com conteúdo e identidade física.
    fn instantaneo(bd: &BaseDados) -> Vec<(PathBuf, Vec<u8>, Identidade)> {
        let mut v = Vec::new();
        let raiz = caminhos::pasta_documentos(bd);
        if !raiz.exists() {
            return v;
        }
        for p in fs::read_dir(&raiz).unwrap() {
            let p = p.unwrap().path();
            if p.is_dir() {
                for f in fs::read_dir(&p).unwrap() {
                    let f = f.unwrap().path();
                    let id = plataforma::identidade(&fs::File::open(&f).unwrap()).unwrap();
                    v.push((f.clone(), fs::read(&f).unwrap(), id));
                }
            }
        }
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    fn nomes(p: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(p)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    // ------------------------------------------------ sucesso

    #[test]
    fn sucesso_nos_quatro_formatos() {
        let (_t, bd) = bd_nova();
        let casos = [
            (
                1,
                TipoDocumento::Fotografia,
                fixture("imagens/rgb8.jpg"),
                Formato::Jpg,
            ),
            (2, TipoDocumento::Fotografia, png(), Formato::Png),
            (
                3,
                TipoDocumento::Fotografia,
                fixture("imagens/sem_perdas.webp"),
                Formato::Webp,
            ),
            (1, TipoDocumento::Bi, pdf(), Formato::Pdf),
        ];
        for (seq, tipo, bytes, formato) in casos {
            let id = if tipo == TipoDocumento::Bi {
                1
            } else {
                inscrito(&bd, seq)
            };
            let d = guardar(&bd, id, tipo, &bytes).unwrap();
            assert_eq!(d.formato, formato);
            assert_eq!(d.tamanho, bytes.len() as u64);
            let definitivo = pasta_do(&bd, seq).join(&d.nome_arquivo);
            assert_eq!(
                fs::read(&definitivo).unwrap(),
                bytes,
                "conteúdo igual byte a byte"
            );
            let (nome, caminho, fmt, tam): (String, String, String, i64) = bd
                .com_ligacao(|c| {
                    Ok(c.query_row(
                        "SELECT nome_arquivo, caminho_relativo, formato, tamanho_original FROM documentos WHERE id = ?1",
                        [d.id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )?)
                })
                .unwrap();
            assert_eq!(
                (nome, caminho, fmt, tam as u64),
                (
                    d.nome_arquivo.clone(),
                    d.caminho_relativo.clone(),
                    formato.extensao().to_string(),
                    d.tamanho
                )
            );
        }
        // A pasta do inscrito 1 foi reutilizada pelo BI; nenhum temporário ficou.
        assert_eq!(
            nomes(&pasta_do(&bd, 1)),
            ["ft_cap0001_2026_00001.jpg", "pdf_cap0001_2026_00001.pdf"]
        );
        assert_eq!(linhas(&bd), 4);
        integridade_ok(&bd);
    }

    // ------------------------------------------------ falhas antes de tocar no disco

    #[test]
    fn validacao_antes_de_qualquer_efeito() {
        let (_t, bd) = bd_nova();
        let id = inscrito(&bd, 1);
        let mut perigoso =
            b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /OpenAction << /S /JavaScript >> >>\nendobj\n"
                .to_vec();
        perigoso.extend_from_slice(format!("xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 1 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", perigoso.len()).as_bytes());
        assert_eq!(
            codigo(guardar(&bd, id, TipoDocumento::Fotografia, b"nao e imagem")),
            "DOC_FORMATO_DESCONHECIDO"
        );
        assert_eq!(
            codigo(guardar(&bd, id, TipoDocumento::Bi, &perigoso)),
            "DOC_PDF_CONTEUDO_ACTIVO"
        );
        assert_eq!(
            codigo(guardar(&bd, id, TipoDocumento::Bi, &png())),
            "DOC_FORMATO_INCOMPATIVEL"
        );
        assert!(
            !caminhos::pasta_documentos(&bd).exists(),
            "nada criado no disco"
        );
        assert_eq!(linhas(&bd), 0);
        integridade_ok(&bd);
    }

    #[test]
    fn inscrito_inexistente_e_documento_repetido() {
        let (_t, bd) = bd_nova();
        assert_eq!(
            codigo(guardar(&bd, 42, TipoDocumento::Fotografia, &png())),
            "DOC_INSCRITO_INEXISTENTE"
        );
        assert!(!caminhos::pasta_documentos(&bd).exists());
        let id = inscrito(&bd, 1);
        guardar(&bd, id, TipoDocumento::Fotografia, &png()).unwrap();
        let antes = instantaneo(&bd);
        let outro = fixture("imagens/rgb8.jpg");
        assert_eq!(
            codigo(guardar(&bd, id, TipoDocumento::Fotografia, &outro)),
            "DOC_JA_EXISTE"
        );
        assert_eq!(
            instantaneo(&bd),
            antes,
            "o original fica igual (conteúdo e identidade)"
        );
        assert_eq!(linhas(&bd), 1);
        integridade_ok(&bd);
    }

    #[test]
    fn conflito_no_disco_nunca_sobrescreve() {
        let (_t, bd) = bd_nova();
        let id = inscrito(&bd, 1);
        let pasta = caminhos::preparar_pasta_inscrito(
            &bd,
            &caminhos::NumeroInscricao::analisar("CAP0001/2026/00001").unwrap(),
        )
        .unwrap();
        fs::write(
            pasta.caminho.join("ft_cap0001_2026_00001.png"),
            b"preexistente",
        )
        .unwrap();
        let antes = instantaneo(&bd);
        assert_eq!(
            codigo(guardar(&bd, id, TipoDocumento::Fotografia, &png())),
            "DOC_CONFLITO"
        );
        assert_eq!(
            instantaneo(&bd),
            antes,
            "ficheiro existente intacto; temporário removido"
        );
        assert_eq!(linhas(&bd), 0, "linha revertida");
        assert!(pasta.caminho.exists(), "pasta pré-existente mantida");
        integridade_ok(&bd);
    }

    #[cfg(unix)]
    #[test]
    fn pasta_symlink_e_recusada_sem_efeitos() {
        let (_t, bd) = bd_nova();
        let fora = tempfile::TempDir::new().unwrap();
        std::os::unix::fs::symlink(fora.path(), caminhos::pasta_documentos(&bd)).unwrap();
        let id = inscrito(&bd, 1);
        assert_eq!(
            codigo(guardar(&bd, id, TipoDocumento::Fotografia, &png())),
            "DOC_CAMINHO_INVALIDO"
        );
        assert!(nomes(fora.path()).is_empty(), "nada criado fora da raiz");
        assert_eq!(linhas(&bd), 0);
        integridade_ok(&bd);
    }

    // ------------------------------------------------ injecção de falhas

    struct FalhaEm(Ponto);
    impl Ganchos for FalhaEm {
        fn em(&self, p: Ponto) -> io::Result<()> {
            if p == self.0 {
                Err(io::Error::other("falha injectada"))
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn falhas_em_cada_ponto_so_removem_o_que_a_operacao_criou() {
        for ponto in [
            Ponto::EscritaTemp,
            Ponto::EscritaParcial,
            Ponto::SyncTemp,
            Ponto::HardLink,
            Ponto::SyncPasta,
        ] {
            let (_t, bd) = bd_nova();
            // Inscrito 1 com uma fotografia já gravada (pasta pré-existente); inscrito 2 sem nada.
            let um = inscrito(&bd, 1);
            let dois = inscrito(&bd, 2);
            guardar(&bd, um, TipoDocumento::Fotografia, &png()).unwrap();
            let antes = instantaneo(&bd);

            // a) pasta pré-existente: BI do inscrito 1.
            let r = guardar_com(&bd, um, TipoDocumento::Bi, &pdf(), &FalhaEm(ponto));
            assert_eq!(codigo(r), "BD_ERRO_IO", "{ponto:?}");
            assert_eq!(
                instantaneo(&bd),
                antes,
                "{ponto:?}: documentos existentes intactos"
            );
            assert_eq!(
                nomes(&pasta_do(&bd, 1)),
                ["ft_cap0001_2026_00001.png"],
                "{ponto:?}: nada criado"
            );

            // b) pasta criada nesta operação: é removida.
            let r = guardar_com(
                &bd,
                dois,
                TipoDocumento::Fotografia,
                &png(),
                &FalhaEm(ponto),
            );
            assert_eq!(codigo(r), "BD_ERRO_IO", "{ponto:?}");
            assert!(
                !pasta_do(&bd, 2).exists(),
                "{ponto:?}: pasta criada agora removida"
            );
            assert_eq!(instantaneo(&bd), antes, "{ponto:?}");
            assert_eq!(linhas(&bd), 1, "{ponto:?}: só a linha anterior");
            integridade_ok(&bd);
        }
    }

    #[test]
    fn falha_ao_remover_o_temporario_nao_e_fatal() {
        let (_t, bd) = bd_nova();
        let id = inscrito(&bd, 1);
        let d = guardar_com(
            &bd,
            id,
            TipoDocumento::Fotografia,
            &png(),
            &FalhaEm(Ponto::RemoverTemp),
        )
        .unwrap();
        let ficheiros = nomes(&pasta_do(&bd, 1));
        assert!(ficheiros.contains(&d.nome_arquivo));
        assert!(
            ficheiros.iter().any(|n| n.starts_with(".tmp_")),
            "temporário fica para a verificação (F5)"
        );
        assert_eq!(linhas(&bd), 1);
        integridade_ok(&bd);
    }

    // ------------------------------------------------ modos de COMMIT

    enum Modo {
        FkDiferida,
        Revertido,
        Incerto,
        JaComitado,
    }
    struct Commit(Modo);
    impl Ganchos for Commit {
        fn antes_commit(&self, c: &Connection) -> ModoCommit {
            match self.0 {
                // Falha REAL do SQLite: FK diferida violada ⇒ o COMMIT é recusado e a
                // transacção continua aberta.
                Modo::FkDiferida => {
                    c.execute_batch(
                        "PRAGMA defer_foreign_keys = ON;
                         INSERT INTO documentos (inscrito_id, tipo_documento, nome_arquivo,
                             caminho_relativo, formato, tamanho_original, sha256)
                         VALUES (9999, 'BI', 'pdf_cap0001_2026_09999.pdf',
                             'CAP0001_2026_09999/pdf_cap0001_2026_09999.pdf', 'pdf', 1,
                             printf('%064d', 0));",
                    )
                    .unwrap();
                    ModoCommit::Real
                }
                Modo::Revertido => ModoCommit::Revertido,
                Modo::Incerto => ModoCommit::Incerto,
                // O COMMIT já aconteceu: o COMMIT da operação falha, mas a linha existe.
                Modo::JaComitado => {
                    c.execute_batch("COMMIT").unwrap();
                    ModoCommit::Real
                }
            }
        }
    }

    #[test]
    fn commit_falhado_real_e_revertido_compensam() {
        for (nome, modo) in [
            ("FK diferida (real)", Modo::FkDiferida),
            ("revertido", Modo::Revertido),
        ] {
            let (_t, bd) = bd_nova();
            let um = inscrito(&bd, 1);
            let dois = inscrito(&bd, 2);
            guardar(&bd, um, TipoDocumento::Fotografia, &png()).unwrap();
            let antes = instantaneo(&bd);
            let r = guardar_com(&bd, dois, TipoDocumento::Fotografia, &png(), &Commit(modo));
            assert!(r.is_err(), "{nome}");
            assert!(
                !pasta_do(&bd, 2).exists(),
                "{nome}: ficheiro e pasta desta operação removidos"
            );
            assert_eq!(instantaneo(&bd), antes, "{nome}: o resto intacto");
            assert_eq!(linhas(&bd), 1, "{nome}: nenhuma linha nova (nem a da FK)");
            integridade_ok(&bd);
        }
    }

    #[test]
    fn commit_incerto_nao_apaga_nada() {
        let (_t, bd) = bd_nova();
        let id = inscrito(&bd, 1);
        let r = guardar_com(
            &bd,
            id,
            TipoDocumento::Fotografia,
            &png(),
            &Commit(Modo::Incerto),
        );
        assert_eq!(codigo(r), "DOC_ESTADO_INCERTO");
        assert!(
            pasta_do(&bd, 1).join("ft_cap0001_2026_00001.png").exists(),
            "na dúvida, o ficheiro fica"
        );
        integridade_ok(&bd);
    }

    #[test]
    fn commit_com_erro_mas_registado_e_sucesso_efectivo() {
        let (_t, bd) = bd_nova();
        let id = inscrito(&bd, 1);
        let d = guardar_com(
            &bd,
            id,
            TipoDocumento::Fotografia,
            &png(),
            &Commit(Modo::JaComitado),
        )
        .unwrap();
        assert!(pasta_do(&bd, 1).join(&d.nome_arquivo).exists());
        assert_eq!(linhas(&bd), 1);
        integridade_ok(&bd);
    }

    // ------------------------------------------------ plataforma (F4)

    #[test]
    fn plataforma_remocao_e_classificacao() {
        let t = tempfile::TempDir::new().unwrap();
        let a = t.path().join("a");
        let f = plataforma::criar_temporario(&a).unwrap();
        let id_a = plataforma::identidade(&f).unwrap();
        drop(f);
        let b = t.path().join("b");
        fs::write(&b, b"outro").unwrap();
        // Identidade diferente: o ficheiro é preservado.
        assert!(!plataforma::remover_se_identico(&b, id_a).unwrap());
        assert_eq!(fs::read(&b).unwrap(), b"outro");
        assert!(plataforma::remover_se_identico(&a, id_a).unwrap());
        assert!(!a.exists());
        // Já não existe: não é erro.
        assert!(plataforma::remover_se_identico(&a, id_a).unwrap());
        plataforma::remover_com_tentativas(&a).unwrap();
        // Classificação do erro do hard_link.
        assert!(plataforma::sem_suporte_hard_link(&io::Error::from(
            io::ErrorKind::Unsupported
        )));
        assert!(!plataforma::sem_suporte_hard_link(&io::Error::from(
            io::ErrorKind::AlreadyExists
        )));
        #[cfg(target_os = "macos")]
        assert!(plataforma::sem_suporte_hard_link(
            &io::Error::from_raw_os_error(45)
        ));
        // Sync da pasta.
        assert!(plataforma::sincronizar_pasta(t.path()).is_ok());
        // Sem detecção em Unix (desenvolvimento): local.
        #[cfg(not(windows))]
        assert_eq!(
            plataforma::armazenamento(&fs::File::open(&b).unwrap(), t.path()),
            Armazenamento::Local
        );
    }

    // ------------------------------------------------ só Windows (corridos na validação Windows)

    /// Regras de classificação (lógica pura, corre em qualquer plataforma). NÃO prova o
    /// comportamento real da API Windows: isso fica para `windows_armazenamento_*`.
    #[test]
    fn classificacao_do_armazenamento() {
        use super::super::plataforma::{classificar, ConsultaRemota as C};
        let local = Path::new(r"\\?\C:\Users\x\AppData\Roaming\ao.sicuma.app");
        let casos: [(&str, &Path, C, Armazenamento); 11] = [
            (
                "local confirmado (87 + letra)",
                local,
                C::Erro(Some(87)),
                Armazenamento::Local,
            ),
            (
                "remoto por UNC verbatim",
                Path::new(r"\\?\UNC\servidor\partilha\x"),
                C::Erro(Some(87)),
                Armazenamento::Remoto,
            ),
            (
                "remoto por UNC simples",
                Path::new(r"\\servidor\partilha\x"),
                C::Erro(Some(87)),
                Armazenamento::Remoto,
            ),
            (
                "remoto por FileRemoteProtocolInfo",
                local,
                C::Sucesso,
                Armazenamento::Remoto,
            ),
            (
                "87 com raiz por GUID de volume",
                Path::new(r"\\?\Volume{01234567-89ab-cdef-0123-456789abcdef}\x"),
                C::Erro(Some(87)),
                Armazenamento::Indeterminado,
            ),
            (
                "87 com raiz não canónica",
                Path::new(r"C:\x"),
                C::Erro(Some(87)),
                Armazenamento::Indeterminado,
            ),
            (
                "87 com raiz de dispositivo",
                Path::new(r"\\.\C:\x"),
                C::Erro(Some(87)),
                Armazenamento::Indeterminado,
            ),
            (
                "acesso negado (5)",
                local,
                C::Erro(Some(5)),
                Armazenamento::Indeterminado,
            ),
            (
                "função inválida (1)",
                local,
                C::Erro(Some(1)),
                Armazenamento::Indeterminado,
            ),
            (
                "não suportado (50)",
                local,
                C::Erro(Some(50)),
                Armazenamento::Indeterminado,
            ),
            (
                "erro sem código",
                local,
                C::Erro(None),
                Armazenamento::Indeterminado,
            ),
        ];
        for (nome, raiz, consulta, esperado) in casos {
            assert_eq!(classificar(raiz, consulta), esperado, "{nome}");
        }
    }

    /// AGUARDA EXECUÇÃO EM WINDOWS (NTFS local): confirma que a API real produz `Local` (a
    /// hipótese é o erro 87 com a raiz em `\\?\X:\`) e as raízes UNC.
    #[cfg(windows)]
    #[test]
    fn windows_armazenamento_local_unc_e_indeterminado() {
        let t = tempfile::TempDir::new().unwrap();
        let p = t.path().join("x");
        fs::write(&p, b"x").unwrap();
        let f = fs::File::open(&p).unwrap();
        let raiz = fs::canonicalize(t.path()).unwrap();
        assert_eq!(
            plataforma::armazenamento(&f, &raiz),
            Armazenamento::Local,
            "temporário local (NTFS)"
        );
        assert_eq!(
            plataforma::armazenamento(&f, Path::new(r"\\?\UNC\servidor\partilha")),
            Armazenamento::Remoto
        );
        assert_eq!(
            plataforma::armazenamento(&f, Path::new(r"\\servidor\partilha")),
            Armazenamento::Remoto
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_remocao_com_tentativas_e_sync_da_pasta() {
        use std::os::windows::fs::OpenOptionsExt;
        let t = tempfile::TempDir::new().unwrap();
        let p = t.path().join("preso");
        fs::write(&p, b"x").unwrap();
        // Aberto sem partilha de remoção: violação de partilha persistente ⇒ erro depois de 3 tentativas.
        let preso = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&p)
            .unwrap();
        let inicio = std::time::Instant::now();
        assert!(plataforma::remover_com_tentativas(&p).is_err());
        assert!(
            inicio.elapsed() >= std::time::Duration::from_millis(100),
            "duas esperas de 50 ms"
        );
        drop(preso);
        plataforma::remover_com_tentativas(&p).unwrap();
        let r = plataforma::sincronizar_pasta(t.path()).unwrap();
        eprintln!("[SICUMA] sync da pasta no Windows: {r:?}");
    }
}

// ================================================================ F5: leitura e integridade

mod leitura_f5 {
    use super::super::escrita::guardar;
    use super::super::integridade::{verificar, Profundidade, TipoAnomalia, LIMITE_ANOMALIAS};
    use super::super::leitura::ler;
    use super::super::plataforma::{self, Identidade};
    use super::super::{caminhos, Formato, TipoDocumento};
    use super::bd_nova;
    use crate::database::{connection, BaseDados};
    use crate::errors::ErroBd;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn fixture(nome: &str) -> Vec<u8> {
        fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(nome),
        )
        .unwrap()
    }

    fn inscrito(bd: &BaseDados, seq: u32) -> i64 {
        bd.com_ligacao(|c| {
            c.execute(
                "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia,
                     nome_completo, data_nascimento, estudante, telefone_principal,
                     data_registo, registado_em)
                 VALUES (?1, 'CAP0001', 2026, ?2, 'Teste', '2000-01-01', 'nao', '900000000',
                     '2026-01-02', '2026-01-02 10:00:00')",
                rusqlite::params![format!("CAP0001/2026/{seq:05}"), seq],
            )?;
            Ok(c.last_insert_rowid())
        })
        .unwrap()
    }

    fn codigo<T: std::fmt::Debug>(r: Result<T, ErroBd>) -> &'static str {
        r.map(|_| "OK").unwrap_or_else(|e| e.codigo())
    }

    fn pasta_do(bd: &BaseDados, seq: u32) -> PathBuf {
        caminhos::pasta_documentos(bd).join(format!("CAP0001_2026_{seq:05}"))
    }

    /// Inscrito 1 com fotografia (PNG) e BI (PDF Quartz); inscrito 2 com fotografia (JPEG).
    fn cenario() -> (tempfile::TempDir, BaseDados) {
        let (t, bd) = bd_nova();
        let um = inscrito(&bd, 1);
        let dois = inscrito(&bd, 2);
        guardar(
            &bd,
            um,
            TipoDocumento::Fotografia,
            &fixture("imagens/rgb8.png"),
        )
        .unwrap();
        guardar(&bd, um, TipoDocumento::Bi, &fixture("pdf/quartz_texto.pdf")).unwrap();
        guardar(
            &bd,
            dois,
            TipoDocumento::Fotografia,
            &fixture("imagens/rgb8.jpg"),
        )
        .unwrap();
        (t, bd)
    }

    fn tipos(bd: &BaseDados, p: Profundidade) -> Vec<(TipoAnomalia, String)> {
        let r = verificar(bd, p).unwrap();
        r.anomalias
            .iter()
            .map(|a| (a.tipo, a.caminho_relativo.clone()))
            .collect()
    }

    // ------------------------------------------------ leitura

    #[test]
    fn leitura_devolve_os_bytes_originais() {
        let (_t, bd) = bd_nova();
        let casos = [
            (
                1,
                TipoDocumento::Fotografia,
                "imagens/rgb8.jpg",
                Formato::Jpg,
            ),
            (
                2,
                TipoDocumento::Fotografia,
                "imagens/rgb8.png",
                Formato::Png,
            ),
            (
                3,
                TipoDocumento::Fotografia,
                "imagens/sem_perdas.webp",
                Formato::Webp,
            ),
            (1, TipoDocumento::Bi, "pdf/quartz_texto.pdf", Formato::Pdf),
        ];
        for (seq, tipo, f, formato) in casos {
            let id = if tipo == TipoDocumento::Bi {
                1
            } else {
                inscrito(&bd, seq)
            };
            let bytes = fixture(f);
            guardar(&bd, id, tipo, &bytes).unwrap();
            let lido = ler(&bd, id, tipo).unwrap();
            assert_eq!((lido.formato, lido.bytes), (formato, bytes), "{f}");
        }
    }

    #[test]
    fn leitura_recusa_documentos_inexistentes_ou_alterados() {
        let (_t, bd) = cenario();
        let foto = pasta_do(&bd, 1).join("ft_cap0001_2026_00001.png");
        let bi = pasta_do(&bd, 1).join("pdf_cap0001_2026_00001.pdf");
        assert_eq!(codigo(ler(&bd, 2, TipoDocumento::Bi)), "DOC_INEXISTENTE");
        assert_eq!(
            codigo(ler(&bd, 99, TipoDocumento::Fotografia)),
            "DOC_INEXISTENTE"
        );

        // Tamanho alterado.
        let original = fs::read(&foto).unwrap();
        fs::write(&foto, &original[..original.len() - 1]).unwrap();
        assert_eq!(
            codigo(ler(&bd, 1, TipoDocumento::Fotografia)),
            "DOC_INCONSISTENTE"
        );
        // Mesmo tamanho, outro formato (bytes de JPEG no lugar do PNG).
        let mut outro = fixture("imagens/rgb8.jpg");
        outro.resize(original.len(), 0);
        fs::write(&foto, &outro).unwrap();
        assert_eq!(
            codigo(ler(&bd, 1, TipoDocumento::Fotografia)),
            "DOC_INCONSISTENTE"
        );
        // Ficheiro apagado.
        fs::remove_file(&foto).unwrap();
        assert_eq!(
            codigo(ler(&bd, 1, TipoDocumento::Fotografia)),
            "DOC_EM_FALTA"
        );

        // R1: PDF com JavaScript injectado e o MESMO tamanho ⇒ recusado ao ler.
        let mut pdf = fs::read(&bi).unwrap();
        // Dentro da string /Producer do Quartz: fecha a string, injecta um gatilho /AA com
        // /S /Launch (A3) e reabre a string; o tamanho e o equilíbrio de parênteses mantêm-se.
        let alvo = b"(macOS";
        let i = pdf.windows(alvo.len()).position(|w| w == alvo).unwrap() + 1;
        let injeccao = b")/AA<</O<</S/Launch>>>>(";
        pdf[i..i + injeccao.len()].copy_from_slice(injeccao);
        let len = pdf.len();
        fs::write(&bi, &pdf).unwrap();
        assert_eq!(fs::metadata(&bi).unwrap().len() as usize, len);
        assert!(matches!(
            super::super::pdf::analisar_pdf(&pdf),
            super::super::pdf::ResultadoPdf::ConteudoActivo(_)
        ));
        assert_eq!(codigo(ler(&bd, 1, TipoDocumento::Bi)), "DOC_INCONSISTENTE");
    }

    #[cfg(unix)]
    #[test]
    fn leitura_nao_segue_symlinks() {
        use std::os::unix::fs::symlink;
        let (_t, bd) = cenario();
        // Ficheiro definitivo substituído por um symlink para uma cópia idêntica fora da raiz.
        let foto = pasta_do(&bd, 2).join("ft_cap0001_2026_00002.jpg");
        let fora = tempfile::TempDir::new().unwrap();
        let copia = fora.path().join("copia.jpg");
        fs::copy(&foto, &copia).unwrap();
        fs::remove_file(&foto).unwrap();
        symlink(&copia, &foto).unwrap();
        assert_eq!(
            codigo(ler(&bd, 2, TipoDocumento::Fotografia)),
            "DOC_INCONSISTENTE"
        );
        // Pasta do inscrito substituída por um symlink.
        let pasta = pasta_do(&bd, 1);
        let movida = fora.path().join("pasta");
        fs::rename(&pasta, &movida).unwrap();
        symlink(&movida, &pasta).unwrap();
        assert_eq!(
            codigo(ler(&bd, 1, TipoDocumento::Fotografia)),
            "DOC_CAMINHO_INVALIDO"
        );
    }

    #[test]
    fn abrir_sem_seguir_classifica_correctamente() {
        let t = tempfile::TempDir::new().unwrap();
        let f = t.path().join("f");
        fs::write(&f, b"x").unwrap();
        assert!(plataforma::abrir_sem_seguir(&f).is_ok());
        assert!(matches!(
            plataforma::abrir_sem_seguir(&t.path().join("nao")),
            Err(plataforma::Abertura::EmFalta)
        ));
        assert!(matches!(
            plataforma::abrir_sem_seguir(t.path()),
            Err(plataforma::Abertura::NaoRegular)
        ));
        #[cfg(unix)]
        {
            let l = t.path().join("l");
            std::os::unix::fs::symlink(&f, &l).unwrap();
            assert!(matches!(
                plataforma::abrir_sem_seguir(&l),
                Err(plataforma::Abertura::NaoRegular)
            ));
        }
    }

    // ------------------------------------------------ integridade

    #[test]
    fn integridade_sem_anomalias_nos_dois_modos() {
        let (_t, bd) = cenario();
        guardar(&bd, 2, TipoDocumento::Bi, &fixture("pdf/quartz_texto.pdf")).unwrap();
        for p in [Profundidade::Rapida, Profundidade::Completa] {
            let r = verificar(&bd, p).unwrap();
            assert!(r.sem_anomalias(), "{p:?}: {:?}", r.anomalias);
            assert_eq!((r.registos, r.ficheiros), (4, 4));
            assert!(!r.truncado);
        }
        // Sem documentos/ nem registos: também sem anomalias.
        let (_t, vazia) = bd_nova();
        assert!(verificar(&vazia, Profundidade::Rapida)
            .unwrap()
            .sem_anomalias());
    }

    #[test]
    fn integridade_detecta_cada_anomalia() {
        let (_t, bd) = cenario();
        let docs = caminhos::pasta_documentos(&bd);
        let p1 = pasta_do(&bd, 1);
        let p2 = pasta_do(&bd, 2);
        // RegistoSemFicheiro
        fs::remove_file(p2.join("ft_cap0001_2026_00002.jpg")).unwrap();
        // FicheiroSemRegisto (na pasta de um inscrito e na raiz de documentos/)
        fs::write(p1.join("intruso.txt"), b"x").unwrap();
        fs::write(docs.join("solto.bin"), b"x").unwrap();
        // TemporarioAbandonado
        fs::write(p1.join(".tmp_ft_cap0001_2026_00001.png_1_1"), b"x").unwrap();
        // PastaDesconhecida (padrão inválido e número sem inscrito)
        fs::create_dir(docs.join("outra")).unwrap();
        fs::create_dir(docs.join("CAP0001_2026_00099")).unwrap();
        // PastaIncompleta: pasta de inscrito sem nenhum ficheiro registado
        let tres = inscrito(&bd, 3);
        let _ = tres;
        fs::create_dir(pasta_do(&bd, 3)).unwrap();
        // TamanhoDivergente
        let foto1 = p1.join("ft_cap0001_2026_00001.png");
        let mut b = fs::read(&foto1).unwrap();
        b.push(0);
        fs::write(&foto1, &b).unwrap();
        let r = verificar(&bd, Profundidade::Rapida).unwrap();
        let c = |t| r.contagem(t);
        assert_eq!(c(TipoAnomalia::RegistoSemFicheiro), 1);
        assert_eq!(c(TipoAnomalia::FicheiroSemRegisto), 2);
        assert_eq!(c(TipoAnomalia::TemporarioAbandonado), 1);
        assert_eq!(c(TipoAnomalia::PastaDesconhecida), 2);
        // Pasta 2 ficou sem o seu ficheiro registado; pasta 3 está vazia.
        assert_eq!(c(TipoAnomalia::PastaIncompleta), 2);
        assert_eq!(c(TipoAnomalia::TamanhoDivergente), 1);
        assert!(
            r.anomalias
                .iter()
                .all(|a| !a.caminho_relativo.starts_with('/')),
            "só caminhos relativos"
        );
        assert!(r
            .anomalias
            .iter()
            .any(|a| a.tipo == TipoAnomalia::RegistoSemFicheiro
                && a.caminho_relativo == "CAP0001_2026_00002/ft_cap0001_2026_00002.jpg"
                && a.inscrito_id == Some(2)));
    }

    #[test]
    fn integridade_formato_e_estrutura() {
        let (_t, bd) = cenario();
        let foto2 = pasta_do(&bd, 2).join("ft_cap0001_2026_00002.jpg");
        let tamanho = fs::metadata(&foto2).unwrap().len() as usize;
        // Mesmo tamanho, assinatura PNG ⇒ FormatoDivergente (nos dois modos).
        let mut png = fixture("imagens/rgb8.png");
        png.resize(tamanho, 0);
        fs::write(&foto2, &png).unwrap();
        assert_eq!(
            tipos(&bd, Profundidade::Rapida),
            vec![
                // O inscrito 2 do cenário não tem BI.
                (
                    TipoAnomalia::InscritoSemBi,
                    "CAP0001_2026_00002".to_string()
                ),
                (
                    TipoAnomalia::FormatoDivergente,
                    "CAP0001_2026_00002/ft_cap0001_2026_00002.jpg".to_string()
                )
            ]
        );
        // Assinatura certa mas estrutura corrompida ⇒ só o modo Completo a detecta.
        let mut jpg = fixture("imagens/rgb8.jpg");
        jpg.resize(tamanho, 0);
        let meio = 200;
        jpg[meio] = 0x00; // corrompe um segmento
        jpg[meio + 1] = 0x00;
        fs::write(&foto2, &jpg).unwrap();
        let rapido = verificar(&bd, Profundidade::Rapida).unwrap();
        let completo = verificar(&bd, Profundidade::Completa).unwrap();
        assert_eq!(rapido.contagem(TipoAnomalia::EstruturaInvalida), 0);
        assert_eq!(completo.contagem(TipoAnomalia::EstruturaInvalida), 1);
    }

    #[cfg(unix)]
    #[test]
    fn integridade_leitura_falhada_e_elementos_nao_regulares() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let (_t, bd) = cenario();
        let foto = pasta_do(&bd, 1).join("ft_cap0001_2026_00001.png");
        fs::set_permissions(&foto, fs::Permissions::from_mode(0o000)).unwrap();
        let r = verificar(&bd, Profundidade::Rapida).unwrap();
        fs::set_permissions(&foto, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(r.contagem(TipoAnomalia::LeituraFalhou), 1);
        // Symlinks dentro de documentos/ são reportados e nunca seguidos.
        let fora = tempfile::TempDir::new().unwrap();
        fs::write(fora.path().join("alvo"), b"x").unwrap();
        symlink(fora.path().join("alvo"), pasta_do(&bd, 1).join("ligacao")).unwrap();
        symlink(
            fora.path(),
            caminhos::pasta_documentos(&bd).join("CAP0001_2026_00009"),
        )
        .unwrap();
        let r = verificar(&bd, Profundidade::Rapida).unwrap();
        assert_eq!(r.contagem(TipoAnomalia::ElementoNaoRegular), 2);
        assert_eq!(fs::read(fora.path().join("alvo")).unwrap(), b"x");
    }

    /// Ficheiros (caminho, conteúdo, identidade), bytes de sicuma.db e bytes do -wal.
    type Instantaneo = (Vec<(PathBuf, Vec<u8>, Identidade)>, Vec<u8>, Vec<u8>);

    /// Snapshot do disco (conteúdo + identidade) e dos bytes de sicuma.db / -wal.
    fn instantaneo(bd: &BaseDados, raiz: &Path) -> Instantaneo {
        let mut v = Vec::new();
        let mut pilha = vec![caminhos::pasta_documentos(bd)];
        while let Some(p) = pilha.pop() {
            for e in fs::read_dir(&p).unwrap() {
                let e = e.unwrap().path();
                if fs::symlink_metadata(&e).unwrap().is_dir() {
                    pilha.push(e);
                } else if plataforma::e_ficheiro_real(&e).unwrap() {
                    let id = plataforma::identidade(&fs::File::open(&e).unwrap()).unwrap();
                    v.push((e.clone(), fs::read(&e).unwrap(), id));
                }
            }
        }
        v.sort_by(|a, b| a.0.cmp(&b.0));
        let db = connection::caminho_bd(raiz);
        let wal = fs::read(db.with_extension("db-wal")).unwrap_or_default();
        (v, fs::read(&db).unwrap(), wal)
    }

    #[test]
    fn verificacao_e_estritamente_de_leitura() {
        let (t, bd) = cenario();
        fs::write(pasta_do(&bd, 1).join(".tmp_x_1_1"), b"x").unwrap();
        fs::remove_file(pasta_do(&bd, 2).join("ft_cap0001_2026_00002.jpg")).unwrap();
        let antes = instantaneo(&bd, t.path());
        for p in [Profundidade::Rapida, Profundidade::Completa] {
            let r = verificar(&bd, p).unwrap();
            assert!(!r.sem_anomalias());
            assert_eq!(
                instantaneo(&bd, t.path()),
                antes,
                "{p:?}: disco e BD inalterados"
            );
        }
        let _ = ler(&bd, 1, TipoDocumento::Bi).unwrap();
        assert_eq!(
            instantaneo(&bd, t.path()),
            antes,
            "leitura também não altera nada"
        );
    }

    /// RegistoIncoerente pelo mecanismo real de integridade. A incoerência é preparada SÓ na BD
    /// temporária deste teste: dentro de uma transacção, o trigger de imutabilidade é removido,
    /// o formato registado passa de `png` para `jpg` (permitido pelos CHECK para fotografias,
    /// mas incoerente com o nome `.png`) e o trigger é recriado com o SQL original. O esquema e
    /// as protecções ficam como estavam; o código de produção não é tocado.
    #[test]
    fn integridade_detecta_registo_incoerente() {
        let (t, bd) = bd_nova();
        let id = inscrito(&bd, 1);
        guardar(
            &bd,
            id,
            TipoDocumento::Fotografia,
            &fixture("imagens/rgb8.png"),
        )
        .unwrap();
        guardar(&bd, id, TipoDocumento::Bi, &fixture("pdf/quartz_texto.pdf")).unwrap();
        assert!(verificar(&bd, Profundidade::Completa)
            .unwrap()
            .sem_anomalias());

        bd.com_ligacao(|c| {
            let sql_trigger: String = c.query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = 'trg_documentos_imutavel'",
                [],
                |r| r.get(0),
            )?;
            let tx = c.transaction()?;
            tx.execute_batch("DROP TRIGGER trg_documentos_imutavel")?;
            let n = tx.execute("UPDATE documentos SET formato = 'jpg' WHERE inscrito_id = ?1 AND tipo_documento = 'fotografia'", [id])?;
            assert_eq!(n, 1);
            tx.execute_batch(&sql_trigger)?;
            tx.commit()?;
            // As protecções voltaram: esquema completo e UPDATE de novo recusado.
            crate::database::schema::verificar(c)?;
            let recusado = c.execute("UPDATE documentos SET formato = 'png' WHERE inscrito_id = ?1", [id]);
            assert!(recusado.unwrap_err().to_string().contains("SICUMA:IMUTAVEL"));
            Ok(())
        })
        .unwrap();

        let antes = instantaneo(&bd, t.path());
        for p in [Profundidade::Rapida, Profundidade::Completa] {
            let r = verificar(&bd, p).unwrap();
            assert_eq!(r.contagem(TipoAnomalia::RegistoIncoerente), 1, "{p:?}");
            assert_eq!(
                r.contagens.values().sum::<u64>(),
                1,
                "{p:?}: só esta anomalia"
            );
            assert_eq!(r.anomalias.len(), 1);
            let a = &r.anomalias[0];
            assert_eq!(a.tipo, TipoAnomalia::RegistoIncoerente);
            assert_eq!(
                a.caminho_relativo,
                "CAP0001_2026_00001/ft_cap0001_2026_00001.png"
            );
            assert_eq!(a.inscrito_id, Some(id));
            assert!(!Path::new(&a.caminho_relativo).is_absolute());
            assert!(!a.caminho_relativo.contains(&*t.path().to_string_lossy()));
            eprintln!("[SICUMA] {p:?}: {:?}", r.anomalias);
        }
        // Só leitura: disco e bytes da BD iguais, e a incoerência continua lá.
        assert_eq!(instantaneo(&bd, t.path()), antes);
        let formato: String = bd
            .com_ligacao(|c| {
                Ok(c.query_row(
                    "SELECT formato FROM documentos WHERE inscrito_id = ?1 AND tipo_documento = 'fotografia'",
                    [id],
                    |r| r.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(formato, "jpg");
        // A leitura também recusa o documento incoerente.
        assert_eq!(
            codigo(ler(&bd, id, TipoDocumento::Fotografia)),
            "DOC_INCONSISTENTE"
        );
    }

    #[test]
    fn lista_de_anomalias_limitada_com_contagens_completas() {
        let (_t, bd) = cenario();
        let docs = caminhos::pasta_documentos(&bd);
        let total = LIMITE_ANOMALIAS + 5;
        for i in 0..total {
            fs::write(docs.join(format!("solto_{i}")), b"").unwrap();
        }
        let r = verificar(&bd, Profundidade::Rapida).unwrap();
        assert_eq!(r.contagem(TipoAnomalia::FicheiroSemRegisto), total as u64);
        assert_eq!(r.anomalias.len(), LIMITE_ANOMALIAS);
        assert!(r.truncado);
    }

    #[cfg(windows)]
    #[test]
    fn windows_abrir_sem_seguir_recusa_junction_e_symlink() {
        // AGUARDA EXECUÇÃO EM WINDOWS.
        let t = tempfile::TempDir::new().unwrap();
        let alvo = t.path().join("alvo");
        fs::create_dir(&alvo).unwrap();
        let j = t.path().join("j");
        let s = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&j)
            .arg(&alvo)
            .output()
            .unwrap();
        assert!(s.status.success());
        let recusado = |p: &Path| {
            let r = plataforma::abrir_sem_seguir(p);
            assert!(
                matches!(r, Err(plataforma::Abertura::NaoRegular)),
                "{}: {r:?}",
                p.display()
            );
        };
        recusado(&alvo);
        recusado(&j);

        let ficheiro = t.path().join("ficheiro");
        fs::write(&ficheiro, b"x").unwrap();
        assert!(plataforma::abrir_sem_seguir(&ficheiro).is_ok());
        let ligacao = t.path().join("ligacao");
        match std::os::windows::fs::symlink_file(&ficheiro, &ligacao) {
            Ok(()) => recusado(&ligacao),
            // ERROR_PRIVILEGE_NOT_HELD: criar symlinks exige Modo de Programador ou administrador.
            Err(e) if e.raw_os_error() == Some(1314) => {
                eprintln!("[SICUMA] caso do symlink NÃO testado: sem privilégio para o criar")
            }
            Err(e) => panic!("symlink_file: {e}"),
        }
    }
}

// ================================================================ Etapa 04, F1: gravação componível

mod gravacao_e04 {
    use super::super::escrita::{gravar_com, Ganchos, ModoCommit, Ponto, SemGanchos};
    use super::super::integridade::{verificar, Profundidade};
    use super::super::{caminhos, DocumentoGuardado, Formato, TipoDocumento};
    use super::bd_nova;
    use crate::database::BaseDados;
    use crate::errors::ErroBd;
    use rusqlite::Connection;
    use std::cell::Cell;
    use std::fs;
    use std::io;
    use std::path::PathBuf;

    fn fixture(nome: &str) -> Vec<u8> {
        fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(nome),
        )
        .unwrap()
    }

    /// INSERT do inscrito DENTRO da transacção da gravação, como fará o cadastro.
    fn inserir(c: &Connection) -> Result<i64, ErroBd> {
        c.execute(
            "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia,
                 nome_completo, data_nascimento, estudante, telefone_principal,
                 data_registo, registado_em)
             VALUES ('CAP0001/2026/00001', 'CAP0001', 2026, 1, 'Teste', '2000-01-01', 'nao',
                 '900000000', '2026-01-02', '2026-01-02 10:00:00')",
            [],
        )?;
        Ok(c.last_insert_rowid())
    }

    fn gravar<G: Ganchos>(bd: &BaseDados, g: &G) -> Result<Vec<DocumentoGuardado>, ErroBd> {
        let (foto, bi) = (fixture("imagens/rgb8.png"), fixture("pdf/quartz_texto.pdf"));
        gravar_com(
            bd,
            inserir,
            &[
                (TipoDocumento::Fotografia, Formato::Png, &foto),
                (TipoDocumento::Bi, Formato::Pdf, &bi),
            ],
            g,
        )
    }

    /// (inscritos, documentos) registados.
    fn totais(bd: &BaseDados) -> (i64, i64) {
        bd.com_ligacao(|c| {
            Ok(c.query_row(
                "SELECT (SELECT count(*) FROM inscritos), (SELECT count(*) FROM documentos)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?)
        })
        .unwrap()
    }

    fn pasta(bd: &BaseDados) -> PathBuf {
        caminhos::pasta_documentos(bd).join("CAP0001_2026_00001")
    }

    fn sem_efeitos(bd: &BaseDados, contexto: &str) {
        assert_eq!(totais(bd), (0, 0), "{contexto}: nenhuma linha");
        assert!(!pasta(bd).exists(), "{contexto}: pasta removida");
    }

    #[test]
    fn inscrito_e_dois_documentos_numa_so_transaccao() {
        let (_t, bd) = bd_nova();
        let docs = gravar(&bd, &SemGanchos).unwrap();
        assert_eq!(docs.len(), 2);
        assert_eq!(totais(&bd), (1, 2));
        assert_eq!(fs::read_dir(pasta(&bd)).unwrap().count(), 2);
        assert!(verificar(&bd, Profundidade::Completa)
            .unwrap()
            .sem_anomalias());
    }

    /// Falha na n-ésima passagem por um ponto (1 = fotografia, 2 = BI).
    struct FalhaNa {
        ponto: Ponto,
        vez: u32,
        vistas: Cell<u32>,
    }
    impl Ganchos for FalhaNa {
        fn em(&self, p: Ponto) -> io::Result<()> {
            if p == self.ponto {
                self.vistas.set(self.vistas.get() + 1);
                if self.vistas.get() == self.vez {
                    return Err(io::Error::other("falha injectada"));
                }
            }
            Ok(())
        }
    }

    #[test]
    fn falha_em_qualquer_documento_reverte_tudo() {
        let mut casos: Vec<(Ponto, u32)> = vec![(Ponto::SyncPastaMae, 1)];
        for ponto in [
            Ponto::EscritaTemp,
            Ponto::EscritaParcial,
            Ponto::SyncTemp,
            Ponto::HardLink,
            Ponto::SyncPasta,
        ] {
            casos.extend([(ponto, 1), (ponto, 2)]);
        }
        for (ponto, vez) in casos {
            let contexto = format!("{ponto:?}, documento {vez}");
            let (_t, bd) = bd_nova();
            let g = FalhaNa {
                ponto,
                vez,
                vistas: Cell::new(0),
            };
            assert_eq!(gravar(&bd, &g).unwrap_err().codigo(), "BD_ERRO_IO");
            assert_eq!(g.vistas.get(), vez, "{contexto}: o ponto foi atingido");
            sem_efeitos(&bd, &contexto);
            // O mesmo número volta a ser possível: não ficou nenhum resíduo.
            gravar(&bd, &SemGanchos).unwrap();
        }
    }

    #[test]
    fn sync_das_pastas_mae_so_quando_a_pasta_e_nova() {
        let (_t, bd) = bd_nova();
        let g = FalhaNa {
            ponto: Ponto::SyncPastaMae,
            vez: 0, // só conta
            vistas: Cell::new(0),
        };
        gravar(&bd, &g).unwrap();
        assert_eq!(g.vistas.get(), 1, "uma vez para os dois documentos");
    }

    #[test]
    fn erro_ao_inserir_o_inscrito_nao_toca_no_disco() {
        let (_t, bd) = bd_nova();
        let foto = fixture("imagens/rgb8.png");
        let r = gravar_com(
            &bd,
            |c| {
                inserir(c)?;
                Err(ErroBd::Sql("falha depois do INSERT".into()))
            },
            &[(TipoDocumento::Fotografia, Formato::Png, &foto)],
            &SemGanchos,
        );
        assert_eq!(r.unwrap_err().codigo(), "BD_ERRO");
        assert_eq!(totais(&bd), (0, 0));
        assert!(!caminhos::pasta_documentos(&bd).exists());
    }

    struct Commit(ModoCommit, &'static str);
    impl Ganchos for Commit {
        fn antes_commit(&self, c: &Connection) -> ModoCommit {
            c.execute_batch(self.1).unwrap();
            self.0
        }
    }

    #[test]
    fn commit_falhado_com_dois_documentos() {
        // Revertido: compensa os dois.
        let (_t, bd) = bd_nova();
        assert!(gravar(&bd, &Commit(ModoCommit::Revertido, "")).is_err());
        sem_efeitos(&bd, "revertido");

        // Incerto: não apaga nada.
        let (_t, bd) = bd_nova();
        let r = gravar(&bd, &Commit(ModoCommit::Incerto, ""));
        assert_eq!(r.unwrap_err().codigo(), "DOC_ESTADO_INCERTO");
        assert_eq!(fs::read_dir(pasta(&bd)).unwrap().count(), 2);

        // Erro no COMMIT mas tudo registado: sucesso efectivo.
        let (_t, bd) = bd_nova();
        let docs = gravar(&bd, &Commit(ModoCommit::Real, "COMMIT")).unwrap();
        assert_eq!((docs.len(), totais(&bd)), (2, (1, 2)));
    }

    #[test]
    fn transaccao_pendente_e_recusada_ate_reabrir() {
        let (t, bd) = bd_nova();
        bd.com_ligacao(|c| {
            c.execute_batch("BEGIN IMMEDIATE")?;
            inserir(c)
        })
        .unwrap();
        let r = bd.com_ligacao(|c| {
            Ok(c.query_row("SELECT count(*) FROM inscritos", [], |r| r.get::<_, i64>(0))?)
        });
        assert_eq!(r.unwrap_err().codigo(), "DOC_ESTADO_INCERTO");
        assert_eq!(
            gravar(&bd, &SemGanchos).unwrap_err().codigo(),
            "DOC_ESTADO_INCERTO"
        );
        assert!(!caminhos::pasta_documentos(&bd).exists());
        drop(bd);
        let bd = BaseDados::abrir(t.path()).unwrap();
        assert_eq!(totais(&bd), (0, 0), "o SQLite reverteu ao reabrir");
        gravar(&bd, &SemGanchos).unwrap();
    }
}

// ================================================================ Etapa 04, F2: SHA-256

mod sha256_e04 {
    use super::super::escrita::guardar;
    use super::super::integridade::{verificar, Profundidade, TipoAnomalia};
    use super::super::leitura::ler;
    use super::super::{caminhos, imagens, sha256_hex, TipoDocumento};
    use super::bd_nova;
    use crate::database::{connection, migrations, BaseDados};
    use rusqlite::Connection;
    use std::fs;
    use std::path::PathBuf;

    const FOTO: &str = "CAP0001_2026_00001/ft_cap0001_2026_00001.jpg";

    fn jpg() -> Vec<u8> {
        fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/imagens/rgb8.jpg"))
            .unwrap()
    }

    fn inserir_inscrito(c: &Connection) {
        c.execute(
            "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia,
                 nome_completo, data_nascimento, estudante, telefone_principal,
                 data_registo, registado_em)
             VALUES ('CAP0001/2026/00001', 'CAP0001', 2026, 1, 'Teste', '2000-01-01', 'nao',
                 '900000000', '2026-01-02', '2026-01-02 10:00:00')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn vectores_conhecidos() {
        // FIPS 180-4.
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn ficheiro_valido_trocado_com_o_mesmo_tamanho_e_detectado() {
        let (_t, bd) = bd_nova();
        bd.com_ligacao(|c| {
            inserir_inscrito(c);
            Ok(())
        })
        .unwrap();
        let original = jpg();
        guardar(&bd, 1, TipoDocumento::Fotografia, &original).unwrap();
        let pdf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pdf");
        let pdf = fs::read(pdf.join("quartz_texto.pdf")).unwrap();
        guardar(&bd, 1, TipoDocumento::Bi, &pdf).unwrap();
        let registado: String = bd
            .com_ligacao(|c| {
                Ok(c.query_row(
                    "SELECT sha256 FROM documentos WHERE formato = 'jpg'",
                    [],
                    |r| r.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(registado, sha256_hex(&original));
        assert!(verificar(&bd, Profundidade::Completa)
            .unwrap()
            .sem_anomalias());

        // Um só bit alterado nos dados da imagem: mesmo tamanho e ainda aceite pelo validador.
        let mut trocado = original.clone();
        let i = (original.len() / 2..original.len() - 2)
            .rev()
            .find(|&i| {
                let mut t = original.clone();
                t[i] ^= 1;
                imagens::validar_fotografia(&t).is_ok()
            })
            .expect("um bit alterado que o validador não detecta");
        trocado[i] ^= 1;
        let ficheiro = caminhos::pasta_documentos(&bd).join(FOTO);
        fs::write(&ficheiro, &trocado).unwrap();

        let e = ler(&bd, 1, TipoDocumento::Fotografia).unwrap_err();
        assert_eq!(e.codigo(), "DOC_INCONSISTENTE");
        assert!(e.to_string().contains("SHA-256"), "motivo exacto: {e}");
        let r = verificar(&bd, Profundidade::Completa).unwrap();
        assert_eq!(r.contagem(TipoAnomalia::ConteudoDivergente), 1);
        assert_eq!(r.contagens.values().sum::<u64>(), 1);
        // O modo Rápido não lê o conteúdo: limitação documentada.
        assert!(verificar(&bd, Profundidade::Rapida)
            .unwrap()
            .sem_anomalias());

        fs::write(&ficheiro, &original).unwrap();
        assert_eq!(
            ler(&bd, 1, TipoDocumento::Fotografia).unwrap().bytes,
            original
        );
    }

    #[test]
    fn migracao_1_para_2_preserva_documentos_antigos_e_assinala_os() {
        let t = tempfile::TempDir::new().unwrap();
        let foto = jpg();
        {
            let mut c = connection::abrir(t.path(), 1).unwrap();
            migrations::aplicar(&mut c, &migrations::MIGRACOES[..1]).unwrap();
            inserir_inscrito(&c);
            c.execute(
                "INSERT INTO documentos (inscrito_id, tipo_documento, nome_arquivo,
                     caminho_relativo, formato, tamanho_original)
                 VALUES (1, 'fotografia', 'ft_cap0001_2026_00001.jpg', ?1, 'jpg', ?2)",
                rusqlite::params![FOTO, foto.len() as i64],
            )
            .unwrap();
            let ficheiro = t.path().join("documentos").join(FOTO);
            fs::create_dir_all(ficheiro.parent().unwrap()).unwrap();
            fs::write(&ficheiro, &foto).unwrap();
        }
        let bd = BaseDados::abrir(t.path()).unwrap();
        bd.com_ligacao(|c| {
            assert_eq!(migrations::versao_actual(c)?, migrations::ULTIMA_VERSAO);
            let linha: (String, i64, Option<String>) = c.query_row(
                "SELECT caminho_relativo, tamanho_original, sha256 FROM documentos",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            assert_eq!(linha, (FOTO.to_string(), foto.len() as i64, None));
            Ok(())
        })
        .unwrap();
        // Continua legível, mas assinalado nos dois modos.
        assert_eq!(ler(&bd, 1, TipoDocumento::Fotografia).unwrap().bytes, foto);
        for p in [Profundidade::Rapida, Profundidade::Completa] {
            let r = verificar(&bd, p).unwrap();
            assert_eq!(r.contagem(TipoAnomalia::RegistoSemHash), 1, "{p:?}");
            assert_eq!(r.contagem(TipoAnomalia::InscritoSemBi), 1, "{p:?}");
            assert_eq!(r.contagens.values().sum::<u64>(), 2, "{p:?}");
        }
    }
}

// ================================================================ Etapa 04, F4: diagnóstico e estado

mod diagnostico_e04 {
    use super::super::escrita::guardar;
    use super::super::integridade::{verificar, Profundidade, TipoAnomalia};
    use super::super::TipoDocumento;
    use super::bd_nova;
    use crate::database::BaseDados;
    use std::fs;
    use std::path::PathBuf;

    fn fixture(nome: &str) -> Vec<u8> {
        fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(nome),
        )
        .unwrap()
    }

    fn inscrever(bd: &BaseDados, seq: u32) -> i64 {
        bd.com_ligacao(|c| {
            c.execute(
                "INSERT INTO inscritos (numero_inscricao, cap_codigo, ano_inscricao, sequencia,
                     nome_completo, data_nascimento, estudante, telefone_principal,
                     data_registo, registado_em)
                 VALUES (printf('CAP0001/2026/%05d', ?1), 'CAP0001', 2026, ?1, 'Teste',
                     '2000-01-01', 'nao', '9', '2026-01-02', '2026-01-02 10:00:00')",
                [seq],
            )?;
            Ok(c.last_insert_rowid())
        })
        .unwrap()
    }

    #[test]
    fn inscrito_incompleto_e_detectado_mesmo_sem_pasta() {
        let (_t, bd) = bd_nova();
        let (sem_nada, so_foto, so_bi) = (inscrever(&bd, 1), inscrever(&bd, 2), inscrever(&bd, 3));
        let ver = || {
            let r = verificar(&bd, Profundidade::Rapida).unwrap();
            let v: Vec<_> = r
                .anomalias
                .into_iter()
                .map(|a| (a.tipo, a.caminho_relativo, a.inscrito_id))
                .collect();
            v
        };
        assert_eq!(ver().len(), 6, "sem a pasta documentos/ no disco");
        let foto = fixture("imagens/rgb8.png");
        guardar(&bd, so_foto, TipoDocumento::Fotografia, &foto).unwrap();
        guardar(
            &bd,
            so_bi,
            TipoDocumento::Bi,
            &fixture("pdf/quartz_texto.pdf"),
        )
        .unwrap();
        let p = |n: u32| format!("CAP0001_2026_{n:05}");
        assert_eq!(
            ver(),
            [
                (TipoAnomalia::InscritoSemFotografia, p(1), Some(sem_nada)),
                (TipoAnomalia::InscritoSemBi, p(1), Some(sem_nada)),
                (TipoAnomalia::InscritoSemBi, p(2), Some(so_foto)),
                (TipoAnomalia::InscritoSemFotografia, p(3), Some(so_bi)),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn pasta_ilegivel_e_reportada_sem_abortar_o_relatorio() {
        use super::super::caminhos;
        use std::os::unix::fs::PermissionsExt;
        let (_t, bd) = bd_nova();
        for seq in [1, 2] {
            let id = inscrever(&bd, seq);
            guardar(
                &bd,
                id,
                TipoDocumento::Fotografia,
                &fixture("imagens/rgb8.png"),
            )
            .unwrap();
            guardar(&bd, id, TipoDocumento::Bi, &fixture("pdf/quartz_texto.pdf")).unwrap();
        }
        let docs = caminhos::pasta_documentos(&bd);
        let modo = |p: &PathBuf, m| fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
        // Anomalia na pasta 2: tem de continuar a ser reportada.
        fs::write(docs.join("CAP0001_2026_00002/intruso"), b"x").unwrap();

        let p1 = docs.join("CAP0001_2026_00001");
        modo(&p1, 0o000);
        let r = verificar(&bd, Profundidade::Rapida);
        modo(&p1, 0o700);
        let r = r.unwrap();
        assert_eq!(
            r.contagem(TipoAnomalia::LeituraFalhou),
            3,
            "a pasta e os seus dois documentos"
        );
        assert_eq!(r.contagem(TipoAnomalia::FicheiroSemRegisto), 1);
        assert_eq!(r.contagens.values().sum::<u64>(), 4);

        // A própria pasta documentos/ ilegível: relatório devolvido, não um erro.
        modo(&docs, 0o000);
        let r = verificar(&bd, Profundidade::Rapida);
        modo(&docs, 0o700);
        assert!(r.unwrap().contagem(TipoAnomalia::LeituraFalhou) >= 1);
    }
}
