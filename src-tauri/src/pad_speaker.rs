//! Salida de audio exclusiva para el altavoz integrado del mando (DualSense / DualShock por USB).
//! Regla estricta: si Windows no expone un dispositivo de reproduccion del mando (p. ej. mando por Bluetooth
//! o mando Xbox sin altavoz), NO se reproduce nada en la salida principal; queda solo la vibracion haptica.
use crate::state::AppState;
use tauri::{AppHandle, Manager};

const RATE: usize = 48_000;

/// Devuelve `true` si el nombre amigable de Windows corresponde al altavoz integrado de un mando.
pub fn is_controller_speaker_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.contains("dualsense") || low.contains("dualshock") || low.contains("wireless controller")
}

#[cfg(windows)]
mod win {
    use super::{is_controller_speaker_name, synthesize_cue, RATE};
    use std::collections::VecDeque;
    use std::sync::{mpsc, OnceLock};
    use std::time::Duration;
    use wasapi::{initialize_mta, Device, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

    static TX: OnceLock<mpsc::Sender<String>> = OnceLock::new();

    fn find_device() -> Option<(Device, String)> {
        let _ = initialize_mta();
        let en = DeviceEnumerator::new().ok()?;
        let col = en.get_device_collection(&Direction::Render).ok()?;
        for dev in &col {
            let Ok(dev) = dev else { continue };
            let Ok(name) = dev.get_friendlyname() else { continue };
            if is_controller_speaker_name(&name) {
                return Some((dev, name));
            }
        }
        None
    }

    pub fn detected_name() -> Option<String> {
        find_device().map(|(_, name)| name)
    }

    fn render_pcm_to_device(dev: &Device, pcm_stereo: &[i16]) -> Result<(), String> {
        let fmt = WaveFormat::new(16, 16, &SampleType::Int, RATE, 2, None);
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
        let mut client = dev.get_iaudioclient().map_err(|e| e.to_string())?;
        client.initialize_client(&fmt, &Direction::Render, &mode).map_err(|e| e.to_string())?;
        let h_event = client.set_get_eventhandle().map_err(|e| e.to_string())?;
        let render = client.get_audiorenderclient().map_err(|e| e.to_string())?;
        let buf_frames = client.get_buffer_size().map_err(|e| e.to_string())? as usize;

        let mut bytes: VecDeque<u8> = VecDeque::with_capacity(pcm_stereo.len() * 2);
        for &s in pcm_stereo {
            let b = s.to_le_bytes();
            bytes.push_back(b[0]);
            bytes.push_back(b[1]);
        }

        // Precarga inicial antes de arrancar el flujo.
        let initial_frames = (bytes.len() / 4).min(buf_frames);
        if initial_frames > 0 {
            let _ = render.write_to_device_from_deque(initial_frames, &mut bytes, None);
        }
        client.start_stream().map_err(|e| e.to_string())?;

        while !bytes.is_empty() {
            if h_event.wait_for_event(250).is_err() {
                break;
            }
            let pad = client.get_current_padding().unwrap_or(0) as usize;
            let avail = buf_frames.saturating_sub(pad);
            let want = (bytes.len() / 4).min(avail);
            if want > 0 {
                let _ = render.write_to_device_from_deque(want, &mut bytes, None);
            }
        }

        // Espera breve para que termine de sonar el ultimo bloque en el altavoz del mando.
        std::thread::sleep(Duration::from_millis(65));
        let _ = client.stop_stream();
        Ok(())
    }

    fn worker() -> &'static mpsc::Sender<String> {
        TX.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<String>();
            let _ = std::thread::Builder::new().name("pad-speaker".into()).spawn(move || {
                let _ = initialize_mta();
                while let Ok(cue) = rx.recv() {
                    // Si hay avisos acumulados, nos quedamos con el mas reciente.
                    let mut latest = cue;
                    while let Ok(next) = rx.try_recv() {
                        latest = next;
                    }
                    let Some((dev, _)) = find_device() else { continue };
                    let pcm = synthesize_cue(&latest);
                    if pcm.is_empty() {
                        continue;
                    }
                    let _ = render_pcm_to_device(&dev, &pcm);
                }
            });
            tx
        })
    }

    pub fn play(cue: &str) -> bool {
        if find_device().is_none() {
            return false;
        }
        worker().send(cue.to_string()).is_ok()
    }
}

#[cfg(not(windows))]
mod win {
    pub fn detected_name() -> Option<String> {
        None
    }
    pub fn play(_cue: &str) -> bool {
        false
    }
}

/// Devuelve el nombre del altavoz del mando si Windows lo tiene activo ahora mismo (USB).
pub fn detected_speaker() -> Option<String> {
    win::detected_name()
}

/// Reproduce un aviso puntual EXCLUSIVAMENTE por el altavoz del mando. Devuelve `false` si no hay altavoz.
pub fn play_cue(cue: &str) -> bool {
    win::play(cue)
}

