//! Telemetria de fotogramas sin inyeccion (ventana de FPS, parser CSV de PresentMon, parser incremental
//! de `OptiScaler.log`), monitor de salud de Frame Generation (reglas F1-F7 con filtro anti falsos positivos)
//! y calculo de geometria del HUD nativo fijado.
//! Todo en este modulo es logica pura (sin Win32 ni Tauri) para probarlo de forma determinista con `cargo test`.

use super::lossless_state::LsSessionPhase;
use super::{FgEngine, FgHealthStatus, FgIssueCode, FgSessionHealth, HudCorner, HudDensity};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

/* ------------------------------------------------------------------ */
/* Ventana deslizante de tiempos de fotograma (FPS, frametime, 1% low) */
/* ------------------------------------------------------------------ */

const DEFAULT_MAX_SAMPLES: usize = 300;
const DEFAULT_WINDOW_MS: u64 = 3_000;
const MIN_FRAMETIME_MS: f32 = 0.5;
const MAX_FRAMETIME_MS: f32 = 2_000.0;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FpsStats {
    pub fps: f32,
    pub frametime_ms: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_1pct_fps: Option<f32>,
    pub sample_count: usize,
}

/// Ventana deslizante de tiempos de fotograma (en ms) para calcular FPS, frametime medio y 1% bajos.
#[derive(Debug, Clone)]
pub struct FpsWindow {
    samples: VecDeque<(u64, f32)>,
    max_samples: usize,
    window_ms: u64,
}

impl Default for FpsWindow {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_SAMPLES, DEFAULT_WINDOW_MS)
    }
}

impl FpsWindow {
    pub fn new(max_samples: usize, window_ms: u64) -> Self {
        Self {
            samples: VecDeque::with_capacity(max_samples.min(512)),
            max_samples: max_samples.max(16),
            window_ms: window_ms.max(500),
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
    }

    /// Registra un fotograma con su tiempo entre fotogramas en milisegundos.
    /// Descarta valores no finitos o fuera de rango razonable (0.5 ms .. 2000 ms).
    pub fn push(&mut self, now_ms: u64, frametime_ms: f32) {
        if !frametime_ms.is_finite() || !(MIN_FRAMETIME_MS..=MAX_FRAMETIME_MS).contains(&frametime_ms) {
            return;
        }
        self.samples.push_back((now_ms, frametime_ms));
        while self.samples.len() > self.max_samples {
            self.samples.pop_front();
        }
        self.prune(now_ms);
    }

    /// Elimina muestras mas antiguas que `window_ms` respecto a `now_ms`.
    pub fn prune(&mut self, now_ms: u64) {
        let cutoff = now_ms.saturating_sub(self.window_ms);
        while let Some(&(t, _)) = self.samples.front() {
            if t < cutoff {
                self.samples.pop_front();
            } else {
                break;
            }
        }
    }

    /// Calcula FPS medio, frametime medio y 1 % bajos (percentil 99 del frametime).
    /// Devuelve `None` si no hay muestras recientes (o menos de 4 fotogramas).
    pub fn stats(&mut self, now_ms: u64) -> Option<FpsStats> {
        self.prune(now_ms);
        let n = self.samples.len();
        if n < 4 {
            return None;
        }
        let sum: f64 = self.samples.iter().map(|&(_, ms)| ms as f64).sum();
        let avg_ms = (sum / n as f64) as f32;
        if avg_ms <= 0.0 || !avg_ms.is_finite() {
            return None;
        }
        let fps = (1000.0 / avg_ms).clamp(0.0, 2000.0);

        let low_1pct_fps = if n >= 20 {
            let mut sorted: Vec<f32> = self.samples.iter().map(|&(_, ms)| ms).collect();
            sorted.sort_by(|a, b| a.total_cmp(b));
            // Percentil 99 de frametime (los 1% fotogramas mas lentos).
            let idx = ((n as f64 * 0.99).ceil() as usize).saturating_sub(1).min(n - 1);
            let p99_ms = sorted[idx];
            (p99_ms > 0.0 && p99_ms.is_finite()).then_some((1000.0 / p99_ms).clamp(0.0, 2000.0))
        } else {
            None
        };

        Some(FpsStats {
            fps,
            frametime_ms: avg_ms,
            low_1pct_fps,
            sample_count: n,
        })
    }
}

/* ------------------------------------------------------------------ */
/* Parser CSV de PresentMon CLI (`--output_stdout`, v1.x y v2.x)       */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, PartialEq)]
pub struct PresentMonFrame {
    pub application: String,
    pub pid: u32,
    pub frametime_ms: f32,
    pub sync_interval: Option<u32>,
    pub allows_tearing: Option<bool>,
}

/// Parser incremental para la salida CSV de `PresentMon --output_stdout`.
/// Localiza columnas por cabecera para ser compatible con PresentMon 1.x y 2.x.
#[derive(Debug, Default, Clone)]
pub struct PresentMonCsvParser {
    col_app: Option<usize>,
    col_pid: Option<usize>,
    col_display_change: Option<usize>,
    col_between_presents: Option<usize>,
    col_frame_time: Option<usize>,
    col_sync_interval: Option<usize>,
    col_allows_tearing: Option<usize>,
    header_parsed: bool,
}

