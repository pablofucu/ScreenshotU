//! Orquestador de Pre-Flight (`PreFlightOrchestrator`), capa desacoplada de limitacion de FPS
//! (`FpsLimiterAdapter`: NVAPI DRS para NVIDIA + respaldo de guia calculada listo para AMD ADLX) y
//! comprobador de salud del entorno (`EnvironmentHealthChecker`: overlays conflictivos, HAGS, HDR, VRR, UIPI).

use crate::lossless::{self, LosslessStatus};
use crate::nvapi::{self, SanitizeOutcome};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
#[cfg(not(windows))]
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use visor_core::framegen::lossless::LsHotkey;
use visor_core::framegen::router::LosslessPlan;
use visor_core::framegen::{GpuVendor, HardwareSummary};

/* ------------------------------------------------------------------ */
/* FpsLimiterAdapter: capa desacoplada (NVAPI DRS / futuro ADLX / guia) */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FpsCapResult {
    NotNeeded,
    AppliedByDriver {
        backend: String,
        fps: u32,
        exe_name: String,
        message: String,
    },
    FallbackGuide {
        fps: u32,
        hint: String,
        reason: String,
    },
}

pub trait FpsLimiterAdapter: Send + Sync {
    fn name(&self) -> &'static str;
    fn is_available(&self) -> bool;
    fn sanitize_lossless(&self) -> Result<SanitizeOutcome, String>;
    fn apply_game_cap(&self, exe_name: &str, fps: u32, state_dir: &Path) -> Result<String, String>;
    fn restore_game_cap(&self, state_dir: &Path) -> Result<bool, String>;
}

pub struct NvapiDrsLimiter;

impl FpsLimiterAdapter for NvapiDrsLimiter {
    fn name(&self) -> &'static str {
        "NVAPI DRS"
    }

    fn is_available(&self) -> bool {
        nvapi::is_available()
    }

    fn sanitize_lossless(&self) -> Result<SanitizeOutcome, String> {
        nvapi::sanitize_lossless_profile()
    }

    fn apply_game_cap(&self, exe_name: &str, fps: u32, state_dir: &Path) -> Result<String, String> {
        nvapi::apply_game_fps_cap(exe_name, fps, state_dir).map(|r| r.message)
    }

    fn restore_game_cap(&self, state_dir: &Path) -> Result<bool, String> {
        nvapi::restore_game_fps_cap(state_dir)
    }
}

pub struct GuideOnlyLimiter;

impl FpsLimiterAdapter for GuideOnlyLimiter {
    fn name(&self) -> &'static str {
        "Guia calculada"
    }

    fn is_available(&self) -> bool {
        false
    }

    fn sanitize_lossless(&self) -> Result<SanitizeOutcome, String> {
        Ok(SanitizeOutcome {
            checked: false,
            modified: false,
            prev_frl: None,
            prev_bg_frl: None,
            message: "Sin driver NVIDIA: no aplica saneado de perfil NVAPI.".into(),
        })
    }

    fn apply_game_cap(&self, _exe_name: &str, _fps: u32, _state_dir: &Path) -> Result<String, String> {
        Err("Sin limitador nativo por driver en esta GPU; usar limite in-game.".into())
    }

    fn restore_game_cap(&self, _state_dir: &Path) -> Result<bool, String> {
        Ok(false)
    }
}

pub fn select_limiter(hw: &HardwareSummary) -> Box<dyn FpsLimiterAdapter> {
    let is_nvidia = hw
        .primary_gpu
        .as_ref()
        .is_some_and(|g| g.vendor == GpuVendor::Nvidia)
        || hw.gpus.iter().any(|g| g.vendor == GpuVendor::Nvidia);
    if is_nvidia && nvapi::is_available() {
        Box::new(NvapiDrsLimiter)
    } else {
        Box::new(GuideOnlyLimiter)
    }
}

