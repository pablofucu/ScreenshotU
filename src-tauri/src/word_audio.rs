//! Pronunciación de palabras japonesas para tarjetas de vocabulario en Anki (`AudioPalabra`).
//!
//! Estrategia en cascada con caché local en `<glossary>/media/word_<hash>.mp3`:
//! 1. Caché en disco: instantáneo y 100 % offline si la palabra ya se consultó alguna vez.
//! 2. Base de datos de pronunciación nativa (JapanesePod101, estándar de Yomitan): voces humanas
//!    japonesas en MP3, descartando el clip genérico de "sin audio" (52.288 bytes).
//! 3. Respaldo TTS japonés en MP3 (Google Translate TTS) para nombres propios o términos raros
//!    que no estén en la base de datos.
//! 4. Respaldo totalmente offline mediante voz sintética de Windows (`voice::synthesize` -> MP3).

use crate::glossary;
use std::path::Path;
use std::time::Duration;
use tauri::AppHandle;

/// Tamaño exacto (en bytes) del MP3 de relleno que devuelve JapanesePod101 cuando no tiene esa palabra.
const JPOD_MISSING_LEN: usize = 52_288;

/// Resultado de resolver el audio de pronunciación de una palabra.
#[derive(Debug, Clone)]
pub struct WordAudioResult {
    /// Nombre de archivo dentro de `<glossary>/media/` (ej. `word_0123456789abcdef.mp3`).
    pub filename: String,
    /// Origen del audio: `"jpod101"` | `"tts"` | `"synth"` | `"cache"`.
    pub source: String,
}

/// Nombre determinista en `<glossary>/media/` para un par `(term, reading)`.
pub fn cache_filename(term: &str, reading: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |s: &str| {
        for b in s.trim().bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= 0;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    feed(term);
    feed(reading);
    format!("word_{h:016x}.mp3")
}

/// Resuelve (usando caché local o descargando/sintetizando) el MP3 de pronunciación de una palabra.
/// Devuelve `None` solo si el término está vacío o fallan todas las fuentes.
pub fn resolve(app: &AppHandle, term: &str, reading: Option<&str>) -> Option<WordAudioResult> {
    let media_dir = glossary::media_dir(app);
    resolve_in_dir(&media_dir, term, reading)
}

/// Variante pura sobre un directorio de media (facilita pruebas y uso directo).
pub fn resolve_in_dir(media_dir: &Path, term: &str, reading: Option<&str>) -> Option<WordAudioResult> {
    let term = term.trim();
    if term.is_empty() {
        return None;
    }
    let reading = reading.map(str::trim).filter(|r| !r.is_empty()).unwrap_or("");
    let filename = cache_filename(term, reading);
    let path = media_dir.join(&filename);

    // 1. Caché local en disco.
    if path.is_file() && std::fs::metadata(&path).map(|m| m.len() >= 400).unwrap_or(false) {
        return Some(WordAudioResult {
            filename,
            source: "cache".into(),
        });
    }

    // 2. Base de datos de pronunciación nativa (JapanesePod101).
    if let Some(mp3) = fetch_jpod101(term, reading) {
        if write_atomic(&path, &mp3).is_ok() {
            return Some(WordAudioResult {
                filename,
                source: "jpod101".into(),
            });
        }
    }

    // 3. Respaldo TTS japonés (Google Translate TTS -> MP3).
    let tts_text = if !reading.is_empty() { reading } else { term };
    if let Some(mp3) = fetch_google_tts(tts_text) {
        if write_atomic(&path, &mp3).is_ok() {
            return Some(WordAudioResult {
                filename,
                source: "tts".into(),
            });
        }
    }

    // 4. Respaldo offline con voz sintética de Windows convertida a MP3.
    if let Ok(wav) = crate::voice::synthesize(tts_text) {
        if let Ok(mp3) = wav_bytes_to_mp3(&wav) {
            if write_atomic(&path, &mp3).is_ok() {
                return Some(WordAudioResult {
                    filename,
                    source: "synth".into(),
                });
            }
        }
    }

    None
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("mp3.tmp");
    std::fs::write(&tmp, bytes)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        // Si otro hilo ya lo creó en paralelo, damos por buena la escritura.
        if path.is_file() {
            return Ok(());
        }
        return Err(e);
    }
    Ok(())
}

fn is_pure_kana(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| {
            ('\u{3040}'..='\u{309F}').contains(&c)
                || ('\u{30A0}'..='\u{30FF}').contains(&c)
                || c == 'ー'
                || c == '・'
        })
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn is_valid_mp3(bytes: &[u8]) -> bool {
    if bytes.len() < 400 {
        return false;
    }
    // ID3v2 header ("ID3") o trama MPEG (sync word 11 bits a 1: 0xFF y (b1 & 0xE0) == 0xE0).
    bytes.starts_with(b"ID3") || (bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0)
}