impl PresentMonCsvParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_header(&self) -> bool {
        self.header_parsed
    }

    /// Alimenta una linea de stdout de PresentMon.
    /// La primera linea valida con cabeceras configura los indices y devuelve `None`.
    pub fn parse_line(&mut self, line: &str) -> Option<PresentMonFrame> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        if !self.header_parsed {
            if trimmed.starts_with("Application,") || trimmed.contains(",ProcessID,") || trimmed.contains(",MsBetweenPresents") || trimmed.contains(",FrameTime") {
                self.parse_header(trimmed);
            }
            return None;
        }
        // Si PresentMon reinicia y reimprime cabecera, la reabsorbe sin fallar.
        if trimmed.starts_with("Application,") {
            self.parse_header(trimmed);
            return None;
        }

        let cols: Vec<&str> = trimmed.split(',').collect();
        let app = self.col_app.and_then(|i| cols.get(i)).map(|s| s.trim().trim_matches('"').to_string()).unwrap_or_default();
        let pid = self.col_pid.and_then(|i| cols.get(i)).and_then(|s| s.trim().parse::<u32>().ok())?;

        // Prioridad: MsBetweenDisplayChange (fotogramas realmente mostrados) -> FrameTime -> MsBetweenPresents.
        let ft = self.parse_pos_f32(&cols, self.col_display_change)
            .or_else(|| self.parse_pos_f32(&cols, self.col_frame_time))
            .or_else(|| self.parse_pos_f32(&cols, self.col_between_presents))?;

        let sync_interval = self
            .col_sync_interval
            .and_then(|i| cols.get(i))
            .and_then(|s| s.trim().parse::<u32>().ok());
        let allows_tearing = self
            .col_allows_tearing
            .and_then(|i| cols.get(i))
            .and_then(|s| match s.trim() {
                "1" | "true" | "True" => Some(true),
                "0" | "false" | "False" => Some(false),
                _ => None,
            });

        Some(PresentMonFrame {
            application: app,
            pid,
            frametime_ms: ft,
            sync_interval,
            allows_tearing,
        })
    }

    fn parse_header(&mut self, header: &str) {
        self.col_app = None;
        self.col_pid = None;
        self.col_display_change = None;
        self.col_between_presents = None;
        self.col_frame_time = None;
        self.col_sync_interval = None;
        self.col_allows_tearing = None;

        for (i, raw) in header.split(',').enumerate() {
            let col = raw.trim().trim_matches('"');
            if col.eq_ignore_ascii_case("Application") {
                self.col_app = Some(i);
            } else if col.eq_ignore_ascii_case("ProcessID") {
                self.col_pid = Some(i);
            } else if col.eq_ignore_ascii_case("MsBetweenDisplayChange") {
                self.col_display_change = Some(i);
            } else if col.eq_ignore_ascii_case("MsBetweenPresents") {
                self.col_between_presents = Some(i);
            } else if col.eq_ignore_ascii_case("FrameTime") || col.eq_ignore_ascii_case("MsBetweenAppStart") {
                if self.col_frame_time.is_none() {
                    self.col_frame_time = Some(i);
                }
            } else if col.eq_ignore_ascii_case("SyncInterval") {
                self.col_sync_interval = Some(i);
            } else if col.eq_ignore_ascii_case("AllowsTearing") {
                self.col_allows_tearing = Some(i);
            }
        }
        self.header_parsed = self.col_pid.is_some()
            && (self.col_display_change.is_some() || self.col_between_presents.is_some() || self.col_frame_time.is_some());
    }

    fn parse_pos_f32(&self, cols: &[&str], idx: Option<usize>) -> Option<f32> {
        let s = cols.get(idx?)?.trim();
        if s.is_empty() || s.eq_ignore_ascii_case("NA") || s.eq_ignore_ascii_case("nan") {
            return None;
        }
        let v = s.parse::<f32>().ok()?;
        (v.is_finite() && (MIN_FRAMETIME_MS..=MAX_FRAMETIME_MS).contains(&v)).then_some(v)
    }
}

/* ------------------------------------------------------------------ */
/* Parser incremental de `OptiScaler.log`                              */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiLogState {
    pub log_found: bool,
    pub loaded: bool,
    pub upscaler_active: bool,
    pub fg_active: bool,
    pub hudfix_active: bool,
    pub hook_failed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub lines_seen: usize,
}

impl OptiLogState {
    /// Alimenta texto nuevo leido incrementalmente desde `OptiScaler.log`.
    pub fn feed_chunk(&mut self, text: &str) {
        self.log_found = true;
        for line in text.lines() {
            self.feed_line(line);
        }
    }

