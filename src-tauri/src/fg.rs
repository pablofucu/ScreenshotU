//! Fachada Tauri y ciclo de vida de sesion para Frame Generation (Lossless Scaling + OptiScaler):
//! - Inspeccion de hardware, escaneo de carpeta de juego, preferencias por titulo (exclusion mutua con Magpie)
//!   y previsualizacion del plan enrutado.
//! - Pre-flight pre-arranque (NVAPI DRS + parcheo transaccional de `Settings.xml` + arranque `-StartMinimized`),
//!   orquestador de foco/disparo seguro durante la partida y restauracion al cierre o tras crash al arrancar.
//! - Gestor de paquetes OptiScaler/OptiPatcher, cache de compatibilidad, despliegue reversible con manifiesto,
//!   reparacion, desinstalacion 1-clic y sincronizacion pre-arranque de `OptiScaler.ini`.

use crate::lossless::{self, FgStatusEvent, LosslessStatus, SessionRunArgs};
use crate::preflight::{self, PreFlightReport, PreparedLosslessSession};
use crate::state::AppState;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use visor_core::db::data as dbd;
use visor_core::framegen::health::HealthContext;
use visor_core::framegen::lossless::RestoreOutcome;
use visor_core::framegen::lossless_state::{LsSessionPhase, LsSessionSnapshot};
use visor_core::framegen::optiscaler::{
    self, OptiCompatAdvice, OptiDeployOutcome, OptiInstallHealth, OptiPackagesStatus, PackageKind, UninstallReport,
};
use visor_core::framegen::router::{self, LsFgMode, OptiScalerPlan, RouteInput, RoutedPlan};
use visor_core::framegen::scanner::{self, GameScanReport};
use visor_core::framegen::{FgEngine, FgMode, FgSessionHealth, FrameGenPref, HardwareSummary, HudCorner, HudDensity, OptiScalerManifest};
use visor_core::games::{Game, Launch, Source};
use visor_core::userdata;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn steam_app_id_of(id: &str) -> Option<String> {
    id.strip_prefix("steam:").filter(|s| !s.is_empty()).map(str::to_string)
}

struct ResolvedGameInfo {
    name: String,
    steam_app_id: Option<String>,
    dir: Option<PathBuf>,
    exe: Option<PathBuf>,
    is_emulator: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameFgOverview {
    pub pref: FrameGenPref,
    pub scan: Option<GameScanReport>,
    pub plan: RoutedPlan,
    pub manifest: Option<OptiScalerManifest>,
    pub install_health: Option<OptiInstallHealth>,
    pub compat: OptiCompatAdvice,
    pub packages: OptiPackagesStatus,
    pub hw: HardwareSummary,
    pub last_health: Option<FgSessionHealth>,
    pub is_emulator: bool,
}

/// Resuelve nombre, carpeta raiz y ejecutable real configurado de un juego de la biblioteca.
fn game_info(st: &AppState, id: &str) -> Option<ResolvedGameInfo> {
    let games = st.games.lock().unwrap();
    let g = games.iter().find(|x| x.id == id)?;
    let is_emulator = g.source == Source::Emulator;
    let exe = match &g.launch {
        Launch::Exe { exe, .. } if !exe.is_empty() => Some(PathBuf::from(exe)),
        Launch::Emulator { exe, .. } if !exe.is_empty() => Some(PathBuf::from(exe)),
        _ => None,
    };
    let dir = g
        .install_dir
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| exe.as_deref().and_then(Path::parent).map(Path::to_path_buf));
    Some(ResolvedGameInfo {
        name: g.name.clone(),
        steam_app_id: steam_app_id_of(&g.id),
        dir,
        exe,
        is_emulator,
    })
}

