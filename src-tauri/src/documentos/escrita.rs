//! Gravação de um documento: ficheiro no disco + metadados no SQLite, com compensação (F4).
//!
//! Sequência aprovada (o passo 0 corre fora do Mutex da BD):
//! - 0: validar os bytes (formato real; PDF pela análise estrutural);
//! - 1: Mutex da BD durante toda a operação; `BEGIN IMMEDIATE` manual (sem o ROLLBACK automático
//!   do `Transaction` do rusqlite, para se poder verificar o estado real depois de uma falha);
//! - 2–3: número de inscrição lido da BD pelo `inscrito_id` e validado;
//! - 4: INSERT dos metadados (triggers e UNIQUE validam antes de tocar no disco);
//! - 5: pasta do inscrito (F1); 6: temporário `create_new` e a sua identidade;
//! - 6b: armazenamento local confirmado (rede ou indeterminado ⇒ DOC_FS_NAO_SUPORTADO);
//! - 7–8: escrita + `sync_all`; 9: `hard_link` (nunca sobrescreve); 10: identidade confirmada;
//! - 11: remoção do temporário (não fatal); 12: sync da pasta (U1) e, se for nova, das
//!   pastas acima (Etapa 04); 13: COMMIT.
//!
//! `gravar_com` aplica os passos 2–12 a vários documentos do mesmo inscrito numa só transacção
//! (Etapa 04): ou ficam todos registados, ou nenhum.
//!
//! Compensação: só se apaga o que ESTA operação criou, confirmado pela identidade física
//! (volume + ID de 128 bits no Windows; dev + ino no Unix); a pasta só se for criada agora, com
//! `remove_dir`. Na dúvida (ROLLBACK falhado, estado do COMMIT indeterminado) não se apaga nada.

use super::caminhos::{self, NumeroInscricao};
use super::plataforma::{self, Armazenamento, Identidade, SincronizacaoPasta};
use super::{imagens, pdf, DocumentoGuardado, Formato, TipoDocumento};
use crate::database::BaseDados;
use crate::errors::{registar, ErroBd};
use rusqlite::{params, Connection, OptionalExtension};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// Pontos onde os testes podem injectar falhas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ponto {
    EscritaTemp,
    /// Depois de escrita metade dos bytes.
    EscritaParcial,
    SyncTemp,
    HardLink,
    RemoverTemp,
    SyncPasta,
    /// Sync de `documentos/` e da raiz (só quando a pasta do inscrito é nova).
    SyncPastaMae,
}

/// Como o COMMIT decorre (testes). Em produção é sempre `Real`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoCommit {
    Real,
    /// Simula um COMMIT falhado com a transacção revertida.
    Revertido,
    /// Simula um COMMIT falhado cujo estado não se consegue confirmar.
    Incerto,
}

/// Injecção de falhas. Em produção usa-se `SemGanchos` (sem dados; as chamadas desaparecem).
pub trait Ganchos {
    fn em(&self, _ponto: Ponto) -> io::Result<()> {
        Ok(())
    }
    fn antes_commit(&self, _conn: &Connection) -> ModoCommit {
        ModoCommit::Real
    }
}

pub struct SemGanchos;
impl Ganchos for SemGanchos {}

/// Grava `bytes` como documento `tipo` do inscrito `inscrito_id`.
pub fn guardar(
    bd: &BaseDados,
    inscrito_id: i64,
    tipo: TipoDocumento,
    bytes: &[u8],
) -> Result<DocumentoGuardado, ErroBd> {
    guardar_com(bd, inscrito_id, tipo, bytes, &SemGanchos)
}

/// `guardar` com ganchos de injecção de falhas (usado pelos testes).
#[doc(hidden)]
pub fn guardar_com<G: Ganchos>(
    bd: &BaseDados,
    inscrito_id: i64,
    tipo: TipoDocumento,
    bytes: &[u8],
    g: &G,
) -> Result<DocumentoGuardado, ErroBd> {
    // 0. Validação dos bytes, fora do Mutex: a BD não fica bloqueada durante a análise.
    let formato = validar(tipo, bytes)?;
    let mut docs = gravar_com(bd, |_| Ok(inscrito_id), &[(tipo, formato, bytes)], g)?;
    docs.pop()
        .ok_or(ErroBd::DocInconsistente("gravação sem documento"))
}