    pub fn feed_line(&mut self, line: &str) {
        let t = line.trim();
        if t.is_empty() {
            return;
        }
        self.log_found = true;
        self.lines_seen += 1;
        let low = t.to_ascii_lowercase();

        if low.contains("optiscaler")
            || low.contains("dll_process_attach")
            || low.contains("hooking dxgi")
            || low.contains("config loaded")
            || low.contains("loaded optiscaler")
        {
            self.loaded = true;
        }

        if low.contains("createfeature")
            || low.contains("evaluatefeature")
            || low.contains("dlss feature")
            || low.contains("fsr2")
            || low.contains("fsr3")
            || low.contains("xess")
            || low.contains("initfeature")
            || low.contains("upscaler initialized")
        {
            self.loaded = true;
            self.upscaler_active = true;
        }

        if low.contains("optifg")
            || low.contains("fsrfg")
            || low.contains("nukem")
            || low.contains("framegen")
            || low.contains("frame generation")
            || low.contains("fg swapchain")
            || low.contains("createfg")
            || low.contains("ffxframeinterpolation")
        {
            // Evitar marcar activo si la linea dice explicitamente que esta desactivado o fallo.
            let negated = low.contains("disabled")
                || low.contains("not enabled")
                || low.contains("failed")
                || low.contains("error");
            if !negated {
                self.loaded = true;
                self.fg_active = true;
            }
        }

        if low.contains("hudfix") && !low.contains("disabled") && !low.contains("false") && !low.contains("failed") {
            self.hudfix_active = true;
        }

        if low.contains("failed to hook")
            || low.contains("hook failed")
            || low.contains("failed to create fg")
            || low.contains("optifg init failed")
            || low.contains("could not initialize")
            || low.contains("unhandled exception")
            || low.contains("directx 12 device not")
            || (low.contains("[error]") && (low.contains("hook") || low.contains("fg") || low.contains("swapchain")))
        {
            self.hook_failed = true;
            self.last_error = Some(t.chars().take(180).collect());
        }
    }
}

/* ------------------------------------------------------------------ */
/* Monitor de salud Frame Generation (reglas F1-F7)                    */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
pub struct HealthContext {
    pub engine: FgEngine,
    /// Multiplicador esperado en modo Fixed (`Some(2.0)`, `Some(3.0)`), o `None` en Adaptive/OptiScaler.
    pub expected_multiplier: Option<f32>,
    /// FPS objetivo final (p. ej. `116` en 120 Hz VRR).
    pub target_output_fps: Option<u32>,
    /// Limite de FPS esperado: `FPS_base` para Lossless Scaling, `FPS_final` para OptiScaler.
    pub expected_cap_fps: Option<u32>,
    pub refresh_hz: u32,
    pub vrr: bool,
    pub vram_total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default)]
pub struct HealthSample {
    pub elapsed_ms: u64,
    pub game_foreground: bool,
    pub quickmenu_open: bool,
    pub paused: bool,
    pub game_fps: Option<f32>,
    pub ls_fps: Option<f32>,
    pub low_1pct_fps: Option<f32>,
    pub gpu_usage: Option<f32>,
    pub vram_used_bytes: Option<u64>,
    pub vram_budget_bytes: Option<u64>,
    pub ls_overlay_active: bool,
    pub ls_phase: Option<LsSessionPhase>,
    pub overlay_conflict_detected: bool,
    pub opti_log: Option<OptiLogState>,
    pub vsync_detected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FgLiveHealth {
    pub status: FgHealthStatus,
    pub issues: Vec<FgIssueCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

pub fn issue_message(code: FgIssueCode) -> &'static str {
    match code {
        FgIssueCode::F1LsNotActivated => "Lossless Scaling no se activó (revisa pantalla sin bordes o permisos UAC).",
        FgIssueCode::F2FgNotEngaged => "Lossless Scaling captura el juego pero no está generando fotogramas.",
        FgIssueCode::F3OverlayConflict => "Un overlay externo (Discord / NVIDIA) está interfiriendo con la captura.",
        FgIssueCode::F4GpuSaturated => "GPU saturada (≥ 97 %) sin margen para generar fotogramas con suavidad.",
        FgIssueCode::F5VramSpillover => "VRAM al límite (≥ 95 % del presupuesto); activa Performance Mode o baja texturas.",
        FgIssueCode::F6OptiInactiveOrHookFailed => "OptiScaler no inició o no tiene FG/upscaler activo dentro del juego.",
        FgIssueCode::F7VsyncOrCapBypassed => "Límite de FPS ignorado o V-Sync chocando con el techo de Hz del monitor.",
    }
}

pub fn issue_short_label(code: FgIssueCode) -> &'static str {
    match code {
        FgIssueCode::F1LsNotActivated => "LS sin activar",
        FgIssueCode::F2FgNotEngaged => "FG sin multiplicar",
        FgIssueCode::F3OverlayConflict => "Conflicto overlay",
        FgIssueCode::F4GpuSaturated => "GPU al 97%+",
        FgIssueCode::F5VramSpillover => "VRAM al límite",
        FgIssueCode::F6OptiInactiveOrHookFailed => "OptiScaler inactivo",
        FgIssueCode::F7VsyncOrCapBypassed => "Cap/V-Sync",
    }
}