fn resolve_optiscaler_plan_for_deploy(
    config_dir: &Path,
    info: &ResolvedGameInfo,
    pref: &FrameGenPref,
    scan: Option<&GameScanReport>,
    hw: &HardwareSummary,
) -> Result<(PathBuf, OptiScalerPlan), String> {
    if info.is_emulator {
        return Err("OptiScaler no aplica a emuladores; usa Lossless Scaling.".into());
    }
    if pref.advanced.online_multiplayer {
        return Err("OptiScaler esta bloqueado porque este juego esta marcado como online/multijugador.".into());
    }
    if let Some(s) = scan {
        if s.has_anti_cheat() {
            let names: Vec<&str> = s.anti_cheat.iter().map(|h| h.kind.label()).collect();
            return Err(format!(
                "OptiScaler bloqueado por seguridad Anti-Cheat ({}). Usa Lossless Scaling.",
                names.join(", ")
            ));
        }
    }
    let mut forced = pref.clone();
    forced.engine = FgEngine::OptiScaler;
    let plan = router::route(RouteInput {
        pref: &forced,
        scan,
        hw,
        is_emulator: false,
        estimated_base_fps: None,
    });
    let RoutedPlan::OptiScaler(mut opti_plan) = plan else {
        return Err("No se pudo construir un plan valido de OptiScaler para este juego.".into());
    };
    let compat = optiscaler::advise_compat(config_dir, &info.name, info.steam_app_id.as_deref(), scan);
    optiscaler::apply_compat_to_plan(&mut opti_plan, pref, &compat);
    let target_dir = opti_plan
        .injection_dir
        .as_deref()
        .map(PathBuf::from)
        .or_else(|| info.dir.clone())
        .ok_or_else(|| "No se pudo localizar la carpeta de instalacion del juego para desplegar OptiScaler.".to_string())?;
    Ok((target_dir, opti_plan))
}

/* ------------------------------------------------------------------ */
/* Ciclo de vida de sesion (llamado desde lib.rs y launcher.rs)        */
/* ------------------------------------------------------------------ */

/// Recuperacion automatica al arrancar la app tras un cierre brusco en mitad de una partida con FG.
pub fn recover_on_startup(config_dir: &Path) {
    let dir = config_dir.to_path_buf();
    let _ = std::thread::Builder::new()
        .name("fg-recover".into())
        .spawn(move || preflight::recover_on_startup(&dir));
}

#[derive(Debug, Clone)]
pub struct FgTelemetryMeta {
    pub engine: FgEngine,
    pub engine_label: String,
    pub mode_label: String,
    pub health_monitor_enabled: bool,
    pub health_ctx: HealthContext,
    pub optiscaler_log_path: Option<PathBuf>,
}

pub struct PreparedLosslessBundle {
    pub config_dir: PathBuf,
    pub prepared: PreparedLosslessSession,
}

pub struct ActiveFgLaunch {
    pub telemetry: FgTelemetryMeta,
    pub lossless: Option<PreparedLosslessBundle>,
}

fn fg_mode_short(mode: FgMode) -> &'static str {
    match mode {
        FgMode::Fg2x => "2×",
        FgMode::Rescue4k => "Rescate 4K",
        FgMode::Adaptive => "Adaptive FG",
        FgMode::Unlock30_60 => "Desbloqueo",
    }
}

