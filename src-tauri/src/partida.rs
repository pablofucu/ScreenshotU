//! Modo partida (plan `docs/planes/juego-primero.md`, parte B; estudio en `docs/referencia/estudio-modo-partida.md`):
//! lo que la app aparta para que el juego tenga el PC entero, y lo devuelve al acabar.
//!
//! - Wallpaper Engine: `-control stop` al empezar y `-control play` al acabar (suelta ~0,6 GB RAM y ~0,6 GB VRAM).
//! - Prioridad del juego: `ABOVE_NORMAL` y sin EcoQoS (nunca `HIGH` ni tiempo real).
//! - Programas de fondo, por niveles siempre reversibles:
//!   * Bajar: `BELOW_NORMAL` + EcoQoS.
//!   * Pausar: `NtSuspendProcess` + `EmptyWorkingSet` (solo programas probados, nunca audio/voz/streaming).
//!   * Cerrar: cierre amable (`WM_CLOSE`, nunca matar), solo los marcados por la persona, con reapertura opcional.
//! - Recuperacion garantizada: todo lo aplicado se guarda en `partida-restaurar.json` ANTES de tocar nada (con PID y
//!   fecha de creacion del proceso para no tocar nunca un PID reciclado), y se deshace al arrancar si la app o el PC
//!   se cerraron a media partida.
//!
//! Todo pasa en un unico hilo en orden: nada retrasa al juego ni al vigilante, y un «restaurar» nunca adelanta a un
//! «aplicar».
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use visor_core::game_mode::{
    build_plan, build_restore_plan, list_candidates, normalize_exe, AppCandidate, AppliedState, ClosedApp,
    GameModeConfig, PartidaStatus, ProcSnapshot, SavedProc,
};

/// Estado aplicado en JSON (sustituye al antiguo `partida-restaurar.txt` de MP-11, que tambien se recupera si existe).
const STATE_FILE: &str = "partida-restaurar.json";
const LEGACY_STATE_FILE: &str = "partida-restaurar.txt";

static STATUS: Mutex<PartidaStatus> = Mutex::new(PartidaStatus {
    active: false,
    wallpaper_stopped: false,
    game_boosted: false,
    lowered_apps: 0,
    paused_apps: 0,
    closed_apps: 0,
    freed_mb: 0,
});

enum Msg {
    Started {
        dir: PathBuf,
        game_id: String,
        game_pids: Vec<u32>,
        cfg: GameModeConfig,
    },
    BoostPids {
        dir: PathBuf,
        pids: Vec<u32>,
    },
    Ended(PathBuf),
}

fn worker() -> &'static Mutex<Sender<Msg>> {
    static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = channel::<Msg>();
        let _ = std::thread::Builder::new().name("partida".into()).spawn(move || {
            for m in rx {
                match m {
                    Msg::Started { dir, game_id, game_pids, cfg } => apply(&dir, &game_id, &game_pids, &cfg),
                    Msg::BoostPids { dir, pids } => boost_extra(&dir, &pids),
                    Msg::Ended(dir) => restore(&dir),
                }
            }
        });
        Mutex::new(tx)
    })
}

fn send(m: Msg) {
    if let Ok(tx) = worker().lock() {
        let _ = tx.send(m);
    }
}

/// Estado actual del Modo partida (para la linea del menu sobre el juego y Ajustes).
pub fn status() -> PartidaStatus {
    crate::quickmenu::lock(&STATUS).clone()
}

/// Desde `launcher::start_at`, al empezar la partida.
pub fn game_started(config_dir: &Path, game_id: &str, game_pids: Vec<u32>, cfg: GameModeConfig) {
    send(Msg::Started {
        dir: config_dir.to_path_buf(),
        game_id: game_id.to_string(),
        game_pids,
        cfg,
    });
}

