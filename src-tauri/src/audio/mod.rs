//! Motor automático de audio de frases para Anki:
//! 1. Captura continua en segundo plano con WASAPI Process Loopback en un búfer circular de 180 s (`ring`).
//! 2. Cada frase de LunaHook registra su fotograma exacto de llegada (`first_frame`) y de fin (`end_frame`).
//! 3. Al abrir el modal de Anki (o pedir extracción), se recorta la ventana de la frase y se ejecuta
//!    el pipeline neural `Silero VAD v5` + `SenseVoice-Small` + alineación fonética en moras (`visor_core::audio`).
//! 4. Si está doblada -> normaliza, codifica a MP3 (128 kbps) y devuelve la forma de onda y la confianza.
//!    Si no está doblada (pensamiento, narración, cola de N-1, BGM) -> marca «Sin voz» y deja al usuario
//!    rescatar manualmente desde la forma de onda del búfer o pedir TTS opcional bajo demanda.

pub mod mp3;
pub mod pkg;
pub mod ring;
pub mod sherpa;

use crate::glossary;
use crate::state::AppState;
use serde::Serialize;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use visor_core::audio::{
    decide_clip, expand_timed_tokens, extract_and_normalize, is_progressive_continuation, morae_from_line,
    morae_from_text, resample_to_mono_f32, wav_mono16, waveform_peaks, CandidateSegment, ClipDecision, Confidence,
    DecisionInput, UnvoicedReason,
};
use visor_core::jp::ReaderLine;

use self::pkg::EngineStatus;
use self::ring::{RingHandle, CHANNELS, SAMPLE_RATE};
use self::sherpa::SherpaEngine;

const PRE_CONTEXT_SECS: f32 = 1.60;
const POST_CONTEXT_SECS: f32 = 0.60;
const MAX_LINE_WINDOW_SECS: f32 = 42.0;
const PROGRESSIVE_CHAIN_MAX_SECS: u64 = 38;
const RESCUE_EXTRA_SECS: f32 = 4.0;
const PAD_BEFORE_MS: u32 = 90;
const PAD_AFTER_MS: u32 = 200;
const WAVEFORM_BARS: usize = 96;
const MAX_TIMELINE_LINES: usize = 250;
const MAX_CACHED_CLIPS: usize = 24;
const MAX_RECENT_EVENTS: usize = 20;

/// Resultado estructurado de la extracción síncrona de audio para guardado en 1 toque.
#[derive(Debug, Clone)]
pub struct ExtractOutcome {
    pub has_clip: bool,
    pub verdict: String,
    pub reason: Option<String>,
    pub score: f32,
    pub duration_ms: u32,
    pub transcript: String,
}

/// Evento reciente del pipeline de audio (para el panel en partida y diagnóstico).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentAudioEvent {
    pub line_id: u64,
    pub at_ms: i64,
    pub who: Option<String>,
    pub text: String,
    pub verdict: String,
    pub reason: Option<String>,
    pub score: f32,
    pub transcript: String,
    pub duration_ms: u32,
    pub has_clip: bool,
    pub has_window: bool,
}

/// Diagnóstico completo en vivo de la captura de audio de frases.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSessionDiag {
    pub engine: EngineStatus,
    pub ring: ring::RingDiag,
    pub timeline_lines: usize,
    pub cached_clips: usize,
    pub recent: Vec<RecentAudioEvent>,
}

#[derive(Clone)]
struct LineMark {
    first_frame: u64,
    end_frame: Option<u64>,
    /// Primera línea de la cadena progresiva (igual a `line_id` en líneas normales).
    origin_id: u64,
    /// Fotogramas de inicio de cada paso cuando la caja de diálogo crece progresivamente (1..N oraciones).
    step_frames: Vec<u64>,
    morae: String,
    has_speaker: bool,
    who: Option<String>,
    text: String,
}

struct CachedExtraction {
    /// Ventana cruda estéreo 44,1 kHz (para recorte fino / rescate sin volver al búfer).
    window_pcm: Arc<Vec<i16>>,
    window_dur_ms: u32,
    /// Dónde cae la línea N dentro de `window_pcm` (para sombrear en la forma de onda).
    line_start_ms: u32,
    line_end_ms: u32,
    /// Inicios de pasos progresivos dentro de `window_pcm` (si la caja creció en varias entregas).
    step_starts_ms: Vec<u32>,
    peaks: Vec<u8>,
    /// Clip MP3 ya codificado (si se detectó voz o el usuario hizo recorte manual).
    clip_mp3: Option<Arc<Vec<u8>>>,
    /// Ventana completa codificada a MP3 bajo demanda (para escuchar al rescatar).
    window_mp3: Option<Arc<Vec<u8>>>,
    trim_start_ms: u32,
    trim_end_ms: u32,
    verdict: String, // "voiced" | "unvoiced" | "manual"
    confidence: Option<String>,
    reason: Option<String>,
    score: f32,
    transcript: String,
    duration_ms: u32,
    version: u64,
}

struct SessionAudio {
    ring: RingHandle,
    timeline: BTreeMap<u64, LineMark>,
    last_line_id: Option<u64>,
    cache: HashMap<u64, CachedExtraction>,
    recent: Vec<RecentAudioEvent>,
}

static SESSION: Mutex<Option<SessionAudio>> = Mutex::new(None);
static ENGINE: Mutex<Option<SherpaEngine>> = Mutex::new(None);
static VERSION_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/* ------------------------------------------------------------------ */
/* Ciclo de vida de la sesión de novela                                */
/* ------------------------------------------------------------------ */

/// Arranca el búfer circular WASAPI para el proceso del juego.
pub fn start_session(app: &AppHandle, pid: u32) {
    let cfg_dir = config_dir(app);
    let log_dir = cfg_dir.join("logs");
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = g.take() {
        old.ring.stop();
    }
    *g = Some(SessionAudio {
        ring: RingHandle::start(pid, Some(log_dir)),
        timeline: BTreeMap::new(),
        last_line_id: None,
        cache: HashMap::new(),
        recent: Vec::new(),
    });
    drop(g);
    let eng_ready = pkg::is_ready(&cfg_dir);
    ring::append_log(&cfg_dir, &format!("session start pid={pid} engine_ready={eng_ready}"));
    push_diag(app);
}

