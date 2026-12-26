//! Validação ESTRUTURAL das fotografias: JPEG, PNG e WebP.
//!
//! Confirma que o ficheiro segue a estrutura do formato detectado pelo conteúdo (assinatura,
//! segmentos/chunks, comprimentos, dimensões, CRC dos chunks PNG) e que não traz dados depois do
//! fim da imagem. NÃO descodifica os pixels: passar nesta validação não garante que a imagem seja
//! descodificável nem que seja segura. O formato devolvido é o real (nunca a extensão ou o MIME).
//!
//! Todas as verificações são lineares no tamanho do ficheiro (≤ 3 MiB) e não alocam memória.

use super::{Formato, TipoDocumento};
use crate::errors::{registar, ErroBd};

/// Motivo interno de uma recusa (vai só para o registo de diagnóstico e para os testes).
pub(super) type Defeito = &'static str;

const ASSINATURA_PNG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Formato real pela assinatura. `None` se não for nenhum dos formatos do SICUMA.
pub fn detectar_formato(b: &[u8]) -> Option<Formato> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Formato::Jpg)
    } else if b.starts_with(&ASSINATURA_PNG) {
        Some(Formato::Png)
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(Formato::Webp)
    } else if b.starts_with(b"%PDF-") {
        Some(Formato::Pdf)
    } else {
        None
    }
}

/// Tamanho real em bytes: não vazio e dentro do limite do tipo (3 MiB / 4 MiB).
pub fn verificar_tamanho(tipo: TipoDocumento, tamanho: usize) -> Result<(), ErroBd> {
    if tamanho == 0 {
        return Err(ErroBd::Validacao {
            codigo: "DOC_VAZIO",
            mensagem: "O ficheiro está vazio.".into(),
        });
    }
    if tamanho as u64 > tipo.limite() {
        return Err(ErroBd::Validacao {
            codigo: "DOC_DEMASIADO_GRANDE",
            mensagem: format!(
                "O ficheiro excede o limite de {} MiB.",
                tipo.limite() / (1024 * 1024)
            ),
        });
    }
    Ok(())
}

/// Valida uma fotografia e devolve o seu formato real (que define a extensão do ficheiro).
pub fn validar_fotografia(b: &[u8]) -> Result<Formato, ErroBd> {
    verificar_tamanho(TipoDocumento::Fotografia, b.len())?;
    let formato = detectar_formato(b).ok_or_else(|| ErroBd::Validacao {
        codigo: "DOC_FORMATO_DESCONHECIDO",
        mensagem: "Formato de imagem não reconhecido. Use JPEG, PNG ou WebP.".into(),
    })?;
    if !TipoDocumento::Fotografia.aceita(formato) {
        return Err(ErroBd::Validacao {
            codigo: "DOC_FORMATO_INCOMPATIVEL",
            mensagem: "O formato do ficheiro não é aceite para este documento.".into(),
        });
    }
    let resultado = match formato {
        Formato::Jpg => jpeg(b),
        Formato::Png => png(b),
        Formato::Webp => webp(b),
        Formato::Pdf => Err("PDF não é uma fotografia"),
    };
    resultado.map_err(|motivo| {
        registar(&format!("fotografia recusada ({formato:?}): {motivo}"));
        ErroBd::Validacao {
            codigo: "DOC_IMAGEM_INVALIDA",
            mensagem: "A fotografia não tem uma estrutura de imagem válida.".into(),
        }
    })?;
    Ok(formato)
}

// ------------------------------------------------------------------ leitura de inteiros

fn u16_be(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_be_bytes(
        b.get(i..i.checked_add(2)?)?.try_into().ok()?,
    ))
}
fn u16_le(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        b.get(i..i.checked_add(2)?)?.try_into().ok()?,
    ))
}
fn u32_be(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(
        b.get(i..i.checked_add(4)?)?.try_into().ok()?,
    ))
}
fn u32_le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(i..i.checked_add(4)?)?.try_into().ok()?,
    ))
}
fn u24_le(b: &[u8], i: usize) -> Option<u32> {
    let s = b.get(i..i.checked_add(3)?)?;
    Some(u32::from(s[0]) | u32::from(s[1]) << 8 | u32::from(s[2]) << 16)
}
fn fatia(b: &[u8], inicio: usize, tamanho: usize) -> Option<&[u8]> {
    b.get(inicio..inicio.checked_add(tamanho)?)
}