/// Si el vigilante descubre procesos hijos nuevos del juego, les aplica tambien `ABOVE_NORMAL` si el modo partida lo activo.
pub fn boost_game_pids(config_dir: &Path, pids: Vec<u32>) {
    if pids.is_empty() || !status().game_boosted {
        return;
    }
    send(Msg::BoostPids { dir: config_dir.to_path_buf(), pids });
}

/// Desde el vigilante, al acabar la partida.
pub fn game_ended(config_dir: &Path) {
    send(Msg::Ended(config_dir.to_path_buf()));
}

/// Al arrancar la app: deshace lo que quedase aplicado de una partida que no termino bien.
pub fn recover(config_dir: &Path) {
    send(Msg::Ended(config_dir.to_path_buf()));
}

fn save_state(dir: &Path, state: &AppliedState) -> bool {
    let f = dir.join(STATE_FILE);
    let tmp = dir.join("partida-restaurar.json.tmp");
    let Ok(json) = serde_json::to_vec(state) else { return false };
    if std::fs::write(&tmp, &json).is_err() {
        return false;
    }
    std::fs::rename(&tmp, &f).is_ok() || std::fs::write(&f, &json).is_ok()
}

fn load_state(dir: &Path) -> Option<AppliedState> {
    let f = dir.join(STATE_FILE);
    if let Ok(raw) = std::fs::read_to_string(&f) {
        if let Ok(st) = serde_json::from_str::<AppliedState>(&raw) {
            return Some(st);
        }
    }
    // Compatibilidad con el fichero de texto de MP-11.
    let legacy = dir.join(LEGACY_STATE_FILE);
    if let Ok(saved) = std::fs::read_to_string(&legacy) {
        let exe = saved.trim().to_string();
        if !exe.is_empty() {
            return Some(AppliedState { wallpaper_exe: Some(exe), ..Default::default() });
        }
    }
    None
}

fn remove_state_files(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(STATE_FILE));
    let _ = std::fs::remove_file(dir.join(LEGACY_STATE_FILE));
}

