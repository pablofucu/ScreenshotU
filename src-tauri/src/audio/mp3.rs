//! Codificador MP3 mono (128 kbps) mediante LAME estático (`mp3lame-encoder`):
//! 100 % compatible con Anki Desktop, AnkiDroid y AnkiMobile (iOS), y ~7× más ligero que WAV.

use mp3lame_encoder::{Bitrate, Builder, FlushNoGap, MonoPcm, Quality};

/// Codifica muestras PCM mono `i16` a `sample_rate` Hz en un archivo `.mp3` listo para guardar o enviar a Anki.
pub fn encode_mono_mp3(samples: &[i16], sample_rate: u32) -> Result<Vec<u8>, String> {
    if samples.is_empty() {
        return Err("No hay muestras para codificar a MP3.".into());
    }
    let mut builder = Builder::new().ok_or_else(|| "No se pudo inicializar el codificador MP3.".to_string())?;
    builder.set_num_channels(1).map_err(|e| format!("MP3 canales: {e:?}"))?;
    builder.set_sample_rate(sample_rate).map_err(|e| format!("MP3 frecuencia: {e:?}"))?;
    builder.set_brate(Bitrate::Kbps128).map_err(|e| format!("MP3 bitrate: {e:?}"))?;
    builder.set_quality(Quality::Good).map_err(|e| format!("MP3 calidad: {e:?}"))?;
    let mut enc = builder.build().map_err(|e| format!("MP3 build: {e:?}"))?;

    let mut out = Vec::with_capacity(mp3lame_encoder::max_required_buffer_size(samples.len()) + 7200);
    let input = MonoPcm(samples);
    let written = enc
        .encode(input, out.spare_capacity_mut())
        .map_err(|e| format!("MP3 encode: {e:?}"))?;
    // SAFETY: `encode` inicializa exactamente `written` bytes en `spare_capacity_mut()`.
    unsafe {
        out.set_len(written);
    }
    out.reserve(7200);
    let flushed = enc
        .flush::<FlushNoGap>(out.spare_capacity_mut())
        .map_err(|e| format!("MP3 flush: {e:?}"))?;
    // SAFETY: `flush` inicializa exactamente `flushed` bytes adicionales.
    unsafe {
        out.set_len(written + flushed);
    }
    if out.is_empty() {
        return Err("El codificador MP3 devolvió un archivo vacío.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codifica_mp3_valido_y_compacto() {
        let rate = 44_100u32;
        let pi2 = 2.0 * std::f32::consts::PI;
        let pcm: Vec<i16> = (0..rate as usize)
            .map(|i| (12_000.0 * (pi2 * 440.0 * i as f32 / rate as f32).sin()) as i16)
            .collect();
        let mp3 = encode_mono_mp3(&pcm, rate).expect("debe codificar MP3");
        // 1 s a 128 kbps ≈ 16 KB (frente a 88 KB de WAV).
        assert!(mp3.len() > 8_000 && mp3.len() < 26_000, "len={}", mp3.len());
        // Cabecera de trama MPEG (0xFF 0xFB / 0xF3 / 0xFA) o ID3.
        assert!(mp3.starts_with(b"ID3") || (mp3[0] == 0xFF && (mp3[1] & 0xE0) == 0xE0));
    }
}
