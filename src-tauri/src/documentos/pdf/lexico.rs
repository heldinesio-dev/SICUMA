//! Análise léxica PDF (ISO 32000-1, 7.2–7.3). Sem cópias: as strings e os comentários são saltados
//! como dados opacos (o seu conteúdo nunca é inspeccionado) e os nomes são descodificados (`#xx`)
//! para um buffer de pilha e convertidos num `Nome` conhecido ou `Outro`.

use super::{limites, Falha};

/// Nomes PDF com significado para a estrutura ou para a política. Tudo o resto é `Outro`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Nome {
    Outro,
    // chaves estruturais
    Type,
    Subtype,
    Length,
    Filter,
    DecodeParms,
    N,
    First,
    Size,
    Prev,
    Root,
    Encrypt,
    XRefStm,
    W,
    Index,
    Predictor,
    Colors,
    BitsPerComponent,
    Columns,
    // chaves da política
    S,
    A,
    AA,
    OpenAction,
    Next,
    JS,
    JavaScript,
    Names,
    EmbeddedFiles,
    AcroForm,
    Xfa,
    EF,
    FS,
    Annots,
    Rect,
    /// Chaves de um dicionário de gatilhos `/AA` (ISO 32000-1, tabelas 194–197).
    Gatilho,
    // valores
    Action,
    Annot,
    Filespec,
    EmbeddedFile,
    ObjStm,
    XRef,
    FlateDecode,
    Launch,
    SubmitForm,
    ImportData,
    GoToE,
    GoToR,
    Rendition,
    RichMediaExecute,
    Movie,
    Sound,
    FileAttachment,
    RichMedia,
    TresD,
}

