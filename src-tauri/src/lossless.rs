//! Orquestador de Lossless Scaling en Windows (`LosslessProcessOrchestrator`, `WindowFocusMonitor`,
//! `HotkeyDispatcher`):
//! - Localizacion del ejecutable (ruta manual / Steam AppID 993090) y de `Settings.xml`.
//! - Cierre limpio desde la bandeja (`EnumWindows` + `WM_CLOSE`, esperando a que cierre sin corromper el XML).
//! - Arranque discreto con `-StartMinimized` y soporte opcional de tarea programada elevada.
//! - Comprobacion UAC/UIPI (proceso elevado vs visor normal).
//! - Deteccion de overlay de escalado/FG activo de Lossless Scaling, FSE (`SHQueryUserNotificationState`) y
//!   coordinacion estricta con `quickmenu::is_open()`.
//! - Disparo seguro del atajo mediante `SendInput` solo con el juego en primer plano y el menu cerrado.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
#[cfg(not(windows))]
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Emitter};
use visor_core::framegen::lossless::{
    self, CorruptedBackupInfo, LosslessInstall, LsHotkey, ParsedSettingsMeta, SettingsXmlManager,
    LOSSLESS_EXE_NAME,
};
use visor_core::framegen::lossless_state::{
    LsAction, LsSessionMachine, LsSessionSnapshot, LsTickInput,
};

pub const ELEVATED_TASK_NAME: &str = "VisorCapturas_LosslessScaling";

/// Carpeta donde el visor guarda el respaldo transaccional de Lossless Scaling y el diario NVAPI.
pub fn state_dir(config_dir: &Path) -> PathBuf {
    config_dir.join("lossless")
}

/// Ruta de `%LOCALAPPDATA%\Lossless Scaling\Settings.xml`.
pub fn default_settings_xml() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|la| lossless::settings_xml_path(&la))
}

/// Crea un `SettingsXmlManager` apuntando al `Settings.xml` real del usuario.
pub fn xml_manager(config_dir: &Path) -> Option<SettingsXmlManager> {
    let settings_path = default_settings_xml()?;
    Some(SettingsXmlManager::new(settings_path, state_dir(config_dir)))
}

/// Localiza `LosslessScaling.exe` en el sistema usando la ruta manual, Steam (AppID 993090) y rutas comunes.
pub fn locate_system(configured_exe: &str) -> Option<LosslessInstall> {
    let steam = imp::steam_path();
    let mut extras = Vec::new();
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = std::env::var_os(env_key).map(PathBuf::from) {
            extras.push(base.join("Steam"));
            extras.push(base);
        }
    }
    if let Some(la) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        extras.push(la.join("Programs"));
    }
    lossless::locate_executable(configured_exe, steam.as_deref(), &extras)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LosslessStatus {
    pub installed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install: Option<LosslessInstall>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings_path: Option<String>,
    pub settings_exists: bool,
    pub running: bool,
    pub overlay_active: bool,
    pub visor_elevated: bool,
    pub ls_elevated: bool,
    pub uipi_blocked: bool,
    pub elevated_task_installed: bool,
    pub dirty_transaction: bool,
    pub has_restorable_backup: bool,
    pub corrupted_backup: Option<CorruptedBackupInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotkey_display: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meta: Option<ParsedSettingsMeta>,
}

/// Devuelve un diagnostico completo del estado actual de Lossless Scaling en el equipo.
pub fn inspect_status(configured_exe: &str, config_dir: &Path) -> LosslessStatus {
    let install = locate_system(configured_exe);
    let mgr = xml_manager(config_dir);
    let settings_path = mgr.as_ref().map(|m| m.settings_path().to_string_lossy().to_string());
    let settings_exists = mgr.as_ref().is_some_and(|m| m.settings_path().is_file());
    let meta = mgr.as_ref().and_then(|m| m.read_meta().ok());
    let corrupted_backup = mgr.as_ref().map(|m| m.inspect_corrupted_backup());
    let dirty_transaction = mgr.as_ref().is_some_and(|m| m.is_dirty());
    let has_restorable_backup = mgr.as_ref().is_some_and(|m| m.has_restorable_backup());

    let pids = running_pids();
    let running = !pids.is_empty();
    let overlay_active = running && is_ls_overlay_active_for(&pids);
    let visor_elevated = imp::is_current_process_elevated();
    let ls_elevated = meta.as_ref().is_some_and(|m| m.start_as_admin)
        || pids.iter().any(|&pid| imp::is_process_elevated(pid).unwrap_or(false));
    let uipi_blocked = !visor_elevated && ls_elevated;
    let elevated_task_installed = has_elevated_task();
    let hotkey_display = meta.as_ref().map(|m| m.hotkey.display());

    LosslessStatus {
        installed: install.is_some(),
        install,
        settings_path,
        settings_exists,
        running,
        overlay_active,
        visor_elevated,
        ls_elevated,
        uipi_blocked,
        elevated_task_installed,
        dirty_transaction,
        has_restorable_backup,
        corrupted_backup,
        hotkey_display,
        meta,
    }
}

