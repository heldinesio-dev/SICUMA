//! Operações de sistema de ficheiros que diferem entre Windows (produção) e macOS/Unix
//! (desenvolvimento). Tudo o resto do módulo é independente da plataforma.
//!
//! Limitação assumida: a `std` não oferece operações relativas a um descritor de pasta (`openat`),
//! por isso há sempre um intervalo entre verificar um caminho e usá-lo. O modelo de ameaça não
//! inclui um atacante concorrente na mesma conta; as verificações de pasta real, contenção e
//! identidade reduzem o risco de seguir um caminho trocado.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io;
use std::path::Path;

/// Cria UMA pasta (nunca os pais). Falha com `AlreadyExists` se o caminho já existir,
/// incluindo um symlink ou junction. Em Unix fica privada (0700); em Windows herda a ACL da raiz.
pub fn criar_pasta(caminho: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(caminho)
    }
    #[cfg(not(unix))]
    {
        fs::create_dir(caminho)
    }
}

/// Cria um ficheiro novo e devolve o handle. `create_new` (O_CREAT|O_EXCL / CREATE_NEW) nunca
/// reutiliza um ficheiro existente nem segue um symlink, mesmo pendente. Unix: 0600.
pub fn criar_temporario(caminho: &Path) -> io::Result<File> {
    let mut opcoes = OpenOptions::new();
    opcoes.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opcoes.mode(0o600);
    }
    opcoes.open(caminho)
}

/// `true` só para uma pasta real: não é symlink, junction nem outro reparse point.
pub fn e_pasta_real(caminho: &Path) -> io::Result<bool> {
    let m = fs::symlink_metadata(caminho)?;
    Ok(m.is_dir() && !m.file_type().is_symlink() && !e_reparse_point(&m))
}

#[cfg(windows)]
fn e_reparse_point(m: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn e_reparse_point(_: &Metadata) -> bool {
    false
}

/// Identidade física de um ficheiro aberto. Dois handles com a mesma identidade referem o mesmo
/// ficheiro (por exemplo, um temporário e o seu hard link definitivo).
/// Windows: número de série do volume (64 bits) + identificador de 128 bits (`FILE_ID_INFO`),
/// guardado integralmente. Unix: `st_dev` + `st_ino` (64 bits, nos primeiros 8 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identidade {
    volume: u64,
    ficheiro: [u8; 16],
}

#[cfg(unix)]
pub fn identidade(f: &File) -> io::Result<Identidade> {
    use std::os::unix::fs::MetadataExt;
    let m = f.metadata()?;
    let mut ficheiro = [0u8; 16];
    ficheiro[..8].copy_from_slice(&m.ino().to_le_bytes());
    Ok(Identidade {
        volume: m.dev(),
        ficheiro,
    })
}

/// `GetFileInformationByHandleEx(FileIdInfo)`: identificador de 128 bits, único também em ReFS
/// (o índice de 64 bits de `GetFileInformationByHandle` não o é). Disponível desde o Windows 8 /
/// Server 2012; o SICUMA exige Windows 10+ (WebView2). Um sistema de ficheiros que não o suporte
/// devolve erro, e a operação que dependa da identidade falha (nunca se assume identidade).
#[cfg(windows)]
#[allow(unsafe_code)] // ÚNICA excepção ao `deny(unsafe_code)` do módulo; ver SAFETY.
pub fn identidade(f: &File) -> io::Result<Identidade> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileIdInfo, GetFileInformationByHandleEx, FILE_ID_INFO,
    };

    let mut info = FILE_ID_INFO::default();
    let tamanho = u32::try_from(std::mem::size_of::<FILE_ID_INFO>())
        .map_err(|_| io::Error::other("FILE_ID_INFO demasiado grande"))?;
    // SAFETY:
    // - `f.as_raw_handle()` é um handle válido e aberto: pertence a `f`, emprestado durante toda a
    //   chamada, por isso não pode ser fechado nem reutilizado entretanto; a API não o guarda.
    // - `&mut info` aponta para uma `FILE_ID_INFO` local, inicializada, alinhada e com exactamente
    //   `tamanho` bytes, que é o buffer que a classe `FileIdInfo` exige; o ponteiro não sobrevive à
    //   chamada e não é partilhado.
    // - `info` só é lida se a função devolver sucesso (≠ 0); a estrutura só contém inteiros, por
    //   isso qualquer conteúdo escrito pela API é um valor válido.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            f.as_raw_handle(),
            FileIdInfo,
            (&mut info as *mut FILE_ID_INFO).cast(),
            tamanho,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Identidade {
        volume: info.VolumeSerialNumber,
        ficheiro: info.FileId.Identifier,
    })
}

