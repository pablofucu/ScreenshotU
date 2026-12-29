//! Búfer circular continuo de audio del juego mediante WASAPI Process Loopback.
//! Arranca al lanzar una novela japonesa y se detiene al cerrarla:
//! - Captura solo el proceso del juego (y sus hijos), o la salida por defecto como respaldo.
//! - Mantiene 180 s en RAM a 44 100 Hz estéreo 16 bits (~31 MB, < 0,2 % CPU, 0 % GPU, 0 disco).
//! - Rellena huecos de silencio sincronizados con un reloj monotónico para que el índice de fotogramas
//!   coincida con los eventos de LunaHook aunque el juego no emita paquetes en silencio.

use serde::Serialize;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use visor_core::audio::{bytes_to_i16, AudioRing};

pub const SAMPLE_RATE: u32 = 44_100;
pub const CHANNELS: usize = 2;
/// Duración guardada en RAM (3 minutos de lectura reciente).
pub const RING_SECS: u32 = 180;
const LOG_MAX_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RingDiag {
    pub active: bool,
    pub pid: u32,
    /// `"process"` (loopback del proceso), `"default"` (salida por defecto), `"starting"`, `"error"` o `"idle"`.
    pub mode: String,
    pub buffered_secs: f32,
    pub packets: u64,
    pub non_silent_packets: u64,
    /// Nivel reciente de señal (0..=100) para mostrar actividad de audio en vivo.
    pub level_pct: u8,
    pub last_error: Option<String>,
}

impl Default for RingDiag {
    fn default() -> Self {
        Self {
            active: false,
            pid: 0,
            mode: "idle".into(),
            buffered_secs: 0.0,
            packets: 0,
            non_silent_packets: 0,
            level_pct: 0,
            last_error: None,
        }
    }
}

struct RingTelemetry {
    active: AtomicBool,
    pid: AtomicU32,
    mode: Mutex<String>,
    packets: AtomicU64,
    non_silent_packets: AtomicU64,
    level_pct: AtomicU8,
    last_error: Mutex<Option<String>>,
    log_path: Option<PathBuf>,
}

impl RingTelemetry {
    fn new(pid: u32, log_dir: Option<PathBuf>) -> Self {
        Self {
            active: AtomicBool::new(true),
            pid: AtomicU32::new(pid),
            mode: Mutex::new("starting".into()),
            packets: AtomicU64::new(0),
            non_silent_packets: AtomicU64::new(0),
            level_pct: AtomicU8::new(0),
            last_error: Mutex::new(None),
            log_path: log_dir.map(|d| d.join("audio-capture.log")),
        }
    }

    fn set_mode(&self, m: &str) {
        *self.mode.lock().unwrap_or_else(|e| e.into_inner()) = m.to_string();
    }

    fn set_error(&self, err: Option<String>) {
        *self.last_error.lock().unwrap_or_else(|e| e.into_inner()) = err;
    }

    fn log(&self, line: &str) {
        if let Some(p) = &self.log_path {
            append_log_file(p, line);
        }
    }
}

/// Escribe una línea con marca temporal en `<config_dir>/logs/audio-capture.log` (rotado a ~512 KB).
pub fn append_log(cfg_dir: &Path, line: &str) {
    append_log_file(&cfg_dir.join("logs").join("audio-capture.log"), line);
}

fn append_log_file(path: &Path, line: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::metadata(path).map(|m| m.len() > LOG_MAX_BYTES).unwrap_or(false) {
        let old = path.with_extension("log.old");
        let _ = fs::remove_file(&old);
        let _ = fs::rename(path, &old);
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{ts}] {line}");
    }
}

pub struct RingHandle {
    pub ring: Arc<Mutex<AudioRing>>,
    stop: Arc<AtomicBool>,
    tel: Arc<RingTelemetry>,
    join: Option<JoinHandle<()>>,
}

impl RingHandle {
    /// Arranca la captura continua para `pid` (o salida por defecto si `pid == 0`).
    pub fn start(pid: u32, log_dir: Option<PathBuf>) -> Self {
        let ring = Arc::new(Mutex::new(AudioRing::new(SAMPLE_RATE, CHANNELS, RING_SECS)));
        let stop = Arc::new(AtomicBool::new(false));
        let tel = Arc::new(RingTelemetry::new(pid, log_dir));
        let r2 = ring.clone();
        let s2 = stop.clone();
        let t2 = tel.clone();
        let join = std::thread::Builder::new()
            .name("audio-ring".into())
            .spawn(move || capture_loop(pid, r2, s2, t2))
            .ok();
        Self { ring, stop, tel, join }
    }