/// Detiene la captura, libera los 31 MB del búfer y descarga el motor neural de RAM.
pub fn stop_session() {
    if let Some(old) = SESSION.lock().unwrap_or_else(|e| e.into_inner()).take() {
        old.ring.stop();
    }
    *ENGINE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Devuelve el fotograma actual del búfer (se llama al llegar el primer fragmento de una frase en `novel.rs`).
pub fn current_frame() -> u64 {
    SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|s| s.ring.current_frame())
        .unwrap_or(0)
}

/// Registra una frase emitida por LunaHook con su fotograma inicial exacto (`first_frame`).
/// Si la frase es una continuación progresiva de la caja anterior (p. ej. oración 1 -> oración 1+2 -> 1+2+3),
/// hereda el `first_frame` y `origin_id` del inicio de la cadena para capturar todas las oraciones sin corte.
/// También cierra la ventana temporal de la frase anterior (`end_frame = Some(first_frame)`).
pub fn on_line(line: &ReaderLine, first_frame: u64) {
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(sess) = g.as_mut() else { return };
    let now_frame = sess.ring.current_frame();
    let start_f = if first_frame > 0 && first_frame <= now_frame { first_frame } else { now_frame };
    let morae = morae_from_line(line);

    let mut chain_first = start_f;
    let mut chain_origin = line.id;
    let mut step_frames = vec![start_f];

    if let Some(prev_id) = sess.last_line_id {
        if prev_id != line.id {
            if let Some(prev) = sess.timeline.get_mut(&prev_id) {
                let same_speaker = prev.who == line.who || prev.who.is_none() || line.who.is_none();
                let within_chain = start_f.saturating_sub(prev.first_frame)
                    <= PROGRESSIVE_CHAIN_MAX_SECS.saturating_mul(SAMPLE_RATE as u64);
                if same_speaker && within_chain && is_progressive_continuation(&prev.text, &line.text, &prev.morae, &morae) {
                    chain_first = prev.first_frame;
                    chain_origin = prev.origin_id;
                    step_frames = prev.step_frames.clone();
                    if step_frames.last().copied() != Some(start_f) {
                        step_frames.push(start_f);
                    }
                }
                if prev.end_frame.is_none() {
                    prev.end_frame = Some(start_f);
                }
            }
        }
    }
    sess.timeline.insert(
        line.id,
        LineMark {
            first_frame: chain_first,
            end_frame: None,
            origin_id: chain_origin,
            step_frames,
            morae,
            has_speaker: line.who.is_some(),
            who: line.who.clone(),
            text: line.text.clone(),
        },
    );
    sess.last_line_id = Some(line.id);
    while sess.timeline.len() > MAX_TIMELINE_LINES {
        if let Some((&oldest, _)) = sess.timeline.iter().next() {
            sess.timeline.remove(&oldest);
            sess.cache.remove(&oldest);
        }
    }
}

/// Devuelve `true` si esta línea ya tiene un clip de voz listo en caché en esta sesión.
pub fn has_clip(line_id: u64) -> bool {
    SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|s| s.cache.get(&line_id))
        .and_then(|c| c.clip_mp3.as_ref())
        .is_some()
}

/// Guarda en disco el clip MP3 en caché de `line_id` para adjuntarlo al glosario / Anki.
/// Devuelve el nombre de archivo (`audio-<phrase_id>.mp3`) si hay clip.
pub fn save_clip_for_phrase(app: &AppHandle, line_id: u64, phrase_id: &str) -> Result<Option<String>, String> {
    let bytes = SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|s| s.cache.get(&line_id))
        .and_then(|c| c.clip_mp3.clone());
    let Some(mp3) = bytes else {
        return Ok(None);
    };
    let dir = glossary::media_dir(app);
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la carpeta de audio: {e}"))?;
    let name = format!("audio-{phrase_id}.mp3");
    std::fs::write(dir.join(&name), mp3.as_slice()).map_err(|e| format!("No se pudo guardar el MP3: {e}"))?;
    Ok(Some(name))
}

/* ------------------------------------------------------------------ */
/* Extracción automática y recorte fino                                */
/* ------------------------------------------------------------------ */

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioInfoPayload {
    #[serde(rename = "type")]
    kind: &'static str,
    line_id: u64,
    status: &'static str, // "analyzing" | "listening" | "ready" | "noEngine" | "expired" | "error"
    verdict: Option<String>,
    confidence: Option<String>,
    reason: Option<String>,
    score: f32,
    transcript: String,
    duration_ms: u32,
    window_dur_ms: u32,
    line_start_ms: u32,
    line_end_ms: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    step_starts_ms: Vec<u32>,
    trim_start_ms: u32,
    trim_end_ms: u32,
    peaks: Vec<u8>,
    has_clip: bool,
    has_window: bool,
    audio_ver: u64,
    engine: EngineStatus,
    error: Option<String>,
}

fn send_info(p: AudioInfoPayload) {
    if let Ok(v) = serde_json::to_value(p) {
        crate::reader::server::send(v);
    }
}

fn config_dir(app: &AppHandle) -> PathBuf {
    app.state::<AppState>().config_dir.clone()
}

fn emit_cached(cfg_dir: &PathBuf, line_id: u64, c: &CachedExtraction) {
    let eng = pkg::status(cfg_dir);
    let status = if c.reason.as_deref() == Some("noEngine") && !eng.ready {
        "noEngine"
    } else {
        "ready"
    };
    send_info(AudioInfoPayload {
        kind: "audioInfo",
        line_id,
        status,
        verdict: Some(c.verdict.clone()),
        confidence: c.confidence.clone(),
        reason: c.reason.clone(),
        score: c.score,
        transcript: c.transcript.clone(),
        duration_ms: c.duration_ms,
        window_dur_ms: c.window_dur_ms,
        line_start_ms: c.line_start_ms,
        line_end_ms: c.line_end_ms,
        step_starts_ms: c.step_starts_ms.clone(),
        trim_start_ms: c.trim_start_ms,
        trim_end_ms: c.trim_end_ms,
        peaks: c.peaks.clone(),
        has_clip: c.clip_mp3.is_some(),
        has_window: !c.window_pcm.is_empty(),
        audio_ver: c.version,
        engine: eng,
        error: None,
    });
}