fn apply(dir: &Path, game_id: &str, game_pids: &[u32], cfg: &GameModeConfig) {
    if dir.join(STATE_FILE).exists() || dir.join(LEGACY_STATE_FILE).exists() {
        // Ya hay algo aplicado sin deshacer (otra partida a medias): se respeta lo apuntado.
        return;
    }

    let procs = snapshot_procs();
    let plan = build_plan(&procs, std::process::id(), game_pids, game_id, cfg);
    if !plan.active {
        *crate::quickmenu::lock(&STATUS) = PartidaStatus::default();
        return;
    }

    let mut applied = AppliedState::default();
    let mut freed_bytes: u64 = 0;

    // 1. Wallpaper Engine: primero porque suelta ~0,6 GB de RAM y ~0,6 GB de VRAM sin riesgo.
    let mut wallpaper_stopped = false;
    if let Some(exe) = plan.wallpaper_exe {
        let we_mem: u64 = procs
            .iter()
            .filter(|p| visor_core::game_mode::WALLPAPER_EXES.iter().any(|w| normalize_exe(&p.name) == *w))
            .map(|p| p.memory_bytes)
            .sum();
        applied.wallpaper_exe = Some(exe.clone());
        if save_state(dir, &applied) {
            if control(Path::new(&exe), "stop") {
                wallpaper_stopped = true;
                freed_bytes = freed_bytes.saturating_add(we_mem.max(520 * 1024 * 1024));
                crate::quickmenu::log("partida: Wallpaper Engine detenido");
            } else {
                applied.wallpaper_exe = None;
            }
        } else {
            applied.wallpaper_exe = None;
        }
    }

    // 2. Prioridad del juego: ABOVE_NORMAL y sin EcoQoS.
    for &pid in &plan.boost_game_pids {
        let created_at = win::created_at(pid);
        if let Some(prev) = win::boost_game(pid) {
            applied.boosted.push(SavedProc {
                pid,
                name: String::new(),
                created_at,
                prev_priority: prev,
            });
        }
    }

    // 3. Bajar prioridad + EcoQoS a programas de fondo.
    let mut lowered_names: HashSet<String> = HashSet::new();
    for t in &plan.lower {
        if let Some(prev) = win::lower_proc(t.pid) {
            applied.lowered.push(SavedProc {
                pid: t.pid,
                name: t.name.clone(),
                created_at: t.created_at,
                prev_priority: prev,
            });
            lowered_names.insert(t.name.clone());
        }
    }

    // 4. Pausar + recortar memoria (EmptyWorkingSet). Se guarda antes por si algo falla a medias.
    let mut paused_names: HashSet<String> = HashSet::new();
    for t in &plan.pause {
        applied.paused.push(SavedProc {
            pid: t.pid,
            name: t.name.clone(),
            created_at: t.created_at,
            prev_priority: 0,
        });
    }
    if !applied.paused.is_empty() {
        let _ = save_state(dir, &applied);
    }
    applied.paused.retain(|s| {
        if win::suspend_and_trim(s.pid) {
            paused_names.insert(s.name.clone());
            true
        } else {
            false
        }
    });
    for t in &plan.pause {
        if applied.paused.iter().any(|s| s.pid == t.pid) {
            freed_bytes = freed_bytes.saturating_add(t.memory_bytes);
        }
    }

    // 5. Cierre amable (WM_CLOSE, nunca matar) solo para programas marcados por la persona.
    let mut closed_names: HashSet<String> = HashSet::new();
    let mut closed_exes: HashSet<String> = HashSet::new();
    for t in &plan.close {
        if win::close_gracefully(t.pid) {
            closed_names.insert(t.name.clone());
            freed_bytes = freed_bytes.saturating_add(t.memory_bytes);
            if let Some(exe) = t.exe.as_ref().filter(|e| !e.is_empty()) {
                if closed_exes.insert(exe.to_ascii_lowercase()) {
                    applied.closed.push(ClosedApp {
                        name: t.name.clone(),
                        exe: exe.clone(),
                        relaunch: cfg.relaunch_closed,
                    });
                }
            }
        }
    }

    let anything = applied.wallpaper_exe.is_some()
        || !applied.boosted.is_empty()
        || !applied.lowered.is_empty()
        || !applied.paused.is_empty()
        || !applied.closed.is_empty();

    if anything {
        let _ = save_state(dir, &applied);
    } else {
        remove_state_files(dir);
    }

    let st = PartidaStatus {
        active: true,
        wallpaper_stopped,
        game_boosted: !applied.boosted.is_empty(),
        lowered_apps: lowered_names.len(),
        paused_apps: paused_names.len(),
        closed_apps: closed_names.len(),
        freed_mb: freed_bytes / (1024 * 1024),
    };
    crate::quickmenu::log(&format!(
        "partida: aplicado (wallpaper={}, boost={}, bajados={}, pausados={}, cerrados={}, ~{} MB)",
        st.wallpaper_stopped, st.game_boosted, st.lowered_apps, st.paused_apps, st.closed_apps, st.freed_mb
    ));
    *crate::quickmenu::lock(&STATUS) = st;
}

fn boost_extra(dir: &Path, pids: &[u32]) {
    let Some(mut applied) = load_state(dir) else { return };
    let mut added = false;
    for &pid in pids {
        if applied.boosted.iter().any(|s| s.pid == pid) {
            continue;
        }
        let created_at = win::created_at(pid);
        if let Some(prev) = win::boost_game(pid) {
            applied.boosted.push(SavedProc {
                pid,
                name: String::new(),
                created_at,
                prev_priority: prev,
            });
            added = true;
        }
    }
    if added {
        let _ = save_state(dir, &applied);
    }
}