/// Depois do fim da imagem só se aceita enchimento com zeros (alguns codificadores acrescentam-no).
/// Qualquer outro conteúdo (ficheiro anexado, poliglota) é recusado.
fn sem_dados_extra(resto: &[u8]) -> Result<(), Defeito> {
    if resto.iter().all(|&x| x == 0) {
        Ok(())
    } else {
        Err("dados após o fim da imagem")
    }
}

// ------------------------------------------------------------------ JPEG

/// Percorre os segmentos desde o SOI até ao EOI. Exige um único SOF suportado pelos visualizadores
/// (baseline C0, sequencial estendido C1, progressivo C2), tabelas de quantização (DQT) antes do
/// primeiro SOS, cabeçalhos SOF/SOS coerentes e dados de entropia terminados por um marcador.
pub(super) fn jpeg(b: &[u8]) -> Result<(), Defeito> {
    if !b.starts_with(&[0xFF, 0xD8]) {
        return Err("assinatura JPEG");
    }
    let mut i = 2;
    let (mut sof, mut dqt, mut sos) = (false, false, false);
    loop {
        if b.get(i) != Some(&0xFF) {
            return Err("marcador JPEG esperado");
        }
        while b.get(i) == Some(&0xFF) {
            i += 1; // bytes de enchimento 0xFF antes do código do marcador
        }
        let marcador = *b.get(i).ok_or("JPEG truncado")?;
        i += 1;
        match marcador {
            0xD9 if sos => return sem_dados_extra(&b[i..]),
            0xD9 => return Err("EOI antes dos dados da imagem"),
            0xD8 => return Err("SOI repetido"),
            0x01 => continue, // TEM: sem comprimento
            0xD0..=0xD7 => return Err("RST fora dos dados da imagem"),
            0x00 => return Err("marcador JPEG inválido"),
            _ => {}
        }
        let comprimento = usize::from(u16_be(b, i).ok_or("JPEG truncado")?);
        if comprimento < 2 {
            return Err("comprimento de segmento JPEG");
        }
        let seg = fatia(b, i + 2, comprimento - 2).ok_or("segmento JPEG truncado")?;
        i += comprimento;
        match marcador {
            0xC0..=0xC2 => {
                if sof {
                    return Err("SOF repetido");
                }
                jpeg_sof(seg)?;
                sof = true;
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return Err("variante JPEG não suportada (sem perdas, hierárquica ou aritmética)")
            }
            0xDB => {
                jpeg_dqt(seg)?;
                dqt = true;
            }
            0xDA => {
                if !sof || !dqt {
                    return Err("SOS antes de SOF ou DQT");
                }
                jpeg_sos(seg)?;
                sos = true;
                i = jpeg_fim_entropia(b, i)?;
            }
            _ => {} // APPn, COM, DHT, DRI, …: só o comprimento interessa
        }
    }
}

fn jpeg_sof(seg: &[u8]) -> Result<(), Defeito> {
    if seg.len() < 6 || seg[0] != 8 {
        return Err("SOF: precisão diferente de 8 bits");
    }
    let altura = u16_be(seg, 1).unwrap_or(0);
    let largura = u16_be(seg, 3).unwrap_or(0);
    if altura == 0 || largura == 0 {
        return Err("SOF: dimensões nulas");
    }
    let componentes = usize::from(seg[5]);
    if !matches!(componentes, 1 | 3 | 4) || seg.len() != 6 + 3 * componentes {
        return Err("SOF: componentes incoerentes");
    }
    for c in seg[6..].chunks_exact(3) {
        let (h, v) = (c[1] >> 4, c[1] & 0x0F);
        if !(1..=4).contains(&h) || !(1..=4).contains(&v) || c[2] > 3 {
            return Err("SOF: amostragem ou tabela inválida");
        }
    }
    Ok(())
}