/// Passo 0: valida o conteúdo e devolve o formato real.
pub(crate) fn validar(tipo: TipoDocumento, bytes: &[u8]) -> Result<Formato, ErroBd> {
    match tipo {
        TipoDocumento::Fotografia => imagens::validar_fotografia(bytes),
        TipoDocumento::Bi => pdf::validar_bi(bytes).map(|()| Formato::Pdf),
    }
}

/// Grava vários documentos JÁ VALIDADOS do mesmo inscrito numa única transacção. `inscrito`
/// corre dentro dela, antes de tocar no disco, e devolve o id (existente ou acabado de inserir).
pub(crate) fn gravar_com<G: Ganchos>(
    bd: &BaseDados,
    inscrito: impl FnOnce(&Connection) -> Result<i64, ErroBd>,
    documentos: &[(TipoDocumento, Formato, &[u8])],
    g: &G,
) -> Result<Vec<DocumentoGuardado>, ErroBd> {
    // 1. Mutex preso até ao fim da operação.
    bd.com_ligacao(|conn| {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        let inscrito_id = match inscrito(conn) {
            Ok(id) => id,
            Err(e) => return Err(abortar(conn, &[], e)),
        };
        let mut criados = Vec::new();
        let mut docs = Vec::new();
        for &(tipo, formato, bytes) in documentos {
            let mut c = Criados::default();
            let r = preparar(bd, conn, inscrito_id, tipo, formato, bytes, g, &mut c);
            criados.push(c); // também em caso de erro: a compensação precisa do que já foi criado
            match r {
                Ok(d) => docs.push(d),
                Err(e) => return Err(abortar(conn, &criados, e)),
            }
        }
        concluir(conn, inscrito_id, &criados, &docs, g)?;
        Ok(docs)
    })
}

/// Recursos criados para um documento desta operação (os únicos que a compensação pode remover).
#[derive(Default)]
struct Criados {
    pasta: Option<PathBuf>,
    temporario: Option<(PathBuf, Identidade)>,
    definitivo: Option<(PathBuf, Identidade)>,
}

static CONTADOR: AtomicU64 = AtomicU64::new(0);