fn record_event(cfg_dir: &PathBuf, line_id: u64, c: &CachedExtraction) {
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(sess) = g.as_mut() else { return };
    let (who, text) = sess
        .timeline
        .get(&line_id)
        .map(|m| (m.who.clone(), m.text.clone()))
        .unwrap_or((None, String::new()));
    let ev = RecentAudioEvent {
        line_id,
        at_ms: glossary::now_ms(),
        who,
        text: text.clone(),
        verdict: c.verdict.clone(),
        reason: c.reason.clone(),
        score: c.score,
        transcript: c.transcript.clone(),
        duration_ms: c.duration_ms,
        has_clip: c.clip_mp3.is_some(),
        has_window: !c.window_pcm.is_empty(),
    };
    sess.recent.retain(|x| x.line_id != line_id);
    sess.recent.insert(0, ev);
    if sess.recent.len() > MAX_RECENT_EVENTS {
        sess.recent.truncate(MAX_RECENT_EVENTS);
    }
    let rd = sess.ring.diag();
    drop(g);
    ring::append_log(
        cfg_dir,
        &format!(
            "extract line={line_id} verdict={} reason={:?} score={:.2} dur_ms={} has_clip={} ring_mode={} non_silent={} asr={:?}",
            c.verdict, c.reason, c.score, c.duration_ms, c.clip_mp3.is_some(), rd.mode, rd.non_silent_packets, c.transcript
        ),
    );
}

/// Construye el diagnóstico en vivo de la captura de audio (motor + búfer WASAPI + últimas extracciones).
pub fn session_diag(cfg_dir: &PathBuf) -> AudioSessionDiag {
    let engine = pkg::status(cfg_dir);
    let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_ref() {
        Some(sess) => AudioSessionDiag {
            engine,
            ring: sess.ring.diag(),
            timeline_lines: sess.timeline.len(),
            cached_clips: sess.cache.values().filter(|c| c.clip_mp3.is_some()).count(),
            recent: sess.recent.clone(),
        },
        None => AudioSessionDiag {
            engine,
            ring: ring::RingDiag::default(),
            timeline_lines: 0,
            cached_clips: 0,
            recent: Vec::new(),
        },
    }
}

/// Envía el diagnóstico actual de audio a la página de lectura / overlay.
pub fn push_diag(app: &AppHandle) {
    let diag = session_diag(&config_dir(app));
    if let Ok(v) = serde_json::to_value(&diag) {
        crate::reader::server::set_extra("audioDiag", v.clone());
        crate::reader::server::send(json!({ "type": "audioDiag", "diag": v }));
    }
}

/// Extrae y verifica automáticamente la voz de `line_id` desde el búfer circular retroactivo.
pub fn extract_for_line(app: &AppHandle, line_id: u64, force: bool) {
    let cfg_dir = config_dir(app);
    // Si ya está en caché y no se pidió forzar, devolvemos al instante (< 1 ms),
    // salvo que fuera un `noEngine` antiguo y el motor neural ya esté instalado.
    if !force {
        let eng_ready = pkg::is_ready(&cfg_dir);
        let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = g.as_ref().and_then(|s| s.cache.get(&line_id)) {
            let stale_no_engine = c.reason.as_deref() == Some("noEngine") && eng_ready;
            if !stale_no_engine {
                emit_cached(&cfg_dir, line_id, c);
                return;
            }
        }
    }

    let app = app.clone();
    let _ = std::thread::Builder::new().name("audio-extract".into()).spawn(move || {
        extract_worker(&app, &cfg_dir, line_id);
        push_diag(&app);
    });
}

/// Versión síncrona para guardado en 1 toque: si no está en caché, analiza el búfer en el hilo actual
/// y devuelve el veredicto completo incluyendo el motivo (`noEngine`, `noSpeech`, `bleedPrev`, etc.).
pub fn extract_for_line_blocking(app: &AppHandle, line_id: u64) -> ExtractOutcome {
    let cfg_dir = config_dir(app);
    let eng_ready = pkg::is_ready(&cfg_dir);
    let cached = {
        let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        g.as_ref().and_then(|s| s.cache.get(&line_id)).and_then(|c| {
            let stale_no_engine = c.reason.as_deref() == Some("noEngine") && eng_ready;
            if stale_no_engine {
                return None;
            }
            emit_cached(&cfg_dir, line_id, c);
            Some(ExtractOutcome {
                has_clip: c.clip_mp3.is_some(),
                verdict: c.verdict.clone(),
                reason: c.reason.clone(),
                score: c.score,
                duration_ms: c.duration_ms,
                transcript: c.transcript.clone(),
            })
        })
    };
    if let Some(res) = cached {
        return res;
    }
    extract_worker(app, &cfg_dir, line_id);
    push_diag(app);
    let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = g.as_ref().and_then(|s| s.cache.get(&line_id)) {
        return ExtractOutcome {
            has_clip: c.clip_mp3.is_some(),
            verdict: c.verdict.clone(),
            reason: c.reason.clone(),
            score: c.score,
            duration_ms: c.duration_ms,
            transcript: c.transcript.clone(),
        };
    }
    let reason = if !pkg::is_ready(&cfg_dir) {
        Some("noEngine".into())
    } else if g.is_none() {
        Some("noSession".into())
    } else {
        Some("expired".into())
    };
    ExtractOutcome {
        has_clip: false,
        verdict: "unvoiced".into(),
        reason,
        score: 0.0,
        duration_ms: 0,
        transcript: String::new(),
    }
}

fn ensure_engine_loaded(cfg_dir: &PathBuf) -> Result<(), String> {
    let mut eg = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if eg.is_some() {
        return Ok(());
    }
    let dir = pkg::engine_dir(cfg_dir);
    let loaded = SherpaEngine::load(&dir)?;
    *eg = Some(loaded);
    Ok(())
}

