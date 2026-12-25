//! Rendimiento para el menu sobre el juego y el HUD nativo fijado:
//! - CPU, GPU (PDH), temperatura (NVML) y presupuesto real de VRAM (DXGI `IDXGIAdapter3`).
//! - Telemetria FPS sin inyeccion: sesion ETW nativa (`Microsoft-Windows-DXGI` / `D3D9`) con fallback
//!   transparente a PresentMon CLI (`--output_stdout`, sin admin).
//! - Lectura incremental de `OptiScaler.log` y monitor de salud `FrameGenHealthMonitor` (reglas F1-F7)
//!   con resumen post-sesion guardado en `fg_session_health`.
//! - Respeto a «Juego primero»: la telemetria FPS solo corre durante los primeros 30 s con FG activo,
//!   cuando el menu sobre el juego esta abierto o mientras el HUD nativo esta fijado.

use crate::fg::FgTelemetryMeta;
use crate::state::AppState;
use serde::Serialize;
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{CpuRefreshKind, RefreshKind, System};
use tauri::{AppHandle, Emitter, Manager};
use visor_core::db::data as dbd;
use visor_core::framegen::health::{
    FpsWindow, FrameGenHealthMonitor, HealthSample, OptiLogState, PresentMonCsvParser,
};
use visor_core::framegen::lossless::LOSSLESS_EXE_NAME;
use visor_core::framegen::lossless_state::LsSessionPhase;
use visor_core::framegen::{FgEngine, FgHealthStatus, FgIssueCode};

const SAMPLES: usize = 60;
const EVERY_FAST: Duration = Duration::from_secs(1);
const EVERY_OPEN: Duration = Duration::from_secs(2);
const EVERY_CLOSED: Duration = Duration::from_secs(10);
const FG_INITIAL_CHECK_SECS: u64 = 30;

