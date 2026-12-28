//! Código local que autoriza alterar a configuração da CAP (Etapa 08). Não é o código da CAP.
//!
//! `<raiz>/config/autorizacao.json` guarda o hash Argon2id do código; a base de dados guarda o
//! SHA-256 desse ficheiro. Só um ficheiro com essa impressão digital é aceite: em falta, alterado
//! ou trocado ⇒ recusa. Isto trava alterações feitas pela aplicação; quem controla a conta do
//! sistema operativo pode sempre editar a base de dados.
//!
//! Gravação: 1. `autorizacao.nova.json` completo e sincronizado; 2. impressão digital na base de
//! dados (é ESTE o ponto de confirmação); 3. o ficheiro novo toma o nome definitivo. Uma
//! interrupção antes de 2 deixa o código anterior a valer; depois de 2, o passo 3 conclui-se na
//! operação seguinte.
//!
//! O código nunca entra em erros, registos nem tipos com `Debug`.

use crate::database::configuracao::{self, CHAVE_AUTORIZACAO};
use crate::database::BaseDados;
use crate::documentos::plataforma::{self, Abertura};
use crate::documentos::sha256_hex;
use crate::errors::{registar, ErroBd};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const PASTA: &str = "config";
const DEFINITIVO: &str = "autorizacao.json";
const NOVO: &str = "autorizacao.nova.json";
const VERSAO: u32 = 1;
const TAMANHO_MAXIMO: u64 = 4096;

const MINIMO: usize = 8;
/// Evita processar textos enormes; muito acima de qualquer código real.
const MAXIMO: usize = 128;

const FALHAS_MAXIMAS: u32 = 5;
const ESPERA: Duration = Duration::from_secs(30);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ficheiro {
    versao: u32,
    /// Formato PHC: `$argon2id$v=19$m=…,t=…,p=…$sal$hash`.
    hash: String,
}