fn restore(dir: &Path) {
    let Some(applied) = load_state(dir) else {
        *crate::quickmenu::lock(&STATUS) = PartidaStatus::default();
        return;
    };

    let alive = snapshot_procs();
    let plan = build_restore_plan(&applied, &alive);

    for s in &plan.resume_paused {
        win::resume_proc(s.pid);
    }
    for s in &plan.restore_priority {
        win::restore_priority(s.pid, s.prev_priority);
    }
    if let Some(exe) = &plan.resume_wallpaper {
        let p = Path::new(exe);
        if p.is_file() && control(p, "play") {
            crate::quickmenu::log("partida: Wallpaper Engine reanudado");
        }
    }
    for app in &plan.relaunch {
        let p = Path::new(&app.exe);
        if p.is_file() {
            let mut cmd = std::process::Command::new(p);
            if let Some(parent) = p.parent().filter(|d| d.is_dir()) {
                cmd.current_dir(parent);
            }
            if cmd.spawn().is_ok() {
                crate::quickmenu::log(&format!("partida: reabierto {}", app.name));
            }
        }
    }

    remove_state_files(dir);
    *crate::quickmenu::lock(&STATUS) = PartidaStatus::default();
    crate::quickmenu::log(&format!(
        "partida: restaurado (reanudados={}, prioridades={}, reabiertos={})",
        plan.resume_paused.len(),
        plan.restore_priority.len(),
        plan.relaunch.len()
    ));
}

/// Foto actual de procesos en marcha (nombre, exe, padre, memoria y marca de creacion).
pub fn snapshot_procs() -> Vec<ProcSnapshot> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_memory(),
    );
    sys.processes()
        .iter()
        .map(|(pid, p)| {
            let id = pid.as_u32();
            ProcSnapshot {
                pid: id,
                parent_pid: p.parent().map(|pp| pp.as_u32()),
                name: p.name().to_string_lossy().into_owned(),
                exe: p.exe().map(|e| e.to_string_lossy().into_owned()),
                memory_bytes: p.memory(),
                created_at: win::created_at(id),
            }
        })
        .collect()
}

/// `wallpaper64.exe -control <orden>`: el proceso nuevo pasa la orden al que ya corre y se cierra.
fn control(exe: &Path, order: &str) -> bool {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["-control", order]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let Ok(mut child) = cmd.spawn() else { return false };
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if t0.elapsed() < Duration::from_secs(15) => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                crate::quickmenu::log(&format!("partida: Wallpaper Engine no respondio a «{order}»"));
                return false;
            }
        }
    }
}

/* ---------------- comandos Tauri ---------------- */

/// Lista de programas abiertos ahora (sin intocables ni el visor) con su RAM y accion actual.
#[tauri::command]
pub fn partida_candidates(state: tauri::State<'_, crate::state::AppState>) -> Vec<AppCandidate> {
    let cfg = state.config.lock().unwrap().game_mode.clone();
    let procs = snapshot_procs();
    list_candidates(&procs, std::process::id(), &cfg)
}

/// Estado resumido del Modo partida actual.
#[tauri::command]
pub fn partida_status() -> PartidaStatus {
    status()
}

/// Estado de solo lectura de ajustes de Windows relevantes para jugar (no modifica nada).
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsGameInfo {
    /// `Some(true)` = Modo Juego activado, `Some(false)` = desactivado, `None` = desconocido.
    pub game_mode_enabled: Option<bool>,
    /// `true` si las notificaciones globales de Windows estan silenciadas.
    pub quiet_notifications: bool,
    /// `true` si Wallpaper Engine esta corriendo ahora mismo.
    pub wallpaper_running: bool,
}

#[tauri::command]
pub fn windows_game_info() -> WindowsGameInfo {
    let procs = snapshot_procs();
    let wallpaper_running = procs.iter().any(|p| {
        let n = normalize_exe(&p.name);
        visor_core::game_mode::WALLPAPER_EXES.iter().any(|w| *w == n)
    });
    WindowsGameInfo {
        game_mode_enabled: win::read_game_mode_enabled(),
        quiet_notifications: win::read_quiet_notifications(),
        wallpaper_running,
    }
}