/// PIDs activos de `LosslessScaling.exe`.
pub fn running_pids() -> Vec<u32> {
    #[cfg(windows)]
    let out = crate::procs::pids_by_name(LOSSLESS_EXE_NAME);
    #[cfg(not(windows))]
    let out = {
        let mut out = Vec::new();
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
        );
        for (pid, proc_) in sys.processes() {
            let name = proc_.name().to_string_lossy();
            let exe_match = proc_
                .exe()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(LOSSLESS_EXE_NAME));
            if exe_match || name.eq_ignore_ascii_case(LOSSLESS_EXE_NAME) {
                out.push(pid.as_u32());
            }
        }
        out
    };
    out
}

/// Comprueba si Windows bloquea el envio de atajos por desajuste de privilegios (UIPI).
pub fn is_uipi_blocked(meta: Option<&ParsedSettingsMeta>) -> bool {
    if imp::is_current_process_elevated() {
        return false;
    }
    if meta.is_some_and(|m| m.start_as_admin) {
        return true;
    }
    running_pids()
        .into_iter()
        .any(|pid| imp::is_process_elevated(pid).unwrap_or(false))
}

/// Cierra todas las instancias de `LosslessScaling.exe` limpiamente enviando `WM_CLOSE` (incluidas ventanas
/// ocultas en bandeja) y espera hasta `timeout` para que guarde/cierre sin corromper `Settings.xml`.
pub fn close_gracefully(timeout: Duration) -> Result<bool, String> {
    let pids = running_pids();
    if pids.is_empty() {
        return Ok(false);
    }

    for &pid in &pids {
        imp::post_close_to_pid(pid);
    }

    let start = Instant::now();
    while start.elapsed() < timeout {
        std::thread::sleep(Duration::from_millis(80));
        if running_pids().is_empty() {
            return Ok(true);
        }
    }

    // Segundo intento suave antes de rendirse (nunca `TerminateProcess` para no corromper `Settings.xml`).
    let remaining = running_pids();
    if !remaining.is_empty() {
        for &pid in &remaining {
            imp::post_close_to_pid(pid);
        }
        std::thread::sleep(Duration::from_millis(400));
    }

    if running_pids().is_empty() {
        Ok(true)
    } else {
        Err("Lossless Scaling no se cerro a tiempo con WM_CLOSE (puede estar elevado o bloqueado en bandeja).".into())
    }
}