static WAKE: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FgRuntimeState {
    pub engine: FgEngine,
    pub engine_label: String,
    pub mode_label: String,
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<LsSessionPhase>,
    pub status_text: String,
    pub can_toggle: bool,
    pub can_retry: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health_status: Option<FgHealthStatus>,
    #[serde(default)]
    pub health_issues: Vec<FgIssueCode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health_summary: Option<String>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PerfState {
    pub cpu_name: String,
    pub cpu_threads: usize,
    pub gpu_name: String,
    /// Uso en % (0..100), de la muestra mas antigua a la mas reciente.
    pub cpu: Vec<f32>,
    pub gpu: Vec<f32>,
    /// VRAM en bytes; `vram_used` es `None` si no hay contador.
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    /// Presupuesto real de VRAM local DXGI en bytes (`IDXGIAdapter3::QueryVideoMemoryInfo`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vram_budget: Option<u64>,
    /// RAM del sistema en bytes (uso y total). `None` si no se pudo leer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ram_used: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ram_total: Option<u64>,
    /// Temperatura de la GPU (solo NVIDIA).
    pub gpu_temp: Option<u32>,
    /// FPS base del juego (sin inyeccion: ETW o PresentMon CLI).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps_game: Option<f32>,
    /// FPS finales en pantalla (con LS activo = FPS de Lossless Scaling; si no = FPS del juego).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps_output: Option<f32>,
    /// 1 % bajos del juego (percentil 99 del frametime).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps_low_1pct: Option<f32>,
    /// Tiempo medio entre fotogramas del juego en milisegundos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frametime_ms: Option<f32>,
    /// Historial reciente de FPS finales (para graficas ligeras).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fps_history: Vec<f32>,
    /// Fuente activa de telemetria FPS (`"etw"` o `"presentmon"`), o `None` si esta en reposo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub telemetry_source: Option<String>,
    /// Estado en vivo de Frame Generation y salud F1-F7.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fg: Option<FgRuntimeState>,
}

/// Contexto de la sesion en marcha para la telemetria FPS y el monitor de salud FG.
pub struct PerfSessionContext {
    pub game_id: String,
    pub game_exe_name: String,
    pub pids: Arc<Mutex<Vec<u32>>>,
    pub presentmon_exe: String,
    pub fg: Option<FgTelemetryMeta>,
}

static STATE: Mutex<Option<PerfState>> = Mutex::new(None);
/// Cada partida arranca su hilo; el de la anterior termina al ver otro numero.
static GEN: AtomicU64 = AtomicU64::new(0);

pub fn snapshot() -> Option<PerfState> {
    crate::quickmenu::lock(&STATE).clone()
}

pub fn stop() {
    GEN.fetch_add(1, Ordering::SeqCst);
    *crate::quickmenu::lock(&STATE) = None;
    wake();
}

/// Despierta el muestreo al instante (p. ej. al abrir el menu, fijar el HUD o parar la partida).
pub fn wake() {
    let mut seq = crate::quickmenu::lock(&WAKE.0);
    *seq = seq.wrapping_add(1);
    WAKE.1.notify_all();
}

fn now_epoch_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Arranca el muestreo de la partida (CPU/GPU/VRAM + telemetria FPS bajo demanda + monitor de salud F1-F7).
pub fn start(app: AppHandle, ctx: PerfSessionContext) {
    let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = std::thread::Builder::new().name("perf".into()).spawn(move || {
        let session_started = Instant::now();
        let mut sys = System::new_with_specifics(
            RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing().with_cpu_usage()),
        );
        let (gpu_name, vram_total) = gpu::adapter();
        let temp = gpu::Temperature::new();
        let mut counters = gpu::Counters::new();
        let mut vram_budget_reader = gpu::VramBudgetReader::new();

        let fg_meta = ctx.fg;
        let has_fg = fg_meta.as_ref().is_some_and(|m| m.engine != FgEngine::Off);
        let has_fg_health = fg_meta
            .as_ref()
            .is_some_and(|m| m.engine != FgEngine::Off && m.health_monitor_enabled);

        let mut health_monitor = fg_meta
            .as_ref()
            .filter(|m| m.engine != FgEngine::Off && m.health_monitor_enabled)
            .map(|m| FrameGenHealthMonitor::new(m.health_ctx.clone()));

        let mut opti_tail = fg_meta
            .as_ref()
            .and_then(|m| m.optiscaler_log_path.clone())
            .map(OptiLogTailer::new);

        let mut collector: Option<fps::FpsCollector> = None;
        let mut last_conflict_check: Option<Instant> = None;
        let mut overlay_conflict_cached = false;

        let initial_fg = fg_meta.as_ref().map(|m| build_fg_runtime(m, None, None, None));

        *crate::quickmenu::lock(&STATE) = Some(PerfState {
            cpu_name: sys
                .cpus()
                .first()
                .map(|c| c.brand().trim().to_string())
                .unwrap_or_default(),
            cpu_threads: sys.cpus().len(),
            gpu_name,
            vram_total,
            fg: initial_fg,
            ..Default::default()
        });

        let mut last_wake = *crate::quickmenu::lock(&WAKE.0);
        let mut first_tick = true;

        while GEN.load(Ordering::SeqCst) == gen {
            let elapsed = session_started.elapsed();
            let fg_check_window = has_fg_health && elapsed < Duration::from_secs(FG_INITIAL_CHECK_SECS);
            let qm_open = crate::quickmenu::is_open();
            let hud_on = crate::hud::is_visible();

            let wait = if first_tick {
                Duration::from_millis(600)
            } else if hud_on || fg_check_window {
                EVERY_FAST
            } else if qm_open {
                EVERY_OPEN
            } else {
                EVERY_CLOSED
            };
            first_tick = false;

            {
                let mut g = crate::quickmenu::lock(&WAKE.0);
                if *g == last_wake {
                    let (g2, _) = WAKE.1.wait_timeout(g, wait).unwrap_or_else(|e| e.into_inner());
                    g = g2;
                }
                last_wake = *g;
            }
            if GEN.load(Ordering::SeqCst) != gen {
                break;
            }

            let elapsed = session_started.elapsed();
            let qm_open = crate::quickmenu::is_open();
            let hud_on = crate::hud::is_visible();
            let fg_check_window = has_fg_health && elapsed < Duration::from_secs(FG_INITIAL_CHECK_SECS);
            let want_fps = fg_check_window || qm_open || hud_on;

            // Encender o apagar la telemetria FPS segun demanda («Juego primero»).
            if want_fps && collector.is_none() {
                let want_ls = fg_meta
                    .as_ref()
                    .is_some_and(|m| m.engine == FgEngine::LosslessScaling);
                collector = fps::FpsCollector::start(
                    ctx.pids.clone(),
                    ctx.game_exe_name.clone(),
                    ctx.presentmon_exe.clone(),
                    want_ls,
                );
            } else if !want_fps && collector.is_some() {
                collector = None;
            }

            // Si no hay menú abierto, ni HUD fijado ni ventana inicial de salud FG: no muestrear PDH/CPU/DXGI/NVML («Juego primero»).
            if !want_fps {
                continue;
            }

            sys.refresh_cpu_usage();
            sys.refresh_memory();
            let sample = counters.as_mut().map(|c| c.sample()).unwrap_or_default();
            let dxgi_mem = vram_budget_reader.as_mut().and_then(|r| r.query());
            let vram_used = dxgi_mem.map(|(u, _)| u).or(sample.vram);
            let vram_budget = dxgi_mem.map(|(_, b)| b);

            let fps_snap = collector.as_ref().map(|c| c.read());
            let telemetry_source = collector.as_ref().map(|c| c.source_name().to_string());

            let opti_state = opti_tail.as_mut().map(|t| {
                t.poll();
                t.state().clone()
            });

            let ls_snap = if fg_meta
                .as_ref()
                .is_some_and(|m| m.engine == FgEngine::LosslessScaling)
            {
                crate::lossless::active_session_snapshot()
            } else {
                None
            };

            // Comprobar conflictos de overlays solo si LS esta activo y como mucho cada 10 s.
            if fg_meta
                .as_ref()
                .is_some_and(|m| m.engine == FgEngine::LosslessScaling)
                && want_fps
                && last_conflict_check.map(|t| t.elapsed() >= Duration::from_secs(10)).unwrap_or(true)
            {
                overlay_conflict_cached = !crate::preflight::detect_overlay_conflicts().is_empty();
                last_conflict_check = Some(Instant::now());
            }

            let gpids = ctx.pids.lock().map(|g| g.clone()).unwrap_or_default();
            let ls_active = ls_snap.as_ref().is_some_and(|s| s.overlay_active);

            let fps_game = fps_snap.as_ref().and_then(|f| f.game.map(|s| s.fps));
            let fps_ls = fps_snap.as_ref().and_then(|f| f.ls.map(|s| s.fps));
            let fps_low_1pct = fps_snap.as_ref().and_then(|f| f.game.and_then(|s| s.low_1pct_fps));
            let frametime_ms = fps_snap.as_ref().and_then(|f| f.game.map(|s| s.frametime_ms));
            let fps_output = if ls_active { fps_ls.or(fps_game) } else { fps_game };

            let live_health = if let Some(mon) = health_monitor.as_mut() {
                if want_fps || fg_check_window {
                    let game_fg = !gpids.is_empty() && (crate::lossless::is_game_foreground(&gpids) || ls_active);
                    let vsync_detected = fps_snap.as_ref().is_some_and(|f| f.vsync_detected);
                    Some(mon.tick(&HealthSample {
                        elapsed_ms: elapsed.as_millis() as u64,
                        game_foreground: game_fg,
                        quickmenu_open: qm_open,
                        paused: qm_open,
                        game_fps: fps_game,
                        ls_fps: fps_ls,
                        low_1pct_fps: fps_low_1pct,
                        gpu_usage: sample.usage,
                        vram_used_bytes: vram_used,
                        vram_budget_bytes: vram_budget,
                        ls_overlay_active: ls_active,
                        ls_phase: ls_snap.as_ref().map(|s| s.phase),
                        overlay_conflict_detected: overlay_conflict_cached,
                        opti_log: opti_state.clone(),
                        vsync_detected,
                    }))
                } else {
                    Some(mon.live_status())
                }
            } else {
                None
            };

            let fg_runtime = fg_meta.as_ref().map(|m| {
                build_fg_runtime(m, ls_snap.as_ref(), opti_state.as_ref(), live_health.as_ref())
            });

            let snap = {
                let mut g = crate::quickmenu::lock(&STATE);
                let Some(s) = g.as_mut() else { break };
                push(&mut s.cpu, sys.global_cpu_usage());
                push(&mut s.gpu, sample.usage.unwrap_or(0.0));
                s.vram_used = vram_used;
                s.vram_budget = vram_budget;
                s.ram_total = Some(sys.total_memory()).filter(|t| *t > 0);
                s.ram_used = s.ram_total.map(|_| sys.used_memory());
                s.gpu_temp = temp.as_ref().and_then(|t| t.read());
                s.fps_game = fps_game;
                s.fps_output = fps_output;
                s.fps_low_1pct = fps_low_1pct;
                s.frametime_ms = frametime_ms;
                if let Some(out_fps) = fps_output {
                    push_unclamped(&mut s.fps_history, out_fps);
                }
                s.telemetry_source = telemetry_source;
                s.fg = fg_runtime;
                s.clone()
            };

            if qm_open {
                let _ = app.emit_to("quickmenu", "qm-perf", &snap);
            }
            if hud_on {
                crate::hud::update(&snap);
            }
        }

        // Al terminar la partida: cerrar telemetria FPS y guardar resumen de salud F1-F7 en BD.
        drop(collector);
        if has_fg {
            if let Some(mon) = health_monitor {
                if let Some(summary) = mon.finalize(now_epoch_ms()) {
                    let st = app.state::<AppState>();
                    let _ = st.db.with(|c| dbd::fg_health_save(c, &ctx.game_id, &summary));
                    crate::quickmenu::log(&format!(
                        "fg/salud ({}): {:?} — {}",
                        ctx.game_id,
                        summary.status,
                        summary.summary.as_deref().unwrap_or("")
                    ));
                }
            }
        }
    });
}