#[allow(clippy::too_many_arguments)]
fn preparar<G: Ganchos>(
    bd: &BaseDados,
    conn: &Connection,
    inscrito_id: i64,
    tipo: TipoDocumento,
    formato: Formato,
    bytes: &[u8],
    g: &G,
    criados: &mut Criados,
) -> Result<DocumentoGuardado, ErroBd> {
    // 2–3. Número de inscrição: só da BD, nunca do frontend.
    let numero: Option<String> = conn
        .query_row(
            "SELECT numero_inscricao FROM inscritos WHERE id = ?1",
            [inscrito_id],
            |r| r.get(0),
        )
        .optional()?;
    let numero = numero.ok_or_else(|| ErroBd::Validacao {
        codigo: "DOC_INSCRITO_INEXISTENTE",
        mensagem: "O inscrito indicado não existe.".into(),
    })?;
    let numero = NumeroInscricao::analisar(&numero)?;
    let nome_arquivo = numero.nome_arquivo(tipo, formato)?;
    let caminho_relativo = numero.caminho_relativo(tipo, formato)?;
    let tamanho = bytes.len() as u64;

    // 4. Metadados (dentro da transacção; nada no disco ainda).
    let inserido = conn.execute(
        "INSERT INTO documentos (inscrito_id, tipo_documento, nome_arquivo, caminho_relativo,
             formato, tamanho_original, sha256) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            inscrito_id,
            tipo.valor_bd(),
            nome_arquivo,
            caminho_relativo,
            formato.extensao(),
            tamanho as i64,
            super::sha256_hex(bytes)
        ],
    );
    if let Err(rusqlite::Error::SqliteFailure(f, _)) = &inserido {
        if f.extended_code.get() == rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE {
            return Err(ErroBd::Validacao {
                codigo: "DOC_JA_EXISTE",
                mensagem: "Este inscrito já tem um documento deste tipo.".into(),
            });
        }
    }
    inserido?;
    let id = conn.last_insert_rowid();

    // 5. Pasta do inscrito (um nível de cada vez, sem symlinks/junctions, dentro da raiz).
    let pasta = caminhos::preparar_pasta_inscrito(bd, &numero)?;
    if pasta.criada_agora {
        criados.pasta = Some(pasta.caminho.clone());
    }

    // 6. Temporário novo (nunca reutilizado) e a sua identidade física.
    let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
    let temporario = pasta
        .caminho
        .join(format!(".tmp_{nome_arquivo}_{}_{n}", std::process::id()));
    let mut f = plataforma::criar_temporario(&temporario)?;
    let id_tmp = plataforma::identidade(&f)?;
    criados.temporario = Some((temporario.clone(), id_tmp));

    // 6b. Armazenamento local confirmado; remoto ou indeterminado ⇒ recusa.
    match plataforma::armazenamento(&f, bd.raiz()) {
        Armazenamento::Local => {}
        Armazenamento::Remoto => {
            return Err(ErroBd::DocFsNaoSuportado(
                "a pasta de dados está num armazenamento remoto",
            ))
        }
        Armazenamento::Indeterminado => {
            return Err(ErroBd::DocFsNaoSuportado(
                "não foi possível confirmar que a pasta de dados é local",
            ))
        }
    }

    // 7–8. Escrita completa e sincronizada.
    g.em(Ponto::EscritaTemp)?;
    let meio = bytes.len() / 2;
    f.write_all(&bytes[..meio])?;
    g.em(Ponto::EscritaParcial)?;
    f.write_all(&bytes[meio..])?;
    g.em(Ponto::SyncTemp)?;
    f.sync_all()?;

    // 9. Definitivo sem sobrescrita: hard_link falha se o destino existir (mesmo symlink).
    let definitivo = pasta.caminho.join(&nome_arquivo);
    g.em(Ponto::HardLink)?;
    match fs::hard_link(&temporario, &definitivo) {
        Ok(()) => criados.definitivo = Some((definitivo.clone(), id_tmp)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(ErroBd::DocConflito),
        Err(e) if plataforma::sem_suporte_hard_link(&e) => {
            return Err(ErroBd::DocFsNaoSuportado(
                "o sistema de ficheiros não suporta hard links",
            ))
        }
        Err(e) => return Err(e.into()),
    }

    // 10. O definitivo é o ficheiro que esta operação escreveu.
    let id_def = plataforma::identidade(&File::open(&definitivo)?)?;
    if id_def != id_tmp {
        return Err(ErroBd::DocInconsistente(
            "o ficheiro definitivo não é o que foi escrito",
        ));
    }

    // 11. Temporário: fechar (necessário no Windows) e remover; uma falha não é fatal.
    drop(f);
    let removido = g
        .em(Ponto::RemoverTemp)
        .and_then(|()| plataforma::remover_se_identico(&temporario, id_tmp));
    match removido {
        Ok(true) => criados.temporario = None,
        Ok(false) => registar("temporário com identidade diferente: não removido"),
        Err(e) => registar(&format!(
            "temporário não removido (fica para a verificação): {e}"
        )),
    }

    // 12. Persistência da entrada da pasta (U1).
    g.em(Ponto::SyncPasta)?;
    if plataforma::sincronizar_pasta(&pasta.caminho)? == SincronizacaoPasta::NaoSuportada {
        registar("sync da pasta não suportado nesta plataforma: sem garantia adicional");
    }
    // Pasta nova: a sua entrada está em `documentos/`, e a desta (se também for nova) na raiz.
    if pasta.criada_agora {
        g.em(Ponto::SyncPastaMae)?;
        plataforma::sincronizar_pasta(&caminhos::pasta_documentos(bd))?;
        plataforma::sincronizar_pasta(bd.raiz())?;
    }

    Ok(DocumentoGuardado {
        id,
        tipo,
        formato,
        nome_arquivo,
        caminho_relativo,
        tamanho,
    })
}