impl Nome {
    fn de(b: &[u8]) -> Self {
        // O nome conhecido mais longo tem 16 bytes: os restantes são `Outro` sem comparações.
        if b.len() > 16 {
            return Self::Outro;
        }
        match b {
            b"Type" => Self::Type,
            b"Subtype" => Self::Subtype,
            b"Length" => Self::Length,
            b"Filter" => Self::Filter,
            b"DecodeParms" => Self::DecodeParms,
            b"N" => Self::N,
            b"First" => Self::First,
            b"Size" => Self::Size,
            b"Prev" => Self::Prev,
            b"Root" => Self::Root,
            b"Encrypt" => Self::Encrypt,
            b"XRefStm" => Self::XRefStm,
            b"W" => Self::W,
            b"Index" => Self::Index,
            b"Predictor" => Self::Predictor,
            b"Colors" => Self::Colors,
            b"BitsPerComponent" => Self::BitsPerComponent,
            b"Columns" => Self::Columns,
            b"S" => Self::S,
            b"A" => Self::A,
            b"AA" => Self::AA,
            b"OpenAction" => Self::OpenAction,
            b"Next" => Self::Next,
            b"JS" => Self::JS,
            b"JavaScript" => Self::JavaScript,
            b"Names" => Self::Names,
            b"EmbeddedFiles" => Self::EmbeddedFiles,
            b"AcroForm" => Self::AcroForm,
            b"XFA" => Self::Xfa,
            b"EF" => Self::EF,
            b"FS" => Self::FS,
            b"Annots" => Self::Annots,
            b"Rect" => Self::Rect,
            b"Action" => Self::Action,
            b"Annot" => Self::Annot,
            b"Filespec" => Self::Filespec,
            b"EmbeddedFile" => Self::EmbeddedFile,
            b"ObjStm" => Self::ObjStm,
            b"XRef" => Self::XRef,
            b"FlateDecode" => Self::FlateDecode,
            b"Launch" => Self::Launch,
            b"SubmitForm" => Self::SubmitForm,
            b"ImportData" => Self::ImportData,
            b"GoToE" => Self::GoToE,
            b"GoToR" => Self::GoToR,
            b"Rendition" => Self::Rendition,
            b"RichMediaExecute" => Self::RichMediaExecute,
            b"Movie" => Self::Movie,
            b"Sound" => Self::Sound,
            b"FileAttachment" => Self::FileAttachment,
            b"RichMedia" => Self::RichMedia,
            b"3D" => Self::TresD,
            b"E" | b"X" | b"D" | b"U" | b"Fo" | b"Bl" | b"PO" | b"PC" | b"PV" | b"PI" | b"O"
            | b"C" | b"K" | b"F" | b"V" | b"WC" | b"WS" | b"DS" | b"WP" | b"DP" => Self::Gatilho,
            _ => Self::Outro,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Token<'a> {
    Inteiro(i64),
    Real,
    Nome(Nome),
    /// String literal ou hexadecimal: só os limites foram verificados.
    Texto,
    AbreDic,
    FechaDic,
    AbreLista,
    FechaLista,
    /// `obj`, `endobj`, `stream`, `R`, `true`, `null`, `xref`, `trailer`, …
    Palavra(&'a [u8]),
}

/// Classe de cada byte (ISO 32000-1, 7.2.2): 1 = espaço, 2 = delimitador, 0 = regular.
const CLASSE: [u8; 256] = {
    let mut t = [0u8; 256];
    let espacos = [0u8, 9, 10, 12, 13, 32];
    let mut i = 0;
    while i < espacos.len() {
        t[espacos[i] as usize] = 1;
        i += 1;
    }
    let delimitadores = *b"()<>[]{}/%";
    let mut i = 0;
    while i < delimitadores.len() {
        t[delimitadores[i] as usize] = 2;
        i += 1;
    }
    t
};

#[inline]
pub(super) fn e_espaco(c: u8) -> bool {
    CLASSE[c as usize] == 1
}

#[inline]
pub(super) fn e_regular(c: u8) -> bool {
    CLASSE[c as usize] == 0
}

fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[derive(Clone)]
pub(super) struct Lexico<'a> {
    b: &'a [u8],
    pub pos: usize,
}

impl<'a> Lexico<'a> {
    pub fn new(b: &'a [u8], pos: usize) -> Self {
        Self { b, pos }
    }

    #[inline]
    pub fn byte(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }

    #[inline]
    pub fn byte_em(&self, desvio: usize) -> Option<u8> {
        self.b.get(self.pos + desvio).copied()
    }

    /// Salta espaços e comentários (`%` até ao fim da linha; o conteúdo é ignorado).
    pub fn saltar_espacos(&mut self) {
        while let Some(&c) = self.b.get(self.pos) {
            if e_espaco(c) {
                self.pos += 1;
            } else if c == b'%' {
                while let Some(&c) = self.b.get(self.pos) {
                    if c == b'\n' || c == b'\r' {
                        break;
                    }
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    /// Próximo token, ou `None` no fim dos dados.
    pub fn proximo(&mut self) -> Result<Option<Token<'a>>, Falha> {
        self.saltar_espacos();
        let Some(&c) = self.b.get(self.pos) else {
            return Ok(None);
        };
        let t = match c {
            b'/' => {
                self.pos += 1;
                Token::Nome(self.nome()?)
            }
            b'(' => {
                self.string_literal()?;
                Token::Texto
            }
            b'<' if self.b.get(self.pos + 1) == Some(&b'<') => {
                self.pos += 2;
                Token::AbreDic
            }
            b'<' => {
                self.string_hex()?;
                Token::Texto
            }
            b'>' if self.b.get(self.pos + 1) == Some(&b'>') => {
                self.pos += 2;
                Token::FechaDic
            }
            b'[' => {
                self.pos += 1;
                Token::AbreLista
            }
            b']' => {
                self.pos += 1;
                Token::FechaLista
            }
            b'+' | b'-' | b'.' | b'0'..=b'9' => self.numero()?,
            _ if e_regular(c) => {
                let ini = self.pos;
                while self.b.get(self.pos).is_some_and(|&c| e_regular(c)) {
                    self.pos += 1;
                }
                Token::Palavra(&self.b[ini..self.pos])
            }
            _ => return Err("delimitador PDF inesperado"),
        };
        Ok(Some(t))
    }

    fn nome(&mut self) -> Result<Nome, Falha> {
        // Caso comum: sem `#`, o nome é comparado directamente na entrada (sem cópia).
        let ini = self.pos;
        let fim = self.b[ini..]
            .iter()
            .position(|&c| !e_regular(c))
            .map_or(self.b.len(), |i| ini + i);
        let bruto = &self.b[ini..fim];
        if !bruto.contains(&b'#') {
            if bruto.len() > limites::NOME {
                return Err("nome PDF demasiado longo");
            }
            self.pos = fim;
            return Ok(Nome::de(bruto));
        }
        let mut buf = [0u8; limites::NOME];
        let mut n = 0;
        while let Some(&c) = self.b.get(self.pos) {
            if !e_regular(c) {
                break;
            }
            let byte = if c == b'#' {
                let alto = self.b.get(self.pos + 1).copied().and_then(hex);
                let baixo = self.b.get(self.pos + 2).copied().and_then(hex);
                match (alto, baixo) {
                    (Some(a), Some(b)) if a << 4 | b != 0 => {
                        self.pos += 3;
                        a << 4 | b
                    }
                    _ => return Err("nome PDF com escape # inválido"),
                }
            } else {
                self.pos += 1;
                c
            };
            if n == limites::NOME {
                return Err("nome PDF demasiado longo");
            }
            buf[n] = byte;
            n += 1;
        }
        Ok(Nome::de(&buf[..n]))
    }

    /// `( … )` com parênteses aninhados e escapes; o conteúdo não é guardado.
    fn string_literal(&mut self) -> Result<(), Falha> {
        self.pos += 1;
        let mut nivel = 1usize;
        while let Some(&c) = self.b.get(self.pos) {
            self.pos += 1;
            match c {
                b'\\' => self.pos += 1, // o byte escapado (incluindo `(`, `)` e `\`) não conta
                b'(' => nivel += 1,
                b')' => {
                    nivel -= 1;
                    if nivel == 0 {
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
        Err("string PDF não terminada")
    }

    fn string_hex(&mut self) -> Result<(), Falha> {
        self.pos += 1;
        while let Some(&c) = self.b.get(self.pos) {
            self.pos += 1;
            if c == b'>' {
                return Ok(());
            }
            if hex(c).is_none() && !e_espaco(c) {
                return Err("string hexadecimal PDF inválida");
            }
        }
        Err("string hexadecimal PDF não terminada")
    }

    fn numero(&mut self) -> Result<Token<'a>, Falha> {
        let ini = self.pos;
        if matches!(self.b[self.pos], b'+' | b'-') {
            self.pos += 1;
        }
        let mut digitos = 0;
        let mut ponto = false;
        while let Some(&c) = self.b.get(self.pos) {
            match c {
                b'0'..=b'9' => digitos += 1,
                b'.' if !ponto => ponto = true,
                _ => break,
            }
            self.pos += 1;
        }
        if digitos == 0 {
            return Err("número PDF inválido");
        }
        if self.b.get(self.pos).is_some_and(|&c| e_regular(c)) {
            return Err("número PDF seguido de caracteres inválidos");
        }
        if ponto {
            return Ok(Token::Real);
        }
        // Inteiros fora de i64 não têm uso estrutural: tratados como reais.
        Ok(std::str::from_utf8(&self.b[ini..self.pos])
            .ok()
            .and_then(|s| s.parse::<i64>().ok())
            .map_or(Token::Real, Token::Inteiro))
    }
}