/// Falhas seguidas. Só em memória: reiniciar a aplicação limpa-as, mas o Argon2id continua a
/// tornar lenta cada tentativa.
#[derive(Default)]
pub(crate) struct Tentativas {
    falhas: u32,
    bloqueado_ate: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoCodigo {
    /// Nunca foi definido um código nesta instalação.
    NaoDefinido,
    Definido,
    /// Há um código definido, mas o ficheiro falta ou não é o que foi gravado.
    Invalido,
}

fn recusa(codigo: &'static str, mensagem: impl Into<String>) -> ErroBd {
    ErroBd::Validacao {
        codigo,
        mensagem: mensagem.into(),
    }
}

fn ficheiro_invalido() -> ErroBd {
    recusa(
        "AUTORIZACAO_INVALIDA",
        "O ficheiro de autorização está em falta ou foi alterado. Contacte o suporte.",
    )
}

pub fn estado(bd: &BaseDados) -> Result<EstadoCodigo, ErroBd> {
    let pasta = pasta(bd);
    bd.com_ligacao(|c| match impressao(c)? {
        None => Ok(EstadoCodigo::NaoDefinido),
        Some(i) => Ok(match localizar(&pasta, &i)? {
            Some(_) => EstadoCodigo::Definido,
            None => EstadoCodigo::Invalido,
        }),
    })
}

/// Define o primeiro código da instalação.
pub fn definir(bd: &BaseDados, novo: &str) -> Result<(), ErroBd> {
    let conteudo = preparar(novo)?;
    gravar(bd, None, &conteudo)
}

/// Substitui o código, com o actual.
pub fn alterar(bd: &BaseDados, actual: &str, novo: &str) -> Result<(), ErroBd> {
    let conteudo = preparar(novo)?;
    let impressao = verificar_em(bd, actual, Instant::now())?;
    gravar(bd, Some(&impressao), &conteudo)
}

/// `Ok` só com o código certo.
pub fn verificar(bd: &BaseDados, codigo: &str) -> Result<(), ErroBd> {
    verificar_em(bd, codigo, Instant::now()).map(|_| ())
}

/// Devolve a impressão digital do ficheiro que validou o código.
fn verificar_em(bd: &BaseDados, codigo: &str, agora: Instant) -> Result<String, ErroBd> {
    // Preso durante a verificação: pedidos em paralelo não contornam o limite de tentativas.
    let mut t = bd.tentativas.lock().map_err(|_| ErroBd::Bloqueada)?;
    if let Some(resta) = t
        .bloqueado_ate
        .and_then(|ate| ate.checked_duration_since(agora))
        .filter(|d| !d.is_zero())
    {
        let segundos = resta.as_secs_f32().ceil();
        return Err(recusa(
            "AUTORIZACAO_ESPERA",
            format!("Demasiadas tentativas. Aguarde {segundos} segundos."),
        ));
    }
    let pasta = pasta(bd);
    let (impressao, ficheiro) = bd.com_ligacao(|c| {
        let i = impressao(c)?.ok_or_else(|| {
            recusa(
                "AUTORIZACAO_NAO_DEFINIDA",
                "Ainda não foi definido um código de autorização.",
            )
        })?;
        let f = localizar(&pasta, &i)?.ok_or_else(ficheiro_invalido)?;
        Ok((i, f.1))
    })?;
    // Fora do Mutex da BD: o Argon2id é lento de propósito.
    let hash = PasswordHash::new(&ficheiro.hash).map_err(|_| ficheiro_invalido())?;
    if codigo.chars().count() <= MAXIMO
        && Argon2::default()
            .verify_password(codigo.as_bytes(), &hash)
            .is_ok()
    {
        *t = Tentativas::default();
        return Ok(impressao);
    }
    t.falhas += 1;
    if t.falhas >= FALHAS_MAXIMAS {
        *t = Tentativas {
            falhas: 0,
            bloqueado_ate: Some(agora + ESPERA),
        };
    }
    Err(recusa(
        "AUTORIZACAO_RECUSADA",
        "Código de autorização incorrecto.",
    ))
}

/// Valida o código novo e devolve o conteúdo do ficheiro.
fn preparar(codigo: &str) -> Result<Vec<u8>, ErroBd> {
    let n = codigo.chars().count();
    if !(MINIMO..=MAXIMO).contains(&n) || codigo.trim() != codigo {
        return Err(recusa(
            "AUTORIZACAO_CODIGO_FRACO",
            format!("O código deve ter entre {MINIMO} e {MAXIMO} caracteres, sem espaços no início nem no fim."),
        ));
    }
    let mut sal = [0u8; 16];
    getrandom::fill(&mut sal).map_err(|e| ErroBd::Io(e.to_string()))?;
    let falha = |_| ErroBd::Esquema("falha ao calcular o hash do código".into());
    let sal = SaltString::encode_b64(&sal).map_err(falha)?;
    let hash = Argon2::default()
        .hash_password(codigo.as_bytes(), &sal)
        .map_err(falha)?
        .to_string();
    serde_json::to_vec(&Ficheiro {
        versao: VERSAO,
        hash,
    })
    .map_err(|_| ErroBd::Esquema("falha ao preparar o ficheiro de autorização".into()))
}

fn pasta(bd: &BaseDados) -> PathBuf {
    bd.raiz().join(PASTA)
}

fn impressao(conn: &Connection) -> Result<Option<String>, ErroBd> {
    configuracao::ler(conn, CHAVE_AUTORIZACAO)
}

/// O ficheiro com esta impressão digital: o definitivo ou, depois de uma interrupção, o novo.
fn localizar(pasta: &Path, impressao: &str) -> Result<Option<(PathBuf, Ficheiro)>, ErroBd> {
    match plataforma::e_pasta_real(pasta) {
        Ok(true) => {}
        Ok(false) => return Ok(None),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    for nome in [DEFINITIVO, NOVO] {
        let caminho = pasta.join(nome);
        let f = match plataforma::abrir_sem_seguir(&caminho) {
            Ok(f) => f,
            Err(Abertura::EmFalta | Abertura::NaoRegular) => continue,
            Err(Abertura::Io(e)) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        f.take(TAMANHO_MAXIMO).read_to_end(&mut bytes)?;
        if sha256_hex(&bytes) != impressao {
            continue;
        }
        return Ok(serde_json::from_slice::<Ficheiro>(&bytes)
            .ok()
            .filter(|f| f.versao == VERSAO)
            .map(|f| (caminho, f)));
    }
    Ok(None)
}

/// Dá o nome definitivo ao ficheiro em vigor, se uma interrupção o deixou com o nome provisório.
fn promover(pasta: &Path, impressao: &str) -> Result<(), ErroBd> {
    let (caminho, _) = localizar(pasta, impressao)?.ok_or_else(ficheiro_invalido)?;
    if caminho.ends_with(NOVO) {
        fs::rename(&caminho, pasta.join(DEFINITIVO))?;
        plataforma::sincronizar_pasta(pasta)?;
    }
    Ok(())
}

/// `anterior`: impressão digital que tem de estar em vigor (`None`: nenhuma).
fn gravar(bd: &BaseDados, anterior: Option<&str>, conteudo: &[u8]) -> Result<(), ErroBd> {
    let pasta = pasta(bd);
    let nova = sha256_hex(conteudo);
    bd.com_ligacao(|c| {
        // `Immediate`: outra janela da aplicação não mexe no ficheiro ao mesmo tempo.
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if impressao(&tx)?.as_deref() != anterior {
            return Err(recusa(
                "AUTORIZACAO_JA_DEFINIDA",
                "O código de autorização já foi definido ou alterado. Volte a abrir as Definições.",
            ));
        }
        match anterior {
            // Nunca escrever por cima do único ficheiro em vigor.
            Some(i) => promover(&pasta, i)?,
            None => criar_pasta(bd.raiz(), &pasta)?,
        }
        escrever_novo(&pasta, conteudo)?;
        tx.execute(
            "INSERT INTO configuracao (chave, valor) VALUES (?1, ?2)
             ON CONFLICT (chave) DO UPDATE SET valor = excluded.valor, actualizado_em = datetime('now', 'localtime')",
            [CHAVE_AUTORIZACAO, &nova],
        )?;
        tx.commit()?;

        // Já está em vigor: uma falha aqui não é um erro, conclui-se na próxima alteração.
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate);
        if let Err(e) = tx.map_err(ErroBd::from).and_then(|_tx| promover(&pasta, &nova)) {
            registar(&format!("autorização: nome definitivo adiado ({})", e.codigo()));
        }
        Ok(())
    })
}

fn criar_pasta(raiz: &Path, pasta: &Path) -> Result<(), ErroBd> {
    match plataforma::criar_pasta(pasta) {
        Ok(()) => {
            plataforma::sincronizar_pasta(raiz)?;
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            if plataforma::e_pasta_real(pasta)? {
                Ok(())
            } else {
                Err(ErroBd::CaminhoInvalido("config não é uma pasta real"))
            }
        }
        Err(e) => Err(e.into()),
    }
}

fn escrever_novo(pasta: &Path, conteudo: &[u8]) -> Result<(), ErroBd> {
    let caminho = pasta.join(NOVO);
    // Resto de uma interrupção anterior à confirmação: nunca esteve em vigor.
    plataforma::remover_com_tentativas(&caminho)?;
    let mut f = plataforma::criar_temporario(&caminho)?;
    f.write_all(conteudo)?;
    f.sync_all()?;
    plataforma::sincronizar_pasta(pasta)?;
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use tempfile::TempDir;

    const CODIGO: &str = "código-fictício-1";
    const OUTRO: &str = "outro-código-2";

    fn bd_nova() -> (TempDir, BaseDados) {
        let t = TempDir::new().unwrap();
        let bd = BaseDados::abrir(t.path()).unwrap();
        (t, bd)
    }
    fn cod<T>(r: Result<T, ErroBd>) -> &'static str {
        r.err().expect("devia falhar").codigo()
    }

    #[test]
    fn definir_verificar_e_alterar() {
        let (_t, bd) = bd_nova();
        assert_eq!(estado(&bd).unwrap(), EstadoCodigo::NaoDefinido);
        assert_eq!(cod(verificar(&bd, CODIGO)), "AUTORIZACAO_NAO_DEFINIDA");
        definir(&bd, CODIGO).unwrap();
        assert_eq!(estado(&bd).unwrap(), EstadoCodigo::Definido);
        assert_eq!(cod(definir(&bd, OUTRO)), "AUTORIZACAO_JA_DEFINIDA");
        verificar(&bd, CODIGO).unwrap();

        assert_eq!(cod(alterar(&bd, OUTRO, OUTRO)), "AUTORIZACAO_RECUSADA");
        alterar(&bd, CODIGO, OUTRO).unwrap();
        verificar(&bd, OUTRO).unwrap();
        assert_eq!(cod(verificar(&bd, CODIGO)), "AUTORIZACAO_RECUSADA");
        assert!(!pasta(&bd).join(NOVO).exists());
    }

    #[test]
    fn codigos_fracos_sao_recusados_sem_efeitos() {
        let (_t, bd) = bd_nova();
        for mau in ["", "1234567", " 12345678", "12345678 ", &"a".repeat(129)] {
            assert_eq!(cod(definir(&bd, mau)), "AUTORIZACAO_CODIGO_FRACO");
        }
        assert_eq!(estado(&bd).unwrap(), EstadoCodigo::NaoDefinido);
        assert!(!pasta(&bd).exists());
    }

    #[test]
    fn nem_o_ficheiro_nem_a_configuracao_expoem_o_codigo() {
        let (_t, bd) = bd_nova();
        definir(&bd, CODIGO).unwrap();
        let texto = fs::read_to_string(pasta(&bd).join(DEFINITIVO)).unwrap();
        assert!(texto.contains("$argon2id$v=19$") && !texto.contains(CODIGO));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = fs::metadata(pasta(&bd).join(DEFINITIVO)).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o600);
        }
        let visiveis = bd.com_ligacao(|c| configuracao::ler_todas(c)).unwrap();
        assert!(visiveis.iter().all(|i| i.chave.starts_with("cap.")));
        let r = bd.com_ligacao(|c| configuracao::definir(c, CHAVE_AUTORIZACAO, "x"));
        assert_eq!(cod(r), "CONFIGURACAO_CHAVE_DESCONHECIDA");
        // O mesmo código dá outro ficheiro noutra instalação (sal aleatório).
        let (_t2, outra) = bd_nova();
        definir(&outra, CODIGO).unwrap();
        assert_ne!(
            texto,
            fs::read_to_string(pasta(&outra).join(DEFINITIVO)).unwrap()
        );
    }

    #[test]
    fn ficheiro_em_falta_alterado_ou_trocado_recusa_ate_ser_reposto() {
        let (_t, bd) = bd_nova();
        definir(&bd, CODIGO).unwrap();
        let caminho = pasta(&bd).join(DEFINITIVO);
        let original = fs::read(&caminho).unwrap();
        // Um ficheiro válido, com um código conhecido, vindo de outra instalação.
        let trocado = preparar(OUTRO).unwrap();
        let mut com_espaco = original.clone();
        com_espaco.push(b' ');
        for mau in [&b""[..], b"{}", &trocado, &com_espaco] {
            fs::write(&caminho, mau).unwrap();
            assert_eq!(estado(&bd).unwrap(), EstadoCodigo::Invalido);
            for c in [CODIGO, OUTRO] {
                assert_eq!(cod(verificar(&bd, c)), "AUTORIZACAO_INVALIDA");
            }
        }
        fs::remove_file(&caminho).unwrap();
        assert_eq!(cod(verificar(&bd, CODIGO)), "AUTORIZACAO_INVALIDA");
        assert_eq!(cod(definir(&bd, OUTRO)), "AUTORIZACAO_JA_DEFINIDA");
        fs::remove_dir_all(pasta(&bd)).unwrap();
        assert_eq!(estado(&bd).unwrap(), EstadoCodigo::Invalido);

        fs::create_dir(pasta(&bd)).unwrap();
        fs::write(&caminho, &original).unwrap();
        verificar(&bd, CODIGO).unwrap();
    }

    #[test]
    fn cinco_falhas_obrigam_a_esperar_mesmo_com_o_codigo_certo() {
        let (_t, bd) = bd_nova();
        definir(&bd, CODIGO).unwrap();
        let t0 = Instant::now();
        // Um acerto pelo meio recomeça a contagem.
        for _ in 0..4 {
            assert_eq!(cod(verificar_em(&bd, "errado", t0)), "AUTORIZACAO_RECUSADA");
        }
        verificar_em(&bd, CODIGO, t0).unwrap();
        for _ in 0..5 {
            assert_eq!(cod(verificar_em(&bd, "errado", t0)), "AUTORIZACAO_RECUSADA");
        }
        let quase = t0 + ESPERA - Duration::from_millis(1);
        for instante in [t0, quase] {
            let r = verificar_em(&bd.clone(), CODIGO, instante);
            assert_eq!(cod(r), "AUTORIZACAO_ESPERA");
        }
        verificar_em(&bd, CODIGO, t0 + ESPERA).unwrap();
    }

    #[test]
    fn interrupcao_antes_ou_depois_da_confirmacao_nunca_deixa_sem_codigo() {
        let (_t, bd) = bd_nova();
        let p = pasta(&bd);
        // Antes da confirmação, na primeira definição: continua por definir e pode repetir-se.
        criar_pasta(bd.raiz(), &p).unwrap();
        escrever_novo(&p, b"{\"versao\":").unwrap();
        assert_eq!(estado(&bd).unwrap(), EstadoCodigo::NaoDefinido);
        definir(&bd, CODIGO).unwrap();

        // Antes da confirmação, numa alteração: vale o código anterior.
        escrever_novo(&p, &preparar(OUTRO).unwrap()).unwrap();
        verificar(&bd, CODIGO).unwrap();

        // Depois da confirmação, sem o nome definitivo: vale o novo, e a alteração seguinte
        // conclui a troca antes de escrever.
        let novo = preparar(OUTRO).unwrap();
        escrever_novo(&p, &novo).unwrap();
        bd.com_ligacao(|c| {
            Ok(c.execute(
                "UPDATE configuracao SET valor = ?2 WHERE chave = ?1",
                [CHAVE_AUTORIZACAO, &sha256_hex(&novo)],
            )?)
        })
        .unwrap();
        assert_eq!(cod(verificar(&bd, CODIGO)), "AUTORIZACAO_RECUSADA");
        verificar(&bd, OUTRO).unwrap();
        alterar(&bd, OUTRO, CODIGO).unwrap();
        verificar(&bd, CODIGO).unwrap();
        assert!(p.join(DEFINITIVO).exists() && !p.join(NOVO).exists());
    }

    #[test]
    #[ignore = "medição: cargo test --release --lib -- --ignored medir_autorizacao --nocapture"]
    fn medir_autorizacao() {
        let (_t, bd) = bd_nova();
        definir(&bd, CODIGO).unwrap();
        let mut v: Vec<_> = (0..20)
            .map(|_| {
                let i = Instant::now();
                verificar(&bd, CODIGO).unwrap();
                i.elapsed()
            })
            .collect();
        v.sort();
        eprintln!(
            "[medir] verificar o código: mediana {:?}, máximo {:?}",
            v[10], v[19]
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_no_lugar_da_pasta_ou_do_ficheiro_sao_recusados() {
        use std::os::unix::fs::symlink;
        let (_t, bd) = bd_nova();
        let fora = TempDir::new().unwrap();
        symlink(fora.path(), pasta(&bd)).unwrap();
        assert_eq!(cod(definir(&bd, CODIGO)), "BD_CAMINHO_INVALIDO");
        assert!(fs::read_dir(fora.path()).unwrap().next().is_none());
        fs::remove_file(pasta(&bd)).unwrap();

        definir(&bd, CODIGO).unwrap();
        let caminho = pasta(&bd).join(DEFINITIVO);
        fs::rename(&caminho, fora.path().join("a")).unwrap();
        symlink(fora.path().join("a"), &caminho).unwrap();
        assert_eq!(cod(verificar(&bd, CODIGO)), "AUTORIZACAO_INVALIDA");
    }
}