/* ------------------------------------------------------------------ */
/* EnvironmentHealthChecker: overlays conflictivos y estado del equipo */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConflictSeverity {
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverlayConflict {
    pub id: String,
    pub name: String,
    pub process: String,
    pub severity: ConflictSeverity,
    pub advice: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreFlightReport {
    pub lossless: LosslessStatus,
    pub nvapi_available: bool,
    pub limiter_backend: String,
    pub pending_nvapi_restore: bool,
    pub overlay_conflicts: Vec<OverlayConflict>,
    pub warnings: Vec<String>,
}

/// Detecta overlays de terceros activos en el sistema que pueden secuestrar la captura de Lossless Scaling.
pub fn detect_overlay_conflicts() -> Vec<OverlayConflict> {
    #[cfg(windows)]
    let names: Vec<String> = crate::procs::snapshot_processes()
        .into_iter()
        .map(|p| p.name)
        .collect();
    #[cfg(not(windows))]
    let names: Vec<String> = {
        let mut sys = System::new();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
        sys.processes()
            .values()
            .map(|p| p.name().to_string_lossy().to_string())
            .collect()
    };

    let mut seen_ids: HashSet<&'static str> = HashSet::new();
    let mut out = Vec::new();

    for pname in names {
        let lower = pname.to_ascii_lowercase();

        let hit: Option<(&'static str, &'static str, ConflictSeverity, &'static str)> = match lower.as_str() {
            "discord.exe" | "discordptb.exe" | "discordcanary.exe" => Some((
                "discord",
                "Discord Overlay",
                ConflictSeverity::Warning,
                "El overlay de Discord puede secuestrar la captura de Lossless Scaling. Desactiva 'Overlay en el juego' en Discord si notas imagen congelada o sin Frame Gen.",
            )),
            "nvidia overlay.exe" | "nvidia share.exe" => Some((
                "nvidia_overlay",
                "NVIDIA Overlay",
                ConflictSeverity::Warning,
                "NVIDIA Overlay puede interferir con la captura DXGI/WGC de Lossless Scaling y provocar tirones o pantalla negra.",
            )),
            "rtss.exe" | "rtsshooksloader64.exe" => Some((
                "rtss",
                "RivaTuner (RTSS)",
                ConflictSeverity::Info,
                "RTSS esta abierto: evita activar un segundo limitador de FPS simultaneo al de NVAPI DRS.",
            )),
            "overwolf.exe" | "overwolfbrowser.exe" => Some((
                "overwolf",
                "Overwolf",
                ConflictSeverity::Warning,
                "Overwolf puede interferir con la captura de ventana de Lossless Scaling.",
            )),
            "gamebar.exe" => Some((
                "gamebar",
                "Xbox Game Bar",
                ConflictSeverity::Info,
                "Xbox Game Bar esta activo; las notificaciones sobre el juego pueden interrumpir temporalmente el escalado.",
            )),
            _ => None,
        };

        if let Some((id, name, severity, advice)) = hit {
            if seen_ids.insert(id) {
                out.push(OverlayConflict {
                    id: id.into(),
                    name: name.into(),
                    process: pname,
                    severity,
                    advice: advice.into(),
                });
            }
        }
    }

    out
}

/// Ejecuta el diagnostico completo de pre-vuelo (sin mutar ningun fichero ni perfil de driver).
pub fn diagnose(configured_ls_exe: &str, config_dir: &Path, hw: &HardwareSummary) -> PreFlightReport {
    let ls = lossless::inspect_status(configured_ls_exe, config_dir);
    let limiter = select_limiter(hw);
    let nvapi_available = nvapi::is_available();
    let sdir = lossless::state_dir(config_dir);
    let pending_nvapi_restore = nvapi::has_pending_restore(&sdir);
    let overlay_conflicts = detect_overlay_conflicts();

    let mut warnings = Vec::new();
    if !ls.installed {
        warnings.push("No se encontro LosslessScaling.exe (ni en Steam AppID 993090 ni en la ruta manual).".into());
    }
    if ls.installed && !ls.settings_exists {
        warnings.push("No existe Settings.xml de Lossless Scaling: abre Lossless Scaling una vez para generarlo.".into());
    }
    if ls.uipi_blocked {
        warnings.push(
            "Lossless Scaling esta configurado como administrador y el visor no esta elevado (UIPI bloqueara el atajo automatico)."
                .into(),
        );
    }
    if ls.corrupted_backup.as_ref().is_some_and(|c| c.present) {
        warnings.push(
            "Se detecto CorruptedSettingsBackup.xml en la carpeta de Lossless Scaling; puedes restaurar el respaldo desde Ajustes."
                .into(),
        );
    }
    for c in &overlay_conflicts {
        if c.severity == ConflictSeverity::Warning {
            warnings.push(format!("{}: {}", c.name, c.advice));
        }
    }

    PreFlightReport {
        lossless: ls,
        nvapi_available,
        limiter_backend: limiter.name().to_string(),
        pending_nvapi_restore,
        overlay_conflicts,
        warnings,
    }
}

/* ------------------------------------------------------------------ */
/* PreFlightOrchestrator: preparar sesion, restaurar y crash recovery  */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
pub struct PreparedLosslessSession {
    pub game_id: String,
    pub ls_exe: PathBuf,
    pub was_running_before: bool,
    pub hotkey: LsHotkey,
    pub uipi_blocked: bool,
    pub delay_secs: u32,
    pub force_borderless: bool,
    pub cap_result: FpsCapResult,
    pub warnings: Vec<String>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Prepara todo el entorno de Lossless Scaling ANTES de lanzar el ejecutable del juego:
/// 1. Localiza `LosslessScaling.exe` y `Settings.xml`.
/// 2. Cierra limpiamente Lossless Scaling (`WM_CLOSE`) si estaba abierto para evitar sobreescrituras de XML.
/// 3. Aplica la transaccion en `Settings.xml` (backup + dirty flag + parcheo quirurgico atomico).
/// 4. Sanea el perfil NVIDIA de `LosslessScaling.exe` y aplica `fps_cap_base` via NVAPI DRS (o guia calculada).
/// 5. Arranca `LosslessScaling.exe -StartMinimized` para que cargue los ajustes parcheados.
pub fn prepare_lossless_session(
    config_dir: &Path,
    configured_ls_exe: &str,
    game_id: &str,
    game_exe_path: &Path,
    plan: &LosslessPlan,
    hw: &HardwareSummary,
) -> Result<PreparedLosslessSession, String> {
    let install = lossless::locate_system(configured_ls_exe)
        .ok_or_else(|| "No se encontro LosslessScaling.exe. Indica su ruta en Ajustes o instalalo desde Steam.".to_string())?;
    let mgr = lossless::xml_manager(config_dir)
        .ok_or_else(|| "No se pudo resolver LOCALAPPDATA para Settings.xml de Lossless Scaling.".to_string())?;
    if !mgr.settings_path().is_file() {
        return Err(format!(
            "No existe {}. Abre Lossless Scaling una vez a mano para inicializar su configuracion.",
            mgr.settings_path().display()
        ));
    }

    let mut warnings = plan.warnings.clone();
    for conflict in detect_overlay_conflicts() {
        if conflict.severity == ConflictSeverity::Warning {
            warnings.push(format!("{}: {}", conflict.name, conflict.advice));
        }
    }

    let was_running_before = !lossless::running_pids().is_empty();
    if was_running_before {
        if let Err(e) = lossless::close_gracefully(Duration::from_millis(3500)) {
            warnings.push(format!("Aviso cerrando Lossless Scaling antes de parchear: {e}"));
        }
    }

    let apply_outcome = mgr
        .apply_plan(game_id, plan, now_ms())
        .map_err(|e| format!("No se pudo preparar Settings.xml de Lossless Scaling: {e}"))?;
    if apply_outcome.recovered_previous_dirty {
        warnings.push("Se recupero automaticamente un respaldo previo de Settings.xml tras un cierre inesperado.".into());
    }
    if apply_outcome.corrupted_backup_before.present {
        warnings.push("Aviso: existe CorruptedSettingsBackup.xml en la carpeta de Lossless Scaling.".into());
    }

    let sdir = lossless::state_dir(config_dir);
    let limiter = select_limiter(hw);

    // Sanea el perfil NVIDIA de LosslessScaling.exe para que ningun cap global limite LSFG.
    if limiter.is_available() {
        if let Err(e) = limiter.sanitize_lossless() {
            warnings.push(format!("No se pudo sanear el perfil NVIDIA de Lossless Scaling: {e}"));
        }
    }

    // Limitador nativo de FPS base (NVAPI DRS) con fallback transparente a guia calculada.
    let cap_result = match plan.fps_cap_base {
        None => FpsCapResult::NotNeeded,
        Some(target_fps) => {
            let exe_name = game_exe_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default();
            if limiter.is_available() && !exe_name.is_empty() {
                match limiter.apply_game_cap(exe_name, target_fps, &sdir) {
                    Ok(msg) => FpsCapResult::AppliedByDriver {
                        backend: limiter.name().to_string(),
                        fps: target_fps,
                        exe_name: exe_name.to_string(),
                        message: msg,
                    },
                    Err(err) => {
                        let hint = plan.cap_hint.clone().unwrap_or_else(|| {
                            format!("Limita el juego a {target_fps} FPS para mantener margen de GPU.")
                        });
                        warnings.push(format!("NVAPI DRS no pudo fijar el limite ({err}). {hint}"));
                        FpsCapResult::FallbackGuide {
                            fps: target_fps,
                            hint,
                            reason: err,
                        }
                    }
                }
            } else {
                let hint = plan.cap_hint.clone().unwrap_or_else(|| {
                    format!("Limita el juego a {target_fps} FPS para mantener margen de GPU.")
                });
                FpsCapResult::FallbackGuide {
                    fps: target_fps,
                    hint,
                    reason: format!("Motor de limitacion activo: {}", limiter.name()),
                }
            }
        }
    };

    let prefer_task = apply_outcome.meta_before.start_as_admin;
    if let Err(e) = lossless::launch_minimized(&install.exe_path, prefer_task) {
        // Si falla el lanzamiento de LS, revertir inmediatamente XML y NVAPI para no dejar nada sucio.
        let _ = limiter.restore_game_cap(&sdir);
        let _ = mgr.restore();
        return Err(e);
    }

    let uipi_blocked = lossless::is_uipi_blocked(Some(&apply_outcome.meta_before));
    if uipi_blocked {
        warnings.push(
            "Lossless Scaling corre elevado (UIPI): el atajo automatico puede ser bloqueado por Windows.".into(),
        );
    }

    Ok(PreparedLosslessSession {
        game_id: game_id.to_string(),
        ls_exe: install.exe_path,
        was_running_before,
        hotkey: apply_outcome.meta_before.hotkey,
        uipi_blocked,
        delay_secs: plan.delay_secs,
        force_borderless: plan.force_borderless,
        cap_result,
        warnings,
    })
}

/// Restaura NVAPI DRS, cierra Lossless Scaling limpiamente y devuelve el `Settings.xml` original.
/// Si Lossless Scaling ya estaba abierto antes de la partida, lo vuelve a dejar minimizado con sus ajustes originales.
pub fn restore_lossless_session(config_dir: &Path, ls_exe: Option<&Path>, was_running_before: bool) {
    let sdir = lossless::state_dir(config_dir);
    if let Err(e) = NvapiDrsLimiter.restore_game_cap(&sdir) {
        eprintln!("fg/nvapi restore: {e}");
    }

    let _ = lossless::close_gracefully(Duration::from_millis(3500));

    if let Some(mgr) = lossless::xml_manager(config_dir) {
        match mgr.restore() {
            Ok(out) => {
                if out.corrupted_backup_detected {
                    eprintln!("fg/lossless: {}", out.message);
                }
            }
            Err(e) => eprintln!("fg/lossless restore Settings.xml: {e}"),
        }
    }

    if was_running_before {
        if let Some(exe) = ls_exe {
            let _ = lossless::launch_minimized(exe, false);
        }
    }
}

/// Recuperacion automatica al arrancar el visor: deshace cualquier cap NVAPI o transaccion `dirty` de
/// `Settings.xml` que quedara pendiente por un cierre brusco durante una partida anterior.
pub fn recover_on_startup(config_dir: &Path) {
    let sdir = lossless::state_dir(config_dir);
    if nvapi::has_pending_restore(&sdir) {
        match NvapiDrsLimiter.restore_game_cap(&sdir) {
            Ok(true) => eprintln!("fg/recovery: limite NVAPI DRS restaurado tras cierre previo."),
            Ok(false) => {}
            Err(e) => eprintln!("fg/recovery nvapi: {e}"),
        }
    }

    if let Some(mgr) = lossless::xml_manager(config_dir) {
        if mgr.is_dirty() {
            let was_running = !lossless::running_pids().is_empty();
            if was_running {
                let _ = lossless::close_gracefully(Duration::from_millis(3000));
            }
            match mgr.recover_if_dirty() {
                Ok(Some(out)) => eprintln!("fg/recovery: {}", out.message),
                Ok(None) => {}
                Err(e) => eprintln!("fg/recovery Settings.xml: {e}"),
            }
        }
    }
}