fn build_fg_runtime(
    meta: &FgTelemetryMeta,
    ls_snap: Option<&visor_core::framegen::lossless_state::LsSessionSnapshot>,
    opti: Option<&OptiLogState>,
    health: Option<&visor_core::framegen::health::FgLiveHealth>,
) -> FgRuntimeState {
    match meta.engine {
        FgEngine::LosslessScaling => {
            let phase = ls_snap.map(|s| s.phase);
            let active = ls_snap.is_some_and(|s| s.overlay_active);
            let status_text = match phase {
                Some(LsSessionPhase::Active) => format!("Activo · {}", meta.mode_label),
                Some(LsSessionPhase::WaitingFocus) => "Esperando foco del juego".into(),
                Some(LsSessionPhase::Triggering) => "Activando Lossless Scaling…".into(),
                Some(LsSessionPhase::PausedQuickMenu) => {
                    if active {
                        format!("Activo · {} (menú abierto)", meta.mode_label)
                    } else {
                        "En pausa (menú abierto)".into()
                    }
                }
                Some(LsSessionPhase::BlockedFse) => "Bloqueado (pantalla completa exclusiva)".into(),
                Some(LsSessionPhase::BlockedUipi) => "Bloqueado por UAC/UIPI".into(),
                Some(LsSessionPhase::Failed) => ls_snap
                    .and_then(|s| s.last_message.clone())
                    .unwrap_or_else(|| "No se pudo activar".into()),
                Some(LsSessionPhase::Stopping) => "Cerrando sesión…".into(),
                Some(LsSessionPhase::Idle) | None => "En espera".into(),
            };
            let can_toggle = ls_snap.is_some()
                && !matches!(phase, Some(LsSessionPhase::BlockedUipi | LsSessionPhase::Stopping));
            let can_retry = matches!(
                phase,
                Some(
                    LsSessionPhase::Failed
                        | LsSessionPhase::BlockedFse
                        | LsSessionPhase::BlockedUipi
                        | LsSessionPhase::Idle
                )
            );
            FgRuntimeState {
                engine: FgEngine::LosslessScaling,
                engine_label: meta.engine_label.clone(),
                mode_label: meta.mode_label.clone(),
                active,
                phase,
                status_text,
                can_toggle,
                can_retry,
                health_status: health.map(|h| h.status),
                health_issues: health.map(|h| h.issues.clone()).unwrap_or_default(),
                health_summary: health.and_then(|h| h.summary.clone()),
            }
        }
        FgEngine::OptiScaler => {
            let active = opti.is_some_and(|o| o.fg_active && !o.hook_failed);
            let status_text = match opti {
                Some(o) if o.hook_failed => "Error de hook en OptiScaler".into(),
                Some(o) if o.fg_active => format!("Activo · {}", meta.mode_label),
                Some(o) if o.upscaler_active => "Upscaler activo (activa FG in-game)".into(),
                Some(o) if o.loaded => "OptiScaler cargado (Insert para menú)".into(),
                _ if meta.optiscaler_log_path.is_some() => "Esperando inicio de OptiScaler".into(),
                _ => "OptiScaler no instalado en este juego".into(),
            };
            FgRuntimeState {
                engine: FgEngine::OptiScaler,
                engine_label: meta.engine_label.clone(),
                mode_label: meta.mode_label.clone(),
                active,
                phase: None,
                status_text,
                can_toggle: false,
                can_retry: false,
                health_status: health.map(|h| h.status),
                health_issues: health.map(|h| h.issues.clone()).unwrap_or_default(),
                health_summary: health.and_then(|h| h.summary.clone()),
            }
        }
        FgEngine::Off | FgEngine::Auto => FgRuntimeState {
            engine: FgEngine::Off,
            engine_label: String::new(),
            mode_label: String::new(),
            active: false,
            phase: None,
            status_text: String::new(),
            can_toggle: false,
            can_retry: false,
            health_status: None,
            health_issues: Vec::new(),
            health_summary: None,
        },
    }
}