// ------------------------------------------------------------------ F4: escrita

/// Onde está fisicamente o ficheiro (regra: o SICUMA não guarda documentos em rede).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Armazenamento {
    /// Local confirmado.
    Local,
    /// Remoto confirmado (raiz UNC ou redirector de rede).
    Remoto,
    /// Não foi possível determinar com segurança: tratado como não suportado.
    Indeterminado,
}

/// O que a consulta `GetFileInformationByHandleEx(FileRemoteProtocolInfo)` devolveu.
/// Não é uma classificação: só o facto observado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsultaRemota {
    /// A chamada teve sucesso: o ficheiro está num redirector de rede (SMB, WebDAV, …).
    Sucesso,
    /// A chamada falhou com este código de erro do sistema (se disponível).
    Erro(Option<i32>),
}

const ERROR_INVALID_PARAMETER: i32 = 87;

/// Classifica o armazenamento do ficheiro aberto `f`, dentro da raiz canónica `raiz`.
///
/// Windows: `classificar(raiz, consulta FileRemoteProtocolInfo no handle de f)`.
/// Unix (só desenvolvimento, `SICUMA_DATA_DIR` em debug): não há detecção; devolve `Local`.
pub fn armazenamento(f: &File, raiz: &Path) -> Armazenamento {
    #[cfg(windows)]
    {
        classificar(raiz, protocolo_remoto(f))
    }
    #[cfg(not(windows))]
    {
        let _ = (f, raiz);
        Armazenamento::Local
    }
}