    /// Diagnóstico en vivo del búfer WASAPI (modo, señal, segundos en RAM y último error).
    pub fn diag(&self) -> RingDiag {
        let buffered_frames = {
            let g = self.ring.lock().unwrap_or_else(|e| e.into_inner());
            g.total_frames().saturating_sub(g.oldest_frame())
        };
        RingDiag {
            active: self.tel.active.load(Ordering::Relaxed),
            pid: self.tel.pid.load(Ordering::Relaxed),
            mode: self.tel.mode.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            buffered_secs: buffered_frames as f32 / SAMPLE_RATE as f32,
            packets: self.tel.packets.load(Ordering::Relaxed),
            non_silent_packets: self.tel.non_silent_packets.load(Ordering::Relaxed),
            level_pct: self.tel.level_pct.load(Ordering::Relaxed),
            last_error: self.tel.last_error.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        }
    }

    /// Fotograma monotónico actual del búfer circular.
    pub fn current_frame(&self) -> u64 {
        self.ring.lock().unwrap_or_else(|e| e.into_inner()).total_frames()
    }

    /// Extrae `[start_frame, end_frame)` en PCM estéreo 16 bits.
    pub fn slice(&self, start_frame: u64, end_frame: u64) -> Option<(u64, Vec<i16>)> {
        self.ring.lock().unwrap_or_else(|e| e.into_inner()).slice(start_frame, end_frame)
    }

    /// Extrae los últimos `secs` segundos del búfer.
    pub fn tail(&self, secs: f32) -> Option<Vec<i16>> {
        let g = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        let end = g.total_frames();
        let want = (secs.max(0.05) * SAMPLE_RATE as f32) as u64;
        let start = end.saturating_sub(want);
        g.slice(start, end).map(|(_, pcm)| pcm)
    }