/// Inicia `LosslessScaling.exe -StartMinimized` (o usa la tarea programada elevada si se solicita y existe).
pub fn launch_minimized(exe: &Path, prefer_elevated_task: bool) -> Result<(), String> {
    if prefer_elevated_task && has_elevated_task() {
        if run_elevated_task().is_ok() {
            wait_until_running(Duration::from_secs(4));
            return Ok(());
        }
    }
    if !exe.is_file() {
        return Err(format!("No existe {}", exe.display()));
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("-StartMinimized");
    if let Some(parent) = exe.parent() {
        cmd.current_dir(parent);
    }
    cmd.spawn()
        .map_err(|e| format!("No se pudo abrir Lossless Scaling ({}): {e}", exe.display()))?;
    wait_until_running(Duration::from_secs(4));
    Ok(())
}

fn wait_until_running(timeout: Duration) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if !running_pids().is_empty() {
            // Breve margen para que WPF termine de leer Settings.xml y registrar el hotkey global.
            std::thread::sleep(Duration::from_millis(350));
            return;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

/// Comprueba si existe la tarea programada elevada opcional para Lossless Scaling.
pub fn has_elevated_task() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("schtasks")
            .args(["/Query", "/TN", ELEVATED_TASK_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Ejecuta la tarea programada elevada opcional.
pub fn run_elevated_task() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new("schtasks")
            .args(["/Run", "/TN", ELEVATED_TASK_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Error invocando schtasks: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            Err(format!("No se pudo lanzar la tarea elevada: {}", err.trim()))
        }
    }
    #[cfg(not(windows))]
    {
        Err("Solo disponible en Windows".into())
    }
}

/// Crea (bajo demanda del usuario) la tarea programada elevada para arrancar Lossless Scaling sin UAC.
pub fn create_elevated_task(exe: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if !exe.is_file() {
            return Err(format!("No existe {}", exe.display()));
        }
        let tr = format!("\"{}\" -StartMinimized", exe.display());
        let out = std::process::Command::new("schtasks")
            .args([
                "/Create",
                "/F",
                "/TN",
                ELEVATED_TASK_NAME,
                "/SC",
                "ONCE",
                "/ST",
                "00:00",
                "/RL",
                "HIGHEST",
                "/TR",
                &tr,
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Error creando tarea programada: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            Err(format!(
                "No se pudo crear la tarea elevada (requiere ejecutar como administrador una vez): {}",
                err.trim()
            ))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        Err("Solo disponible en Windows".into())
    }
}

/// Detecta si el overlay de escalado/FG de Lossless Scaling esta activo en pantalla (no la ventana de ajustes).
pub fn is_ls_overlay_active_for(ls_pids: &[u32]) -> bool {
    imp::is_ls_overlay_active_for(ls_pids)
}

/// Detecta pantalla completa exclusiva D3D real (`SHQueryUserNotificationState`), descartando el propio overlay LS.
pub fn is_exclusive_fullscreen(ls_overlay_active: bool) -> bool {
    if ls_overlay_active {
        return false;
    }
    imp::query_d3d_fullscreen()
}

/// Comprueba si la ventana en primer plano pertenece a alguno de los PIDs del juego.
pub fn is_game_foreground(game_pids: &[u32]) -> bool {
    imp::is_game_foreground(game_pids)
}

/// Fuerza la ventana en primer plano del juego a modo ventana sin bordes (opt-in estricto; nunca con Anti-Cheat).
pub fn force_game_borderless(game_pids: &[u32]) -> bool {
    imp::force_game_borderless(game_pids)
}

/// Envia el atajo de Lossless Scaling mediante `SendInput` solo si todas las guardas de seguridad pasan:
/// - Menu sobre el juego cerrado (`!quickmenu::is_open()`).
/// - Sin bloqueo UIPI.
/// - Ventana del juego en primer plano.
pub fn dispatch_hotkey(hotkey: &LsHotkey, game_pids: &[u32], uipi_blocked: bool) -> Result<(), String> {
    if crate::quickmenu::is_open() {
        return Err("Menu sobre el juego abierto: disparo de atajo cancelado.".into());
    }
    if uipi_blocked {
        return Err("Disparo bloqueado por UIPI (Lossless Scaling elevado).".into());
    }
    if !is_game_foreground(game_pids) {
        return Err("El juego no esta en primer plano: disparo de atajo cancelado.".into());
    }
    let key_vk = hotkey
        .key_vk()
        .ok_or_else(|| format!("Tecla de atajo no soportada: {}", hotkey.key))?;
    let mods: Vec<u16> = hotkey.modifiers.iter().map(|m| m.vk()).collect();
    imp::send_hotkey_combo(&mods, key_vk)
}

/* ------------------------------------------------------------------ */
/* Controlador de sesion activa de Lossless Scaling                    */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FgStatusEvent {
    pub game_id: String,
    pub message: String,
    pub error: bool,
    pub snapshot: LsSessionSnapshot,
}

#[derive(Default)]
struct SessionControl {
    stop_flag: AtomicBool,
    retry_flag: AtomicBool,
    toggle_flag: AtomicBool,
    snapshot: Mutex<Option<LsSessionSnapshot>>,
}

static ACTIVE_SESSION: Mutex<Option<Arc<SessionControl>>> = Mutex::new(None);

/// Fotografia en vivo de la maquina de estados de Lossless Scaling (para el menu sobre el juego).
pub fn active_session_snapshot() -> Option<LsSessionSnapshot> {
    let ctrl = ACTIVE_SESSION.lock().ok()?.clone()?;
    let snap = ctrl.snapshot.lock().ok()?.clone();
    snap
}

/// Solicita reintentar la activacion de Lossless Scaling en la sesion actual.
pub fn request_session_retry() -> bool {
    let Ok(guard) = ACTIVE_SESSION.lock() else { return false };
    let Some(ctrl) = guard.as_ref() else { return false };
    ctrl.retry_flag.store(true, Ordering::SeqCst);
    true
}

/// Solicita conmutar (activar/desactivar) Lossless Scaling al volver al juego.
pub fn request_session_toggle() -> bool {
    let Ok(guard) = ACTIVE_SESSION.lock() else { return false };
    let Some(ctrl) = guard.as_ref() else { return false };
    ctrl.toggle_flag.store(true, Ordering::SeqCst);
    true
}

/// Avisa al hilo de sesion de Lossless Scaling que el juego ha terminado.
pub fn signal_game_exited() {
    if let Ok(guard) = ACTIVE_SESSION.lock() {
        if let Some(ctrl) = guard.as_ref() {
            ctrl.stop_flag.store(true, Ordering::SeqCst);
        }
    }
}

pub struct SessionRunArgs {
    pub app: AppHandle,
    pub game_id: String,
    pub game_pids: Arc<Mutex<Vec<u32>>>,
    pub hotkey: LsHotkey,
    pub delay_secs: u32,
    pub force_borderless: bool,
    pub initial_uipi_blocked: bool,
}

/// Arranca el hilo de vigilancia de foco y disparo seguro de Lossless Scaling.
/// Cuando el juego termina, ejecuta `on_cleanup` para restaurar NVAPI y `Settings.xml`.
pub fn spawn_session_runner<F>(args: SessionRunArgs, on_cleanup: F)
where
    F: FnOnce() + Send + 'static,
{
    let ctrl = Arc::new(SessionControl::default());
    if let Ok(mut slot) = ACTIVE_SESSION.lock() {
        if let Some(prev) = slot.replace(ctrl.clone()) {
            prev.stop_flag.store(true, Ordering::SeqCst);
        }
    }

    let _ = std::thread::Builder::new()
        .name("lossless-session".into())
        .spawn(move || {
            let started = Instant::now();
            let mut machine = LsSessionMachine::new(args.delay_secs);
            let mut borderless_applied = false;
            let mut ls_pids_cache: Vec<u32> = running_pids();
            let mut last_pid_refresh = Instant::now();
            let mut uipi_blocked = args.initial_uipi_blocked;

            if let Ok(mut snap) = ctrl.snapshot.lock() {
                *snap = Some(machine.snapshot());
            }

            loop {
                std::thread::sleep(Duration::from_millis(250));

                if ctrl.retry_flag.swap(false, Ordering::SeqCst) {
                    machine.request_retry();
                }
                if ctrl.toggle_flag.swap(false, Ordering::SeqCst) {
                    machine.request_manual_toggle();
                }

                // Refrescar lista de PIDs de LosslessScaling.exe cada 2 s para detectar reinicios o cambios.
                if last_pid_refresh.elapsed() >= Duration::from_secs(2) {
                    ls_pids_cache = running_pids();
                    if !imp::is_current_process_elevated() {
                        uipi_blocked = args.initial_uipi_blocked
                            || ls_pids_cache.iter().any(|&p| imp::is_process_elevated(p).unwrap_or(false));
                    }
                    last_pid_refresh = Instant::now();
                }

                let game_alive = !ctrl.stop_flag.load(Ordering::SeqCst);
                let gpids = args.game_pids.lock().map(|g| g.clone()).unwrap_or_default();
                let quickmenu_open = crate::quickmenu::is_open();
                let ls_overlay_active = !ls_pids_cache.is_empty() && is_ls_overlay_active_for(&ls_pids_cache);
                let game_foreground = !gpids.is_empty() && (is_game_foreground(&gpids) || ls_overlay_active);

                if args.force_borderless && !borderless_applied && game_foreground && !quickmenu_open && !ls_overlay_active {
                    if force_game_borderless(&gpids) {
                        borderless_applied = true;
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }

                let exclusive_fullscreen = is_exclusive_fullscreen(ls_overlay_active);
                let actions = machine.tick(LsTickInput {
                    now_ms: started.elapsed().as_millis() as u64,
                    game_alive,
                    game_foreground,
                    quickmenu_open,
                    ls_overlay_active,
                    exclusive_fullscreen,
                    uipi_blocked,
                });

                let snap = machine.snapshot();
                if let Ok(mut s) = ctrl.snapshot.lock() {
                    *s = Some(snap.clone());
                }

                let mut should_exit = false;
                for act in actions {
                    match act {
                        LsAction::None => {}
                        LsAction::DispatchHotkey => {
                            if let Err(e) = dispatch_hotkey(&args.hotkey, &gpids, uipi_blocked) {
                                crate::quickmenu::log(&format!("lossless hotkey: {e}"));
                            } else {
                                crate::quickmenu::log(&format!(
                                    "lossless hotkey enviado ({}) para {}",
                                    args.hotkey.display(),
                                    args.game_id
                                ));
                            }
                        }
                        LsAction::Notify { message, error } => {
                            let _ = args.app.emit(
                                "fg-status",
                                FgStatusEvent {
                                    game_id: args.game_id.clone(),
                                    message,
                                    error,
                                    snapshot: snap.clone(),
                                },
                            );
                        }
                        LsAction::CleanupAndRestore => {
                            should_exit = true;
                        }
                    }
                }

                if should_exit {
                    break;
                }
            }

            on_cleanup();

            if let Ok(mut slot) = ACTIVE_SESSION.lock() {
                if slot.as_ref().is_some_and(|cur| Arc::ptr_eq(cur, &ctrl)) {
                    *slot = None;
                }
            }
        });
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::time::Duration;
    use windows::core::{w, BOOL};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
    };
    use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SetWindowLongPtrW,
        SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
        WM_CLOSE, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU, WS_THICKFRAME,
    };

    pub fn steam_path() -> Option<PathBuf> {
        let mut buf = [0u16; 1024];
        let mut len = (buf.len() * 2) as u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Valve\\Steam"),
                w!("SteamPath"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut c_void),
                Some(&mut len),
            )
        };
        if r.is_err() {
            return None;
        }
        let n = (len as usize / 2).saturating_sub(1);
        let p = PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())]));
        p.is_dir().then_some(p)
    }

    fn token_is_elevated(proc_handle: HANDLE) -> Option<bool> {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(proc_handle, TOKEN_QUERY, &mut token).is_err() {
                return None;
            }
            let mut elev = TOKEN_ELEVATION::default();
            let mut ret_len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut elev as *mut TOKEN_ELEVATION as *mut c_void),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            )
            .is_ok();
            let _ = CloseHandle(token);
            ok.then_some(elev.TokenIsElevated != 0)
        }
    }

    pub fn is_current_process_elevated() -> bool {
        unsafe { token_is_elevated(GetCurrentProcess()).unwrap_or(false) }
    }

    pub fn is_process_elevated(pid: u32) -> Option<bool> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let res = token_is_elevated(h);
            let _ = CloseHandle(h);
            // Si OpenProcess funciono pero OpenProcessToken dio acceso denegado desde un proceso no elevado,
            // significa que el proceso objetivo corre con nivel de integridad superior (elevado).
            Some(res.unwrap_or_else(|| !is_current_process_elevated()))
        }
    }

    unsafe extern "system" fn enum_post_close(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let target_pid = lparam.0 as u32;
        let mut wpid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut wpid));
        if wpid == target_pid {
            let mut cls_buf = [0u16; 128];
            let n = GetClassNameW(hwnd, &mut cls_buf) as usize;
            let cls = String::from_utf16_lossy(&cls_buf[..n]);
            // Evitar ventanas auxiliares de IME/sistema.
            if !cls.eq_ignore_ascii_case("IME") && !cls.eq_ignore_ascii_case("MSCTFIME UI") {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        BOOL(1)
    }

    pub fn post_close_to_pid(pid: u32) {
        unsafe {
            let _ = EnumWindows(Some(enum_post_close), LPARAM(pid as isize));
        }
    }

    struct OverlayCtx<'a> {
        pids: &'a [u32],
        found: bool,
    }

    unsafe extern "system" fn enum_ls_overlay(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut OverlayCtx<'_>);
        let mut wpid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut wpid));
        if !ctx.pids.contains(&wpid) {
            return BOOL(1);
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return BOOL(1);
        }

        // La ventana principal de ajustes de Lossless Scaling es WPF (`HwndWrapper[...]`) con barra de titulo.
        // El overlay activo de escalado/FG es una ventana sin bordes (`!WS_CAPTION`) a pantalla completa.
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CAPTION.0) != 0 {
            return BOOL(1);
        }
        let mut cls_buf = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut cls_buf) as usize;
        let cls = String::from_utf16_lossy(&cls_buf[..n]);
        if cls.starts_with("HwndWrapper[") || cls.eq_ignore_ascii_case("IME") || cls.eq_ignore_ascii_case("MSCTFIME UI") {
            return BOOL(1);
        }

        let mut wr = RECT::default();
        if GetWindowRect(hwnd, &mut wr).is_err() {
            return BOOL(1);
        }
        let w = (wr.right - wr.left).max(0) as i64;
        let h = (wr.bottom - wr.top).max(0) as i64;
        if w < 320 || h < 200 {
            return BOOL(1);
        }

        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let mw = (mi.rcMonitor.right - mi.rcMonitor.left).max(1) as i64;
            let mh = (mi.rcMonitor.bottom - mi.rcMonitor.top).max(1) as i64;
            if w * 100 >= mw * 85 && h * 100 >= mh * 85 {
                ctx.found = true;
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    pub fn is_ls_overlay_active_for(ls_pids: &[u32]) -> bool {
        let mut ctx = OverlayCtx { pids: ls_pids, found: false };
        unsafe {
            let _ = EnumWindows(Some(enum_ls_overlay), LPARAM((&raw mut ctx) as isize));
        }
        ctx.found
    }

    pub fn query_d3d_fullscreen() -> bool {
        unsafe {
            SHQueryUserNotificationState()
                .map(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
                .unwrap_or(false)
        }
    }

    pub fn is_game_foreground(game_pids: &[u32]) -> bool {
        if game_pids.is_empty() {
            return false;
        }
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            pid != std::process::id() && game_pids.contains(&pid)
        }
    }

    pub fn force_game_borderless(game_pids: &[u32]) -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(fg, Some(&mut pid));
            if !game_pids.contains(&pid) {
                return false;
            }
            let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if !GetMonitorInfoW(mon, &mut mi).as_bool() {
                return false;
            }
            let cur = GetWindowLongPtrW(fg, GWL_STYLE);
            let strip = (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0 | WS_SYSMENU.0) as isize;
            let next = cur & !strip;
            if next != cur {
                SetWindowLongPtrW(fg, GWL_STYLE, next);
            }
            let r = mi.rcMonitor;
            SetWindowPos(
                fg,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE,
            )
            .is_ok()
        }
    }

    fn is_extended_vk(vk: u16) -> bool {
        matches!(
            vk,
            0x21..=0x28 // PageUp, PageDown, End, Home, Arrows
            | 0x2D | 0x2E // Insert, Delete
            | 0x5B | 0x5C // LWin, RWin
            | 0x6F // NumPad Divide
            | 0xA3 | 0xA5 // RControl, RMenu
        )
    }

    fn key_input(vk: u16, up: bool) -> INPUT {
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if is_extended_vk(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send_one(input: INPUT) -> Result<(), String> {
        let sent = unsafe { SendInput(&[input], std::mem::size_of::<INPUT>() as i32) };
        if sent == 0 {
            Err("SendInput devolvio 0 (posible bloqueo UIPI de Windows).".into())
        } else {
            Ok(())
        }
    }

    pub fn send_hotkey_combo(modifiers: &[u16], key_vk: u16) -> Result<(), String> {
        for &m in modifiers {
            send_one(key_input(m, false))?;
        }
        if !modifiers.is_empty() {
            std::thread::sleep(Duration::from_millis(18));
        }
        send_one(key_input(key_vk, false))?;
        std::thread::sleep(Duration::from_millis(40));
        let _ = send_one(key_input(key_vk, true));
        if !modifiers.is_empty() {
            std::thread::sleep(Duration::from_millis(18));
            for &m in modifiers.iter().rev() {
                let _ = send_one(key_input(m, true));
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;
    pub fn steam_path() -> Option<PathBuf> { None }
    pub fn is_current_process_elevated() -> bool { false }
    pub fn is_process_elevated(_pid: u32) -> Option<bool> { Some(false) }
    pub fn post_close_to_pid(_pid: u32) {}
    pub fn is_ls_overlay_active_for(_ls_pids: &[u32]) -> bool { false }
    pub fn query_d3d_fullscreen() -> bool { false }
    pub fn is_game_foreground(_game_pids: &[u32]) -> bool { false }
    pub fn force_game_borderless(_game_pids: &[u32]) -> bool { false }
    pub fn send_hotkey_combo(_modifiers: &[u16], _key_vk: u16) -> Result<(), String> {
        Err("Solo disponible en Windows".into())
    }
}