fn push(a: &mut Vec<f32>, v: f32) {
    if a.len() >= SAMPLES {
        a.remove(0);
    }
    a.push(v.clamp(0.0, 100.0));
}

fn push_unclamped(a: &mut Vec<f32>, v: f32) {
    if a.len() >= SAMPLES {
        a.remove(0);
    }
    a.push(v.clamp(0.0, 2000.0));
}

/* ------------------------------------------------------------------ */
/* Lectura incremental de `OptiScaler.log`                             */
/* ------------------------------------------------------------------ */

struct OptiLogTailer {
    path: PathBuf,
    offset: u64,
    state: OptiLogState,
}

impl OptiLogTailer {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            state: OptiLogState::default(),
        }
    }

    fn state(&self) -> &OptiLogState {
        &self.state
    }

    fn poll(&mut self) {
        let Ok(mut f) = File::open(&self.path) else { return };
        let Ok(meta) = f.metadata() else { return };
        let len = meta.len();
        if len < self.offset {
            // El juego reinicio y trunco OptiScaler.log.
            self.offset = 0;
            self.state = OptiLogState::default();
        }
        if len == self.offset {
            return;
        }
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return;
        }
        // Limitar lectura por tick a 128 KB para no bloquear nunca el hilo de telemetria.
        let to_read = (len - self.offset).min(128 * 1024) as usize;
        let mut buf = vec![0u8; to_read];
        let Ok(n) = f.read(&mut buf) else { return };
        self.offset += n as u64;
        if n > 0 {
            let chunk = String::from_utf8_lossy(&buf[..n]);
            self.state.feed_chunk(&chunk);
        }
    }
}

/* ------------------------------------------------------------------ */
/* Telemetria FPS dual sin inyeccion (ETW nativo + fallback PresentMon)*/
/* ------------------------------------------------------------------ */

mod fps {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use visor_core::framegen::health::FpsStats;

    #[derive(Clone, Default)]
    pub struct FpsSnapshot {
        pub game: Option<FpsStats>,
        pub ls: Option<FpsStats>,
        pub vsync_detected: bool,
    }

    pub struct SharedFps {
        started: Instant,
        game_pids: Arc<Mutex<Vec<u32>>>,
        game_exe_lower: String,
        ls_pids: Mutex<(Instant, Vec<u32>)>,
        inner: Mutex<FpsInner>,
    }

    struct FpsInner {
        game: FpsWindow,
        ls: FpsWindow,
        last_game_qpc: Option<i64>,
        last_ls_qpc: Option<i64>,
        vsync_hits: u32,
        vsync_total: u32,
    }

    impl SharedFps {
        fn new(game_pids: Arc<Mutex<Vec<u32>>>, game_exe_name: String) -> Self {
            Self {
                started: Instant::now(),
                game_pids,
                game_exe_lower: game_exe_name.to_ascii_lowercase(),
                ls_pids: Mutex::new((Instant::now() - Duration::from_secs(10), Vec::new())),
                inner: Mutex::new(FpsInner {
                    game: FpsWindow::default(),
                    ls: FpsWindow::default(),
                    last_game_qpc: None,
                    last_ls_qpc: None,
                    vsync_hits: 0,
                    vsync_total: 0,
                }),
            }
        }

        fn now_ms(&self) -> u64 {
            self.started.elapsed().as_millis() as u64
        }

        fn refresh_ls_pids_if_needed(&self) -> Vec<u32> {
            let Ok(mut g) = self.ls_pids.lock() else { return Vec::new() };
            if g.0.elapsed() >= Duration::from_secs(3) {
                g.1 = crate::lossless::running_pids();
                g.0 = Instant::now();
            }
            g.1.clone()
        }

        fn classify_pid(&self, pid: u32, app_name: Option<&str>) -> Option<bool> {
            // `Some(true)` = Lossless Scaling, `Some(false)` = juego, `None` = otro proceso.
            if let Some(name) = app_name {
                if name.eq_ignore_ascii_case(LOSSLESS_EXE_NAME) {
                    return Some(true);
                }
            }
            if let Ok(gpids) = self.game_pids.lock() {
                if gpids.contains(&pid) {
                    return Some(false);
                }
            }
            if let Some(name) = app_name {
                if !self.game_exe_lower.is_empty() && name.eq_ignore_ascii_case(&self.game_exe_lower) {
                    return Some(false);
                }
            }
            let ls = self.refresh_ls_pids_if_needed();
            if ls.contains(&pid) {
                return Some(true);
            }
            None
        }

        fn push_frametime(&self, is_ls: bool, ft_ms: f32, sync_interval: Option<u32>, allows_tearing: Option<bool>) {
            let now = self.now_ms();
            let Ok(mut inner) = self.inner.lock() else { return };
            if is_ls {
                inner.ls.push(now, ft_ms);
            } else {
                inner.game.push(now, ft_ms);
                if let Some(si) = sync_interval {
                    inner.vsync_total = inner.vsync_total.saturating_add(1);
                    if si >= 1 && allows_tearing != Some(true) {
                        inner.vsync_hits = inner.vsync_hits.saturating_add(1);
                    }
                    if inner.vsync_total > 120 {
                        inner.vsync_total /= 2;
                        inner.vsync_hits /= 2;
                    }
                }
            }
        }