/// Se ejecuta en `launcher::start_at` JUSTO ANTES de arrancar el proceso del juego para que:
/// - Con Lossless Scaling: el limite NVAPI DRS y `Settings.xml` esten aplicados antes de iniciar D3D/Vulkan.
/// - Con OptiScaler: `OptiScaler.ini` quede sincronizado con los Hz/VRR/HAGS reales del monitor objetivo.
/// Nunca bloquea el arranque del juego: si falla emite un aviso y devuelve `None`.
pub fn before_game_launch(
    app: &AppHandle,
    game: &Game,
    launched_exe: &Path,
    target_device: Option<&str>,
) -> Option<ActiveFgLaunch> {
    let st = app.state::<AppState>();
    let pref = st
        .prefs
        .lock()
        .unwrap()
        .get(&game.id)
        .and_then(|p| p.framegen.clone())?;
    if !pref.enabled() {
        return None;
    }

    let is_emulator = game.source == Source::Emulator;
    let scan = if is_emulator {
        None
    } else {
        let root = game
            .install_dir
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| launched_exe.parent().map(Path::to_path_buf));
        root.map(|r| scanner::scan_game_dir(&r, Some(launched_exe)))
    };

    let hw = crate::hw::inspect(target_device);
    let plan = router::route(RouteInput {
        pref: &pref,
        scan: scan.as_ref(),
        hw: &hw,
        is_emulator,
        estimated_base_fps: None,
    });

    match plan {
        RoutedPlan::Disabled => None,
        RoutedPlan::OptiScaler(mut opti_plan) => {
            let steam_id = steam_app_id_of(&game.id);
            let compat = optiscaler::advise_compat(&st.config_dir, &game.name, steam_id.as_deref(), scan.as_ref());
            optiscaler::apply_compat_to_plan(&mut opti_plan, &pref, &compat);
            let manifest = st
                .db
                .with(|c| dbd::optiscaler_manifest_load(c, &game.id))
                .unwrap_or(None);
            let mut log_path = None;
            if let Some(mut m) = manifest {
                log_path = Some(PathBuf::from(&m.target_dir).join("OptiScaler.log"));
                match optiscaler::sync_ini_before_launch(&mut m, &opti_plan) {
                    Ok(true) => {
                        let _ = st.db.with(|c| dbd::optiscaler_manifest_save(c, &game.id, &m));
                        crate::quickmenu::log(&format!("fg/optiscaler: OptiScaler.ini sincronizado antes de lanzar {}", game.id));
                    }
                    Ok(false) => {}
                    Err(e) => {
                        crate::quickmenu::log(&format!("fg/optiscaler aviso ({}): {e}", game.id));
                    }
                }
            } else {
                let msg = "OptiScaler seleccionado pero aun no instalado en este juego. Instalalo desde Ajustes del juego › Jugar.";
                crate::quickmenu::log(&format!("fg/optiscaler ({}): {msg}", game.id));
                let _ = app.emit(
                    "fg-status",
                    FgStatusEvent {
                        game_id: game.id.clone(),
                        message: msg.into(),
                        error: false,
                        snapshot: LsSessionSnapshot {
                            phase: LsSessionPhase::Idle,
                            attempts: 0,
                            max_attempts: 0,
                            overlay_active: false,
                            last_message: Some(msg.into()),
                        },
                    },
                );
            }
            let target_output = opti_plan.framerate_limit_final.or(Some(hw.target_monitor.refresh_hz));
            Some(ActiveFgLaunch {
                telemetry: FgTelemetryMeta {
                    engine: FgEngine::OptiScaler,
                    engine_label: "OptiScaler".into(),
                    mode_label: fg_mode_short(pref.mode).into(),
                    health_monitor_enabled: pref.advanced.health_monitor && log_path.is_some(),
                    health_ctx: HealthContext {
                        engine: FgEngine::OptiScaler,
                        expected_multiplier: None,
                        target_output_fps: target_output,
                        expected_cap_fps: opti_plan.framerate_limit_final,
                        refresh_hz: hw.target_monitor.refresh_hz,
                        vrr: hw.target_monitor.vrr_supported,
                        vram_total_bytes: hw.primary_gpu.as_ref().map(|g| g.dedicated_vram_bytes),
                    },
                    optiscaler_log_path: log_path,
                },
                lossless: None,
            })
        }
        RoutedPlan::LosslessScaling(ls_plan) => {
            let configured_ls_exe = st.config.lock().unwrap().lossless_exe.clone();
            let config_dir = st.config_dir.clone();
            let target_exe = scan
                .as_ref()
                .and_then(|s| s.real_exe_path.as_deref())
                .map(PathBuf::from)
                .unwrap_or_else(|| launched_exe.to_path_buf());

            match preflight::prepare_lossless_session(
                &config_dir,
                &configured_ls_exe,
                &game.id,
                &target_exe,
                &ls_plan,
                &hw,
            ) {
                Ok(prepared) => {
                    for w in &prepared.warnings {
                        crate::quickmenu::log(&format!("fg/preflight aviso ({}): {w}", game.id));
                    }
                    if let preflight::FpsCapResult::FallbackGuide { hint, .. } = &prepared.cap_result {
                        let _ = app.emit(
                            "fg-status",
                            FgStatusEvent {
                                game_id: game.id.clone(),
                                message: hint.clone(),
                                error: false,
                                snapshot: LsSessionSnapshot {
                                    phase: LsSessionPhase::WaitingFocus,
                                    attempts: 0,
                                    max_attempts: 3,
                                    overlay_active: false,
                                    last_message: Some(hint.clone()),
                                },
                            },
                        );
                    }
                    let (expected_multiplier, target_output_fps, mode_label) = match ls_plan.fg_mode {
                        LsFgMode::Fixed { multiplier } => {
                            let label = if pref.mode == FgMode::Rescue4k {
                                format!("Rescate 4K {}×", multiplier)
                            } else {
                                format!("{}×", multiplier)
                            };
                            let tgt = ls_plan
                                .fps_cap_base
                                .map(|b| b.saturating_mul(multiplier))
                                .or(Some(hw.target_monitor.refresh_hz));
                            (Some(multiplier as f32), tgt, label)
                        }
                        LsFgMode::Adaptive { target_fps } => (None, Some(target_fps), format!("AFG {}", target_fps)),
                    };
                    Some(ActiveFgLaunch {
                        telemetry: FgTelemetryMeta {
                            engine: FgEngine::LosslessScaling,
                            engine_label: "LSFG 3.1".into(),
                            mode_label,
                            health_monitor_enabled: pref.advanced.health_monitor,
                            health_ctx: HealthContext {
                                engine: FgEngine::LosslessScaling,
                                expected_multiplier,
                                target_output_fps,
                                expected_cap_fps: ls_plan.fps_cap_base,
                                refresh_hz: hw.target_monitor.refresh_hz,
                                vrr: hw.target_monitor.vrr_supported,
                                vram_total_bytes: hw.primary_gpu.as_ref().map(|g| g.dedicated_vram_bytes),
                            },
                            optiscaler_log_path: None,
                        },
                        lossless: Some(PreparedLosslessBundle { config_dir, prepared }),
                    })
                }
                Err(err) => {
                    crate::quickmenu::log(&format!("fg/preflight error ({}): {err}", game.id));
                    let _ = app.emit(
                        "fg-status",
                        FgStatusEvent {
                            game_id: game.id.clone(),
                            message: err.clone(),
                            error: true,
                            snapshot: LsSessionSnapshot {
                                phase: LsSessionPhase::Failed,
                                attempts: 0,
                                max_attempts: 3,
                                overlay_active: false,
                                last_message: Some(err),
                            },
                        },
                    );
                    None
                }
            }
        }
    }
}

