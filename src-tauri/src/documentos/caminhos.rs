//! Número de inscrição → pasta e nomes dos ficheiros, e preparação segura das pastas.
//!
//! Os caminhos são construídos só aqui, a partir de um número de inscrição validado (lido da BD
//! pelo `inscrito_id`, nunca recebido do frontend) e da raiz canónica de `BaseDados`.

use super::{plataforma, Formato, TipoDocumento};
use crate::database::BaseDados;
use crate::errors::ErroBd;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const PASTA_DOCUMENTOS: &str = "documentos";

/// Número de inscrição validado, no formato `CAP0001/2026/00001` (as mesmas regras dos CHECK
/// da tabela `inscritos`: ano 2000–2999, sequência 00001–99999).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumeroInscricao(String);

impl NumeroInscricao {
    pub fn analisar(texto: &str) -> Result<Self, ErroBd> {
        let invalido = || ErroBd::Validacao {
            codigo: "DOC_NUMERO_INVALIDO",
            mensagem: "Número de inscrição inválido.".into(),
        };
        let b = texto.as_bytes();
        // Só ASCII e comprimento exacto: impede Unicode, NUL, separadores e `..` por construção.
        if b.len() != 18 || !b.is_ascii() {
            return Err(invalido());
        }
        let digitos = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
        let forma = &b[..3] == b"CAP"
            && digitos(3..7)
            && b[7] == b'/'
            && digitos(8..12)
            && b[12] == b'/'
            && digitos(13..18);
        if !forma {
            return Err(invalido());
        }
        let ano: u32 = texto[8..12].parse().map_err(|_| invalido())?;
        let sequencia: u32 = texto[13..18].parse().map_err(|_| invalido())?;
        if !(2000..=2999).contains(&ano) || sequencia == 0 {
            return Err(invalido());
        }
        Ok(Self(texto.to_owned()))
    }

    pub fn como_str(&self) -> &str {
        &self.0
    }

    /// `CAP0001/2026/00001` → `CAP0001_2026_00001`.
    pub fn pasta(&self) -> String {
        self.0.replace('/', "_")
    }

    /// `ft_cap0001_2026_00001.jpg` ou `pdf_cap0001_2026_00001.pdf`.
    pub fn nome_arquivo(&self, tipo: TipoDocumento, formato: Formato) -> Result<String, ErroBd> {
        if !tipo.aceita(formato) {
            return Err(ErroBd::Validacao {
                codigo: "DOC_FORMATO_INCOMPATIVEL",
                mensagem: "O formato do ficheiro não é aceite para este documento.".into(),
            });
        }
        Ok(format!(
            "{}{}.{}",
            tipo.prefixo(),
            self.pasta().to_ascii_lowercase(),
            formato.extensao()
        ))
    }

    /// Valor da coluna `caminho_relativo`: `CAP0001_2026_00001/ft_cap0001_2026_00001.jpg`
    /// (sempre com `/`, independente da plataforma).
    pub fn caminho_relativo(
        &self,
        tipo: TipoDocumento,
        formato: Formato,
    ) -> Result<String, ErroBd> {
        Ok(format!(
            "{}/{}",
            self.pasta(),
            self.nome_arquivo(tipo, formato)?
        ))
    }
}

/// `<raiz canónica>/documentos`. Única forma de obter a localização dos documentos.
pub fn pasta_documentos(bd: &BaseDados) -> PathBuf {
    bd.raiz().join(PASTA_DOCUMENTOS)
}

/// Pasta de um inscrito, pronta a receber ficheiros.
#[derive(Debug)]
pub struct PastaInscrito {
    pub caminho: PathBuf,
    /// `true` se foi criada nesta chamada: só nesse caso uma compensação a pode remover.
    pub criada_agora: bool,
}

/// Garante `<raiz>/documentos/<pasta do inscrito>/`, criando um nível de cada vez. Recusa
/// componentes que não sejam pastas reais (ficheiro, symlink, junction) e confirma que o
/// resultado continua dentro da raiz canónica. Nunca apaga nem altera o que já existe.
pub fn preparar_pasta_inscrito(
    bd: &BaseDados,
    numero: &NumeroInscricao,
) -> Result<PastaInscrito, ErroBd> {
    let documentos = pasta_documentos(bd);
    garantir_pasta(&documentos)?;
    let caminho = documentos.join(numero.pasta());
    let criada_agora = garantir_pasta(&caminho)?;
    confirmar_contencao(&caminho)?;
    Ok(PastaInscrito {
        caminho,
        criada_agora,
    })
}

/// Localiza, SEM CRIAR, a pasta de um inscrito (leitura e verificação): `documentos/` e a pasta
/// têm de existir e ser pastas reais (sem symlinks, junctions ou reparse points), e a forma
/// canónica tem de ser o próprio caminho (contenção na raiz).
pub fn localizar_pasta_inscrito(
    bd: &BaseDados,
    numero: &NumeroInscricao,
) -> Result<PathBuf, ErroBd> {
    let documentos = pasta_documentos(bd);
    let caminho = documentos.join(numero.pasta());
    for p in [&documentos, &caminho] {
        match plataforma::e_pasta_real(p) {
            Ok(true) => {}
            Ok(false) => {
                return Err(ErroBd::DocCaminhoInvalido(
                    "componente do caminho dos documentos não é uma pasta real",
                ))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(ErroBd::DocEmFalta("pasta do documento em falta"))
            }
            Err(e) => return Err(e.into()),
        }
    }
    confirmar_contencao(&caminho)?;
    Ok(caminho)
}

/// Cria a pasta se não existir. Devolve `true` se foi criada agora. Se já existir, tem de ser uma
/// pasta real; a verificação repete-se depois de criar (outra entidade pode tê-la trocado).
fn garantir_pasta(caminho: &Path) -> Result<bool, ErroBd> {
    let criada = match plataforma::criar_pasta(caminho) {
        Ok(()) => true,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => false,
        Err(e) => return Err(e.into()),
    };
    if !plataforma::e_pasta_real(caminho)? {
        return Err(ErroBd::DocCaminhoInvalido(
            "componente do caminho dos documentos não é uma pasta real",
        ));
    }
    Ok(criada)
}

/// `caminho` foi construído a partir da raiz canónica, por isso a sua forma canónica tem de ser
/// ele próprio. Se não for, algum componente foi redireccionado (symlink, junction).
fn confirmar_contencao(caminho: &Path) -> Result<(), ErroBd> {
    if std::fs::canonicalize(caminho)? != caminho {
        return Err(ErroBd::DocCaminhoInvalido(
            "pasta dos documentos fora da raiz autorizada",
        ));
    }
    Ok(())
}