fn jpeg_dqt(mut seg: &[u8]) -> Result<(), Defeito> {
    if seg.is_empty() {
        return Err("DQT vazio");
    }
    while let Some((&pq_tq, resto)) = seg.split_first() {
        let (pq, tq) = (pq_tq >> 4, pq_tq & 0x0F);
        let tamanho = match pq {
            0 => 64,
            1 => 128,
            _ => return Err("DQT: precisão inválida"),
        };
        if tq > 3 || resto.len() < tamanho {
            return Err("DQT incoerente");
        }
        seg = &resto[tamanho..];
    }
    Ok(())
}

fn jpeg_sos(seg: &[u8]) -> Result<(), Defeito> {
    let n = usize::from(*seg.first().ok_or("SOS vazio")?);
    if !(1..=4).contains(&n) || seg.len() != 1 + 2 * n + 3 {
        return Err("SOS incoerente");
    }
    Ok(())
}

/// Avança pelos dados de entropia até ao próximo marcador real (0xFF seguido de um código que não
/// seja 0x00 — byte escapado — nem RST0–7). Devolve a posição do 0xFF desse marcador.
fn jpeg_fim_entropia(b: &[u8], mut i: usize) -> Result<usize, Defeito> {
    loop {
        let rel = b
            .get(i..)
            .and_then(|r| r.iter().position(|&x| x == 0xFF))
            .ok_or("dados da imagem JPEG truncados")?;
        i += rel;
        match b.get(i + 1) {
            None => return Err("dados da imagem JPEG truncados"),
            Some(0x00) | Some(0xD0..=0xD7) => i += 2,
            Some(0xFF) => i += 1,
            Some(_) => return Ok(i),
        }
    }
}

// ------------------------------------------------------------------ PNG

/// Percorre os chunks: IHDR primeiro e único, CRC de todos, PLTE coerente com o tipo de cor e,
/// nas imagens indexadas, com no máximo 2^profundidade entradas,
/// IDAT presente e consecutivo, nenhum chunk crítico desconhecido, IEND vazio e último.
pub(super) fn png(b: &[u8]) -> Result<(), Defeito> {
    if !b.starts_with(&ASSINATURA_PNG) {
        return Err("assinatura PNG");
    }
    let mut i = ASSINATURA_PNG.len();
    // (profundidade de bits, tipo de cor), lidos do IHDR.
    let mut ihdr: Option<(u8, u8)> = None;
    let tipo_cor = |ihdr: Option<(u8, u8)>| ihdr.map(|(_, cor)| cor);
    let mut plte = false;
    // 0: ainda sem IDAT; 1: dentro da sequência de IDAT; 2: sequência terminada.
    let mut idat = 0u8;
    loop {
        let tamanho = u32_be(b, i).ok_or("PNG truncado")?;
        if tamanho > 0x7FFF_FFFF {
            return Err("comprimento de chunk PNG");
        }
        let tamanho = tamanho as usize;
        let tipo = fatia(b, i + 4, 4).ok_or("PNG truncado")?;
        let dados = fatia(b, i + 8, tamanho).ok_or("chunk PNG truncado")?;
        let crc = u32_be(b, i + 8 + tamanho).ok_or("PNG truncado")?;
        if !tipo.iter().all(u8::is_ascii_alphabetic) {
            return Err("tipo de chunk PNG inválido");
        }
        if crc32(&b[i + 4..i + 8 + tamanho]) != crc {
            return Err("CRC de chunk PNG incorrecto");
        }
        if ihdr.is_none() && tipo != b"IHDR" {
            return Err("IHDR não é o primeiro chunk");
        }
        if idat == 1 && tipo != b"IDAT" {
            idat = 2;
        }
        match tipo {
            b"IHDR" => {
                if ihdr.is_some() {
                    return Err("IHDR repetido");
                }
                ihdr = Some(png_ihdr(dados)?);
            }
            b"PLTE" => {
                if plte || idat != 0 || matches!(tipo_cor(ihdr), Some(0 | 4)) {
                    return Err("PLTE fora do lugar ou não permitido");
                }
                if tamanho == 0 || tamanho % 3 != 0 || tamanho > 768 {
                    return Err("PLTE com tamanho inválido");
                }
                // Indexada: os índices têm `profundidade` bits, por isso há no máximo 2^p cores.
                if let Some((profundidade, 3)) = ihdr {
                    if tamanho / 3 > 1usize << profundidade {
                        return Err("PLTE com mais entradas do que a profundidade permite");
                    }
                }
                plte = true;
            }
            b"IDAT" => {
                if idat == 2 {
                    return Err("IDAT não consecutivos");
                }
                if tipo_cor(ihdr) == Some(3) && !plte {
                    return Err("imagem com paleta sem PLTE");
                }
                idat = 1;
            }
            b"IEND" => {
                if tamanho != 0 || idat == 0 {
                    return Err("IEND inválido ou sem IDAT");
                }
                return sem_dados_extra(&b[i + 12..]);
            }
            _ if tipo[0].is_ascii_uppercase() => return Err("chunk crítico PNG desconhecido"),
            _ => {} // chunks auxiliares (tEXt, pHYs, iCCP, …)
        }
        i += 12 + tamanho;
    }
}