    pub fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.tel.active.store(false, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        self.ring.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

impl Drop for RingHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.tel.active.store(false, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[cfg(windows)]
fn capture_loop(pid: u32, ring: Arc<Mutex<AudioRing>>, stop: Arc<AtomicBool>, tel: Arc<RingTelemetry>) {
    use wasapi::initialize_mta;
    let _ = initialize_mta();
    let t0 = Instant::now();
    tel.log(&format!("ring start pid={pid}"));
    // Si el dispositivo o la sesión de audio se reinician, reintentamos suavemente sin perder el reloj.
    while !stop.load(Ordering::SeqCst) {
        if let Err(e) = run_once(pid, &ring, &stop, t0, &tel) {
            eprintln!("audio-ring: {e}");
            tel.set_mode("error");
            tel.set_error(Some(e.clone()));
            tel.level_pct.store(0, Ordering::Relaxed);
            tel.log(&format!("ring error pid={pid}: {e}"));
            // Rellenamos silencio mientras esperamos para no descuadrar los índices de fotogramas.
            for _ in 0..10 {
                if stop.load(Ordering::SeqCst) {
                    tel.active.store(false, Ordering::SeqCst);
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
                sync_silence(&ring, t0);
            }
        }
    }
    tel.active.store(false, Ordering::SeqCst);
    tel.log(&format!(
        "ring stop pid={pid} packets={} non_silent={}",
        tel.packets.load(Ordering::Relaxed),
        tel.non_silent_packets.load(Ordering::Relaxed),
    ));
}

#[cfg(windows)]
fn sync_silence(ring: &Arc<Mutex<AudioRing>>, t0: Instant) {
    let want_frames = (t0.elapsed().as_secs_f64() * SAMPLE_RATE as f64) as u64;
    let mut g = ring.lock().unwrap_or_else(|e| e.into_inner());
    let cur = g.total_frames();
    // Tolerancia de 35 ms para absorber el jitter de los paquetes de WASAPI sin meter silencios falsos.
    let slack = (SAMPLE_RATE as u64 * 35) / 1000;
    if want_frames > cur + slack {
        let gap = (want_frames - cur) as usize;
        g.push_silence(gap);
    }
}

#[cfg(windows)]
fn run_once(
    pid: u32,
    ring: &Arc<Mutex<AudioRing>>,
    stop: &Arc<AtomicBool>,
    t0: Instant,
    tel: &Arc<RingTelemetry>,
) -> Result<(), String> {
    use std::collections::VecDeque;
    use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat};

    let fmt = WaveFormat::new(16, 16, &SampleType::Int, SAMPLE_RATE as usize, CHANNELS, None);
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };

    let client = if pid != 0 {
        let process = AudioClient::new_application_loopback_client(pid, true)
            .and_then(|mut c| c.initialize_client(&fmt, &Direction::Capture, &mode).map(|_| c));
        match process {
            Ok(c) => {
                tel.set_mode("process");
                tel.set_error(None);
                tel.log(&format!("ring mode=process pid={pid}"));
                c
            }
            Err(e) => {
                eprintln!("audio-ring: loopback del proceso {pid} no disponible ({e}); usando salida por defecto");
                tel.log(&format!("ring loopback pid={pid} fallback to default ({e})"));
                let c = open_default_loopback(&fmt, &mode)?;
                tel.set_mode("default");
                tel.set_error(None);
                c
            }
        }
    } else {
        let c = open_default_loopback(&fmt, &mode)?;
        tel.set_mode("default");
        tel.set_error(None);
        tel.log("ring mode=default (pid=0)");
        c
    };

    let h_event = client.set_get_eventhandle().map_err(|e| format!("eventhandle: {e}"))?;
    let cap = client.get_audiocaptureclient().map_err(|e| format!("captureclient: {e}"))?;
    client.start_stream().map_err(|e| format!("start_stream: {e}"))?;

    let mut queue: VecDeque<u8> = VecDeque::with_capacity(SAMPLE_RATE as usize * CHANNELS * 2 / 4);
    while !stop.load(Ordering::SeqCst) {
        let mut got_audio = false;
        loop {
            let n = cap.get_next_packet_size().map_err(|e| format!("packet_size: {e}"))?.unwrap_or(0);
            if n == 0 {
                break;
            }
            if cap.read_from_device_to_deque(&mut queue).is_err() {
                break;
            }
            let avail = queue.len() - (queue.len() % (CHANNELS * 2));
            if avail > 0 {
                let bytes: Vec<u8> = queue.drain(..avail).collect();
                let samples = bytes_to_i16(&bytes);
                let peak = samples.iter().fold(0i32, |m, &s| m.max((s as i32).abs()));
                tel.packets.fetch_add(1, Ordering::Relaxed);
                if peak > 96 {
                    tel.non_silent_packets.fetch_add(1, Ordering::Relaxed);
                }
                let lvl = (((peak as f32 / 32768.0).sqrt()) * 100.0).round().clamp(0.0, 100.0) as u8;
                tel.level_pct.store(lvl, Ordering::Relaxed);

                let mut g = ring.lock().unwrap_or_else(|e| e.into_inner());
                // Si llevabamos silencio largo antes de este paquete, sincronizamos el reloj antes de empujar.
                let want = (t0.elapsed().as_secs_f64() * SAMPLE_RATE as f64) as u64;
                let incoming_frames = (samples.len() / CHANNELS) as u64;
                let expected_start = want.saturating_sub(incoming_frames);
                let cur = g.total_frames();
                let slack = (SAMPLE_RATE as u64 * 60) / 1000;
                if expected_start > cur + slack {
                    g.push_silence((expected_start - cur) as usize);
                }
                g.push_interleaved(&samples);
                got_audio = true;
            }
        }
        if h_event.wait_for_event(40).is_err() || !got_audio {
            let prev = tel.level_pct.load(Ordering::Relaxed);
            if prev > 0 {
                tel.level_pct.store(prev.saturating_sub(18), Ordering::Relaxed);
            }
            sync_silence(ring, t0);
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

#[cfg(windows)]
fn open_default_loopback(fmt: &wasapi::WaveFormat, mode: &wasapi::StreamMode) -> Result<wasapi::AudioClient, String> {
    use wasapi::{DeviceEnumerator, Direction};
    let dev = DeviceEnumerator::new()
        .and_then(|d| d.get_default_device(&Direction::Render))
        .map_err(|e| format!("No hay dispositivo de audio: {e}"))?;
    let mut c = dev.get_iaudioclient().map_err(|e| format!("No se pudo abrir el audio: {e}"))?;
    c.initialize_client(fmt, &Direction::Capture, mode)
        .map_err(|e| format!("No se pudo capturar el audio: {e}"))?;
    Ok(c)
}

#[cfg(not(windows))]
fn capture_loop(_pid: u32, ring: Arc<Mutex<AudioRing>>, stop: Arc<AtomicBool>, tel: Arc<RingTelemetry>) {
    tel.set_mode("default");
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
        ring.lock().unwrap_or_else(|e| e.into_inner()).push_silence(SAMPLE_RATE as usize / 10);
    }
    tel.active.store(false, Ordering::SeqCst);
}