        #[cfg(windows)]
        fn push_qpc(&self, is_ls: bool, qpc: i64, qpc_freq: f64) {
            if qpc <= 0 || qpc_freq <= 0.0 {
                return;
            }
            let now = self.now_ms();
            let Ok(mut inner) = self.inner.lock() else { return };
            let prev = if is_ls {
                std::mem::replace(&mut inner.last_ls_qpc, Some(qpc))
            } else {
                std::mem::replace(&mut inner.last_game_qpc, Some(qpc))
            };
            if let Some(p) = prev {
                if qpc > p {
                    let dt_ms = ((qpc - p) as f64 * 1000.0 / qpc_freq) as f32;
                    if is_ls {
                        inner.ls.push(now, dt_ms);
                    } else {
                        inner.game.push(now, dt_ms);
                    }
                }
            }
        }

        fn snapshot(&self) -> FpsSnapshot {
            let now = self.now_ms();
            let Ok(mut inner) = self.inner.lock() else { return FpsSnapshot::default() };
            let game = inner.game.stats(now);
            let ls = inner.ls.stats(now);
            let vsync_detected = inner.vsync_total >= 15 && (inner.vsync_hits as f32 / inner.vsync_total as f32) >= 0.8;
            FpsSnapshot {
                game,
                ls,
                vsync_detected,
            }
        }
    }

    pub enum FpsCollector {
        #[cfg(windows)]
        Etw {
            shared: Arc<SharedFps>,
            handle: etw::EtwSession,
        },
        PresentMon {
            shared: Arc<SharedFps>,
            stop: Arc<AtomicBool>,
            child: Mutex<Option<Child>>,
        },
    }

    impl FpsCollector {
        pub fn start(
            game_pids: Arc<Mutex<Vec<u32>>>,
            game_exe_name: String,
            configured_presentmon: String,
            include_lossless: bool,
        ) -> Option<Self> {
            let shared = Arc::new(SharedFps::new(game_pids.clone(), game_exe_name.clone()));

            // 1) Intento primario: sesion ETW nativa en Windows (sin proceso hijo).
            #[cfg(windows)]
            {
                match etw::EtwSession::start(shared.clone()) {
                    Ok(handle) => {
                        crate::quickmenu::log("perf/fps: telemetria ETW nativa activa (DXGI/D3D9)");
                        return Some(Self::Etw { shared, handle });
                    }
                    Err(e) => {
                        crate::quickmenu::log(&format!("perf/fps: ETW nativo no disponible ({e}), usando fallback PresentMon CLI"));
                    }
                }
            }

            // 2) Fallback transparente: PresentMon CLI `--output_stdout` (sin admin).
            let pm_exe = locate_presentmon(&configured_presentmon)?;
            let mut names: HashSet<String> = HashSet::new();
            if !game_exe_name.is_empty() {
                names.insert(game_exe_name);
            }
            if let Ok(gpids) = game_pids.lock() {
                for &pid in gpids.iter() {
                    if let Some(exe) = crate::snap::exe_of(pid) {
                        if let Some(fname) = Path::new(&exe).file_name().and_then(|n| n.to_str()) {
                            names.insert(fname.to_string());
                        }
                    }
                }
            }
            if include_lossless {
                names.insert(LOSSLESS_EXE_NAME.to_string());
            }

            let mut cmd = Command::new(&pm_exe);
            cmd.args([
                "--output_stdout",
                "--no_console_stats",
                "--no_track_input",
                "--no_track_gpu",
                "--stop_existing_session",
                "--session_name",
                "VisorHudFps",
            ]);
            for n in &names {
                cmd.args(["--process_name", n]);
            }
            cmd.stdout(Stdio::piped()).stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    crate::quickmenu::log(&format!("perf/fps: no se pudo arrancar PresentMon ({}): {e}", pm_exe.display()));
                    return None;
                }
            };
            let Some(stdout) = child.stdout.take() else {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            };

            let stop = Arc::new(AtomicBool::new(false));
            let stop_r = stop.clone();
            let shared_r = shared.clone();
            let _ = std::thread::Builder::new().name("perf-pm".into()).spawn(move || {
                let mut parser = PresentMonCsvParser::new();
                let reader = BufReader::new(stdout);
                for line in reader.lines() {
                    if stop_r.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok(l) = line else { break };
                    if let Some(frame) = parser.parse_line(&l) {
                        if let Some(is_ls) = shared_r.classify_pid(frame.pid, Some(&frame.application)) {
                            shared_r.push_frametime(is_ls, frame.frametime_ms, frame.sync_interval, frame.allows_tearing);
                        }
                    }
                }
            });