/// Evalua reglas F1-F7 durante la sesion filtrando pausas, menu abierto, pantallas de carga y picos breves.
#[derive(Debug, Clone)]
pub struct FrameGenHealthMonitor {
    ctx: HealthContext,
    active_ticks: u32,
    // Contadores consecutivos por regla (para evitar falsos positivos por 1 sola muestra).
    streak_f1: u32,
    streak_f2: u32,
    streak_f3: u32,
    streak_f4: u32,
    streak_f5: u32,
    streak_f6: u32,
    streak_f7: u32,
    // Incidencias confirmadas durante la sesion.
    raised: HashSet<FgIssueCode>,
    // Acumuladores para resumen post-sesion.
    game_fps_sum: f64,
    game_fps_cnt: u32,
    out_fps_sum: f64,
    out_fps_cnt: u32,
    low_1pct_sum: f64,
    low_1pct_cnt: u32,
    peak_vram_bytes: u64,
}

impl FrameGenHealthMonitor {
    pub fn new(ctx: HealthContext) -> Self {
        Self {
            ctx,
            active_ticks: 0,
            streak_f1: 0,
            streak_f2: 0,
            streak_f3: 0,
            streak_f4: 0,
            streak_f5: 0,
            streak_f6: 0,
            streak_f7: 0,
            raised: HashSet::new(),
            game_fps_sum: 0.0,
            game_fps_cnt: 0,
            out_fps_sum: 0.0,
            out_fps_cnt: 0,
            low_1pct_sum: 0.0,
            low_1pct_cnt: 0,
            peak_vram_bytes: 0,
        }
    }

    pub fn context(&self) -> &HealthContext {
        &self.ctx
    }