fn http_get_bytes(url: &str, timeout_secs: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(4))
        .timeout(Duration::from_secs(timeout_secs))
        .build();
    let resp = agent
        .get(url)
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .call()
        .ok()?;
    if resp.status() != 200 {
        return None;
    }
    let mut buf = Vec::with_capacity(16 * 1024);
    resp.into_reader().take(2 * 1024 * 1024).read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn fetch_jpod101(term: &str, reading: &str) -> Option<Vec<u8>> {
    let mut urls: Vec<String> = Vec::new();
    let k = url_encode(term);
    let r = url_encode(reading);

    if !reading.is_empty() {
        if is_pure_kana(term) || term == reading {
            urls.push(format!(
                "https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?kana={r}"
            ));
        } else {
            urls.push(format!(
                "https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?kanji={k}&kana={r}"
            ));
        }
    } else if is_pure_kana(term) {
        urls.push(format!(
            "https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?kana={k}"
        ));
    } else {
        urls.push(format!(
            "https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?kanji={k}"
        ));
    }

    for url in urls {
        let Some(bytes) = http_get_bytes(&url, 6) else { continue };
        if bytes.len() == JPOD_MISSING_LEN || bytes.len() < 800 {
            continue;
        }
        if is_valid_mp3(&bytes) {
            return Some(bytes);
        }
    }
    None
}

fn fetch_google_tts(text: &str) -> Option<Vec<u8>> {
    let q = url_encode(text);
    let url = format!("https://translate.google.com/translate_tts?ie=UTF-8&tl=ja&client=tw-ob&q={q}");
    let bytes = http_get_bytes(&url, 6)?;
    if is_valid_mp3(&bytes) {
        Some(bytes)
    } else {
        None
    }
}

/// Convierte un WAV PCM 16-bit (como el que genera `voice::synthesize`) a MP3 mono.
fn wav_bytes_to_mp3(wav: &[u8]) -> Result<Vec<u8>, String> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err("Cabecera WAV inválida.".into());
    }
    let mut pos = 12usize;
    let mut channels = 1u16;
    let mut sample_rate = 16_000u32;
    let mut bits_per_sample = 16u16;
    let mut data: Option<&[u8]> = None;

    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let size = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]) as usize;
        pos += 8;
        if pos + size > wav.len() {
            break;
        }
        if id == b"fmt " && size >= 16 {
            channels = u16::from_le_bytes([wav[pos + 2], wav[pos + 3]]);
            sample_rate = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]]);
            bits_per_sample = u16::from_le_bytes([wav[pos + 14], wav[pos + 15]]);
        } else if id == b"data" {
            data = Some(&wav[pos..pos + size]);
        }
        pos += size + (size & 1);
    }

    let raw = data.ok_or_else(|| "WAV sin bloque data.".to_string())?;
    if bits_per_sample != 16 || channels == 0 {
        return Err("Formato WAV no soportado.".into());
    }
    let ch = channels as usize;
    let frame_bytes = ch * 2;
    let frames = raw.len() / frame_bytes;
    let mut mono = Vec::with_capacity(frames);
    for i in 0..frames {
        let mut acc: i32 = 0;
        for c in 0..ch {
            let off = i * frame_bytes + c * 2;
            acc += i16::from_le_bytes([raw[off], raw[off + 1]]) as i32;
        }
        mono.push((acc / ch as i32) as i16);
    }
    crate::audio::mp3::encode_mono_mp3(&mono, sample_rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_filename_es_determinista_y_seguro() {
        let a = cache_filename("勢い", "いきおい");
        let b = cache_filename(" 勢い ", " いきおい ");
        let c = cache_filename("寝る", "ねる");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.starts_with("word_") && a.ends_with(".mp3"));
        assert!(a.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.'));
    }

    #[test]
    fn detecta_kana_puro_y_codifica_url() {
        assert!(is_pure_kana("より"));
        assert!(is_pure_kana("カタカナ・ー"));
        assert!(!is_pure_kana("勢い"));
        assert!(!is_pure_kana(""));
        assert_eq!(url_encode("a-b_1.2"), "a-b_1.2");
        assert_eq!(url_encode("より"), "%E3%82%88%E3%82%8A");
    }

    #[test]
    fn convierte_wav_pcm16_a_mp3() {
        let pcm: Vec<i16> = (0..16_000)
            .map(|i| (8000.0 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 16_000.0).sin()) as i16)
            .collect();
        let wav = visor_core::audio::wav_mono16(&pcm, 16_000);
        let mp3 = wav_bytes_to_mp3(&wav).expect("convierte WAV a MP3");
        assert!(is_valid_mp3(&mp3));
    }
}