/// Si `spawn_exe` fallo tras preparar el pre-flight, revierte inmediatamente NVAPI y `Settings.xml`.
pub fn abort_launch(launch: ActiveFgLaunch) {
    let Some(bundle) = launch.lossless else { return };
    let dir = bundle.config_dir;
    let exe = bundle.prepared.ls_exe;
    let was_running = bundle.prepared.was_running_before;
    let _ = std::thread::Builder::new()
        .name("fg-abort".into())
        .spawn(move || preflight::restore_lossless_session(&dir, Some(&exe), was_running));
}

/// Arranca el hilo de vigilancia de foco y disparo seguro de Lossless Scaling una vez lanzado el juego.
pub fn after_game_spawned(app: AppHandle, pids: Arc<Mutex<Vec<u32>>>, launch: ActiveFgLaunch) {
    let Some(bundle) = launch.lossless else { return };
    let dir = bundle.config_dir;
    let ls_exe = bundle.prepared.ls_exe.clone();
    let was_running = bundle.prepared.was_running_before;
    let run_args = SessionRunArgs {
        app,
        game_id: bundle.prepared.game_id,
        game_pids: pids,
        hotkey: bundle.prepared.hotkey,
        delay_secs: bundle.prepared.delay_secs,
        force_borderless: bundle.prepared.force_borderless,
        initial_uipi_blocked: bundle.prepared.uipi_blocked,
    };
    lossless::spawn_session_runner(run_args, move || {
        preflight::restore_lossless_session(&dir, Some(&ls_exe), was_running);
    });
}

