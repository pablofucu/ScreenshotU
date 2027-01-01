//! Nucleo puro del sistema automatico de audio para minado en Anki:
//! - Bufer circular en RAM (`AudioRing`) con reloj monotono de fotogramas.
//! - Normalizacion fonetica a moras japonesas (hiragana) y alineamiento local (Smith-Waterman)
//!   para verificar que el audio corresponde de verdad a la frase `N` y no a la cola de `N-1`,
//!   a `N+1`, a musica de fondo o a una frase sin doblar.
//! - Motor de decision determinista (`decide_clip`) que maneja frases normales, pausas dramaticas,
//!   repeticiones de voz, colas heredadas, solapamientos y exclamaciones cortas.
//! - Remuestreo antialiasing a 16 kHz (para Silero VAD / SenseVoice), normalizacion de volumen,
//!   picos de forma de onda para la UI y empaquetado WAV de respaldo.

use crate::jp::tokenize::{kata_to_hira, Tokenizer};
use crate::jp::ReaderLine;
use serde::{Deserialize, Serialize};

/* ------------------------------------------------------------------ */
/* Conversiones basicas PCM y WAV                                      */
/* ------------------------------------------------------------------ */

/// Convierte bytes PCM de 16 bits little-endian en muestras (descarta un byte suelto final).
pub fn bytes_to_i16(b: &[u8]) -> Vec<i16> {
    b.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
}

/// Mezcla `channels` canales entrelazados a uno (media).
pub fn to_mono(samples: &[i16], channels: usize) -> Vec<i16> {
    if channels <= 1 {
        return samples.to_vec();
    }
    samples
        .chunks_exact(channels)
        .map(|f| (f.iter().map(|&s| s as i32).sum::<i32>() / channels as i32) as i16)
        .collect()
}

/// Convierte muestras `i16` a `f32` normalizado en `[-1.0, 1.0]`.
pub fn i16_to_f32(samples: &[i16]) -> Vec<f32> {
    samples.iter().map(|&s| s as f32 / 32768.0).collect()
}

/// Duracion en segundos.
pub fn secs(samples: usize, rate: u32) -> f32 {
    samples as f32 / rate.max(1) as f32
}

/// WAV PCM de 16 bits, mono.
pub fn wav_mono16(samples: &[i16], rate: u32) -> Vec<u8> {
    wav16(samples, rate, 1)
}