/// Reproduce un aviso puntual en el altavoz del mando solo si el ajuste `pad_speaker` esta activo.
pub fn play_if_enabled(app: &AppHandle, cue: &str) -> bool {
    let enabled = app.state::<AppState>().config.lock().map(|c| c.pad_speaker).unwrap_or(true);
    if !enabled {
        return false;
    }
    play_cue(cue)
}

#[tauri::command]
pub fn pad_speaker_status() -> Option<String> {
    detected_speaker()
}

#[tauri::command]
pub fn pad_speaker_cue(app: AppHandle, cue: String, force: Option<bool>) -> bool {
    if force.unwrap_or(false) {
        return play_cue(&cue);
    }
    play_if_enabled(&app, &cue)
}

/* ------------------------------------------------------------------ */
/* Sintesis de tonos cortos (48 kHz estereo 16-bit)                     */
/* ------------------------------------------------------------------ */

struct Tone {
    f0: f32,
    f1: f32,
    delay_ms: f32,
    dur_ms: f32,
    gain: f32,
    tri: bool,
}

fn add_tone(buf: &mut Vec<f32>, t: Tone) {
    let start = ((t.delay_ms / 1000.0) * RATE as f32).round() as usize;
    let len = ((t.dur_ms / 1000.0) * RATE as f32).round().max(1.0) as usize;
    if buf.len() < start + len {
        buf.resize(start + len, 0.0);
    }
    let mut phase = 0.0f32;
    let attack = (len as f32 * 0.08).max(24.0);
    for i in 0..len {
        let p = i as f32 / len as f32;
        let freq = t.f0 * (t.f1 / t.f0).powf(p);
        phase += std::f32::consts::TAU * freq / RATE as f32;
        let wave = if t.tri {
            let x = (phase / std::f32::consts::TAU).fract();
            4.0 * (x - 0.5).abs() - 1.0
        } else {
            phase.sin()
        };
        let env = if (i as f32) < attack {
            (i as f32) / attack
        } else {
            (1.0 - ((i as f32 - attack) / (len as f32 - attack))).powf(1.8)
        };
        buf[start + i] += wave * env * t.gain;
    }
}

fn add_click(buf: &mut Vec<f32>, delay_ms: f32, dur_ms: f32, gain: f32) {
    let start = ((delay_ms / 1000.0) * RATE as f32).round() as usize;
    let len = ((dur_ms / 1000.0) * RATE as f32).round().max(1.0) as usize;
    if buf.len() < start + len {
        buf.resize(start + len, 0.0);
    }
    // Ruido pseudoaleatorio filtrado paso-alto simple para simular el obturador mecanico.
    let mut seed: u32 = 0x9E37_79B9;
    let mut prev = 0.0f32;
    for i in 0..len {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let n = ((seed >> 8) as f32 / (1u32 << 24) as f32) * 2.0 - 1.0;
        let hp = n - prev * 0.65;
        prev = n;
        let env = (1.0 - (i as f32 / len as f32)).powf(2.4);
        buf[start + i] += hp * env * gain;
    }
}