fn extract_worker(app: &AppHandle, cfg_dir: &PathBuf, line_id: u64) {
    let eng_status = pkg::status(cfg_dir);

    // 1. Comprobar si existe sesión y la línea está en la línea temporal.
    let (mark, prev_morae, next_morae, is_latest) = {
        let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let Some(sess) = g.as_ref() else {
            send_info(AudioInfoPayload {
                kind: "audioInfo",
                line_id,
                status: "expired",
                verdict: Some("unvoiced".into()),
                confidence: None,
                reason: Some("noSession".into()),
                score: 0.0,
                transcript: String::new(),
                duration_ms: 0,
                window_dur_ms: 0,
                line_start_ms: 0,
                line_end_ms: 0,
                step_starts_ms: Vec::new(),
                trim_start_ms: 0,
                trim_end_ms: 0,
                peaks: Vec::new(),
                has_clip: false,
                has_window: false,
                audio_ver: 0,
                engine: eng_status,
                error: Some("No hay una partida activa con captura de audio.".into()),
            });
            return;
        };
        let Some(m) = sess.timeline.get(&line_id).cloned() else {
            send_info(AudioInfoPayload {
                kind: "audioInfo",
                line_id,
                status: "expired",
                verdict: Some("unvoiced".into()),
                confidence: None,
                reason: Some("expired".into()),
                score: 0.0,
                transcript: String::new(),
                duration_ms: 0,
                window_dur_ms: 0,
                line_start_ms: 0,
                line_end_ms: 0,
                step_starts_ms: Vec::new(),
                trim_start_ms: 0,
                trim_end_ms: 0,
                peaks: Vec::new(),
                has_clip: false,
                has_window: false,
                audio_ver: 0,
                engine: eng_status,
                error: Some("Esa frase salió hace más de 3 minutos y ya no está en el búfer.".into()),
            });
            return;
        };
        let prev = sess
            .timeline
            .range(..m.origin_id)
            .rev()
            .find(|(_, p)| !is_progressive_continuation(&p.text, &m.text, &p.morae, &m.morae))
            .map(|(_, p)| p.morae.clone());
        let next = sess
            .timeline
            .range((line_id + 1)..)
            .find(|(_, n)| !is_progressive_continuation(&m.text, &n.text, &m.morae, &n.morae))
            .map(|(_, n)| n.morae.clone());
        let is_latest = sess.last_line_id == Some(line_id);
        (m, prev, next, is_latest)
    };

    // 2. Si el motor neural no está instalado, aún entregamos la forma de onda cruda para rescate manual
    //    junto con el estado `noEngine` para ofrecer la descarga en 1 clic.
    if !eng_status.ready {
        if let Some(raw_cache) = build_raw_window_only(line_id, &mark) {
            send_info(AudioInfoPayload {
                kind: "audioInfo",
                line_id,
                status: "noEngine",
                verdict: Some("unvoiced".into()),
                confidence: None,
                reason: Some("noEngine".into()),
                score: 0.0,
                transcript: String::new(),
                duration_ms: 0,
                window_dur_ms: raw_cache.window_dur_ms,
                line_start_ms: raw_cache.line_start_ms,
                line_end_ms: raw_cache.line_end_ms,
                step_starts_ms: raw_cache.step_starts_ms.clone(),
                trim_start_ms: raw_cache.line_start_ms,
                trim_end_ms: raw_cache.line_end_ms,
                peaks: raw_cache.peaks.clone(),
                has_clip: false,
                has_window: true,
                audio_ver: raw_cache.version,
                engine: eng_status,
                error: None,
            });
            record_event(cfg_dir, line_id, &raw_cache);
            store_cache(line_id, raw_cache);
        } else {
            ring::append_log(cfg_dir, &format!("extract line={line_id} noEngine (sin ventana en búfer)"));
            send_info(AudioInfoPayload {
                kind: "audioInfo",
                line_id,
                status: "noEngine",
                verdict: None,
                confidence: None,
                reason: Some("noEngine".into()),
                score: 0.0,
                transcript: String::new(),
                duration_ms: 0,
                window_dur_ms: 0,
                line_start_ms: 0,
                line_end_ms: 0,
                step_starts_ms: Vec::new(),
                trim_start_ms: 0,
                trim_end_ms: 0,
                peaks: Vec::new(),
                has_clip: false,
                has_window: false,
                audio_ver: 0,
                engine: eng_status,
                error: None,
            });
        }
        return;
    }

    // 3. Avisar que estamos analizando y cargar el motor (perezoso la primera vez de la sesión).
    send_info(AudioInfoPayload {
        kind: "audioInfo",
        line_id,
        status: "analyzing",
        verdict: None,
        confidence: None,
        reason: None,
        score: 0.0,
        transcript: String::new(),
        duration_ms: 0,
        window_dur_ms: 0,
        line_start_ms: 0,
        line_end_ms: 0,
        step_starts_ms: Vec::new(),
        trim_start_ms: 0,
        trim_end_ms: 0,
        peaks: Vec::new(),
        has_clip: false,
        has_window: false,
        audio_ver: 0,
        engine: eng_status.clone(),
        error: None,
    });

    if let Err(e) = ensure_engine_loaded(cfg_dir) {
        send_info(AudioInfoPayload {
            kind: "audioInfo",
            line_id,
            status: "error",
            verdict: Some("unvoiced".into()),
            confidence: None,
            reason: None,
            score: 0.0,
            transcript: String::new(),
            duration_ms: 0,
            window_dur_ms: 0,
            line_start_ms: 0,
            line_end_ms: 0,
            step_starts_ms: Vec::new(),
            trim_start_ms: 0,
            trim_end_ms: 0,
            peaks: Vec::new(),
            has_clip: false,
            has_window: false,
            audio_ver: 0,
            engine: pkg::status(cfg_dir),
            error: Some(e),
        });
        return;
    }

    // 4. Si es la última línea y el personaje sigue hablando ahora mismo, esperamos suavemente a que termine.
    let is_compound = mark.step_frames.len() > 1
        || mark.morae.chars().count() >= 18
        || mark.text.matches(['。', '！', '？', '!', '?']).count() >= 2;
    if is_latest && mark.end_frame.is_none() {
        wait_live_tail(cfg_dir, line_id, mark.first_frame, is_compound);
    }

    // 5. Releer la marca (por si llegó `end_frame` mientras esperábamos) y recortar la ventana del búfer.
    let (actual_mark, slice_res) = {
        let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let Some(sess) = g.as_ref() else { return };
        let m = sess.timeline.get(&line_id).cloned().unwrap_or(mark);
        let now_f = sess.ring.current_frame();
        let pre_f = (PRE_CONTEXT_SECS * SAMPLE_RATE as f32) as u64;
        let post_f = (POST_CONTEXT_SECS * SAMPLE_RATE as f32) as u64;
        let max_f = (MAX_LINE_WINDOW_SECS * SAMPLE_RATE as f32) as u64;
        let line_end_f = m.end_frame.unwrap_or(now_f).min(m.first_frame.saturating_add(max_f));
        let win_start_f = m.first_frame.saturating_sub(pre_f);
        // Dejamos también un poco de margen extra en la ventana guardada para el rescate manual si hace falta.
        let win_end_f = line_end_f.saturating_add(post_f).min(now_f);
        let sliced = sess.ring.slice(win_start_f, win_end_f);
        (m, sliced.map(|(a, pcm)| (a, line_end_f, pcm)))
    };

    let Some((actual_start_f, line_end_f, window_pcm)) = slice_res else {
        send_info(AudioInfoPayload {
            kind: "audioInfo",
            line_id,
            status: "expired",
            verdict: Some("unvoiced".into()),
            confidence: None,
            reason: Some("expired".into()),
            score: 0.0,
            transcript: String::new(),
            duration_ms: 0,
            window_dur_ms: 0,
            line_start_ms: 0,
            line_end_ms: 0,
            step_starts_ms: Vec::new(),
            trim_start_ms: 0,
            trim_end_ms: 0,
            peaks: Vec::new(),
            has_clip: false,
            has_window: false,
            audio_ver: 0,
            engine: pkg::status(cfg_dir),
            error: Some("Esa frase ya salió del búfer de 3 minutos.".into()),
        });
        return;
    };

    let total_frames = window_pcm.len() / CHANNELS;
    let window_dur_s = total_frames as f32 / SAMPLE_RATE as f32;
    let line_start_s = actual_mark.first_frame.saturating_sub(actual_start_f) as f32 / SAMPLE_RATE as f32;
    let line_end_s = (line_end_f.saturating_sub(actual_start_f) as f32 / SAMPLE_RATE as f32)
        .max(line_start_s + 0.25)
        .min(window_dur_s);

    // 6. Remuestrear a 16 kHz mono -> Silero VAD v5 -> SenseVoice-Small en cada segmento candidato.
    let mono_16k = resample_to_mono_f32(&window_pcm, CHANNELS, SAMPLE_RATE, 16_000);
    let tok = crate::novel::active_tokenizer(app);

    let segments = {
        let mut eg = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(eng) = eg.as_mut() else { return };
        let vad_spans = eng.detect_vad(&mono_16k);
        let mut cands = Vec::with_capacity(vad_spans.len());
        for (sa, sb) in vad_spans {
            // Saltar segmentos completamente fuera de interés (muy anteriores a N-1 o posteriores a N+1).
            if sb < line_start_s - 0.35 || sa > line_end_s + 0.45 {
                continue;
            }
            let a_idx = ((sa * 16_000.0).floor() as usize).min(mono_16k.len());
            let b_idx = ((sb * 16_000.0).ceil() as usize).min(mono_16k.len());
            if b_idx <= a_idx + 800 {
                continue;
            }
            let asr = eng.transcribe(&mono_16k[a_idx..b_idx]);
            // Desplazar marcas de tiempo de tokens al reloj de la ventana.
            let shifted: Vec<_> = asr
                .tokens
                .into_iter()
                .map(|mut t| {
                    t.start_s += sa;
                    t.end_s += sa;
                    t
                })
                .collect();
            let morae = if shifted.is_empty() && !asr.text.is_empty() {
                // Respaldo si algun modelo no devolviera tokens individuales.
                let m = morae_from_text(tok.as_deref(), &asr.text);
                let chars: Vec<char> = m.chars().collect();
                let step = (sb - sa) / chars.len().max(1) as f32;
                chars
                    .into_iter()
                    .enumerate()
                    .map(|(i, ch)| visor_core::audio::TimedMora { ch, start_s: sa + i as f32 * step, end_s: sa + (i + 1) as f32 * step })
                    .collect()
            } else {
                expand_timed_tokens(tok.as_deref(), &shifted)
            };
            cands.push(CandidateSegment {
                start_s: sa,
                end_s: sb,
                transcript: visor_core::audio::strip_asr_tags(&asr.text).trim().to_string(),
                morae,
                event: asr.event,
            });
        }
        cands
    };

    // 7. Motor de decisión fonética puro (`visor_core::audio::decide_clip`).
    let decision = decide_clip(&DecisionInput {
        line_start_s,
        line_end_s,
        target_morae: actual_mark.morae.clone(),
        prev_morae,
        next_morae,
        has_speaker: actual_mark.has_speaker,
        segments,
    });

    let peaks = waveform_peaks(&window_pcm, CHANNELS, WAVEFORM_BARS);
    let ver = VERSION_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let window_dur_ms = (window_dur_s * 1000.0).round() as u32;
    let line_start_ms = (line_start_s * 1000.0).round() as u32;
    let line_end_ms = (line_end_s * 1000.0).round() as u32;
    let step_starts_ms: Vec<u32> = actual_mark
        .step_frames
        .iter()
        .map(|&f| (f.saturating_sub(actual_start_f) * 1000 / SAMPLE_RATE as u64).min(window_dur_ms as u64) as u32)
        .collect();

    let cached = match decision {
        ClipDecision::Voiced { start_s, end_s, confidence, score, transcript } => {
            let trimmed = extract_and_normalize(&window_pcm, CHANNELS, SAMPLE_RATE, start_s, end_s, PAD_BEFORE_MS, PAD_AFTER_MS);
            let encoded = trimmed.as_deref().and_then(|pcm| mp3::encode_mono_mp3(pcm, SAMPLE_RATE).ok());
            let trim_a = ((start_s - PAD_BEFORE_MS as f32 / 1000.0).max(0.0) * 1000.0).round() as u32;
            let trim_b = ((end_s + PAD_AFTER_MS as f32 / 1000.0).min(window_dur_s) * 1000.0).round() as u32;
            let dur_ms = trimmed.as_ref().map(|p| (p.len() as u64 * 1000 / SAMPLE_RATE as u64) as u32).unwrap_or(0);
            let conf_str = match confidence {
                Confidence::High => "high",
                Confidence::Medium => "medium",
            };
            let has_audio = encoded.is_some();
            CachedExtraction {
                window_pcm: Arc::new(window_pcm),
                window_dur_ms,
                line_start_ms,
                line_end_ms,
                step_starts_ms,
                peaks,
                clip_mp3: encoded.map(Arc::new),
                window_mp3: None,
                trim_start_ms: trim_a,
                trim_end_ms: trim_b,
                verdict: if has_audio { "voiced".into() } else { "unvoiced".into() },
                confidence: has_audio.then(|| conf_str.into()),
                reason: if has_audio { None } else { Some("encodeFailed".into()) },
                score,
                transcript,
                duration_ms: dur_ms,
                version: ver,
            }
        }
        ClipDecision::Unvoiced { reason, best_score, transcript } => {
            let reason_str = match reason {
                UnvoicedReason::NoSpeech => "noSpeech",
                UnvoicedReason::BleedFromPrev => "bleedPrev",
                UnvoicedReason::BleedFromNext => "bleedNext",
                UnvoicedReason::MismatchOrBgm => "mismatch",
            };
            CachedExtraction {
                window_pcm: Arc::new(window_pcm),
                window_dur_ms,
                line_start_ms,
                line_end_ms,
                step_starts_ms,
                peaks,
                clip_mp3: None,
                window_mp3: None,
                trim_start_ms: line_start_ms,
                trim_end_ms: line_end_ms,
                verdict: "unvoiced".into(),
                confidence: None,
                reason: Some(reason_str.into()),
                score: best_score,
                transcript,
                duration_ms: 0,
                version: ver,
            }
        }
    };

    emit_cached(cfg_dir, line_id, &cached);
    record_event(cfg_dir, line_id, &cached);
    store_cache(line_id, cached);
}