    /// Procesa una muestra periodica (~1-2 s) y devuelve el estado de salud en vivo.
    pub fn tick(&mut self, s: &HealthSample) -> FgLiveHealth {
        if self.ctx.engine == FgEngine::Off {
            return FgLiveHealth {
                status: FgHealthStatus::Healthy,
                issues: Vec::new(),
                summary: None,
            };
        }

        // Filtro anti falsos positivos: nunca evaluar mientras el juego esta pausado, con el menu abierto o sin foco.
        if s.paused || s.quickmenu_open || !s.game_foreground {
            return self.live_status();
        }

        self.active_ticks += 1;

        if let Some(vram) = s.vram_used_bytes {
            self.peak_vram_bytes = self.peak_vram_bytes.max(vram);
        }

        // Acumular promedios solo con fotogramas de juego reales (>= 10 FPS para excluir pantallas de carga congeladas).
        if let Some(gfps) = s.game_fps.filter(|&v| v >= 10.0) {
            self.game_fps_sum += gfps as f64;
            self.game_fps_cnt += 1;
            let out_fps = match self.ctx.engine {
                FgEngine::LosslessScaling if s.ls_overlay_active => s.ls_fps.filter(|&v| v >= 10.0).unwrap_or(gfps),
                _ => gfps,
            };
            self.out_fps_sum += out_fps as f64;
            self.out_fps_cnt += 1;
        }
        if let Some(low) = s.low_1pct_fps.filter(|&v| v >= 5.0) {
            self.low_1pct_sum += low as f64;
            self.low_1pct_cnt += 1;
        }

        let in_gameplay = s.game_fps.map(|f| f >= 12.0).unwrap_or(true) && s.gpu_usage.map(|g| g >= 15.0).unwrap_or(true);

        // ---- F1: Lossless Scaling esperado pero sin activar (FSE, UIPI o fallo tras estabilizacion) ----
        if self.ctx.engine == FgEngine::LosslessScaling {
            let phase_blocked = matches!(
                s.ls_phase,
                Some(LsSessionPhase::BlockedFse | LsSessionPhase::BlockedUipi | LsSessionPhase::Failed)
            );
            let f1_cond = !s.ls_overlay_active && (phase_blocked || s.elapsed_ms >= 15_000);
            bump_streak(&mut self.streak_f1, f1_cond, 3, FgIssueCode::F1LsNotActivated, &mut self.raised);
            if s.ls_overlay_active {
                self.raised.remove(&FgIssueCode::F1LsNotActivated);
            }
        }

        // ---- F2: Lossless Scaling captura pero no genera fotogramas (FPS_LS / FPS_juego < 1.15) ----
        if self.ctx.engine == FgEngine::LosslessScaling && s.elapsed_ms >= 10_000 && s.ls_overlay_active && in_gameplay {
            let f2_cond = match (s.game_fps, s.ls_fps) {
                (Some(g), Some(ls)) if g >= 15.0 && ls >= 10.0 => {
                    let ratio = ls / g;
                    let below_target = self.ctx.target_output_fps.map(|t| ls < (t as f32 - 4.0)).unwrap_or(true);
                    let expects_mult = self.ctx.expected_multiplier.map(|m| m > 1.1).unwrap_or(below_target);
                    expects_mult && ratio < 1.15
                }
                _ => false,
            };
            bump_streak(&mut self.streak_f2, f2_cond, 3, FgIssueCode::F2FgNotEngaged, &mut self.raised);
            if let (Some(g), Some(ls)) = (s.game_fps, s.ls_fps) {
                if g >= 15.0 && ls / g >= 1.25 {
                    self.raised.remove(&FgIssueCode::F2FgNotEngaged);
                }
            }
        }

        // ---- F3: Conflicto con overlay externo (Discord / NVIDIA Overlay) ----
        if self.ctx.engine == FgEngine::LosslessScaling && s.elapsed_ms >= 10_000 {
            let ls_unhealthy = !s.ls_overlay_active
                || matches!((s.game_fps, s.ls_fps), (Some(g), Some(ls)) if g >= 15.0 && ls / g < 1.15);
            let f3_cond = s.overlay_conflict_detected && ls_unhealthy;
            bump_streak(&mut self.streak_f3, f3_cond, 3, FgIssueCode::F3OverlayConflict, &mut self.raised);
        }

        // ---- F4: GPU saturada (>= 97 %) sin headroom mientras el juego rinde ----
        if s.elapsed_ms >= 10_000 && in_gameplay {
            let out_fps = match self.ctx.engine {
                FgEngine::LosslessScaling if s.ls_overlay_active => s.ls_fps.or(s.game_fps),
                _ => s.game_fps,
            };
            let below_target = match (out_fps, self.ctx.target_output_fps) {
                (Some(out), Some(tgt)) => out < (tgt as f32 * 0.95),
                _ => true,
            };
            let f4_cond = s.gpu_usage.is_some_and(|u| u >= 97.0) && below_target;
            bump_streak(&mut self.streak_f4, f4_cond, 4, FgIssueCode::F4GpuSaturated, &mut self.raised);
        }

        // ---- F5: Desbordamiento de VRAM (>= 95 % del presupuesto DXGI o VRAM total) ----
        let budget = s.vram_budget_bytes.filter(|&b| b > 0).or(self.ctx.vram_total_bytes.filter(|&b| b > 0));
        if let (Some(used), Some(b)) = (s.vram_used_bytes, budget) {
            let ratio = used as f64 / b as f64;
            bump_streak(&mut self.streak_f5, ratio >= 0.95, 3, FgIssueCode::F5VramSpillover, &mut self.raised);
        }

        // ---- F6: OptiScaler inactivo o fallo de hook en OptiScaler.log ----
        if self.ctx.engine == FgEngine::OptiScaler {
            let f6_cond = match &s.opti_log {
                Some(log) if log.hook_failed => true,
                Some(log) if s.elapsed_ms >= 20_000 => {
                    (log.loaded && !log.upscaler_active && !log.fg_active)
                        || (!log.loaded && s.elapsed_ms >= 25_000)
                }
                None if s.elapsed_ms >= 25_000 => true,
                _ => false,
            };
            let needed = if s.opti_log.as_ref().is_some_and(|l| l.hook_failed) { 1 } else { 3 };
            bump_streak(&mut self.streak_f6, f6_cond, needed, FgIssueCode::F6OptiInactiveOrHookFailed, &mut self.raised);
            if s.opti_log.as_ref().is_some_and(|l| !l.hook_failed && l.fg_active) {
                self.raised.remove(&FgIssueCode::F6OptiInactiveOrHookFailed);
            }
        }

        // ---- F7: Limite de FPS ignorado o V-Sync chocando con techo de Hz ----
        if s.elapsed_ms >= 10_000 && in_gameplay {
            let hz = self.ctx.refresh_hz.max(30) as f32;
            let cap_bypassed = match (self.ctx.expected_cap_fps, s.game_fps) {
                (Some(cap), Some(gfps)) if cap >= 20 => gfps > (cap as f32 + 5.0),
                _ => false,
            };
            let output_fps = match self.ctx.engine {
                FgEngine::LosslessScaling if s.ls_overlay_active => s.ls_fps.or(s.game_fps),
                _ => s.game_fps,
            };
            let hitting_vrr_ceiling = self.ctx.vrr
                && s.vsync_detected
                && output_fps.is_some_and(|o| o >= hz - 1.5);
            let f7_cond = cap_bypassed || hitting_vrr_ceiling;
            bump_streak(&mut self.streak_f7, f7_cond, 3, FgIssueCode::F7VsyncOrCapBypassed, &mut self.raised);
        }

        self.live_status()
    }

    pub fn live_status(&self) -> FgLiveHealth {
        let issues = ordered_issues(&self.raised);
        let status = classify_status(&issues);
        let summary = issues.first().map(|&c| issue_message(c).to_string());
        FgLiveHealth { status, issues, summary }
    }