/// Devolve (profundidade de bits, tipo de cor). Combinações válidas (PNG 1.2, tabela 11.1).
fn png_ihdr(d: &[u8]) -> Result<(u8, u8), Defeito> {
    if d.len() != 13 {
        return Err("IHDR com tamanho inválido");
    }
    let largura = u32_be(d, 0).unwrap_or(0);
    let altura = u32_be(d, 4).unwrap_or(0);
    if largura == 0 || altura == 0 || largura > 0x7FFF_FFFF || altura > 0x7FFF_FFFF {
        return Err("IHDR: dimensões inválidas");
    }
    let (profundidade, tipo_cor) = (d[8], d[9]);
    let valida = match tipo_cor {
        0 => matches!(profundidade, 1 | 2 | 4 | 8 | 16),
        3 => matches!(profundidade, 1 | 2 | 4 | 8),
        2 | 4 | 6 => matches!(profundidade, 8 | 16),
        _ => false,
    };
    if !valida || d[10] != 0 || d[11] != 0 || d[12] > 1 {
        return Err("IHDR: profundidade, tipo de cor ou métodos inválidos");
    }
    Ok((profundidade, tipo_cor))
}

const TABELA_CRC: [u32; 256] = {
    let mut tabela = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        tabela[n] = c;
        n += 1;
    }
    tabela
};

/// CRC-32 (ISO 3309 / ITU-T V.42), o usado nos chunks PNG.
pub fn crc32(dados: &[u8]) -> u32 {
    !dados.iter().fold(!0u32, |c, &x| {
        TABELA_CRC[((c ^ u32::from(x)) & 0xFF) as usize] ^ (c >> 8)
    })
}

// ------------------------------------------------------------------ WebP

/// RIFF com tamanho exacto, `WEBP` e: formato simples (um único chunk `VP8 ` ou `VP8L`) ou
/// estendido (`VP8X` seguido de exactamente uma imagem com as dimensões da tela). Animação não é
/// aceite numa fotografia.
pub(super) fn webp(b: &[u8]) -> Result<(), Defeito> {
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WEBP" {
        return Err("cabeçalho RIFF/WEBP");
    }
    let tamanho = u32_le(b, 4).ok_or("WebP truncado")? as usize;
    if tamanho.checked_add(8) != Some(b.len()) {
        return Err("tamanho RIFF incoerente com o ficheiro");
    }
    let (fourcc, dados, seguinte) = webp_chunk(b, 12)?;
    match fourcc {
        b"VP8 " | b"VP8L" => {
            webp_imagem(fourcc, dados)?;
            if seguinte != b.len() {
                return Err("chunks a mais num WebP simples");
            }
            Ok(())
        }
        b"VP8X" => webp_estendido(b, dados, seguinte),
        _ => Err("primeiro chunk WebP inválido"),
    }
}