/// Espera suavemente mientras el personaje sigue hablando al final del búfer (si el usuario abrió Anki a mitad de frase).
fn wait_live_tail(cfg_dir: &PathBuf, line_id: u64, first_frame: u64, is_compound: bool) {
    let started = Instant::now();
    let max_wait = Duration::from_secs(if is_compound { 10 } else { 8 });
    let quiet_needed: u8 = if is_compound { 4 } else { 2 };
    let mut notified = false;
    let mut quiet_streak = 0u8;

    while started.elapsed() < max_wait {
        let (closed, age_s, tail_pcm) = {
            let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
            let Some(sess) = g.as_ref() else { return };
            let closed = sess.timeline.get(&line_id).and_then(|m| m.end_frame).is_some()
                || sess.last_line_id != Some(line_id);
            let now_f = sess.ring.current_frame();
            let age_s = now_f.saturating_sub(first_frame) as f32 / SAMPLE_RATE as f32;
            let tail = sess.ring.tail(0.65);
            (closed, age_s, tail)
        };
        if closed {
            break;
        }
        let active = if let Some(pcm) = tail_pcm {
            let mono16 = resample_to_mono_f32(&pcm, CHANNELS, SAMPLE_RATE, 16_000);
            let mut eg = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
            eg.as_mut().map(|e| e.is_speech_active_at_end(&mono16)).unwrap_or(false)
        } else {
            false
        };

        // Si la frase acaba de salir (< 0.75 s) damos un respiro corto por si el audio arranca con 200 ms de retardo.
        if active || age_s < 0.75 {
            quiet_streak = 0;
            if active && !notified {
                notified = true;
                send_info(AudioInfoPayload {
                    kind: "audioInfo",
                    line_id,
                    status: "listening",
                    verdict: None,
                    confidence: None,
                    reason: None,
                    score: 0.0,
                    transcript: String::new(),
                    duration_ms: 0,
                    window_dur_ms: 0,
                    line_start_ms: 0,
                    line_end_ms: 0,
                    step_starts_ms: Vec::new(),
                    trim_start_ms: 0,
                    trim_end_ms: 0,
                    peaks: Vec::new(),
                    has_clip: false,
                    has_window: false,
                    audio_ver: 0,
                    engine: pkg::status(cfg_dir),
                    error: None,
                });
            }
            std::thread::sleep(Duration::from_millis(220));
        } else {
            quiet_streak += 1;
            if quiet_streak >= quiet_needed {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

fn build_raw_window_only(line_id: u64, mark: &LineMark) -> Option<CachedExtraction> {
    let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let sess = g.as_ref()?;
    let now_f = sess.ring.current_frame();
    let pre_f = (PRE_CONTEXT_SECS * SAMPLE_RATE as f32) as u64;
    let post_f = (POST_CONTEXT_SECS * SAMPLE_RATE as f32) as u64;
    let max_f = (MAX_LINE_WINDOW_SECS * SAMPLE_RATE as f32) as u64;
    let line_end_f = mark.end_frame.unwrap_or(now_f).min(mark.first_frame.saturating_add(max_f));
    let (a, pcm) = sess.ring.slice(mark.first_frame.saturating_sub(pre_f), line_end_f.saturating_add(post_f).min(now_f))?;
    let total_frames = pcm.len() / CHANNELS;
    let dur_ms = (total_frames as u64 * 1000 / SAMPLE_RATE as u64) as u32;
    let ls_ms = (mark.first_frame.saturating_sub(a) * 1000 / SAMPLE_RATE as u64) as u32;
    let le_ms = (line_end_f.saturating_sub(a) * 1000 / SAMPLE_RATE as u64).min(dur_ms as u64) as u32;
    let step_starts_ms: Vec<u32> = mark
        .step_frames
        .iter()
        .map(|&f| (f.saturating_sub(a) * 1000 / SAMPLE_RATE as u64).min(dur_ms as u64) as u32)
        .collect();
    let peaks = waveform_peaks(&pcm, CHANNELS, WAVEFORM_BARS);
    let _ = line_id;
    Some(CachedExtraction {
        window_pcm: Arc::new(pcm),
        window_dur_ms: dur_ms,
        line_start_ms: ls_ms,
        line_end_ms: le_ms.max(ls_ms + 100).min(dur_ms),
        step_starts_ms,
        peaks,
        clip_mp3: None,
        window_mp3: None,
        trim_start_ms: ls_ms,
        trim_end_ms: le_ms.max(ls_ms + 100).min(dur_ms),
        verdict: "unvoiced".into(),
        confidence: None,
        reason: Some("noEngine".into()),
        score: 0.0,
        transcript: String::new(),
        duration_ms: 0,
        version: VERSION_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst),
    })
}

fn store_cache(line_id: u64, c: CachedExtraction) {
    let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    let Some(sess) = g.as_mut() else { return };
    sess.cache.insert(line_id, c);
    if sess.cache.len() > MAX_CACHED_CLIPS {
        // Borramos la entrada más antigua distinta de `line_id`.
        if let Some(&old_id) = sess.cache.keys().filter(|&&k| k != line_id).min() {
            sess.cache.remove(&old_id);
        }
    }
}

/// Expande la ventana del búfer (±4 s extra) para rescatar manualmente una frase cuyo audio llegó muy desplazado.
pub fn expand_rescue_window(app: &AppHandle, line_id: u64) {
    let cfg_dir = config_dir(app);
    let updated = {
        let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let Some(sess) = g.as_mut() else { return };
        let Some(mark) = sess.timeline.get(&line_id).cloned() else { return };
        let now_f = sess.ring.current_frame();
        let extra = ((PRE_CONTEXT_SECS + RESCUE_EXTRA_SECS) * SAMPLE_RATE as f32) as u64;
        let max_f = ((MAX_LINE_WINDOW_SECS + RESCUE_EXTRA_SECS) * SAMPLE_RATE as f32) as u64;
        let line_end_f = mark.end_frame.unwrap_or(now_f).min(mark.first_frame.saturating_add(max_f));
        let Some((a, pcm)) = sess.ring.slice(mark.first_frame.saturating_sub(extra), line_end_f.saturating_add(extra).min(now_f)) else {
            return;
        };
        let dur_ms = ((pcm.len() / CHANNELS) as u64 * 1000 / SAMPLE_RATE as u64) as u32;
        let ls_ms = (mark.first_frame.saturating_sub(a) * 1000 / SAMPLE_RATE as u64) as u32;
        let le_ms = (line_end_f.saturating_sub(a) * 1000 / SAMPLE_RATE as u64).min(dur_ms as u64) as u32;
        let step_starts_ms: Vec<u32> = mark
            .step_frames
            .iter()
            .map(|&f| (f.saturating_sub(a) * 1000 / SAMPLE_RATE as u64).min(dur_ms as u64) as u32)
            .collect();
        let peaks = waveform_peaks(&pcm, CHANNELS, WAVEFORM_BARS);
        let ver = VERSION_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let c = CachedExtraction {
            window_pcm: Arc::new(pcm),
            window_dur_ms: dur_ms,
            line_start_ms: ls_ms,
            line_end_ms: le_ms.max(ls_ms + 150).min(dur_ms),
            step_starts_ms,
            peaks,
            clip_mp3: None,
            window_mp3: None,
            trim_start_ms: ls_ms,
            trim_end_ms: le_ms.max(ls_ms + 150).min(dur_ms),
            verdict: "unvoiced".into(),
            confidence: None,
            reason: Some("rescue".into()),
            score: 0.0,
            transcript: String::new(),
            duration_ms: 0,
            version: ver,
        };
        sess.cache.insert(line_id, c);
        sess.cache.get(&line_id).map(|x| {
            emit_cached(&cfg_dir, line_id, x);
        })
    };
    let _ = updated;
}

/// Aplica un recorte manual `[start_ms, end_ms]` sobre la ventana en memoria de `line_id` (< 20 ms).
pub fn trim_for_line(app: &AppHandle, line_id: u64, start_ms: u32, end_ms: u32) {
    let cfg_dir = config_dir(app);
    let app = app.clone();
    let _ = std::thread::Builder::new().name("audio-trim".into()).spawn(move || {
        let pcm_arc = {
            let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
            g.as_ref().and_then(|s| s.cache.get(&line_id)).map(|c| c.window_pcm.clone())
        };
        let Some(pcm) = pcm_arc else {
            crate::reader::server::send(json!({ "type": "toast", "msg": "No hay ventana de audio cargada para recortar.", "bad": true }));
            return;
        };
        let a_s = start_ms as f32 / 1000.0;
        let b_s = end_ms as f32 / 1000.0;
        let Some(norm) = extract_and_normalize(&pcm, CHANNELS, SAMPLE_RATE, a_s, b_s, 0, 0) else {
            crate::reader::server::send(json!({ "type": "toast", "msg": "El tramo elegido está en silencio o es demasiado corto.", "bad": true }));
            return;
        };
        let encoded = match mp3::encode_mono_mp3(&norm, SAMPLE_RATE) {
            Ok(b) => b,
            Err(e) => {
                crate::reader::server::send(json!({ "type": "toast", "msg": e, "bad": true }));
                return;
            }
        };
        let dur_ms = (norm.len() as u64 * 1000 / SAMPLE_RATE as u64) as u32;
        let ver = VERSION_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

        let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let mut trimmed_snapshot: Option<RecentAudioEvent> = None;
        if let Some(sess) = g.as_mut() {
            let (who, text) = sess
                .timeline
                .get(&line_id)
                .map(|m| (m.who.clone(), m.text.clone()))
                .unwrap_or((None, String::new()));
            if let Some(c) = sess.cache.get_mut(&line_id) {
                c.clip_mp3 = Some(Arc::new(encoded));
                c.trim_start_ms = start_ms;
                c.trim_end_ms = end_ms;
                c.duration_ms = dur_ms;
                c.verdict = "manual".into();
                c.confidence = Some("manual".into());
                c.reason = None;
                c.version = ver;
                emit_cached(&cfg_dir, line_id, c);
                trimmed_snapshot = Some(RecentAudioEvent {
                    line_id,
                    at_ms: glossary::now_ms(),
                    who,
                    text,
                    verdict: c.verdict.clone(),
                    reason: None,
                    score: c.score,
                    transcript: c.transcript.clone(),
                    duration_ms: dur_ms,
                    has_clip: true,
                    has_window: !c.window_pcm.is_empty(),
                });
            }
            if let Some(ev) = trimmed_snapshot {
                sess.recent.retain(|x| x.line_id != line_id);
                sess.recent.insert(0, ev);
                if sess.recent.len() > MAX_RECENT_EVENTS {
                    sess.recent.truncate(MAX_RECENT_EVENTS);
                }
            }
        }
        drop(g);
        ring::append_log(&cfg_dir, &format!("trim line={line_id} start_ms={start_ms} end_ms={end_ms} dur_ms={dur_ms}"));
        push_diag(&app);
        // Si la frase ya está guardada en el glosario, actualizamos su archivo de audio en disco.
        if let Some((p, _)) = glossary::update_line(&app, line_id, |_| ()) {
            if let Ok(Some(fname)) = save_clip_for_phrase(&app, line_id, &p.id) {
                if let Some((p2, _)) = glossary::update_line(&app, line_id, |x| x.audio = Some(fname)) {
                    glossary::push_state(&p2, line_id);
                }
            }
        }
    });
}

/* ------------------------------------------------------------------ */
/* Voz sintética opcional (bajo demanda)                               */
/* ------------------------------------------------------------------ */

pub fn synth(app: &AppHandle, line_id: u64) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("synth".into()).spawn(move || {
        let Some(line) = crate::reader::server::line(line_id) else {
            crate::reader::server::send(json!({ "type": "toast", "msg": "Esa frase ya no está en el historial.", "bad": true }));
            return;
        };
        match crate::voice::synthesize(&line.text) {
            Ok(wav) => {
                let dir = glossary::media_dir(&app);
                let _ = std::fs::create_dir_all(&dir);
                let mut err = None;
                let saved = glossary::update_line(&app, line_id, |p| {
                    let name = format!("synth-{}.wav", p.id);
                    match std::fs::write(dir.join(&name), &wav) {
                        Ok(()) => p.synth = Some(name),
                        Err(e) => err = Some(e.to_string()),
                    }
                });
                match (err, saved) {
                    (Some(e), _) => crate::reader::server::send(json!({ "type": "toast", "msg": format!("No se pudo guardar la voz sintética: {e}"), "bad": true })),
                    (None, Some((p, _))) => glossary::push_state(&p, line_id),
                    _ => crate::reader::server::send(json!({ "type": "toast", "msg": "No se pudo guardar la frase en el glosario.", "bad": true })),
                }
            }
            Err(e) => crate::reader::server::send(json!({ "type": "toast", "msg": e, "bad": true })),
        }
    });
}

/* ------------------------------------------------------------------ */
/* Servicio HTTP para AnkiModal (`/audio/<id>/clip` y `/audio/<id>/win`) */
/* ------------------------------------------------------------------ */

/// Devuelve el clip MP3 en memoria de `line_id` (para reproducirlo en `AnkiModal` antes de enviarlo a Anki).
pub fn http_clip(line_id: u64) -> Option<(String, Vec<u8>)> {
    let bytes = SESSION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|s| s.cache.get(&line_id))
        .and_then(|c| c.clip_mp3.clone())?;
    Some(("audio/mpeg".into(), bytes.as_ref().clone()))
}

/// Devuelve la ventana entera del búfer para escuchar y rescatar manualmente en `AnkiModal`.
pub fn http_window(line_id: u64) -> Option<(String, Vec<u8>)> {
    let (already, pcm) = {
        let g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        let c = g.as_ref()?.cache.get(&line_id)?;
        (c.window_mp3.clone(), c.window_pcm.clone())
    };
    if let Some(mp3) = already {
        return Some(("audio/mpeg".into(), mp3.as_ref().clone()));
    }
    let mono = visor_core::audio::to_mono(&pcm, CHANNELS);
    if let Ok(encoded) = mp3::encode_mono_mp3(&mono, SAMPLE_RATE) {
        let arc = Arc::new(encoded);
        let mut g = SESSION.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(c) = g.as_mut().and_then(|s| s.cache.get_mut(&line_id)) {
            c.window_mp3 = Some(arc.clone());
        }
        return Some(("audio/mpeg".into(), arc.as_ref().clone()));
    }
    Some(("audio/wav".into(), wav_mono16(&mono, SAMPLE_RATE)))
}

/* ------------------------------------------------------------------ */
/* Instalación del motor (WS de la página de lectura + comandos Tauri) */
/* ------------------------------------------------------------------ */

pub fn install_engine_async(app: &AppHandle, reextract_line: Option<u64>) {
    let app = app.clone();
    let cfg_dir = config_dir(&app);
    let _ = std::thread::Builder::new().name("audio-engine-dl".into()).spawn(move || {
        // Descargar primero cualquier instancia cargada para que Windows permita reemplazar DLLs.
        *ENGINE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let res = pkg::install_blocking(&cfg_dir, |pct, stage| {
            let st = pkg::status(&cfg_dir);
            crate::reader::server::send(json!({ "type": "audioEngine", "engine": st }));
            let _ = app.emit("audio-engine-progress", json!({ "progress": pct, "stage": stage, "engine": st }));
        });
        let st = pkg::status(&cfg_dir);
        crate::reader::server::send(json!({ "type": "audioEngine", "engine": st }));
        let _ = app.emit("audio-engine-progress", json!({ "progress": st.progress, "stage": st.stage, "engine": st }));
        match res {
            Ok(()) => {
                ring::append_log(&cfg_dir, "engine installed ok");
                crate::reader::server::send(json!({ "type": "toast", "msg": "Motor neural de audio listo" }));
                if let Some(lid) = reextract_line {
                    extract_for_line(&app, lid, true);
                } else {
                    push_diag(&app);
                }
            }
            Err(e) => {
                ring::append_log(&cfg_dir, &format!("engine install failed: {e}"));
                crate::reader::server::send(json!({ "type": "toast", "msg": e, "bad": true }));
                push_diag(&app);
            }
        }
    });
}

#[tauri::command]
pub fn audio_session_diag(app: AppHandle) -> AudioSessionDiag {
    session_diag(&config_dir(&app))
}

#[tauri::command]
pub fn audio_engine_status(app: AppHandle) -> EngineStatus {
    pkg::status(&config_dir(&app))
}

#[tauri::command]
pub fn audio_engine_install(app: AppHandle) -> EngineStatus {
    install_engine_async(&app, None);
    pkg::status(&config_dir(&app))
}

#[tauri::command]
pub fn audio_engine_remove(app: AppHandle) -> Result<EngineStatus, String> {
    *ENGINE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let cfg_dir = config_dir(&app);
    pkg::remove(&cfg_dir)?;
    Ok(pkg::status(&cfg_dir))
}