/// Regras de classificação (Windows), independentes da plataforma para poderem ser testadas.
///
/// `raiz` é a raiz de dados canónica (`std::fs::canonicalize`, isto é,
/// `GetFinalPathNameByHandleW` com `VOLUME_NAME_DOS`): o caminho final real, depois de resolver
/// unidades mapeadas, `subst`, symlinks e junctions acima da raiz.
///
/// 1. Raiz `\\?\UNC\…` ou `\\servidor\…` ⇒ `Remoto` (o caminho final é de rede).
/// 2. Consulta com sucesso ⇒ `Remoto` (só os redirectores de rede a respondem).
/// 3. `Local` só com DUAS evidências independentes, ambas obrigatórias:
///    a) a consulta falhou com `ERROR_INVALID_PARAMETER` (87): o pedido de protocolo remoto não
///    se aplica ao handle; e
///    b) o caminho final da raiz tem a forma de letra de unidade `\\?\X:\…` (uma unidade mapeada
///    ou outro redirector resolve para `\\?\UNC\…`, não para uma letra).
///
///    Entre a raiz e o ficheiro não há pontos de montagem nem outros reparse points (F1:
///    `e_pasta_real`), por isso o ficheiro está no volume do caminho final da raiz.
/// 4. Tudo o resto (87 sem a evidência b, raiz de dispositivo `\\.\…` ou por GUID de volume,
///    outros erros, erro sem código) ⇒ `Indeterminado`.
pub fn classificar(raiz: &Path, consulta: ConsultaRemota) -> Armazenamento {
    let t = raiz.as_os_str().to_string_lossy();
    let unc = t.starts_with(r"\\?\UNC\")
        || (t.starts_with(r"\\") && !t.starts_with(r"\\?\") && !t.starts_with(r"\\.\"));
    if unc {
        return Armazenamento::Remoto;
    }
    match consulta {
        ConsultaRemota::Sucesso => Armazenamento::Remoto,
        ConsultaRemota::Erro(Some(ERROR_INVALID_PARAMETER)) if letra_de_unidade(&t) => {
            Armazenamento::Local
        }
        ConsultaRemota::Erro(_) => Armazenamento::Indeterminado,
    }
}

/// `\\?\X:\…` (caminho final canónico numa letra de unidade).
fn letra_de_unidade(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() >= 7
        && t.starts_with(r"\\?\")
        && b[4].is_ascii_alphabetic()
        && b[5] == b':'
        && b[6] == b'\\'
}

#[cfg(windows)]
#[allow(unsafe_code)] // 2.ª excepção ao `deny(unsafe_code)` do módulo (Q1); ver SAFETY.
fn protocolo_remoto(f: &File) -> ConsultaRemota {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileRemoteProtocolInfo, GetFileInformationByHandleEx, FILE_REMOTE_PROTOCOL_INFO,
    };
    let mut info = FILE_REMOTE_PROTOCOL_INFO::default();
    let Ok(tamanho) = u32::try_from(std::mem::size_of::<FILE_REMOTE_PROTOCOL_INFO>()) else {
        return ConsultaRemota::Erro(None);
    };
    // SAFETY:
    // - `f.as_raw_handle()` é um handle válido e aberto, emprestado de `f` durante toda a
    //   chamada (não pode ser fechado nem reutilizado entretanto); a API não o guarda.
    // - `&mut info` aponta para uma `FILE_REMOTE_PROTOCOL_INFO` local, inicializada (`Default`
    //   = zeros), alinhada e com exactamente `tamanho` bytes, o buffer que a classe
    //   `FileRemoteProtocolInfo` exige; o ponteiro não sobrevive à chamada nem é partilhado.
    // - O conteúdo de `info` nunca é lido: só o valor de retorno e o último erro são devolvidos.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            f.as_raw_handle(),
            FileRemoteProtocolInfo,
            (&mut info as *mut FILE_REMOTE_PROTOCOL_INFO).cast(),
            tamanho,
        )
    };
    // Só o facto observado; a decisão é de `classificar` (nunca se presume local aqui).
    if ok != 0 {
        ConsultaRemota::Sucesso
    } else {
        ConsultaRemota::Erro(io::Error::last_os_error().raw_os_error())
    }
}

/// Resultado do sync de uma pasta (U1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SincronizacaoPasta {
    Feita,
    /// A plataforma não o permite: registado, e NÃO conta como garantia de persistência.
    NaoSuportada,
}

/// Unix: `fsync` da pasta. Windows: abre a pasta com `FILE_FLAG_BACKUP_SEMANTICS` (só `std`) e
/// faz `FlushFileBuffers`; acesso negado / função ou parâmetro inválido ⇒ `NaoSuportada`.
pub fn sincronizar_pasta(pasta: &Path) -> io::Result<SincronizacaoPasta> {
    #[cfg(unix)]
    {
        File::open(pasta)?.sync_all()?;
        Ok(SincronizacaoPasta::Feita)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let nao_suportado = |e: &io::Error| matches!(e.raw_os_error(), Some(1 | 5 | 50 | 87));
        let aberta = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(pasta);
        match aberta.and_then(|p| p.sync_all()) {
            Ok(()) => Ok(SincronizacaoPasta::Feita),
            Err(e) if nao_suportado(&e) => Ok(SincronizacaoPasta::NaoSuportada),
            Err(e) => Err(e),
        }
    }
}

/// Erro transitório típico do Windows (antivírus, indexador): violação de partilha (32) ou
/// acesso negado momentâneo (5). Noutras plataformas não há novas tentativas.
fn transitorio(e: &io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 5))
}