    /// Genera el resumen post-sesion para guardar en `fg_session_health`.
    /// Devuelve `None` si la sesion no tuvo FG activo o no llego a registrar muestras activas.
    pub fn finalize(&self, recorded_ms: i64) -> Option<FgSessionHealth> {
        if self.ctx.engine == FgEngine::Off || self.active_ticks == 0 {
            return None;
        }
        let issues = ordered_issues(&self.raised);
        let status = classify_status(&issues);
        let avg_game_fps = (self.game_fps_cnt > 0).then(|| (self.game_fps_sum / self.game_fps_cnt as f64) as f32);
        let avg_output_fps = (self.out_fps_cnt > 0).then(|| (self.out_fps_sum / self.out_fps_cnt as f64) as f32);
        let low_1pct_fps = (self.low_1pct_cnt > 0).then(|| (self.low_1pct_sum / self.low_1pct_cnt as f64) as f32);
        let peak_vram_mb = (self.peak_vram_bytes > 0).then_some(self.peak_vram_bytes / (1024 * 1024));

        let summary = if let Some(&first) = issues.first() {
            Some(issue_message(first).to_string())
        } else if let (Some(g), Some(o)) = (avg_game_fps, avg_output_fps) {
            if o >= g * 1.15 {
                Some(format!("Sesión estable: {:.0} → {:.0} FPS.", g, o))
            } else {
                Some(format!("Sesión estable: {:.0} FPS de media.", o))
            }
        } else {
            Some("Sesión de Frame Generation sin incidencias.".into())
        };

        Some(FgSessionHealth {
            status,
            engine_used: self.ctx.engine,
            issues,
            summary,
            avg_game_fps,
            avg_output_fps,
            low_1pct_fps,
            peak_vram_mb,
            recorded_ms,
        })
    }
}

fn bump_streak(streak: &mut u32, cond: bool, threshold: u32, code: FgIssueCode, raised: &mut HashSet<FgIssueCode>) {
    if cond {
        *streak = streak.saturating_add(1);
        if *streak >= threshold {
            raised.insert(code);
        }
    } else {
        *streak = 0;
    }
}

fn ordered_issues(set: &HashSet<FgIssueCode>) -> Vec<FgIssueCode> {
    const ORDER: [FgIssueCode; 7] = [
        FgIssueCode::F1LsNotActivated,
        FgIssueCode::F6OptiInactiveOrHookFailed,
        FgIssueCode::F2FgNotEngaged,
        FgIssueCode::F3OverlayConflict,
        FgIssueCode::F5VramSpillover,
        FgIssueCode::F4GpuSaturated,
        FgIssueCode::F7VsyncOrCapBypassed,
    ];
    ORDER.iter().copied().filter(|c| set.contains(c)).collect()
}

fn classify_status(issues: &[FgIssueCode]) -> FgHealthStatus {
    if issues.is_empty() {
        return FgHealthStatus::Healthy;
    }
    let fatal = issues.iter().any(|c| {
        matches!(
            c,
            FgIssueCode::F1LsNotActivated
                | FgIssueCode::F2FgNotEngaged
                | FgIssueCode::F6OptiInactiveOrHookFailed
        )
    });
    if fatal {
        FgHealthStatus::Failed
    } else {
        FgHealthStatus::Warning
    }
}

/* ------------------------------------------------------------------ */
/* Geometria pura del HUD nativo fijado en esquina                     */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Calcula el rectangulo fisico (px) del HUD nativo dentro de un monitor `(mon_x, mon_y, mon_w, mon_h)`
/// para la esquina, densidad y escala DPI elegidas. `top_right_offset_px` permite bajarlo si el
/// indicador REC esta visible en la esquina superior derecha.
pub fn compute_hud_rect(
    mon_x: i32,
    mon_y: i32,
    mon_w: u32,
    mon_h: u32,
    corner: HudCorner,
    density: HudDensity,
    dpi_scale: f32,
    top_right_offset_px: i32,
) -> HudRect {
    let scale = dpi_scale.clamp(1.0, 3.0);
    let (lw, lh) = match density {
        HudDensity::Compact => (232.0, 38.0),
        HudDensity::Full => (264.0, 126.0),
    };
    let w = (lw * scale).round() as i32;
    let h = (lh * scale).round() as i32;
    let margin = (16.0 * scale).round() as i32;
    let mw = mon_w as i32;
    let mh = mon_h as i32;

    let x = match corner {
        HudCorner::TopLeft | HudCorner::BottomLeft => mon_x + margin,
        HudCorner::TopRight | HudCorner::BottomRight => mon_x + (mw - w - margin).max(margin),
    };
    let y = match corner {
        HudCorner::TopLeft => mon_y + margin,
        HudCorner::TopRight => mon_y + margin + top_right_offset_px.max(0),
        HudCorner::BottomLeft | HudCorner::BottomRight => mon_y + (mh - h - margin).max(margin),
    };
    HudRect { x, y, w, h }
}