/// (fourcc, dados, posição do chunk seguinte). Os chunks de tamanho ímpar têm um byte de enchimento.
fn webp_chunk(b: &[u8], i: usize) -> Result<(&[u8], &[u8], usize), Defeito> {
    let fourcc = fatia(b, i, 4).ok_or("chunk WebP truncado")?;
    let tamanho = u32_le(b, i + 4).ok_or("chunk WebP truncado")? as usize;
    let dados = fatia(b, i + 8, tamanho).ok_or("chunk WebP truncado")?;
    let seguinte = i + 8 + tamanho + (tamanho & 1);
    if seguinte > b.len() {
        return Err("enchimento de chunk WebP em falta");
    }
    Ok((fourcc, dados, seguinte))
}

fn webp_estendido(b: &[u8], vp8x: &[u8], mut i: usize) -> Result<(), Defeito> {
    if vp8x.len() < 10 {
        return Err("VP8X curto");
    }
    let flags = vp8x[0];
    if flags & 0b1100_0001 != 0 {
        return Err("VP8X: bits reservados activos");
    }
    if flags & 0b0000_0010 != 0 {
        return Err("WebP animado não é aceite como fotografia");
    }
    let largura = u24_le(vp8x, 4).unwrap_or(0) + 1;
    let altura = u24_le(vp8x, 7).unwrap_or(0) + 1;
    if u64::from(largura) * u64::from(altura) > u64::from(u32::MAX) {
        return Err("VP8X: tela demasiado grande");
    }
    let mut imagem = false;
    while i < b.len() {
        let (fourcc, dados, seguinte) = webp_chunk(b, i)?;
        match fourcc {
            b"VP8 " | b"VP8L" => {
                if imagem {
                    return Err("mais do que uma imagem no WebP");
                }
                if webp_imagem(fourcc, dados)? != (largura, altura) {
                    return Err("dimensões da imagem diferentes da tela VP8X");
                }
                imagem = true;
            }
            b"ALPH" if imagem => return Err("ALPH depois da imagem"),
            b"ANIM" | b"ANMF" | b"VP8X" => return Err("chunk WebP inesperado"),
            _ => {} // ALPH, ICCP, EXIF, XMP, desconhecidos: ignorados pelos leitores
        }
        i = seguinte;
    }
    if !imagem {
        return Err("WebP sem imagem");
    }
    Ok(())
}

/// Valida o cabeçalho de `VP8 ` (com perdas) ou `VP8L` (sem perdas) e devolve (largura, altura).
fn webp_imagem(fourcc: &[u8], d: &[u8]) -> Result<(u32, u32), Defeito> {
    if fourcc == b"VP8 " {
        if d.len() < 10 {
            return Err("VP8 curto");
        }
        let etiqueta = u24_le(d, 0).unwrap_or(0);
        let chave = etiqueta & 1 == 0;
        let versao = (etiqueta >> 1) & 7;
        let visivel = (etiqueta >> 4) & 1 == 1;
        let particao = (etiqueta >> 5) as usize;
        if !chave || versao > 3 || !visivel || particao > d.len() - 10 {
            return Err("VP8: cabeçalho de frame inválido");
        }
        if d[3..6] != [0x9D, 0x01, 0x2A] {
            return Err("VP8: código de início");
        }
        let largura = u32::from(u16_le(d, 6).unwrap_or(0) & 0x3FFF);
        let altura = u32::from(u16_le(d, 8).unwrap_or(0) & 0x3FFF);
        if largura == 0 || altura == 0 {
            return Err("VP8: dimensões nulas");
        }
        Ok((largura, altura))
    } else {
        if d.len() < 5 || d[0] != 0x2F {
            return Err("VP8L: assinatura");
        }
        let bits = u32_le(d, 1).unwrap_or(0);
        if bits >> 29 != 0 {
            return Err("VP8L: versão");
        }
        Ok(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
    }
}