/// WAV PCM de 16 bits con `channels` canales entrelazados.
pub fn wav16(samples: &[i16], rate: u32, channels: u16) -> Vec<u8> {
    let block = 2 * channels;
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&channels.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * block as u32).to_le_bytes());
    v.extend_from_slice(&block.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

/* ------------------------------------------------------------------ */
/* Remuestreo a 16 kHz con filtro paso-bajo antialiasing               */
/* ------------------------------------------------------------------ */

struct LowPass {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl LowPass {
    fn new(rate: u32, cutoff: f32) -> Self {
        let w = 2.0 * std::f32::consts::PI * cutoff / rate.max(1) as f32;
        let (sin, cos) = w.sin_cos();
        let alpha = sin / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b = [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0].map(|v| v / a0);
        let a = [-2.0 * cos / a0, (1.0 - alpha) / a0];
        Self { b, a, x: [0.0; 2], y: [0.0; 2] }
    }

    fn run(&mut self, v: f32) -> f32 {
        let y = self.b[0] * v + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x = [v, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Convierte PCM entrelazado `i16` (mono o estereo) a `f32` mono a `target_rate` (normalmente 16 000 Hz)
/// con prefiltro paso-bajo antialiasing antes de diezmar.
pub fn resample_to_mono_f32(samples: &[i16], channels: usize, from_rate: u32, to_rate: u32) -> Vec<f32> {
    if samples.is_empty() || from_rate == 0 || to_rate == 0 {
        return Vec::new();
    }
    let ch = channels.max(1);
    let frames = samples.len() / ch;
    if frames == 0 {
        return Vec::new();
    }
    let mut mono = Vec::with_capacity(frames);
    if ch == 1 {
        for &s in samples {
            mono.push(s as f32 / 32768.0);
        }
    } else {
        let inv = 1.0 / (32768.0 * ch as f32);
        for f in samples.chunks_exact(ch) {
            let sum: f32 = f.iter().map(|&s| s as f32).sum();
            mono.push(sum * inv);
        }
    }
    if from_rate == to_rate {
        return mono;
    }
    if to_rate < from_rate {
        let cutoff = (to_rate as f32 * 0.45).min(from_rate as f32 * 0.48);
        let mut lp1 = LowPass::new(from_rate, cutoff);
        let mut lp2 = LowPass::new(from_rate, cutoff);
        for s in &mut mono {
            *s = lp2.run(lp1.run(*s));
        }
    }
    let out_len = ((frames as u64 * to_rate as u64) / from_rate as u64).max(1) as usize;
    let ratio = from_rate as f64 / to_rate as f64;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let idx = pos as usize;
        let frac = (pos - idx as f64) as f32;
        let a = mono[idx.min(frames - 1)];
        let b = mono[(idx + 1).min(frames - 1)];
        out.push(a + (b - a) * frac);
    }
    out
}

/* ------------------------------------------------------------------ */
/* Bufer circular en RAM con reloj monotono de fotogramas              */
/* ------------------------------------------------------------------ */

/// Bufer circular de audio PCM `i16` entrelazado (p. ej. 180 s a 44 100 Hz estereo ≈ 31 MB).
/// `total_frames` crece de forma monotona desde el inicio de la sesion, permitiendo asociar
/// cada linea de LunaHook a un rango exacto de fotogramas sin desplazamientos por envolver el bufer.
pub struct AudioRing {
    rate: u32,
    channels: usize,
    cap_frames: usize,
    buf: Vec<i16>,
    write_pos: usize,
    total_frames: u64,
}

impl AudioRing {
    pub fn new(rate: u32, channels: usize, max_secs: u32) -> Self {
        let channels = channels.max(1);
        let cap_frames = (rate.max(1) as usize).saturating_mul(max_secs.max(1) as usize);
        Self {
            rate: rate.max(1),
            channels,
            cap_frames,
            buf: vec![0; cap_frames * channels],
            write_pos: 0,
            total_frames: 0,
        }
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Fotograma monotono actual (total acumulado desde el inicio).
    pub fn total_frames(&self) -> u64 {
        self.total_frames
    }

    /// Primer fotograma que aun vive dentro del bufer circular.
    pub fn oldest_frame(&self) -> u64 {
        self.total_frames.saturating_sub(self.cap_frames as u64)
    }

    /// Inserta muestras entrelazadas (debe ser multiplo de `channels`; el resto se ignora).
    pub fn push_interleaved(&mut self, samples: &[i16]) {
        let frames = samples.len() / self.channels;
        if frames == 0 {
            return;
        }
        let samples = &samples[..frames * self.channels];
        if frames >= self.cap_frames {
            // Mas grande que todo el bufer: nos quedamos con el final exacto.
            let skip = (frames - self.cap_frames) * self.channels;
            self.buf.copy_from_slice(&samples[skip..]);
            self.write_pos = 0;
            self.total_frames += frames as u64;
            return;
        }
        let first = (self.cap_frames - self.write_pos).min(frames);
        let dst = self.write_pos * self.channels;
        self.buf[dst..dst + first * self.channels].copy_from_slice(&samples[..first * self.channels]);
        let rem = frames - first;
        if rem > 0 {
            self.buf[..rem * self.channels].copy_from_slice(&samples[first * self.channels..]);
            self.write_pos = rem;
        } else {
            self.write_pos = (self.write_pos + first) % self.cap_frames;
        }
        self.total_frames += frames as u64;
    }

    /// Rellena `frames` fotogramas de silencio (cuando WASAPI no entrega paquetes porque el juego calla).
    pub fn push_silence(&mut self, frames: usize) {
        if frames == 0 {
            return;
        }
        if frames >= self.cap_frames {
            self.buf.fill(0);
            self.write_pos = 0;
            self.total_frames += frames as u64;
            return;
        }
        let first = (self.cap_frames - self.write_pos).min(frames);
        let dst = self.write_pos * self.channels;
        self.buf[dst..dst + first * self.channels].fill(0);
        let rem = frames - first;
        if rem > 0 {
            self.buf[..rem * self.channels].fill(0);
            self.write_pos = rem;
        } else {
            self.write_pos = (self.write_pos + first) % self.cap_frames;
        }
        self.total_frames += frames as u64;
    }

    /// Extrae el rango `[start_frame, end_frame)` ajustado a lo que sigue disponible en el bufer.
    /// Devuelve `(inicio_real, pcm_entrelazado)` o `None` si el rango ya caduco o esta vacio.
    pub fn slice(&self, start_frame: u64, end_frame: u64) -> Option<(u64, Vec<i16>)> {
        let oldest = self.oldest_frame();
        let a = start_frame.max(oldest);
        let b = end_frame.min(self.total_frames);
        if b <= a {
            return None;
        }
        let count = (b - a) as usize;
        let offset_from_end = (self.total_frames - a) as usize;
        let start_idx = (self.write_pos + self.cap_frames - (offset_from_end % self.cap_frames)) % self.cap_frames;
        let mut out = Vec::with_capacity(count * self.channels);
        let first = (self.cap_frames - start_idx).min(count);
        let src = start_idx * self.channels;
        out.extend_from_slice(&self.buf[src..src + first * self.channels]);
        let rem = count - first;
        if rem > 0 {
            out.extend_from_slice(&self.buf[..rem * self.channels]);
        }
        Some((a, out))
    }

    /// Limpia todo el bufer y reinicia el reloj de fotogramas.
    pub fn clear(&mut self) {
        self.buf.fill(0);
        self.write_pos = 0;
        self.total_frames = 0;
    }
}

/* ------------------------------------------------------------------ */
/* Postprocesado: recorte, fundidos, normalizacion y picos de onda     */
/* ------------------------------------------------------------------ */

/// Recorta `[start_s - pad_before_ms, end_s + pad_after_ms]` de un bufer entrelazado, mezcla a mono,
/// elimina DC, normaliza el volumen con limite seguro (sin amplificar ruido de fondo) y aplica fundidos de 15 ms.
pub fn extract_and_normalize(
    interleaved: &[i16],
    channels: usize,
    rate: u32,
    start_s: f32,
    end_s: f32,
    pad_before_ms: u32,
    pad_after_ms: u32,
) -> Option<Vec<i16>> {
    let ch = channels.max(1);
    let total_frames = interleaved.len() / ch;
    if total_frames == 0 || rate == 0 || end_s <= start_s {
        return None;
    }
    let start_f = ((start_s - pad_before_ms as f32 / 1000.0).max(0.0) * rate as f32).floor() as usize;
    let end_f = (((end_s + pad_after_ms as f32 / 1000.0) * rate as f32).ceil() as usize).min(total_frames);
    if end_f <= start_f + (rate as usize / 20) {
        // Menos de 50 ms no sirve como clip usable.
        return None;
    }
    let slice = &interleaved[start_f * ch..end_f * ch];
    let mono = to_mono(slice, ch);
    if mono.is_empty() {
        return None;
    }

    // Eliminacion de DC y medicion de pico y RMS.
    let mean = mono.iter().map(|&s| s as f64).sum::<f64>() / mono.len() as f64;
    let mut floats: Vec<f32> = Vec::with_capacity(mono.len());
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    for &s in &mono {
        let v = (s as f64 - mean) as f32 / 32768.0;
        let a = v.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += (v as f64) * (v as f64);
        floats.push(v);
    }
    if peak < 1e-4 {
        return None;
    }
    let rms = (sum_sq / floats.len() as f64).sqrt() as f32;

    // Objetivo: RMS ~ -16 dBFS (0.158) sin pasar el pico de -1.5 dBFS (0.84) ni subir mas de +14 dB (5.0x).
    let target_rms = 0.158f32;
    let max_peak = 0.84f32;
    let desired_gain = if rms > 1e-4 { (target_rms / rms).clamp(0.5, 5.0) } else { 1.0 };
    let gain = desired_gain.min(max_peak / peak);

    let fade = (rate as usize * 15 / 1000).min(floats.len() / 3);
    let n = floats.len();
    let mut out = Vec::with_capacity(n);
    for (i, &v) in floats.iter().enumerate() {
        let mut g = gain;
        if fade > 0 {
            if i < fade {
                let t = i as f32 / fade as f32;
                g *= 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
            } else if i >= n - fade {
                let t = (n - 1 - i) as f32 / fade as f32;
                g *= 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
            }
        }
        let s = (v * g * 32767.0).clamp(-32767.0, 32767.0).round() as i16;
        out.push(s);
    }
    Some(out)
}

/// Genera `bars` barras de amplitud (`0..=100`) para dibujar la forma de onda de una ventana en la interfaz.
pub fn waveform_peaks(interleaved: &[i16], channels: usize, bars: usize) -> Vec<u8> {
    let ch = channels.max(1);
    let frames = interleaved.len() / ch;
    let bars = bars.clamp(8, 240);
    if frames == 0 {
        return vec![0; bars];
    }
    let mut raw = Vec::with_capacity(bars);
    let mut max_val = 1.0f32;
    for b in 0..bars {
        let a = b * frames / bars;
        let z = ((b + 1) * frames / bars).max(a + 1).min(frames);
        let mut p = 0.0f32;
        for f in a..z {
            let mut acc = 0.0f32;
            for c in 0..ch {
                acc += interleaved[f * ch + c] as f32;
            }
            let v = (acc / ch as f32).abs();
            if v > p {
                p = v;
            }
        }
        if p > max_val {
            max_val = p;
        }
        raw.push(p);
    }
    // Compresion suave (raiz cuadrada) para que voces suaves sigan viendose bien frente a picos fuertes.
    raw.into_iter()
        .map(|p| ((p / max_val).sqrt() * 100.0).round().clamp(0.0, 100.0) as u8)
        .collect()
}

/* ------------------------------------------------------------------ */
/* Normalizacion fonetica japonesa y alineamiento local                */
/* ------------------------------------------------------------------ */

/// Quita etiquetas especiales de SenseVoice (`<|ja|>`, `<|Speech|>`, `<|BGM|>`, ...).
pub fn strip_asr_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find("<|") {
        out.push_str(&rest[..a]);
        if let Some(b) = rest[a + 2..].find("|>") {
            rest = &rest[a + 2 + b + 2..];
        } else {
            break;
        }
    }
    out.push_str(rest);
    out
}

/// Normaliza texto en kana (hiragana/katakana) a moras foneticas comparables:
/// - Katakana -> hiragana.
/// - Elimina signos, comillas, espacios y etiquetas `<|...|>`.
/// - Unifica equivalencias foneticas del japones hablado (`ぢ->じ`, `づ->ず`, `を->お`, `ゐ->い`, `ゑ->え`).
/// - Quita `ー` y colapsa vocales largas (`おう->お`, `えい->え`, `ああ->あ`, etc.) que el doblaje y el ASR
///   escriben indistintamente (`ほんとう` / `ほんと` / `ほんとー`).
pub fn normalize_phonetic(s: &str) -> String {
    let clean = strip_asr_tags(s);
    let hira = kata_to_hira(&clean);
    let mut raw: Vec<char> = Vec::with_capacity(hira.len());
    for c in hira.chars() {
        let mapped = match c {
            'ぢ' => 'じ',
            'づ' => 'ず',
            'を' => 'お',
            'ゐ' => 'い',
            'ゑ' => 'え',
            'ぁ' => 'あ',
            'ぃ' => 'い',
            'ぅ' => 'う',
            'ぇ' => 'え',
            'ぉ' => 'お',
            'ー' | 'ｰ' | '〜' | '～' => continue,
            c if ('\u{3041}'..='\u{3096}').contains(&c) => c,
            c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
            // Si quedase algun kanji sin lectura, se conserva para no perder informacion.
            c if ('\u{4E00}'..='\u{9FFF}').contains(&c) => c,
            _ => continue,
        };
        raw.push(mapped);
    }

    // Colapsar prolongaciones vocalicas: X + vocal prolongadora -> X
    let mut out = String::with_capacity(raw.len() * 3);
    let mut prev_vowel: Option<char> = None;
    let mut prev_char: Option<char> = None;
    for c in raw {
        let is_long = match (prev_vowel, c) {
            (Some('あ'), 'あ') => true,
            (Some('い'), 'い') => true,
            (Some('う'), 'う') => true,
            (Some('え'), 'え' | 'い') => true,
            (Some('お'), 'お' | 'う') => true,
            _ => false,
        };
        if is_long && prev_char != Some('っ') {
            continue;
        }
        // Evitar duplicacion exagerada de la misma letra (p. ej. "ああああ" -> "あ").
        if prev_char == Some(c) && matches!(c, 'あ' | 'い' | 'う' | 'え' | 'お' | 'っ' | 'ん') {
            continue;
        }
        out.push(c);
        prev_char = Some(c);
        prev_vowel = kana_vowel(c);
    }
    out
}

fn kana_vowel(c: char) -> Option<char> {
    match c {
        'あ' | 'か' | 'が' | 'さ' | 'ざ' | 'た' | 'だ' | 'な' | 'は' | 'ば' | 'ぱ' | 'ま' | 'や' | 'ゃ' | 'ら' | 'わ' => Some('あ'),
        'い' | 'き' | 'ぎ' | 'し' | 'じ' | 'ち' | 'に' | 'ひ' | 'び' | 'ぴ' | 'み' | 'り' => Some('い'),
        'う' | 'く' | 'ぐ' | 'す' | 'ず' | 'つ' | 'ぬ' | 'ふ' | 'ぶ' | 'ぷ' | 'む' | 'ゆ' | 'ゅ' | 'る' => Some('う'),
        'え' | 'け' | 'げ' | 'せ' | 'ぜ' | 'て' | 'で' | 'ね' | 'へ' | 'べ' | 'ぺ' | 'め' | 'れ' => Some('え'),
        'お' | 'こ' | 'ご' | 'そ' | 'ぞ' | 'と' | 'ど' | 'の' | 'ほ' | 'ぼ' | 'ぽ' | 'も' | 'よ' | 'ょ' | 'ろ' => Some('お'),
        _ => None,
    }
}

/// Extrae las moras foneticas de una `ReaderLine` aprovechando los tokens y furigana ya calculados.
pub fn morae_from_line(line: &ReaderLine) -> String {
    if line.toks.is_empty() {
        return normalize_phonetic(&line.text);
    }
    let mut buf = String::new();
    for tok in &line.toks {
        let surf: String = tok.parts.iter().map(|p| p.0.as_str()).collect();
        if tok.pos == "p" {
            match surf.as_str() {
                "は" => {
                    buf.push('わ');
                    continue;
                }
                "へ" => {
                    buf.push('え');
                    continue;
                }
                "を" => {
                    buf.push('お');
                    continue;
                }
                _ => {}
            }
        }
        for (s, rd) in &tok.parts {
            match rd.as_deref().filter(|r| !r.is_empty()) {
                Some(r) => buf.push_str(r),
                None => buf.push_str(s),
            }
        }
    }
    normalize_phonetic(&buf)
}

/// Extrae las moras foneticas de un texto japones arbitrario (como la salida de SenseVoice) usando Lindera.
pub fn morae_from_text(tok: Option<&Tokenizer>, text: &str) -> String {
    let clean = strip_asr_tags(text);
    let Some(t) = tok else {
        return normalize_phonetic(&clean);
    };
    let (_, morphemes) = t.analyze(&clean, &[]);
    if morphemes.is_empty() {
        return normalize_phonetic(&clean);
    }
    let mut buf = String::new();
    for m in &morphemes {
        if m.pos == "p" {
            match m.surface.as_str() {
                "は" => {
                    buf.push('わ');
                    continue;
                }
                "へ" => {
                    buf.push('え');
                    continue;
                }
                "を" => {
                    buf.push('お');
                    continue;
                }
                _ => {}
            }
        }
        if !m.reading.is_empty() {
            buf.push_str(&m.reading);
        } else {
            buf.push_str(&m.surface);
        }
    }
    normalize_phonetic(&buf)
}

/// Token devuelto por SenseVoice con su marca temporal en segundos (relativa al inicio del segmento/ventana).
#[derive(Debug, Clone, PartialEq)]
pub struct AsrToken {
    pub text: String,
    pub start_s: f32,
    pub end_s: f32,
}

/// Mora fonetica individual con marca temporal interpolada.
#[derive(Debug, Clone, PartialEq)]
pub struct TimedMora {
    pub ch: char,
    pub start_s: f32,
    pub end_s: f32,
}

/// Expande los tokens con marcas de tiempo de SenseVoice a moras normalizadas con tiempos interpolados.
pub fn expand_timed_tokens(tok: Option<&Tokenizer>, tokens: &[AsrToken]) -> Vec<TimedMora> {
    let mut out = Vec::new();
    for t in tokens {
        let morae = morae_from_text(tok, &t.text);
        let chars: Vec<char> = morae.chars().collect();
        if chars.is_empty() {
            continue;
        }
        let span = (t.end_s - t.start_s).max(0.04);
        let step = span / chars.len() as f32;
        for (i, ch) in chars.into_iter().enumerate() {
            let a = t.start_s + i as f32 * step;
            let b = a + step;
            out.push(TimedMora { ch, start_s: a, end_s: b });
        }
    }
    out
}

/// Puntuacion de sustitucion entre dos moras japonesas (permite tolerancia suave a sonorizacion y vocales).
fn mora_pair_score(a: char, b: char) -> f32 {
    if a == b {
        return 2.0;
    }
    let same_base = matches!(
        (a, b),
        ('は', 'わ') | ('わ', 'は') | ('へ', 'え') | ('え', 'へ')
            | ('か', 'が') | ('が', 'か') | ('き', 'ぎ') | ('ぎ', 'き') | ('く', 'ぐ') | ('ぐ', 'く')
            | ('け', 'げ') | ('げ', 'け') | ('こ', 'ご') | ('ご', 'こ')
            | ('さ', 'ざ') | ('ざ', 'さ') | ('し', 'じ') | ('じ', 'し') | ('す', 'ず') | ('ず', 'す')
            | ('せ', 'ぜ') | ('ぜ', 'せ') | ('そ', 'ぞ') | ('ぞ', 'そ')
            | ('た', 'だ') | ('だ', 'た') | ('ち', 'じ') | ('じ', 'ち') | ('つ', 'ず') | ('ず', 'つ')
            | ('て', 'で') | ('で', 'て') | ('と', 'ど') | ('ど', 'と')
            | ('は', 'ば') | ('ば', 'は') | ('は', 'ぱ') | ('ぱ', 'は') | ('ば', 'ぱ') | ('ぱ', 'ば')
            | ('ひ', 'び') | ('び', 'ひ') | ('ひ', 'ぴ') | ('ぴ', 'ひ') | ('び', 'ぴ') | ('ぴ', 'び')
            | ('ふ', 'ぶ') | ('ぶ', 'ふ') | ('ふ', 'ぷ') | ('ぷ', 'ふ') | ('ぶ', 'ぷ') | ('ぷ', 'ぶ')
            | ('へ', 'べ') | ('べ', 'へ') | ('へ', 'ぺ') | ('ぺ', 'へ') | ('べ', 'ぺ') | ('ぺ', 'べ')
            | ('ほ', 'ぼ') | ('ぼ', 'ほ') | ('ほ', 'ぽ') | ('ぽ', 'ほ') | ('ぼ', 'ぽ') | ('ぽ', 'ぼ')
            | ('ん', 'う') | ('う', 'ん')
    );
    if same_base {
        0.9
    } else if kana_vowel(a).is_some() && kana_vowel(a) == kana_vowel(b) {
        -0.35
    } else {
        -1.35
    }
}

/// Resultado del alineamiento local Smith-Waterman entre `haystack` (ASR) y `needle` (frase de referencia).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlignResult {
    /// Puntuacion combinada en `[0.0, 1.0]`.
    pub score: f32,
    /// Porcentaje de la frase de referencia (`needle`) cubierto por la coincidencia.
    pub needle_cov: f32,
    /// Porcentaje del texto ASR (`haystack`) explicado por la coincidencia.
    pub hay_prec: f32,
    /// Puntuacion bruta maxima del alineamiento (util para exigir un minimo de moras reales).
    pub raw: f32,
    /// Rango `[hay_start, hay_end)` dentro de `haystack` donde se alinea `needle`.
    pub hay_start: usize,
    pub hay_end: usize,
}

/// Alineamiento local Smith-Waterman en moras: localiza con precision donde empieza y acaba `needle`
/// dentro de `haystack`, incluso si `haystack` incluye la cola de la frase anterior o el inicio de la siguiente.
pub fn align_morae(haystack: &[char], needle: &[char]) -> AlignResult {
    let m = haystack.len();
    let n = needle.len();
    if m == 0 || n == 0 {
        return AlignResult { score: 0.0, needle_cov: 0.0, hay_prec: 0.0, raw: 0.0, hay_start: 0, hay_end: 0 };
    }
    const GAP: f32 = 1.45;
    let cols = m + 1;
    let mut dp = vec![0.0f32; (n + 1) * cols];
    // 0 = stop, 1 = diag, 2 = up (skip needle), 3 = left (skip haystack)
    let mut bt = vec![0u8; (n + 1) * cols];
    let mut best_raw = 0.0f32;
    let mut best_i = 0usize;
    let mut best_j = 0usize;

    for i in 1..=n {
        let row = i * cols;
        let prev = (i - 1) * cols;
        for j in 1..=m {
            let diag = dp[prev + j - 1] + mora_pair_score(needle[i - 1], haystack[j - 1]);
            let up = dp[prev + j] - GAP;
            let left = dp[row + j - 1] - GAP;
            let mut val = 0.0f32;
            let mut dir = 0u8;
            if diag > val {
                val = diag;
                dir = 1;
            }
            if up > val {
                val = up;
                dir = 2;
            }
            if left > val {
                val = left;
                dir = 3;
            }
            dp[row + j] = val;
            bt[row + j] = dir;
            if val > best_raw {
                best_raw = val;
                best_i = i;
                best_j = j;
            }
        }
    }

    if best_raw <= 0.0 {
        return AlignResult { score: 0.0, needle_cov: 0.0, hay_prec: 0.0, raw: 0.0, hay_start: 0, hay_end: 0 };
    }

    let mut i = best_i;
    let mut j = best_j;
    while i > 0 && j > 0 {
        match bt[i * cols + j] {
            1 => {
                i -= 1;
                j -= 1;
            }
            2 => i -= 1,
            3 => j -= 1,
            _ => break,
        }
    }
    let hay_start = j;
    let hay_end = best_j;

    let needle_cov = (best_raw / (2.0 * n as f32)).clamp(0.0, 1.0);
    let hay_prec = (best_raw / (2.0 * m as f32)).clamp(0.0, 1.0);
    let span_len = (hay_end - hay_start).max(1);
    let span_prec = (best_raw / (2.0 * span_len as f32)).clamp(0.0, 1.0);
    // Combinacion equilibrada: premia que cubra la frase esperada y que el tramo alineado sea nitido.
    let score = (0.62 * needle_cov + 0.23 * span_prec + 0.15 * hay_prec).clamp(0.0, 1.0);

    AlignResult { score, needle_cov, hay_prec, raw: best_raw, hay_start, hay_end }
}

/* ------------------------------------------------------------------ */
/* Motor de decision anti-falsos-positivos (`decide_clip`)             */
/* ------------------------------------------------------------------ */

/// Evento acustico reconocido por SenseVoice (normalizado).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AcousticEvent {
    Speech,
    Laughter,
    Crying,
    Bgm,
    Applause,
    Other,
}

impl AcousticEvent {
    pub fn parse(raw: &str) -> Self {
        let u = raw.to_ascii_uppercase();
        if u.contains("BGM") || u.contains("MUSIC") {
            Self::Bgm
        } else if u.contains("LAUGH") {
            Self::Laughter
        } else if u.contains("CRY") {
            Self::Crying
        } else if u.contains("APPLAUSE") {
            Self::Applause
        } else if u.is_empty() || u.contains("SPEECH") || u.contains("EVENT_UNK") {
            Self::Speech
        } else {
            Self::Other
        }
    }

    pub fn is_vocal(self) -> bool {
        matches!(self, Self::Speech | Self::Laughter | Self::Crying)
    }
}

/// Segmento de voz detectado por el VAD junto con su transcripcion SenseVoice (ya en tiempos de la ventana).
#[derive(Debug, Clone)]
pub struct CandidateSegment {
    pub start_s: f32,
    pub end_s: f32,
    pub transcript: String,
    pub morae: Vec<TimedMora>,
    pub event: AcousticEvent,
}

/// Entrada pura para decidir si la frase `N` esta doblada y que rango `[start_s, end_s]` le corresponde.
#[derive(Debug, Clone)]
pub struct DecisionInput {
    /// Inicio y fin esperados de la linea `N` en segundos relativos al inicio de la ventana extraida.
    pub line_start_s: f32,
    pub line_end_s: f32,
    /// Moras foneticas de la linea `N`, de la anterior `N-1` y de la siguiente `N+1`.
    pub target_morae: String,
    pub prev_morae: Option<String>,
    pub next_morae: Option<String>,
    /// `true` si la linea tiene nombre de personaje asignado (pista debil, nunca bloquea narradores doblados).
    pub has_speaker: bool,
    /// Segmentos VAD+ASR encontrados en la ventana (pueden incluir el final de `N-1` o el inicio de `N+1`).
    pub segments: Vec<CandidateSegment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Confidence {
    High,
    Medium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnvoicedReason {
    NoSpeech,
    BleedFromPrev,
    BleedFromNext,
    MismatchOrBgm,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "verdict", rename_all = "camelCase")]
pub enum ClipDecision {
    Voiced {
        start_s: f32,
        end_s: f32,
        confidence: Confidence,
        score: f32,
        transcript: String,
    },
    Unvoiced {
        reason: UnvoicedReason,
        best_score: f32,
        transcript: String,
    },
}

/// Comprueba si `next` es una continuación progresiva de `prev` dentro de la misma caja de diálogo
/// (p. ej. caja que va añadiendo oración 1 -> oración 1+2 -> oración 1+2+3 sin borrarse).
pub fn is_progressive_continuation(prev_text: &str, next_text: &str, prev_morae: &str, next_morae: &str) -> bool {
    const TRIM: &[char] = &[' ', '\t', '\r', '\n', '\u{3000}', '「', '」', '『', '』', '（', '）', '(', ')'];
    let p_tx = prev_text.trim_matches(TRIM);
    let n_tx = next_text.trim_matches(TRIM);
    if p_tx.chars().count() >= 2 && n_tx.len() > p_tx.len() && n_tx.starts_with(p_tx) {
        return true;
    }
    let p_len = prev_morae.chars().count();
    let n_len = next_morae.chars().count();
    p_len >= 3 && n_len > p_len + 1 && next_morae.starts_with(prev_morae)
}

/// Evalua todos los segmentos VAD+ASR de la ventana (individuales y grupos contiguos separados por pausas
/// dramaticas o entre oraciones compuestas de hasta 4,2 s) y decide de forma determinista si la frase `N`
/// esta doblada y su recorte exacto.
pub fn decide_clip(input: &DecisionInput) -> ClipDecision {
    // Margen temporal donde puede empezar/terminar una voz de la linea N.
    let win_a = (input.line_start_s - 0.45).max(0.0);
    let win_b = input.line_end_s + 0.35;

    // Filtrar segmentos que al menos tocan la ventana de la linea N.
    let touching: Vec<&CandidateSegment> = input
        .segments
        .iter()
        .filter(|s| s.end_s > input.line_start_s - 0.20 && s.start_s < win_b)
        .collect();

    if touching.is_empty() {
        return ClipDecision::Unvoiced {
            reason: UnvoicedReason::NoSpeech,
            best_score: 0.0,
            transcript: String::new(),
        };
    }

    let target_chars: Vec<char> = input.target_morae.chars().collect();
    let prev_chars: Vec<char> = input.prev_morae.as_deref().unwrap_or("").chars().collect();
    let next_chars: Vec<char> = input.next_morae.as_deref().unwrap_or("").chars().collect();

    // Si la linea actual es casi identica a la anterior (repeticion literaria) o es una continuacion progresiva
    // de la caja anterior (`prev` es prefijo/subconjunto de `target`), no penalizar por `prev`.
    let prev_is_progressive = !prev_chars.is_empty()
        && target_chars.len() > prev_chars.len()
        && (target_chars.starts_with(&prev_chars)
            || (prev_chars.len() >= 4 && align_morae(&target_chars, &prev_chars).needle_cov >= 0.85));
    let prev_same_as_target = prev_is_progressive
        || (!prev_chars.is_empty()
            && !target_chars.is_empty()
            && align_morae(&prev_chars, &target_chars).needle_cov >= 0.85
            && align_morae(&target_chars, &prev_chars).needle_cov >= 0.85);
    let next_same_as_target = !next_chars.is_empty()
        && !target_chars.is_empty()
        && align_morae(&next_chars, &target_chars).needle_cov >= 0.85
        && align_morae(&target_chars, &next_chars).needle_cov >= 0.85;

    // Construimos candidatos: cada segmento suelto + agrupaciones contiguas con pausas <= 4.2 s
    // (soporta frases compuestas de varias oraciones y pausas dramaticas largas; si el jugador repite la voz,
    // el ranking penaliza la menor precision `hay_prec` y la mayor duracion para elegir una sola toma).
    struct EvalCand {
        vad_start_s: f32,
        vad_end_s: f32,
        transcript: String,
        morae: Vec<TimedMora>,
    }

    let mut cands: Vec<EvalCand> = Vec::new();
    for i in 0..touching.len() {
        let mut combined_morae = Vec::new();
        let mut combined_text = String::new();
        let start_s = touching[i].start_s;
        let mut prev_end = start_s;
        for j in i..touching.len() {
            let seg = touching[j];
            if j > i {
                let gap = seg.start_s - prev_end;
                if gap > 4.20 {
                    break;
                }
                if seg.end_s - start_s > 38.0 {
                    break;
                }
                // No unir un tramo que empieza claramente ya dentro de la siguiente linea.
                if seg.start_s > input.line_end_s - 0.05 {
                    break;
                }
            }
            if !combined_text.is_empty() && !seg.transcript.is_empty() {
                combined_text.push(' ');
            }
            combined_text.push_str(&seg.transcript);
            combined_morae.extend(seg.morae.iter().cloned());
            prev_end = seg.end_s;
            cands.push(EvalCand {
                vad_start_s: start_s,
                vad_end_s: seg.end_s,
                transcript: combined_text.clone(),
                morae: combined_morae.clone(),
            });
            // Permitir hasta 12 tramos seguidos (frases compuestas de varias oraciones con respiraciones).
            if j - i >= 11 {
                break;
            }
        }
    }

    // ---- CASO A: Frase normal (>= 4 moras) -> verificacion fonetica estricta ----
    if target_chars.len() >= 4 {
        let mut best_voiced: Option<(f32, f32, f32, Confidence, f32, String)> = None;
        let mut saw_prev_bleed = false;
        let mut saw_next_bleed = false;
        let mut best_reject_score = 0.0f32;
        let mut best_reject_tx = String::new();

        for c in &cands {
            let hay: Vec<char> = c.morae.iter().map(|m| m.ch).collect();
            let al = align_morae(&hay, &target_chars);
            let prev_al = if prev_chars.is_empty() || prev_same_as_target {
                AlignResult { score: 0.0, needle_cov: 0.0, hay_prec: 0.0, raw: 0.0, hay_start: 0, hay_end: 0 }
            } else {
                align_morae(&hay, &prev_chars)
            };
            let next_al = if next_chars.is_empty() || next_same_as_target {
                AlignResult { score: 0.0, needle_cov: 0.0, hay_prec: 0.0, raw: 0.0, hay_start: 0, hay_end: 0 }
            } else {
                align_morae(&hay, &next_chars)
            };

            if al.score > best_reject_score {
                best_reject_score = al.score;
                best_reject_tx = c.transcript.clone();
            }

            let started_before_line = c.vad_start_s < input.line_start_s - 0.45;
            let started_after_line = c.vad_start_s > input.line_end_s - 0.05;

            // Comprobar si todo el tramo pertenece en realidad a N-1 o a N+1.
            // OJO: si el tramo combina N-1 + N juntos (sin silencio entre ambos), `al` cubre bien `target`
            // Y `hay_start > 0` (empieza despues de la cola de N-1). En ese caso NO lo rechazamos: recortamos!
            let aligned_span_valid = al.raw >= 5.0 && al.hay_end > al.hay_start;
            let aligned_start_s = if aligned_span_valid { c.morae[al.hay_start].start_s } else { c.vad_start_s };
            let aligned_end_s = if aligned_span_valid { c.morae[al.hay_end - 1].end_s } else { c.vad_end_s };

            // Si el segmento entero solo coincide con N-1 (y no con N), marcarlo como bleed de N-1.
            if started_before_line && prev_al.hay_prec >= 0.42 && prev_al.score > al.score + 0.12 && al.needle_cov < 0.35 {
                saw_prev_bleed = true;
                continue;
            }
            if started_after_line && next_al.hay_prec >= 0.42 && next_al.score > al.score + 0.12 && al.needle_cov < 0.35 {
                saw_next_bleed = true;
                continue;
            }

            // Si la parte alineada empieza muy antes de la linea N, es cola de N-1.
            if aligned_span_valid && aligned_start_s < input.line_start_s - 0.55 && al.needle_cov < 0.55 {
                saw_prev_bleed = true;
                continue;
            }
            // Si la parte alineada empieza despues del fin de la linea N, pertenece a N+1.
            if aligned_span_valid && aligned_start_s > input.line_end_s + 0.05 {
                saw_next_bleed = true;
                continue;
            }

            // Determinar si la coincidencia fonetica basta para aceptar el tramo.
            let beats_prev = prev_same_as_target
                || al.needle_cov >= prev_al.needle_cov + 0.08
                || (al.needle_cov >= 0.48 && aligned_start_s >= input.line_start_s - 0.40);
            let beats_next = next_same_as_target
                || al.needle_cov >= next_al.needle_cov + 0.08
                || aligned_end_s <= input.line_end_s + 0.15;

            let verdict_conf = if aligned_span_valid && al.score >= 0.44 && al.needle_cov >= 0.34 && beats_prev && beats_next {
                Some(Confidence::High)
            } else if aligned_span_valid
                && al.score >= 0.29
                && al.needle_cov >= 0.24
                && !started_before_line
                && !started_after_line
                && beats_prev
                && beats_next
            {
                Some(Confidence::Medium)
            } else {
                None
            };

            let Some(conf) = verdict_conf else { continue };

            // Calcular bordes exactos:
            // - Si el tramo VAD venia arrastrado de N-1 (solapado sin silencio), cortamos en el primer token de N.
            // - Si el tramo VAD nacio limpiamente en N, usamos el borde del VAD (no corta consonantes iniciales).
            let trim_start = if started_before_line && al.hay_start > 0 {
                (aligned_start_s - 0.06).max(win_a)
            } else {
                c.vad_start_s.max(win_a)
            };
            // Igualmente al final: si el tramo VAD se mete mucho en N+1 y hay tokens extra despues, cortar en el ultimo token de N.
            let spills_into_next = c.vad_end_s > input.line_end_s + 0.45 && al.hay_end < hay.len();
            let trim_end = if spills_into_next {
                (aligned_end_s + 0.08).min(c.vad_end_s)
            } else {
                c.vad_end_s
            };
            if trim_end <= trim_start + 0.08 {
                continue;
            }

            // En caso de repeticion de voz (2 tomas iguales), preferimos mayor cobertura y menor desperdicio (tramo mas limpio).
            // En frases compuestas con varias oraciones y pausas largas, unir tramos sube mucho `needle_cov` manteniendo `hay_prec` alto.
            let rank = al.score + 0.35 * al.needle_cov + 0.25 * al.hay_prec - 0.006 * (trim_end - trim_start).max(0.0);
            let replace = match &best_voiced {
                None => true,
                Some((best_rank, _, _, _, _, _)) => rank > *best_rank,
            };
            if replace {
                best_voiced = Some((rank, trim_start, trim_end, conf, al.score, c.transcript.clone()));
            }
        }

        if let Some((_, start_s, end_s, confidence, score, transcript)) = best_voiced {
            return ClipDecision::Voiced { start_s, end_s, confidence, score, transcript };
        }

        let reason = if saw_prev_bleed {
            UnvoicedReason::BleedFromPrev
        } else if saw_next_bleed {
            UnvoicedReason::BleedFromNext
        } else {
            UnvoicedReason::MismatchOrBgm
        };
        return ClipDecision::Unvoiced { reason, best_score: best_reject_score, transcript: best_reject_tx };
    }

    // ---- CASO B: Frases muy cortas / exclamaciones / suspiros (0..=3 moras: "えっ", "ふふっ", "……") ----
    let mut best_short: Option<(f32, f32, f32, Confidence, String)> = None;
    let mut saw_prev_bleed = false;

    for seg in &touching {
        let dur = seg.end_s - seg.start_s;
        if dur < 0.10 || dur > 4.0 {
            continue;
        }
        // Un inicio arrastrado desde N-1 jamas puede aceptarse como exclamacion corta de N.
        if seg.start_s < input.line_start_s - 0.35 {
            saw_prev_bleed = true;
            continue;
        }
        // Debe nacer pronto tras aparecer la frase corta (o justo al aparecer), antes de la siguiente linea.
        if seg.start_s > input.line_end_s - 0.05 || seg.start_s > input.line_start_s + 1.80 {
            continue;
        }
        // Nota: SenseVoice marca `Bgm` cuando hay voz CON musica de fondo (tipico en novelas visuales);
        // solo descartamos eventos claramente no vocales como `Applause` u `Other`.
        if matches!(seg.event, AcousticEvent::Applause | AcousticEvent::Other) {
            continue;
        }

        let hay: Vec<char> = seg.morae.iter().map(|m| m.ch).collect();
        if !prev_chars.is_empty() && !prev_same_as_target && hay.len() >= 2 {
            let prev_al = align_morae(&hay, &prev_chars);
            if prev_al.hay_prec >= 0.50 {
                saw_prev_bleed = true;
                continue;
            }
        }

        if target_chars.is_empty() {
            // Lineas de pura puntuacion ("……", "！？"): solo aceptar si hay hablante y el estallido nace justo al inicio.
            if !input.has_speaker || seg.start_s > input.line_start_s + 0.90 || dur > 2.2 {
                continue;
            }
            let rank = 0.55 - (seg.start_s - input.line_start_s).abs() * 0.1;
            if best_short.as_ref().map(|b| rank > b.0).unwrap_or(true) {
                best_short = Some((rank, seg.start_s, seg.end_s, Confidence::Medium, seg.transcript.clone()));
            }
            continue;
        }

        // 1..=3 moras (p. ej. "えっ", "うん", "ふふっ", "待って"):
        let al = align_morae(&hay, &target_chars);
        let (conf, rank) = if al.score >= 0.45 {
            (Confidence::High, 0.8 + al.score)
        } else if seg.event == AcousticEvent::Laughter || seg.event == AcousticEvent::Crying {
            (Confidence::Medium, 0.65)
        } else if hay.len() <= 5 && dur <= 2.4 && (input.has_speaker || al.raw > 0.0) {
            (Confidence::Medium, 0.50 + al.score * 0.5)
        } else {
            continue;
        };

        if best_short.as_ref().map(|b| rank > b.0).unwrap_or(true) {
            best_short = Some((rank, seg.start_s, seg.end_s, conf, seg.transcript.clone()));
        }
    }

    if let Some((rank, start_s, end_s, confidence, transcript)) = best_short {
        return ClipDecision::Voiced {
            start_s,
            end_s,
            confidence,
            score: (rank.min(1.0)).max(0.5),
            transcript,
        };
    }

    ClipDecision::Unvoiced {
        reason: if saw_prev_bleed { UnvoicedReason::BleedFromPrev } else { UnvoicedReason::MismatchOrBgm },
        best_score: 0.0,
        transcript: String::new(),
    }
}

/* ------------------------------------------------------------------ */
/* Pruebas unitarias exhaustivas                                       */
/* ------------------------------------------------------------------ */

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_morae(text: &str, start_s: f32, end_s: f32) -> Vec<TimedMora> {
        let chars: Vec<char> = normalize_phonetic(text).chars().collect();
        if chars.is_empty() {
            return Vec::new();
        }
        let step = (end_s - start_s) / chars.len() as f32;
        chars
            .into_iter()
            .enumerate()
            .map(|(i, ch)| TimedMora { ch, start_s: start_s + i as f32 * step, end_s: start_s + (i + 1) as f32 * step })
            .collect()
    }

    fn seg(text: &str, start_s: f32, end_s: f32, event: AcousticEvent) -> CandidateSegment {
        CandidateSegment {
            start_s,
            end_s,
            transcript: text.to_string(),
            morae: mk_morae(text, start_s, end_s),
            event,
        }
    }

    #[test]
    fn normalizacion_fonetica_unifica_variantes_japonesas() {
        assert_eq!(normalize_phonetic("「ほんとうに？」"), "ほんとに");
        assert_eq!(normalize_phonetic("ホントーに！"), "ほんとに");
        assert_eq!(normalize_phonetic("<|ja|><|Speech|>おはようーーっ！"), "おはよっ");
        assert_eq!(normalize_phonetic("お姉ちゃんを呼ぶ"), normalize_phonetic("お姉ちゃんお呼ぶ"));
        assert_eq!(normalize_phonetic("つづく"), normalize_phonetic("つずく"));
    }

    #[test]
    fn frase_doblada_normal_con_musica_antes_y_despues() {
        let input = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 7.0,
            target_morae: normalize_phonetic("きょうはいいてんきだね"),
            prev_morae: Some(normalize_phonetic("きのうはあめだったのに")),
            next_morae: None,
            has_speaker: true,
            segments: vec![seg("きょうはいいてんきだね", 1.75, 4.10, AcousticEvent::Speech)],
        };
        match decide_clip(&input) {
            ClipDecision::Voiced { start_s, end_s, confidence, score, .. } => {
                assert_eq!(confidence, Confidence::High);
                assert!(score > 0.85, "score={score}");
                assert!((start_s - 1.75).abs() < 0.05);
                assert!((end_s - 4.10).abs() < 0.05);
            }
            other => panic!("esperaba Voiced, salio {other:?}"),
        }
    }

    #[test]
    fn pensamiento_sin_doblar_en_silencio() {
        let input = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 6.0,
            target_morae: normalize_phonetic("なんだかきょうはむなさわぎがするな"),
            prev_morae: Some(normalize_phonetic("おはよ")),
            next_morae: None,
            has_speaker: false,
            segments: vec![],
        };
        assert!(matches!(decide_clip(&input), ClipDecision::Unvoiced { reason: UnvoicedReason::NoSpeech, .. }));
    }

    #[test]
    fn pensamiento_sin_doblar_con_cola_de_frase_anterior() {
        // La heroina seguia hablando de la linea N-1 ("きのうからずっとまってたんだよ") cuando el jugador paso
        // al pensamiento sin doblar N ("そういえばやくそくしていたな").
        let input = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 5.5,
            target_morae: normalize_phonetic("そういえばやくそくしていたな"),
            prev_morae: Some(normalize_phonetic("きのうからずっとまってたんだよ")),
            next_morae: None,
            has_speaker: false,
            segments: vec![seg("ずっとまってたんだよ", 0.40, 2.30, AcousticEvent::Speech)],
        };
        match decide_clip(&input) {
            ClipDecision::Unvoiced { reason, .. } => assert_eq!(reason, UnvoicedReason::BleedFromPrev),
            other => panic!("JAMAS debe colar la voz de N-1 en un pensamiento sin doblar: {other:?}"),
        }
    }

    #[test]
    fn pensamiento_sin_doblar_con_cancion_de_fondo() {
        // Suena una cancion japonesa en el BGM cuyas palabras no coinciden con la frase en pantalla.
        let input = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 6.5,
            target_morae: normalize_phonetic("ぼくはしずかにとびらをあけた"),
            prev_morae: None,
            next_morae: None,
            has_speaker: false,
            segments: vec![seg("きらめくほしぞらにとどけたいこのおもい", 1.80, 5.20, AcousticEvent::Bgm)],
        };
        assert!(matches!(decide_clip(&input), ClipDecision::Unvoiced { reason: UnvoicedReason::MismatchOrBgm, .. }));
    }

    #[test]
    fn dos_frases_dobladas_pegadas_sin_pausa_recorta_exactamente_en_n() {
        // N-1 ("げんきだった") y N ("うんきのうからまってたよ") quedaron pegadas en un unico bloque VAD.
        let mut morae = mk_morae("げんきだった", 0.20, 1.30);
        morae.extend(mk_morae("うんきのうからまってたよ", 1.55, 3.90));
        let input = DecisionInput {
            line_start_s: 1.50,
            line_end_s: 5.00,
            target_morae: normalize_phonetic("うんきのうからまってたよ"),
            prev_morae: Some(normalize_phonetic("おはよげんきだった")),
            next_morae: None,
            has_speaker: true,
            segments: vec![CandidateSegment {
                start_s: 0.20,
                end_s: 3.90,
                transcript: "げんきだったうんきのうからまってたよ".into(),
                morae,
                event: AcousticEvent::Speech,
            }],
        };
        match decide_clip(&input) {
            ClipDecision::Voiced { start_s, end_s, confidence, .. } => {
                assert_eq!(confidence, Confidence::High);
                // Debe cortar la cola de N-1 y empezar cerca de 1.55s, no en 0.20s!
                assert!(start_s >= 1.35 && start_s <= 1.70, "start_s={start_s}");
                assert!((end_s - 3.90).abs() < 0.10, "end_s={end_s}");
            }
            other => panic!("esperaba Voiced recortado en N, salio {other:?}"),
        }
    }

    #[test]
    fn frase_doblada_con_pausa_dramatica_en_medio_conserva_ambas_mitades() {
        let input = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 9.0,
            target_morae: normalize_phonetic("まさかほんとうにきてくれるなんておもわなかった"),
            prev_morae: None,
            next_morae: None,
            has_speaker: true,
            segments: vec![
                seg("まさかほんとに", 1.70, 3.10, AcousticEvent::Speech),
                // 1.3 s de pausa dramatica
                seg("きてくれるなんておもわなかった", 4.40, 7.20, AcousticEvent::Speech),
            ],
        };
        match decide_clip(&input) {
            ClipDecision::Voiced { start_s, end_s, confidence, .. } => {
                assert_eq!(confidence, Confidence::High);
                assert!((start_s - 1.70).abs() < 0.05);
                assert!((end_s - 7.20).abs() < 0.05);
            }
            other => panic!("esperaba ambas mitades unidas, salio {other:?}"),
        }
    }

    #[test]
    fn repeticion_de_voz_elige_una_sola_toma_y_no_duplica() {
        let input = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 12.0,
            target_morae: normalize_phonetic("あしたまたあおうね"),
            prev_morae: None,
            next_morae: None,
            has_speaker: true,
            segments: vec![
                seg("あしたまたあおうね", 1.65, 3.40, AcousticEvent::Speech),
                // El jugador pulso repetir voz 3 segundos despues
                seg("あしたまたあおうね", 6.50, 8.20, AcousticEvent::Speech),
            ],
        };
        match decide_clip(&input) {
            ClipDecision::Voiced { start_s, end_s, .. } => {
                let dur = end_s - start_s;
                assert!(dur < 2.2, "no debe pegar las dos repeticiones (dur={dur:.2}s)");
            }
            other => panic!("esperaba Voiced de una sola toma, salio {other:?}"),
        }
    }

    #[test]
    fn narrador_o_protagonista_doblado_sin_nombre_tambien_se_acepta() {
        let input = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 6.0,
            target_morae: normalize_phonetic("そのひせかいはすこしだけかわった"),
            prev_morae: None,
            next_morae: None,
            has_speaker: false, // sin nombre de personaje
            segments: vec![seg("そのひせかいはすこしだけかわった", 1.70, 4.80, AcousticEvent::Speech)],
        };
        assert!(matches!(decide_clip(&input), ClipDecision::Voiced { confidence: Confidence::High, .. }));
    }

    #[test]
    fn exclamacion_corta_y_risa_nueva_se_aceptan_pero_cola_anterior_no() {
        let ok = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 4.5,
            target_morae: normalize_phonetic("ふふっ"),
            prev_morae: Some(normalize_phonetic("そんなこといわないでよ")),
            next_morae: None,
            has_speaker: true,
            segments: vec![seg("", 1.68, 2.35, AcousticEvent::Laughter)],
        };
        assert!(matches!(decide_clip(&ok), ClipDecision::Voiced { confidence: Confidence::Medium, .. }));

        // Misma linea corta "……", pero lo unico que suena venia arrastrado de N-1 -> rechazar!
        let bleed = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 4.5,
            target_morae: String::new(),
            prev_morae: Some(normalize_phonetic("そんなこといわないでよ")),
            next_morae: None,
            has_speaker: false,
            segments: vec![seg("ないでよ", 0.90, 1.85, AcousticEvent::Speech)],
        };
        assert!(matches!(decide_clip(&bleed), ClipDecision::Unvoiced { reason: UnvoicedReason::BleedFromPrev, .. }));
    }

    #[test]
    fn ring_buffer_envuelve_y_corta_con_precision() {
        let mut ring = AudioRing::new(10, 2, 1); // capacidad: 10 fotogramas estereo
        let first: Vec<i16> = (0..12).flat_map(|i| [i as i16, -(i as i16)]).collect();
        ring.push_interleaved(&first); // total = 12, oldest = 2
        assert_eq!(ring.total_frames(), 12);
        assert_eq!(ring.oldest_frame(), 2);
        let (start, pcm) = ring.slice(0, 5).unwrap();
        assert_eq!(start, 2); // recortado a oldest_frame
        assert_eq!(pcm, vec![2, -2, 3, -3, 4, -4]);

        ring.push_silence(3); // total = 15, oldest = 5
        assert_eq!(ring.total_frames(), 15);
        let (s2, pcm2) = ring.slice(11, 15).unwrap();
        assert_eq!(s2, 11);
        assert_eq!(pcm2, vec![11, -11, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn remuestreo_normalizacion_y_picos() {
        // Tono de 440 Hz a 44 100 Hz estereo durante 1 s -> 16 000 muestras mono f32.
        let rate = 44_100u32;
        let pi2 = 2.0 * std::f32::consts::PI;
        let stereo: Vec<i16> = (0..rate as usize)
            .flat_map(|i| {
                let s = (4000.0 * (pi2 * 440.0 * i as f32 / rate as f32).sin()) as i16;
                [s, s]
            })
            .collect();
        let mono16 = resample_to_mono_f32(&stereo, 2, rate, 16_000);
        assert_eq!(mono16.len(), 16_000);
        assert!(mono16.iter().map(|x| x.abs()).fold(0.0f32, f32::max) > 0.08);

        let norm = extract_and_normalize(&stereo, 2, rate, 0.2, 0.8, 50, 50).unwrap();
        assert!((secs(norm.len(), rate) - 0.7).abs() < 0.02);
        let max_amp = norm.iter().map(|&x| x.unsigned_abs()).max().unwrap();
        // Debe subir la ganancia desde 4000 hasta un nivel comodo sin recortar.
        assert!(max_amp > 6000 && max_amp <= 28000, "max_amp={max_amp}");

        let peaks = waveform_peaks(&stereo, 2, 40);
        assert_eq!(peaks.len(), 40);
        assert!(peaks.iter().all(|&p| p >= 90));
    }

    #[test]
    fn frase_compuesta_tres_oraciones_con_pausas_largas_se_captura_entera() {
        // Caso real de novela visual: 3 oraciones en una sola caja con pausas de 2,6 s y 3,2 s entre ellas.
        let input = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 16.0,
            target_morae: normalize_phonetic("そうだねきょうはすごくいいてんきだよだからうみまであるいていこうよ"),
            prev_morae: Some(normalize_phonetic("きのうはよるおそくまでおきていたんだ")),
            next_morae: None,
            has_speaker: true,
            segments: vec![
                seg("そうだね", 1.70, 2.45, AcousticEvent::Speech),
                // Pausa larga de 2,65 s entre oracion 1 y 2
                seg("きょうはすごくいいてんきだよ", 5.10, 7.60, AcousticEvent::Speech),
                // Pausa larga de 3,20 s entre oracion 2 y 3
                seg("だからうみまであるいていこうよ", 10.80, 13.50, AcousticEvent::Speech),
            ],
        };
        match decide_clip(&input) {
            ClipDecision::Voiced { start_s, end_s, confidence, score, .. } => {
                assert_eq!(confidence, Confidence::High);
                assert!(score > 0.85, "score={score}");
                assert!((start_s - 1.70).abs() < 0.08, "start_s={start_s}");
                assert!((end_s - 13.50).abs() < 0.08, "end_s={end_s}");
            }
            other => panic!("esperaba las 3 oraciones unidas, salio {other:?}"),
        }
    }

    #[test]
    fn caja_progresiva_no_rechaza_oraciones_anteriores_como_bleed() {
        // La caja crecio en 3 clics: (1) "そうだね。" -> (2) "そうだね。今日はすごくいい天気だよ。"
        // -> (3) "そうだね。今日はすごくいい天気だよ。だから、海まで歩いて行こうよ！".
        assert!(is_progressive_continuation(
            "「そうだね。」",
            "「そうだね。今日はすごくいい天気だよ。」",
            &normalize_phonetic("そうだね"),
            &normalize_phonetic("そうだねきょうはすごくいいてんきだよ"),
        ));
        assert!(is_progressive_continuation(
            "そうだね。今日はすごくいい天気だよ。",
            "そうだね。今日はすごくいい天気だよ。だから、海まで歩いて行こうよ！",
            &normalize_phonetic("そうだねきょうはすごくいいてんきだよ"),
            &normalize_phonetic("そうだねきょうはすごくいいてんきだよだからうみまであるいていこうよ"),
        ));
        assert!(!is_progressive_continuation(
            "そうだね。",
            "そうだね。",
            &normalize_phonetic("そうだね"),
            &normalize_phonetic("そうだね"),
        ));
        assert!(!is_progressive_continuation(
            "昨日は雨だったのに",
            "今日はすごくいい天気だよ",
            &normalize_phonetic("きのうはあめだったのに"),
            &normalize_phonetic("きょうはすごくいいてんきだよ"),
        ));

        // Incluso si `prev_morae` llegara con el prefijo parcial de la caja progresiva (oraciones 1+2),
        // `decide_clip` no debe marcarlo como BleedFromPrev ni cortar las oraciones 1 y 2.
        let input = DecisionInput {
            line_start_s: 1.5,
            line_end_s: 15.0,
            target_morae: normalize_phonetic("そうだねきょうはすごくいいてんきだよだからうみまであるいていこうよ"),
            prev_morae: Some(normalize_phonetic("そうだねきょうはすごくいいてんきだよ")),
            next_morae: None,
            has_speaker: true,
            segments: vec![
                seg("そうだね", 1.65, 2.30, AcousticEvent::Speech),
                seg("きょうはすごくいいてんきだよ", 4.60, 7.10, AcousticEvent::Speech),
                seg("だからうみまであるいていこうよ", 9.90, 12.60, AcousticEvent::Speech),
            ],
        };
        match decide_clip(&input) {
            ClipDecision::Voiced { start_s, end_s, confidence, .. } => {
                assert_eq!(confidence, Confidence::High);
                assert!((start_s - 1.65).abs() < 0.08, "start_s={start_s}");
                assert!((end_s - 12.60).abs() < 0.08, "end_s={end_s}");
            }
            other => panic!("caja progresiva debe capturar las 3 oraciones completas, salio {other:?}"),
        }
    }

    #[test]
    fn wav_valido() {
        let w = wav_mono16(&[1, -2, 3], 44100);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 6);
        assert_eq!(w.len(), 44 + 6);
        assert_eq!(i16::from_le_bytes([w[46], w[47]]), -2);
    }
}