            crate::quickmenu::log(&format!("perf/fps: telemetria PresentMon CLI activa ({})", pm_exe.display()));
            Some(Self::PresentMon {
                shared,
                stop,
                child: Mutex::new(Some(child)),
            })
        }

        pub fn source_name(&self) -> &'static str {
            match self {
                #[cfg(windows)]
                Self::Etw { .. } => "etw",
                Self::PresentMon { .. } => "presentmon",
            }
        }

        pub fn read(&self) -> FpsSnapshot {
            match self {
                #[cfg(windows)]
                Self::Etw { shared, .. } => shared.snapshot(),
                Self::PresentMon { shared, .. } => shared.snapshot(),
            }
        }
    }

    impl Drop for FpsCollector {
        fn drop(&mut self) {
            match self {
                #[cfg(windows)]
                Self::Etw { handle, .. } => handle.stop(),
                Self::PresentMon { stop, child, .. } => {
                    stop.store(true, Ordering::SeqCst);
                    if let Ok(mut g) = child.lock() {
                        if let Some(mut c) = g.take() {
                            let _ = c.kill();
                            let _ = c.wait();
                        }
                    }
                }
            }
        }
    }

    /// Localiza PresentMon CLI desde la ruta configurada, `%LOCALAPPDATA%\Programs\PresentMon` o `PATH`.
    fn locate_presentmon(configured: &str) -> Option<PathBuf> {
        let trimmed = configured.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
        if let Some(la) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            let dir = la.join("Programs").join("PresentMon");
            if let Ok(entries) = std::fs::read_dir(&dir) {
                let mut candidates: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.is_file()
                            && p.file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| {
                                    let low = n.to_ascii_lowercase();
                                    low.starts_with("presentmon") && low.ends_with(".exe")
                                })
                    })
                    .collect();
                candidates.sort();
                if let Some(best) = candidates.pop() {
                    return Some(best);
                }
            }
        }
        // Buscar en PATH.
        if let Some(paths) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&paths) {
                let p = dir.join("PresentMon.exe");
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        None
    }

    #[cfg(windows)]
    mod etw {
        use super::SharedFps;
        use std::sync::{Arc, Mutex};
        use windows::core::{GUID, PCWSTR, PWSTR};
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Diagnostics::Etw::{
            CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW, CONTROLTRACE_HANDLE,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW,
            EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, PROCESSTRACE_HANDLE,
            PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, TRACE_LEVEL_INFORMATION,
            WNODE_FLAG_TRACED_GUID,
        };
        use windows::Win32::System::Performance::QueryPerformanceFrequency;

        const SESSION_NAME: &str = "VisorCapturasFpsEtw";

        // Microsoft-Windows-DXGI {CA11C036-0102-4A2D-A6AD-F03CFED5D3C9}
        const DXGI_PROVIDER: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
        // Microsoft-Windows-D3D9 {783ACA0A-790E-4D7F-8451-AA850511C6B9}
        const D3D9_PROVIDER: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);

        const INVALID_TRACE_HANDLE: u64 = u64::MAX;

        struct ActiveEtwContext {
            shared: Arc<SharedFps>,
            qpc_freq: f64,
        }

        static ACTIVE_CTX: Mutex<Option<Arc<ActiveEtwContext>>> = Mutex::new(None);

        fn wide_null(s: &str) -> Vec<u16> {
            s.encode_utf16().chain(Some(0)).collect()
        }

        fn make_properties_buf(name_wide: &[u16]) -> Vec<u8> {
            let props_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
            let name_bytes = name_wide.len() * 2;
            let total = props_size + name_bytes + 64;
            let mut buf = vec![0u8; total];
            unsafe {
                let p = buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
                (*p).Wnode.BufferSize = total as u32;
                (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
                (*p).Wnode.ClientContext = 1; // QPC
                (*p).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
                (*p).LoggerNameOffset = props_size as u32;
                let dst = buf.as_mut_ptr().add(props_size) as *mut u16;
                std::ptr::copy_nonoverlapping(name_wide.as_ptr(), dst, name_wide.len());
            }
            buf
        }

        unsafe extern "system" fn event_record_cb(record: *mut EVENT_RECORD) {
            if record.is_null() {
                return;
            }
            let rec = &*record;
            let prov = rec.EventHeader.ProviderId;
            let id = rec.EventHeader.EventDescriptor.Id;
            let is_present = (prov == DXGI_PROVIDER && id == 42) || (prov == D3D9_PROVIDER && id == 1);
            if !is_present {
                return;
            }
            let ctx = match ACTIVE_CTX.try_lock() {
                Ok(g) => g.clone(),
                Err(_) => return,
            };
            let Some(ctx) = ctx else { return };
            let pid = rec.EventHeader.ProcessId;
            if let Some(is_ls) = ctx.shared.classify_pid(pid, None) {
                ctx.shared.push_qpc(is_ls, rec.EventHeader.TimeStamp, ctx.qpc_freq);
            }
        }

        pub struct EtwSession {
            control_handle: CONTROLTRACE_HANDLE,
            stopped: bool,
        }

        impl EtwSession {
            pub fn start(shared: Arc<SharedFps>) -> Result<Self, String> {
                unsafe {
                    let mut freq = 0i64;
                    let _ = QueryPerformanceFrequency(&mut freq);
                    let qpc_freq = if freq > 0 { freq as f64 } else { 10_000_000.0 };

                    let name_w = wide_null(SESSION_NAME);
                    // Limpiar sesion huerfana con el mismo nombre si existiese.
                    let mut stop_buf = make_properties_buf(&name_w);
                    let _ = ControlTraceW(
                        CONTROLTRACE_HANDLE::default(),
                        PCWSTR(name_w.as_ptr()),
                        stop_buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
                        EVENT_TRACE_CONTROL_STOP,
                    );

                    let mut props_buf = make_properties_buf(&name_w);
                    let mut handle = CONTROLTRACE_HANDLE::default();
                    let err = StartTraceW(
                        &mut handle,
                        PCWSTR(name_w.as_ptr()),
                        props_buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
                    );
                    if err != ERROR_SUCCESS {
                        return Err(format!("StartTraceW fallo con codigo {}", err.0));
                    }

                    let e1 = EnableTraceEx2(
                        handle,
                        &DXGI_PROVIDER,
                        EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                        TRACE_LEVEL_INFORMATION as u8,
                        0,
                        0,
                        0,
                        None,
                    );
                    let e2 = EnableTraceEx2(
                        handle,
                        &D3D9_PROVIDER,
                        EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
                        TRACE_LEVEL_INFORMATION as u8,
                        0,
                        0,
                        0,
                        None,
                    );
                    if e1 != ERROR_SUCCESS && e2 != ERROR_SUCCESS {
                        let mut sb = make_properties_buf(&name_w);
                        let _ = ControlTraceW(
                            handle,
                            PCWSTR(name_w.as_ptr()),
                            sb.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
                            EVENT_TRACE_CONTROL_STOP,
                        );
                        return Err(format!("EnableTraceEx2 fallo ({}, {})", e1.0, e2.0));
                    }

                    if let Ok(mut slot) = ACTIVE_CTX.lock() {
                        *slot = Some(Arc::new(ActiveEtwContext { shared, qpc_freq }));
                    }

                    let mut name_open = wide_null(SESSION_NAME);
                    let mut logfile = EVENT_TRACE_LOGFILEW::default();
                    logfile.LoggerName = PWSTR(name_open.as_mut_ptr());
                    logfile.Anonymous1.ProcessTraceMode =
                        PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
                    logfile.Anonymous2.EventRecordCallback = Some(event_record_cb);

                    let trace_handle: PROCESSTRACE_HANDLE = OpenTraceW(&mut logfile);
                    if trace_handle.Value == INVALID_TRACE_HANDLE {
                        if let Ok(mut slot) = ACTIVE_CTX.lock() {
                            *slot = None;
                        }
                        let mut sb = make_properties_buf(&name_w);
                        let _ = ControlTraceW(
                            handle,
                            PCWSTR(name_w.as_ptr()),
                            sb.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
                            EVENT_TRACE_CONTROL_STOP,
                        );
                        return Err("OpenTraceW devolvio handle invalido".into());
                    }

                    let th_raw = trace_handle.Value;
                    let _ = std::thread::Builder::new().name("perf-etw".into()).spawn(move || {
                        let handles = [PROCESSTRACE_HANDLE { Value: th_raw }];
                        let _ = ProcessTrace(&handles, None, None);
                        let _ = CloseTrace(PROCESSTRACE_HANDLE { Value: th_raw });
                    });

                    Ok(Self {
                        control_handle: handle,
                        stopped: false,
                    })
                }
            }

            pub fn stop(&mut self) {
                if self.stopped {
                    return;
                }
                self.stopped = true;
                if let Ok(mut slot) = ACTIVE_CTX.lock() {
                    *slot = None;
                }
                unsafe {
                    let name_w = wide_null(SESSION_NAME);
                    let mut stop_buf = make_properties_buf(&name_w);
                    let _ = ControlTraceW(
                        self.control_handle,
                        PCWSTR(name_w.as_ptr()),
                        stop_buf.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
                        EVENT_TRACE_CONTROL_STOP,
                    );
                }
            }
        }

        impl Drop for EtwSession {
            fn drop(&mut self) {
                self.stop();
            }
        }
    }
}