/// Avisa al orquestador de FG que el juego ha terminado para que restaure NVAPI y `Settings.xml`.
pub fn on_game_exited() {
    lossless::signal_game_exited();
}

/* ------------------------------------------------------------------ */
/* Comandos Tauri                                                      */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub async fn fg_hardware_info(app: AppHandle) -> Result<HardwareSummary, String> {
    let hwnd = crate::launcher::main_hwnd(&app);
    tauri::async_runtime::spawn_blocking(move || crate::hw::inspect_for_window(hwnd))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fg_scan_game(state: State<'_, AppState>, id: String) -> Result<Option<GameScanReport>, String> {
    let Some(info) = game_info(&state, &id) else {
        return Ok(None);
    };
    if info.is_emulator {
        return Ok(None);
    }
    let Some(root) = info.dir else { return Ok(None) };
    let exe = info.exe;
    tauri::async_runtime::spawn_blocking(move || Some(scanner::scan_game_dir(&root, exe.as_deref())))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fg_game_overview(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<GameFgOverview, String> {
    let pref = state
        .prefs
        .lock()
        .unwrap()
        .get(&id)
        .and_then(|p| p.framegen.clone())
        .unwrap_or_default();
    let manifest = state.db.with(|c| dbd::optiscaler_manifest_load(c, &id)).unwrap_or(None);
    let last_health = state.db.with(|c| dbd::fg_health_load(c, &id)).unwrap_or(None);
    let info = game_info(&state, &id);
    let is_emulator = info.as_ref().map(|i| i.is_emulator).unwrap_or(false);
    let hwnd = crate::launcher::main_hwnd(&app);
    let config_dir = state.config_dir.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let hw = crate::hw::inspect_for_window(hwnd);
        let scan = match &info {
            Some(i) if !i.is_emulator => i
                .dir
                .as_ref()
                .map(|root| scanner::scan_game_dir(root, i.exe.as_deref())),
            _ => None,
        };
        let game_name = info.as_ref().map(|i| i.name.as_str()).unwrap_or("");
        let steam_id = info.as_ref().and_then(|i| i.steam_app_id.as_deref());
        let compat = optiscaler::advise_compat(&config_dir, game_name, steam_id, scan.as_ref());
        let mut plan = router::route(RouteInput {
            pref: &pref,
            scan: scan.as_ref(),
            hw: &hw,
            is_emulator,
            estimated_base_fps: None,
        });
        if let RoutedPlan::OptiScaler(ref mut op) = plan {
            optiscaler::apply_compat_to_plan(op, &pref, &compat);
        }
        let opti_plan_ref = match &plan {
            RoutedPlan::OptiScaler(op) => Some(op),
            _ => None,
        };
        let install_health = manifest
            .as_ref()
            .map(|m| optiscaler::verify_installation(m, opti_plan_ref));
        let packages = optiscaler::packages_status(&config_dir);
        GameFgOverview {
            pref,
            scan,
            plan,
            manifest,
            install_health,
            compat,
            packages,
            hw,
            last_health,
            is_emulator,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn fg_set_pref(app: AppHandle, state: State<'_, AppState>, id: String, pref: FrameGenPref) -> Result<(), String> {
    let fg_on = pref.enabled();
    let mut p = state.prefs.lock().unwrap();
    let store_pref = if pref.is_default() { None } else { Some(pref) };
    userdata::set_framegen(&mut p, &id, store_pref.clone());
    let now = now_ms();
    state
        .db
        .with(|c| {
            dbd::pref_save(c, &id, p.get(&id))?;
            dbd::framegen_save(c, &id, store_pref.as_ref(), now)
        })
        .map_err(|e| e.to_string())?;
    if fg_on {
        let active = state.active.lock().unwrap().as_ref().map(|a| a.id == id).unwrap_or(false);
        if active {
            std::thread::spawn(crate::magpie::stop_if_running);
        }
    }
    let _ = app;
    Ok(())
}

#[tauri::command]
pub async fn fg_lossless_status(state: State<'_, AppState>) -> Result<LosslessStatus, String> {
    let configured = state.config.lock().unwrap().lossless_exe.clone();
    let config_dir = state.config_dir.clone();
    tauri::async_runtime::spawn_blocking(move || lossless::inspect_status(&configured, &config_dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fg_preflight_check(app: AppHandle, state: State<'_, AppState>) -> Result<PreFlightReport, String> {
    let configured = state.config.lock().unwrap().lossless_exe.clone();
    let config_dir = state.config_dir.clone();
    let hwnd = crate::launcher::main_hwnd(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let hw = crate::hw::inspect_for_window(hwnd);
        preflight::diagnose(&configured, &config_dir, &hw)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fg_lossless_restore_backup(state: State<'_, AppState>) -> Result<RestoreOutcome, String> {
    let config_dir = state.config_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mgr = lossless::xml_manager(&config_dir)
            .ok_or_else(|| "No se pudo resolver la ruta de Settings.xml de Lossless Scaling.".to_string())?;
        let was_running = !lossless::running_pids().is_empty();
        if was_running {
            let _ = lossless::close_gracefully(std::time::Duration::from_millis(3500));
        }
        mgr.restore().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn fg_session_status() -> Option<LsSessionSnapshot> {
    lossless::active_session_snapshot()
}

#[tauri::command]
pub fn fg_lossless_toggle() -> bool {
    lossless::request_session_toggle()
}

#[tauri::command]
pub fn fg_lossless_retry() -> bool {
    lossless::request_session_retry()
}

#[tauri::command]
pub async fn fg_create_ls_task(state: State<'_, AppState>) -> Result<(), String> {
    let configured = state.config.lock().unwrap().lossless_exe.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let install = lossless::locate_system(&configured)
            .ok_or_else(|| "No se encontro LosslessScaling.exe en el sistema.".to_string())?;
        lossless::create_elevated_task(&install.exe_path)
    })
    .await
    .map_err(|e| e.to_string())?
}

/* ------------------------------------------------------------------ */
/* Comandos Tauri: OptiScaler (paquetes, compatibilidad y despliegue)  */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub async fn fg_opti_packages_status(state: State<'_, AppState>) -> Result<OptiPackagesStatus, String> {
    let config_dir = state.config_dir.clone();
    tauri::async_runtime::spawn_blocking(move || optiscaler::packages_status(&config_dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fg_opti_download_packages(
    state: State<'_, AppState>,
    include_patcher: Option<bool>,
) -> Result<OptiPackagesStatus, String> {
    let config_dir = state.config_dir.clone();
    let with_patcher = include_patcher.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        optiscaler::download_latest_package(&config_dir, PackageKind::OptiScaler)
            .map_err(|e| e.to_string())?;
        if with_patcher {
            optiscaler::download_latest_package(&config_dir, PackageKind::OptiPatcher)
                .map_err(|e| e.to_string())?;
        }
        let _ = optiscaler::sync_compat_cache(&config_dir);
        Ok(optiscaler::packages_status(&config_dir))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn fg_opti_sync_compat(state: State<'_, AppState>) -> Result<OptiPackagesStatus, String> {
    let config_dir = state.config_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        optiscaler::sync_compat_cache(&config_dir).map_err(|e| e.to_string())?;
        Ok(optiscaler::packages_status(&config_dir))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn fg_opti_remove_packages(state: State<'_, AppState>) -> Result<OptiPackagesStatus, String> {
    let config_dir = state.config_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        optiscaler::remove_cached_packages(&config_dir).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn fg_opti_install(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<OptiDeployOutcome, String> {
    deploy_or_repair_opti(app, state, id, false).await
}

#[tauri::command]
pub async fn fg_opti_repair(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<OptiDeployOutcome, String> {
    deploy_or_repair_opti(app, state, id, true).await
}

async fn deploy_or_repair_opti(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    is_repair: bool,
) -> Result<OptiDeployOutcome, String> {
    let info = game_info(&state, &id)
        .ok_or_else(|| "No se encontro el juego en la biblioteca.".to_string())?;
    let pref = state
        .prefs
        .lock()
        .unwrap()
        .get(&id)
        .and_then(|p| p.framegen.clone())
        .unwrap_or_default();
    let existing = state.db.with(|c| dbd::optiscaler_manifest_load(c, &id)).unwrap_or(None);
    let hwnd = crate::launcher::main_hwnd(&app);
    let config_dir = state.config_dir.clone();

    let outcome = tauri::async_runtime::spawn_blocking(move || -> Result<OptiDeployOutcome, String> {
        let hw = crate::hw::inspect_for_window(hwnd);
        let scan = info
            .dir
            .as_ref()
            .map(|root| scanner::scan_game_dir(root, info.exe.as_deref()));
        let (target_dir, plan) = resolve_optiscaler_plan_for_deploy(&config_dir, &info, &pref, scan.as_ref(), &hw)?;

        // Descarga automatica bajo demanda si los paquetes locales aun no estan en disco.
        let pkg_status = optiscaler::packages_status(&config_dir);
        if pkg_status.optiscaler.is_none() {
            optiscaler::download_latest_package(&config_dir, PackageKind::OptiScaler)
                .map_err(|e| format!("No se pudo descargar OptiScaler: {e}"))?;
        }
        if plan.load_asi_plugins && pkg_status.optipatcher.is_none() {
            let _ = optiscaler::download_latest_package(&config_dir, PackageKind::OptiPatcher);
        }

        let res = if is_repair {
            optiscaler::repair(&config_dir, &target_dir, &plan, existing.as_ref(), scan.as_ref())
        } else {
            optiscaler::deploy(&config_dir, &target_dir, &plan, existing.as_ref(), scan.as_ref())
        };
        res.map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    state
        .db
        .with(|c| dbd::optiscaler_manifest_save(c, &id, &outcome.manifest))
        .map_err(|e| e.to_string())?;

    Ok(outcome)
}

#[tauri::command]
pub async fn fg_opti_uninstall(state: State<'_, AppState>, id: String) -> Result<UninstallReport, String> {
    let manifest = state
        .db
        .with(|c| dbd::optiscaler_manifest_load(c, &id))
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Este juego no tiene OptiScaler instalado por el visor.".to_string())?;

    let report = tauri::async_runtime::spawn_blocking(move || {
        optiscaler::uninstall(&manifest).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    state
        .db
        .with(|c| dbd::optiscaler_manifest_delete(c, &id))
        .map_err(|e| e.to_string())?;

    Ok(report)
}

/* ------------------------------------------------------------------ */
/* Comandos Tauri: HUD nativo fijado en esquina                        */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn fg_hud_status(app: AppHandle) -> crate::hud::HudState {
    crate::hud::state(&app)
}

#[tauri::command]
pub fn fg_hud_set_pinned(app: AppHandle, pinned: bool) -> crate::hud::HudState {
    crate::hud::set_pinned(&app, pinned)
}

#[tauri::command]
pub fn fg_hud_set_prefs(app: AppHandle, corner: HudCorner, density: HudDensity) -> Result<crate::hud::HudState, String> {
    crate::hud::set_prefs(&app, corner, density)
}