fn synthesize_cue(cue: &str) -> Vec<i16> {
    let mut mono = Vec::<f32>::new();
    match cue {
        "shutter" => {
            add_click(&mut mono, 0.0, 22.0, 0.34);
            add_tone(&mut mono, Tone { f0: 1450.0, f1: 720.0, delay_ms: 0.0, dur_ms: 26.0, gain: 0.16, tri: true });
            add_click(&mut mono, 46.0, 28.0, 0.28);
            add_tone(&mut mono, Tone { f0: 980.0, f1: 520.0, delay_ms: 46.0, dur_ms: 34.0, gain: 0.14, tri: true });
        }
        "rec_start" => {
            add_tone(&mut mono, Tone { f0: 880.0, f1: 1175.0, delay_ms: 0.0, dur_ms: 72.0, gain: 0.24, tri: false });
        }
        "rec_stop" => {
            add_tone(&mut mono, Tone { f0: 880.0, f1: 587.0, delay_ms: 0.0, dur_ms: 82.0, gain: 0.22, tri: false });
        }
        "achievement" => {
            add_tone(&mut mono, Tone { f0: 1046.5, f1: 1046.5, delay_ms: 0.0, dur_ms: 95.0, gain: 0.22, tri: false });
            add_tone(&mut mono, Tone { f0: 1568.0, f1: 1568.0, delay_ms: 75.0, dur_ms: 175.0, gain: 0.25, tri: false });
            add_tone(&mut mono, Tone { f0: 3136.0, f1: 3136.0, delay_ms: 75.0, dur_ms: 90.0, gain: 0.07, tri: false });
        }
        "achievement_rare" => {
            let notes = [(1046.5, 0.0, 90.0), (1318.5, 65.0, 95.0), (1568.0, 130.0, 110.0), (2093.0, 195.0, 240.0)];
            for (f, d, dur) in notes {
                add_tone(&mut mono, Tone { f0: f, f1: f, delay_ms: d, dur_ms: dur, gain: 0.22, tri: false });
            }
            add_tone(&mut mono, Tone { f0: 4186.0, f1: 4186.0, delay_ms: 195.0, dur_ms: 120.0, gain: 0.06, tri: false });
        }
        "goal" => {
            add_tone(&mut mono, Tone { f0: 698.5, f1: 698.5, delay_ms: 0.0, dur_ms: 90.0, gain: 0.20, tri: true });
            add_tone(&mut mono, Tone { f0: 880.0, f1: 880.0, delay_ms: 65.0, dur_ms: 105.0, gain: 0.22, tri: false });
            add_tone(&mut mono, Tone { f0: 1046.5, f1: 1046.5, delay_ms: 130.0, dur_ms: 190.0, gain: 0.24, tri: false });
        }
        "phrase_saved" => {
            add_tone(&mut mono, Tone { f0: 880.0, f1: 880.0, delay_ms: 0.0, dur_ms: 55.0, gain: 0.18, tri: false });
            add_tone(&mut mono, Tone { f0: 1318.5, f1: 1318.5, delay_ms: 42.0, dur_ms: 105.0, gain: 0.22, tri: false });
        }
        "done" => {
            add_tone(&mut mono, Tone { f0: 659.25, f1: 659.25, delay_ms: 0.0, dur_ms: 75.0, gain: 0.19, tri: false });
            add_tone(&mut mono, Tone { f0: 987.77, f1: 987.77, delay_ms: 60.0, dur_ms: 145.0, gain: 0.22, tri: false });
        }
        "play" => {
            for (i, f) in [523.25f32, 659.25, 783.99, 1046.5].into_iter().enumerate() {
                add_tone(&mut mono, Tone {
                    f0: f,
                    f1: f,
                    delay_ms: i as f32 * 26.0,
                    dur_ms: 210.0,
                    gain: 0.16,
                    tri: i == 0,
                });
            }
        }
        "profile_a" => {
            add_tone(&mut mono, Tone { f0: 660.0, f1: 690.0, delay_ms: 0.0, dur_ms: 70.0, gain: 0.22, tri: true });
        }
        "profile_b" => {
            add_tone(&mut mono, Tone { f0: 880.0, f1: 920.0, delay_ms: 0.0, dur_ms: 55.0, gain: 0.20, tri: true });
            add_tone(&mut mono, Tone { f0: 1046.5, f1: 1080.0, delay_ms: 75.0, dur_ms: 70.0, gain: 0.22, tri: false });
        }
        "profile_c" => {
            for (i, f) in [784.0f32, 988.0, 1175.0].into_iter().enumerate() {
                add_tone(&mut mono, Tone { f0: f, f1: f, delay_ms: i as f32 * 65.0, dur_ms: 55.0, gain: 0.19, tri: false });
            }
        }
        "quickmenu_open" => {
            add_tone(&mut mono, Tone { f0: 520.0, f1: 780.0, delay_ms: 0.0, dur_ms: 68.0, gain: 0.20, tri: false });
        }
        "quickmenu_close" => {
            add_tone(&mut mono, Tone { f0: 660.0, f1: 440.0, delay_ms: 0.0, dur_ms: 62.0, gain: 0.18, tri: false });
        }
        "battery_low" => {
            add_tone(&mut mono, Tone { f0: 440.0, f1: 420.0, delay_ms: 0.0, dur_ms: 110.0, gain: 0.22, tri: true });
            add_tone(&mut mono, Tone { f0: 349.2, f1: 330.0, delay_ms: 160.0, dur_ms: 140.0, gain: 0.22, tri: true });
        }
        "error" => {
            add_tone(&mut mono, Tone { f0: 250.0, f1: 210.0, delay_ms: 0.0, dur_ms: 65.0, gain: 0.24, tri: true });
            add_tone(&mut mono, Tone { f0: 210.0, f1: 170.0, delay_ms: 85.0, dur_ms: 85.0, gain: 0.24, tri: true });
        }
        "test" => {
            add_tone(&mut mono, Tone { f0: 784.0, f1: 784.0, delay_ms: 0.0, dur_ms: 75.0, gain: 0.22, tri: false });
            add_tone(&mut mono, Tone { f0: 1175.0, f1: 1175.0, delay_ms: 70.0, dur_ms: 130.0, gain: 0.24, tri: false });
        }
        _ => return Vec::new(),
    }

    let mut stereo = Vec::with_capacity(mono.len() * 2);
    for s in mono {
        let v = (s.clamp(-0.95, 0.95) * 32767.0) as i16;
        stereo.push(v);
        stereo.push(v);
    }
    stereo
}