/// 13. COMMIT, com verificação do estado real se falhar.
fn concluir<G: Ganchos>(
    conn: &Connection,
    inscrito_id: i64,
    criados: &[Criados],
    docs: &[DocumentoGuardado],
    g: &G,
) -> Result<(), ErroBd> {
    let modo = g.antes_commit(conn);
    let commit = match modo {
        ModoCommit::Real => conn.execute_batch("COMMIT").map_err(ErroBd::from),
        ModoCommit::Revertido | ModoCommit::Incerto => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(ErroBd::Sql("falha de COMMIT simulada".into()))
        }
    };
    let Err(erro) = commit else {
        return Ok(());
    };
    registar(&format!("COMMIT falhou: {erro}"));
    // 1) Transacção ainda aberta ⇒ ROLLBACK explícito; se continuar aberta ⇒ estado incerto.
    if !conn.is_autocommit() {
        let _ = conn.execute_batch("ROLLBACK");
    }
    if !conn.is_autocommit() {
        return Err(ErroBd::DocEstadoIncerto(
            "a transacção continua aberta depois do ROLLBACK",
        ));
    }
    // 2) As linhas ficaram registadas?
    let verificacao = if modo == ModoCommit::Incerto {
        Err(ErroBd::Sql("verificação simulada indisponível".into()))
    } else {
        docs.iter()
            .map(|d| registado(conn, inscrito_id, d))
            .collect::<Result<Vec<_>, _>>()
    };
    match verificacao {
        // O COMMIT aconteceu de facto: manter o ficheiro e reconhecer o sucesso.
        Ok(v) if v.iter().all(|r| *r == Some(true)) => {
            registar("COMMIT reportou erro mas está tudo registado: sucesso efectivo");
            Ok(())
        }
        // Revertido com certeza: remover só o que esta operação criou.
        Ok(v) if v.iter().all(Option::is_none) => {
            compensar(criados);
            Err(erro)
        }
        Ok(_) | Err(_) => Err(ErroBd::DocEstadoIncerto(
            "não foi possível confirmar o resultado do COMMIT",
        )),
    }
}

/// `None`: sem linha deste tipo. `Some(true)`: a linha é a deste documento.
fn registado(
    conn: &Connection,
    inscrito_id: i64,
    d: &DocumentoGuardado,
) -> Result<Option<bool>, ErroBd> {
    let caminho: Option<String> = conn
        .query_row(
            "SELECT caminho_relativo FROM documentos WHERE inscrito_id = ?1 AND tipo_documento = ?2",
            params![inscrito_id, d.tipo.valor_bd()],
            |r| r.get(0),
        )
        .optional()?;
    Ok(caminho.map(|c| c == d.caminho_relativo))
}

/// Falha antes do COMMIT: ROLLBACK e compensação. Se o ROLLBACK não se confirmar, nada é apagado.
fn abortar(conn: &Connection, criados: &[Criados], erro: ErroBd) -> ErroBd {
    if !conn.is_autocommit() {
        let _ = conn.execute_batch("ROLLBACK");
    }
    if !conn.is_autocommit() {
        registar(&format!("ROLLBACK não confirmado depois de: {erro}"));
        return ErroBd::DocEstadoIncerto("o ROLLBACK não se confirmou");
    }
    compensar(criados);
    erro
}

/// Remove apenas os recursos desta operação, pela ordem inversa: a pasta foi criada pelo
/// primeiro documento e só fica vazia depois de removidos os ficheiros dos seguintes.
fn compensar(criados: &[Criados]) {
    criados.iter().rev().for_each(compensar_um);
}

/// Confirma a identidade de cada ficheiro antes de o remover.
fn compensar_um(criados: &Criados) {
    for (caminho, id) in [&criados.definitivo, &criados.temporario]
        .into_iter()
        .flatten()
    {
        match plataforma::remover_se_identico(caminho, *id) {
            Ok(true) => {}
            Ok(false) => registar("compensação: identidade diferente, ficheiro preservado"),
            Err(e) => registar(&format!("compensação: ficheiro não removido: {e}")),
        }
    }
    if let Some(pasta) = &criados.pasta {
        // `remove_dir` falha se a pasta não estiver vazia: nunca remove conteúdo alheio.
        if let Err(e) = fs::remove_dir(pasta) {
            registar(&format!("compensação: pasta mantida: {e}"));
        }
    }
}