/* ------------------------------------------------------------------ */
/* Pruebas unitarias                                                   */
/* ------------------------------------------------------------------ */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fps_window_computes_avg_and_1pct_low() {
        let mut win = FpsWindow::default();
        // 98 fotogramas a 16.666 ms (60 FPS) + 2 tirones de 50 ms (20 FPS) -> p99 debe reflejar 50 ms (20 FPS).
        let mut t = 1_000u64;
        for i in 0..100 {
            let ft = if i == 40 || i == 90 { 50.0 } else { 16.6667 };
            win.push(t, ft);
            t += 16;
        }
        let st = win.stats(t).expect("debe haber stats");
        assert_eq!(st.sample_count, 100);
        assert!((st.fps - 57.7).abs() < 1.0, "fps={}", st.fps);
        let low = st.low_1pct_fps.expect("debe calcular 1% bajos");
        assert!((low - 20.0).abs() < 0.5, "low_1pct={low}");

        // Descarta muestras fuera de ventana.
        assert!(win.stats(t + 10_000).is_none());
    }

    #[test]
    fn presentmon_csv_parser_handles_v2_and_na() {
        let mut p = PresentMonCsvParser::new();
        assert!(p
            .parse_line("Application,ProcessID,SwapChainAddress,PresentRuntime,SyncInterval,PresentFlags,AllowsTearing,PresentMode,CPUStartTime,FrameTime,MsBetweenPresents,MsBetweenDisplayChange")
            .is_none());
        assert!(p.has_header());

        // Con MsBetweenDisplayChange valido, lo prefiere sobre MsBetweenPresents.
        let f1 = p
            .parse_line("game.exe,1234,0x1,DXGI,0,0,1,Hardware: Independent Flip,1.0,16.5,16.6,16.4")
            .expect("fila 1 valida");
        assert_eq!(f1.application, "game.exe");
        assert_eq!(f1.pid, 1234);
        assert!((f1.frametime_ms - 16.4).abs() < 0.01);
        assert_eq!(f1.sync_interval, Some(0));
        assert_eq!(f1.allows_tearing, Some(true));

        // Con MsBetweenDisplayChange = NA, cae a FrameTime / MsBetweenPresents.
        let f2 = p
            .parse_line("LosslessScaling.exe,5678,0x2,DXGI,1,0,0,Composed: Flip,1.1,8.3,8.4,NA")
            .expect("fila 2 valida");
        assert_eq!(f2.application, "LosslessScaling.exe");
        assert_eq!(f2.pid, 5678);
        assert!((f2.frametime_ms - 8.3).abs() < 0.01);
        assert_eq!(f2.sync_interval, Some(1));
        assert_eq!(f2.allows_tearing, Some(false));
    }

    #[test]
    fn opti_log_parser_detects_active_and_failure() {
        let mut st = OptiLogState::default();
        st.feed_chunk("[INFO] OptiScaler v0.7.9 initialized\n[INFO] DLSS CreateFeature succeeded\n");
        assert!(st.loaded);
        assert!(st.upscaler_active);
        assert!(!st.fg_active);
        assert!(!st.hook_failed);

        st.feed_chunk("[INFO] OptiFG frame generation enabled\n[INFO] HUDfix active\n");
        assert!(st.fg_active);
        assert!(st.hudfix_active);

        let mut fail = OptiLogState::default();
        fail.feed_chunk("[INFO] OptiScaler loaded\n[ERROR] OptiFG init failed: DirectX 12 device not found\n");
        assert!(fail.hook_failed);
        assert!(!fail.fg_active);
        assert!(fail.last_error.is_some());
    }

    fn base_ls_ctx() -> HealthContext {
        HealthContext {
            engine: FgEngine::LosslessScaling,
            expected_multiplier: Some(2.0),
            target_output_fps: Some(116),
            expected_cap_fps: Some(58),
            refresh_hz: 120,
            vrr: true,
            vram_total_bytes: Some(8 * 1024 * 1024 * 1024),
        }
    }

    #[test]
    fn health_monitor_filters_false_positives_when_paused_or_warmup() {
        let mut mon = FrameGenHealthMonitor::new(base_ls_ctx());
        // Durante warmup (< 10s) o menu abierto o pausa no debe disparar nada.
        for i in 0..5 {
            let live = mon.tick(&HealthSample {
                elapsed_ms: 2_000 + i * 1_000,
                game_foreground: true,
                quickmenu_open: false,
                paused: false,
                game_fps: Some(58.0),
                ls_fps: Some(58.0),
                gpu_usage: Some(99.0),
                ls_overlay_active: false,
                ..Default::default()
            });
            assert_eq!(live.status, FgHealthStatus::Healthy);
        }
        // Con menu abierto tras 20s tampoco debe disparar F1/F2/F4.
        for i in 0..5 {
            let live = mon.tick(&HealthSample {
                elapsed_ms: 20_000 + i * 2_000,
                game_foreground: true,
                quickmenu_open: true,
                paused: true,
                game_fps: Some(58.0),
                ls_fps: Some(58.0),
                gpu_usage: Some(99.0),
                ls_overlay_active: false,
                ..Default::default()
            });
            assert_eq!(live.status, FgHealthStatus::Healthy);
        }
    }

    #[test]
    fn health_monitor_rules_f1_to_f5_and_f7_for_lossless() {
        // F1 + F3: LS no activado con overlay conflictivo.
        let mut m1 = FrameGenHealthMonitor::new(base_ls_ctx());
        for i in 0..3 {
            m1.tick(&HealthSample {
                elapsed_ms: 16_000 + i * 2_000,
                game_foreground: true,
                game_fps: Some(58.0),
                gpu_usage: Some(70.0),
                ls_overlay_active: false,
                ls_phase: Some(LsSessionPhase::BlockedFse),
                overlay_conflict_detected: true,
                ..Default::default()
            });
        }
        let live1 = m1.live_status();
        assert_eq!(live1.status, FgHealthStatus::Failed);
        assert!(live1.issues.contains(&FgIssueCode::F1LsNotActivated));
        assert!(live1.issues.contains(&FgIssueCode::F3OverlayConflict));

        // F2 + F4 + F5 + F7: LS activo pero ratio < 1.15, GPU 99%, VRAM 97%, FPS juego > cap+5.
        let mut m2 = FrameGenHealthMonitor::new(base_ls_ctx());
        for i in 0..4 {
            m2.tick(&HealthSample {
                elapsed_ms: 15_000 + i * 2_000,
                game_foreground: true,
                game_fps: Some(70.0),
                ls_fps: Some(72.0), // ratio 1.03 < 1.15
                low_1pct_fps: Some(52.0),
                gpu_usage: Some(98.5),
                vram_used_bytes: Some(7_800 * 1024 * 1024),
                vram_budget_bytes: Some(8_000 * 1024 * 1024),
                ls_overlay_active: true,
                ls_phase: Some(LsSessionPhase::Active),
                ..Default::default()
            });
        }
        let live2 = m2.live_status();
        assert_eq!(live2.status, FgHealthStatus::Failed);
        assert!(live2.issues.contains(&FgIssueCode::F2FgNotEngaged));
        assert!(live2.issues.contains(&FgIssueCode::F4GpuSaturated));
        assert!(live2.issues.contains(&FgIssueCode::F5VramSpillover));
        assert!(live2.issues.contains(&FgIssueCode::F7VsyncOrCapBypassed));

        let final_h = m2.finalize(1_700_000_000_000).expect("resumen post-sesion");
        assert_eq!(final_h.engine_used, FgEngine::LosslessScaling);
        assert_eq!(final_h.peak_vram_mb, Some(7_800));
        assert!(final_h.avg_game_fps.unwrap() > 65.0);
    }

    #[test]
    fn health_monitor_rule_f6_for_optiscaler() {
        let ctx = HealthContext {
            engine: FgEngine::OptiScaler,
            expected_multiplier: None,
            target_output_fps: Some(116),
            expected_cap_fps: Some(116),
            refresh_hz: 120,
            vrr: true,
            vram_total_bytes: Some(12 * 1024 * 1024 * 1024),
        };
        let mut mon = FrameGenHealthMonitor::new(ctx);
        let mut log = OptiLogState::default();
        log.feed_chunk("[INFO] OptiScaler loaded\n"); // sin upscaler ni FG tras 22s
        for i in 0..3 {
            mon.tick(&HealthSample {
                elapsed_ms: 21_000 + i * 2_000,
                game_foreground: true,
                game_fps: Some(60.0),
                gpu_usage: Some(75.0),
                opti_log: Some(log.clone()),
                ..Default::default()
            });
        }
        assert!(mon.live_status().issues.contains(&FgIssueCode::F6OptiInactiveOrHookFailed));

        // Cuando OptiFG arranca despues, limpia F6.
        log.feed_chunk("[INFO] OptiFG frame generation enabled\n");
        let live = mon.tick(&HealthSample {
            elapsed_ms: 30_000,
            game_foreground: true,
            game_fps: Some(112.0),
            gpu_usage: Some(80.0),
            opti_log: Some(log),
            ..Default::default()
        });
        assert!(!live.issues.contains(&FgIssueCode::F6OptiInactiveOrHookFailed));
        assert_eq!(live.status, FgHealthStatus::Healthy);
    }

    #[test]
    fn hud_rect_places_all_four_corners_with_dpi() {
        let tl = compute_hud_rect(0, 0, 1920, 1080, HudCorner::TopLeft, HudDensity::Compact, 1.0, 0);
        assert_eq!(tl, HudRect { x: 16, y: 16, w: 232, h: 38 });

        let tr = compute_hud_rect(0, 0, 1920, 1080, HudCorner::TopRight, HudDensity::Compact, 1.0, 62);
        assert_eq!(tr, HudRect { x: 1920 - 232 - 16, y: 16 + 62, w: 232, h: 38 });

        let br = compute_hud_rect(1920, 0, 3840, 2160, HudCorner::BottomRight, HudDensity::Full, 1.5, 0);
        assert_eq!(br.w, 396);
        assert_eq!(br.h, 189);
        assert_eq!(br.x, 1920 + 3840 - 396 - 24);
        assert_eq!(br.y, 2160 - 189 - 24);
    }
}
