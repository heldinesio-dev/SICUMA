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