/// Abre una pagina concreta de Configuracion de Windows (solo URIs permitidos).
#[tauri::command]
pub fn open_windows_setting(uri: String) -> Result<(), String> {
    const ALLOWED: [&str; 2] = ["ms-settings:gaming-gamemode", "ms-settings:notifications"];
    if !ALLOWED.contains(&uri.as_str()) {
        return Err("Ajuste de Windows no permitido".into());
    }
    win::open_uri(&uri)
}

/* ---------------- capa Windows ---------------- */

#[cfg(windows)]
mod win {
    use windows::core::{s, w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD};
    use windows::Win32::System::Threading::{
        GetPriorityClass, GetProcessTimes, OpenProcess, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation,
        ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS, PROCESS_CREATION_FLAGS,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
        PROCESS_SET_QUOTA, PROCESS_SUSPEND_RESUME,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SW_SHOWNORMAL, WM_CLOSE,
    };
    use windows_core::BOOL;

    type NtProc = unsafe extern "system" fn(HANDLE) -> i32;
    type EmptyWsProc = unsafe extern "system" fn(HANDLE) -> i32;

    fn nt(name: windows::core::PCSTR) -> Option<NtProc> {
        unsafe {
            let lib = GetModuleHandleW(w!("ntdll.dll")).ok()?;
            let f = GetProcAddress(lib, name)?;
            Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, NtProc>(f))
        }
    }

    fn empty_ws_fn() -> Option<EmptyWsProc> {
        unsafe {
            let lib = GetModuleHandleW(w!("kernel32.dll")).ok()?;
            let f = GetProcAddress(lib, s!("K32EmptyWorkingSet"))?;
            Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, EmptyWsProc>(f))
        }
    }

    /// Marca de creacion del proceso (FILETIME de 64 bits). 0 si no se pudo leer.
    pub fn created_at(pid: u32) -> u64 {
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
            let (mut c, mut e, mut k, mut u) = (
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
            );
            let ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).is_ok();
            let _ = CloseHandle(h);
            if ok {
                ((c.dwHighDateTime as u64) << 32) | (c.dwLowDateTime as u64)
            } else {
                0
            }
        }
    }

    fn set_eco_qos(h: HANDLE, enable: bool) {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if enable { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
        };
        unsafe {
            let _ = SetProcessInformation(
                h,
                ProcessPowerThrottling,
                (&raw const state).cast(),
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
        }
    }

    /// Sube un proceso del juego a `ABOVE_NORMAL` y quita EcoQoS. Devuelve la prioridad previa.
    pub fn boost_game(pid: u32) -> Option<u32> {
        unsafe {
            let h = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let prev = GetPriorityClass(h);
            let ok = SetPriorityClass(h, ABOVE_NORMAL_PRIORITY_CLASS).is_ok();
            set_eco_qos(h, false);
            let _ = CloseHandle(h);
            ok.then_some(if prev == 0 { NORMAL_PRIORITY_CLASS.0 } else { prev })
        }
    }

    /// Baja un proceso de fondo a `BELOW_NORMAL` con EcoQoS. Devuelve la prioridad previa.
    pub fn lower_proc(pid: u32) -> Option<u32> {
        unsafe {
            let h = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let prev = GetPriorityClass(h);
            let ok = SetPriorityClass(h, BELOW_NORMAL_PRIORITY_CLASS).is_ok();
            set_eco_qos(h, true);
            let _ = CloseHandle(h);
            ok.then_some(if prev == 0 { NORMAL_PRIORITY_CLASS.0 } else { prev })
        }
    }

    /// Devuelve la prioridad previa y quita EcoQoS.
    pub fn restore_priority(pid: u32, prev_priority: u32) {
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) else { return };
            let class = if prev_priority == 0 {
                NORMAL_PRIORITY_CLASS
            } else {
                PROCESS_CREATION_FLAGS(prev_priority)
            };
            let _ = SetPriorityClass(h, class);
            set_eco_qos(h, false);
            let _ = CloseHandle(h);
        }
    }

    /// Suspende el proceso (`NtSuspendProcess`) y recorta su memoria fisica (`K32EmptyWorkingSet`).
    pub fn suspend_and_trim(pid: u32) -> bool {
        let Some(suspend) = nt(s!("NtSuspendProcess")) else { return false };
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_SUSPEND_RESUME | PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
                .or_else(|_| OpenProcess(PROCESS_SUSPEND_RESUME, false, pid))
            else {
                return false;
            };
            let status = suspend(h);
            let ok = status >= 0;
            if ok {
                if let Some(trim) = empty_ws_fn() {
                    let _ = trim(h);
                }
            }
            let _ = CloseHandle(h);
            ok
        }
    }

    /// Reanuda un proceso suspendido (`NtResumeProcess`).
    pub fn resume_proc(pid: u32) {
        let Some(resume) = nt(s!("NtResumeProcess")) else { return };
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_SUSPEND_RESUME, false, pid) else { return };
            let _ = resume(h);
            let _ = CloseHandle(h);
        }
    }

    struct CloseCtx {
        pid: u32,
        sent: bool,
    }

    unsafe extern "system" fn enum_close(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut CloseCtx);
        let mut wpid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut wpid));
        if wpid == ctx.pid && IsWindowVisible(hwnd).as_bool() {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            ctx.sent = true;
        }
        BOOL(1)
    }

    /// Envia `WM_CLOSE` a las ventanas visibles del proceso (cierre amable; nunca mata).
    pub fn close_gracefully(pid: u32) -> bool {
        let mut ctx = CloseCtx { pid, sent: false };
        unsafe {
            let _ = EnumWindows(Some(enum_close), LPARAM((&raw mut ctx) as isize));
        }
        ctx.sent
    }

    fn read_hkcu_dword(subkey: PCWSTR, value: PCWSTR) -> Option<u32> {
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, Some(0), KEY_READ, &mut key).is_err() {
                return None;
            }
            let mut kind = REG_DWORD;
            let mut data = 0u32;
            let mut len = std::mem::size_of::<u32>() as u32;
            let ok = RegQueryValueExW(
                key,
                value,
                None,
                Some(&mut kind),
                Some((&raw mut data).cast()),
                Some(&mut len),
            )
            .is_ok();
            let _ = RegCloseKey(key);
            ok.then_some(data)
        }
    }

    /// Lee `AutoGameModeEnabled` del registro (solo lectura). Si no existe la clave, Windows lo tiene activo por defecto.
    pub fn read_game_mode_enabled() -> Option<bool> {
        match read_hkcu_dword(w!("Software\\Microsoft\\GameBar"), w!("AutoGameModeEnabled")) {
            Some(v) => Some(v != 0),
            None => Some(true),
        }
    }

    /// Lee si las notificaciones globales estan silenciadas en Windows.
    pub fn read_quiet_notifications() -> bool {
        read_hkcu_dword(
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings"),
            w!("NOC_GLOBAL_SETTING_TOASTS_ENABLED"),
        ) == Some(0)
    }

    pub fn open_uri(uri: &str) -> Result<(), String> {
        let u = HSTRING::from(uri);
        unsafe {
            let r = ShellExecuteW(None, w!("open"), &u, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
            if r.0 as isize <= 32 {
                return Err(format!("No se pudo abrir {uri}"));
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod win {
    pub fn created_at(_pid: u32) -> u64 { 0 }
    pub fn boost_game(_pid: u32) -> Option<u32> { None }
    pub fn lower_proc(_pid: u32) -> Option<u32> { None }
    pub fn restore_priority(_pid: u32, _prev: u32) {}
    pub fn suspend_and_trim(_pid: u32) -> bool { false }
    pub fn resume_proc(_pid: u32) {}
    pub fn close_gracefully(_pid: u32) -> bool { false }
    pub fn read_game_mode_enabled() -> Option<bool> { None }
    pub fn read_quiet_notifications() -> bool { false }
    pub fn open_uri(_uri: &str) -> Result<(), String> { Err("Solo disponible en Windows".into()) }
}