/* ------------------------------------------------------------------ */
/* Sensores de GPU (PDH, DXGI VRAM budget, NVML)                       */
/* ------------------------------------------------------------------ */

#[derive(Default)]
struct GpuSample {
    usage: Option<f32>,
    vram: Option<u64>,
}

#[cfg(windows)]
mod gpu {
    use super::GpuSample;
    use std::collections::HashMap;
    use windows::core::{w, Interface};
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIAdapter3, IDXGIFactory1, DXGI_ADAPTER_FLAG, DXGI_ADAPTER_FLAG_SOFTWARE,
        DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
    };
    use windows::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
        PDH_CSTATUS_INVALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    };

    /// Nombre y VRAM de la grafica con mas memoria dedicada (asi no se elige la integrada).
    pub fn adapter() -> (String, Option<u64>) {
        unsafe {
            let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return (String::new(), None) };
            let mut best: Option<(String, u64)> = None;
            let mut i = 0;
            while let Ok(a) = f.EnumAdapters1(i) {
                i += 1;
                let Ok(d) = a.GetDesc1() else { continue };
                if DXGI_ADAPTER_FLAG(d.Flags as i32) & DXGI_ADAPTER_FLAG_SOFTWARE != DXGI_ADAPTER_FLAG(0) {
                    continue;
                }
                let mem = d.DedicatedVideoMemory as u64;
                if best.as_ref().map(|b| mem > b.1).unwrap_or(true) {
                    let n = d.Description.iter().position(|c| *c == 0).unwrap_or(d.Description.len());
                    best = Some((String::from_utf16_lossy(&d.Description[..n]).trim().to_string(), mem));
                }
            }
            best.map(|(n, m)| (n, Some(m))).unwrap_or_default()
        }
    }

    /// Lector de presupuesto y uso real de VRAM local mediante DXGI (`IDXGIAdapter3::QueryVideoMemoryInfo`).
    pub struct VramBudgetReader {
        adapter: IDXGIAdapter3,
    }

    unsafe impl Send for VramBudgetReader {}

    impl VramBudgetReader {
        pub fn new() -> Option<Self> {
            unsafe {
                let f = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
                let mut best: Option<(IDXGIAdapter3, u64)> = None;
                let mut i = 0;
                while let Ok(a) = f.EnumAdapters1(i) {
                    i += 1;
                    let Ok(d) = a.GetDesc1() else { continue };
                    if DXGI_ADAPTER_FLAG(d.Flags as i32) & DXGI_ADAPTER_FLAG_SOFTWARE != DXGI_ADAPTER_FLAG(0) {
                        continue;
                    }
                    let mem = d.DedicatedVideoMemory as u64;
                    if best.as_ref().map(|b| mem > b.1).unwrap_or(true) {
                        if let Ok(a3) = a.cast::<IDXGIAdapter3>() {
                            best = Some((a3, mem));
                        }
                    }
                }
                best.map(|(adapter, _)| Self { adapter })
            }
        }

        /// Devuelve `(current_usage_bytes, budget_bytes)`.
        pub fn query(&mut self) -> Option<(u64, u64)> {
            unsafe {
                let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
                self.adapter
                    .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
                    .ok()?;
                (info.Budget > 0).then_some((info.CurrentUsage, info.Budget))
            }
        }
    }

    /// Contadores de rendimiento de Windows, los del Administrador de tareas. Valen para NVIDIA, AMD e Intel.
    pub struct Counters {
        query: PDH_HQUERY,
        usage: PDH_HCOUNTER,
        vram: PDH_HCOUNTER,
    }

    // Los manejadores de PDH solo se usan desde el hilo que los crea, pero sus tipos son punteros.
    unsafe impl Send for Counters {}

    impl Counters {
        pub fn new() -> Option<Self> {
            unsafe {
                let mut query = PDH_HQUERY::default();
                if PdhOpenQueryW(None, 0, &mut query) != 0 {
                    return None;
                }
                let (mut usage, mut vram) = (PDH_HCOUNTER::default(), PDH_HCOUNTER::default());
                let a = PdhAddEnglishCounterW(query, w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"), 0, &mut usage);
                let b = PdhAddEnglishCounterW(query, w!("\\GPU Adapter Memory(*)\\Dedicated Usage"), 0, &mut vram);
                if a != 0 && b != 0 {
                    let _ = PdhCloseQuery(query);
                    return None;
                }
                // La utilizacion es un contador de frecuencia: necesita una primera lectura de referencia.
                let _ = PdhCollectQueryData(query);
                Some(Counters { query, usage, vram })
            }
        }

        pub fn sample(&mut self) -> GpuSample {
            unsafe {
                let _ = PdhCollectQueryData(self.query);
            }
            // El motor 3D de cada proceso va aparte: se suma por adaptador y se queda el que mas uso tiene.
            let mut per_adapter: HashMap<String, f64> = HashMap::new();
            let usage_items = read(self.usage);
            let any_usage = usage_items.is_some();
            for (name, v) in usage_items.unwrap_or_default() {
                *per_adapter.entry(luid_of(&name)).or_default() += v;
            }
            let usage = any_usage.then(|| per_adapter.values().cloned().fold(0.0, f64::max).min(100.0) as f32);
            let vram = read(self.vram).map(|items| items.iter().map(|(_, v)| *v).fold(0.0, f64::max) as u64);
            GpuSample { usage, vram }
        }
    }

    impl Drop for Counters {
        fn drop(&mut self) {
            unsafe {
                let _ = PdhCloseQuery(self.query);
            }
        }
    }

    /// «pid_12_luid_0x0_0xABC_phys_0_eng_0_engtype_3D» -> «0x0_0xABC».
    fn luid_of(instance: &str) -> String {
        let Some(i) = instance.find("luid_") else { return String::new() };
        let rest = &instance[i + 5..];
        rest.split("_phys").next().unwrap_or(rest).to_string()
    }

    fn read(counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        unsafe {
            let (mut bytes, mut count) = (0u32, 0u32);
            let r = PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
            if r != PDH_MORE_DATA || bytes == 0 {
                return None;
            }
            // Alineado para la estructura; los nombres van detras, en el mismo bloque.
            let mut buf = vec![0u64; (bytes as usize).div_ceil(8)];
            let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(items)) != 0 {
                return None;
            }
            let mut out = Vec::with_capacity(count as usize);
            for it in std::slice::from_raw_parts(items, count as usize) {
                // Instancias que aparecen entre dos lecturas vienen sin dato todavia.
                if it.FmtValue.CStatus == 0 || it.FmtValue.CStatus == PDH_CSTATUS_INVALID_DATA {
                    out.push((it.szName.to_string().unwrap_or_default(), it.FmtValue.Anonymous.doubleValue));
                }
            }
            Some(out)
        }
    }

    /// Temperatura con `nvml.dll` (la instala el controlador de NVIDIA). AMD e Intel no tienen API comun sencilla.
    type NvmlGetTempFn = unsafe extern "C" fn(*mut std::ffi::c_void, i32, *mut u32) -> i32;

    pub struct Temperature {
        _lib: libloading::Library,
        device: *mut std::ffi::c_void,
        get_temp: NvmlGetTempFn,
    }

    unsafe impl Send for Temperature {}

    impl Temperature {
        pub fn new() -> Option<Self> {
            unsafe {
                let lib = libloading::Library::new("nvml.dll").ok()?;
                let init: libloading::Symbol<unsafe extern "C" fn() -> i32> = lib.get(b"nvmlInit_v2").ok()?;
                if init() != 0 {
                    return None;
                }
                let by_index: libloading::Symbol<unsafe extern "C" fn(u32, *mut *mut std::ffi::c_void) -> i32> =
                    lib.get(b"nvmlDeviceGetHandleByIndex_v2").ok()?;
                let mut device = std::ptr::null_mut();
                if by_index(0, &mut device) != 0 {
                    return None;
                }
                let get_temp: NvmlGetTempFn = *lib.get::<NvmlGetTempFn>(b"nvmlDeviceGetTemperature").ok()?;
                drop(by_index);
                drop(init);
                Some(Temperature { _lib: lib, device, get_temp })
            }
        }

        pub fn read(&self) -> Option<u32> {
            unsafe {
                let mut t = 0u32;
                ((self.get_temp)(self.device, 0, &mut t) == 0).then_some(t)
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::luid_of;

        #[test]
        fn luid_from_instance() {
            assert_eq!(luid_of("pid_1234_luid_0x00000000_0x0000C5F2_phys_0_eng_0_engtype_3D"), "0x00000000_0x0000C5F2");
            assert_eq!(luid_of("raro"), "");
        }
    }
}

#[cfg(not(windows))]
mod gpu {
    use super::GpuSample;

    pub fn adapter() -> (String, Option<u64>) {
        (String::new(), None)
    }

    pub struct VramBudgetReader;
    impl VramBudgetReader {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn query(&mut self) -> Option<(u64, u64)> {
            None
        }
    }

    pub struct Counters;
    impl Counters {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn sample(&mut self) -> GpuSample {
            GpuSample::default()
        }
    }

    pub struct Temperature;
    impl Temperature {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn read(&self) -> Option<u32> {
            None
        }
    }
}