/// Remove um ficheiro com até 3 tentativas (50 ms) só para erros transitórios (U2).
/// Um ficheiro que já não existe não é erro.
pub fn remover_com_tentativas(caminho: &Path) -> io::Result<()> {
    let mut tentativa = 1;
    loop {
        match fs::remove_file(caminho) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) if transitorio(&e) && tentativa < 3 => {
                tentativa += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Remove `caminho` só se for o ficheiro com a identidade `esperada` (criado por esta operação).
/// Devolve `true` se removeu ou se já não existia; `false` se a identidade não coincide.
pub fn remover_se_identico(caminho: &Path, esperada: Identidade) -> io::Result<bool> {
    let actual = match File::open(caminho) {
        Ok(f) => identidade(&f)?, // o handle fecha aqui (necessário no Windows antes de remover)
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(e),
    };
    if actual != esperada {
        return Ok(false);
    }
    remover_com_tentativas(caminho)?;
    Ok(true)
}

/// O sistema de ficheiros não suporta hard links (FAT/exFAT, alguns volumes de rede).
pub fn sem_suporte_hard_link(e: &io::Error) -> bool {
    if e.kind() == io::ErrorKind::Unsupported {
        return true;
    }
    let codigo = e.raw_os_error();
    #[cfg(windows)]
    {
        // ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED
        matches!(codigo, Some(1 | 50))
    }
    #[cfg(target_os = "macos")]
    {
        // EPERM, ENOTSUP
        matches!(codigo, Some(1 | 45))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // EPERM, EOPNOTSUPP
        matches!(codigo, Some(1 | 95))
    }
}

// ------------------------------------------------------------------ F5: leitura

/// `true` só para um ficheiro regular: não é symlink, junction nem outro reparse point.
pub fn e_ficheiro_real(caminho: &Path) -> io::Result<bool> {
    let m = fs::symlink_metadata(caminho)?;
    Ok(m.is_file() && !m.file_type().is_symlink() && !e_reparse_point(&m))
}

/// Falha de `abrir_sem_seguir`.
#[derive(Debug)]
pub enum Abertura {
    EmFalta,
    /// Symlink, junction, reparse point, troca durante a abertura ou algo que não é ficheiro.
    NaoRegular,
    Io(io::Error),
}

/// Abre para leitura SEM seguir o último componente.
/// - Windows: `FILE_FLAG_OPEN_REPARSE_POINT` (só `std`): um reparse point é aberto como tal e
///   recusado pelos atributos do próprio handle. `FILE_FLAG_BACKUP_SEMANTICS` é necessário para
///   abrir pastas e junctions; sem ele dariam um erro de E/S em vez de `NaoRegular`.
/// - Unix: `lstat` antes e `fstat` do handle depois; o par (dev, ino) tem de ser o mesmo
///   (detecta a troca por um symlink entre a verificação e a abertura).
pub fn abrir_sem_seguir(caminho: &Path) -> Result<File, Abertura> {
    let em_falta = |e: io::Error| {
        if e.kind() == io::ErrorKind::NotFound {
            Abertura::EmFalta
        } else {
            Abertura::Io(e)
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let antes = fs::symlink_metadata(caminho).map_err(em_falta)?;
        if !antes.file_type().is_file() {
            return Err(Abertura::NaoRegular);
        }
        let f = File::open(caminho).map_err(em_falta)?;
        let depois = f.metadata().map_err(Abertura::Io)?;
        if !depois.is_file() || (antes.dev(), antes.ino()) != (depois.dev(), depois.ino()) {
            return Err(Abertura::NaoRegular);
        }
        Ok(f)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(caminho)
            .map_err(em_falta)?;
        let m = f.metadata().map_err(Abertura::Io)?;
        if m.is_dir() || m.file_type().is_symlink() || e_reparse_point(&m) {
            return Err(Abertura::NaoRegular);
        }
        Ok(f)
    }
}
