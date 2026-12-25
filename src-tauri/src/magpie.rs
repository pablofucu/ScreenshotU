//! Escalado con Magpie en Windows:
//! - Motor integrado (`sidecar`): lanza `VisorMagpie.exe` bajo demanda y lo controla en vivo por Named Pipe,
//!   sin escribir `config.json` ni reiniciar procesos. Solo pide elevacion (UAC) si el juego corre elevado.
//! - Motor externo de respaldo (`external`): localiza `Magpie.exe`, escribe su `config.json` y lo reinicia
//!   con `--magpie-restart` cuando cambia el perfil.

use crate::state::AppState;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use visor_core::games::Game;
use visor_core::magpie;
use visor_core::userdata::MagpiePref;

/// Argumento del modo auxiliar elevado (respaldo externo `Magpie.exe`).
pub const RESTART_ARG: &str = "--magpie-restart";

static SIDECAR_PID: AtomicU32 = AtomicU32::new(0);
static SIDECAR_GEN: AtomicU64 = AtomicU64::new(1);

/// PID del sidecar `VisorMagpie.exe` si esta en marcha (para excluirlo de `quiet::set_children_low`).
pub fn sidecar_pid() -> Option<u32> {
    let pid = SIDECAR_PID.load(Ordering::Relaxed);
    (pid != 0).then_some(pid)
}

/// Lo medido de la ventana de un juego.
#[derive(Debug, Clone)]
pub struct GameWindow {
    pub hwnd: isize,
    pub exe: String,
    pub class: String,
    pub native: (u32, u32),
    pub monitor: (u32, u32),
}

/// Busca `VisorMagpie.exe` empaquetado junto al visor o compilado en desarrollo.
pub fn find_sidecar_binary(resource_dir: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("magpie").join("VisorMagpie.exe"));
            candidates.push(dir.join("VisorMagpie.exe"));
        }
    }
    if let Some(res) = resource_dir {
        candidates.push(res.join("magpie").join("VisorMagpie.exe"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        for base in [cwd.as_path(), cwd.parent().unwrap_or(cwd.as_path())] {
            candidates.push(base.join("sidecar/visor-magpie/dist/win-x64/VisorMagpie.exe"));
            candidates.push(base.join("sidecar/visor-magpie/upstream/bin/x64/Release/VisorMagpie.exe"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// `Magpie.exe` a usar en el modo externo de respaldo: el configurado o, entre el que esta abierto y los de
/// las carpetas habituales, el de version mas alta (a igual version, el usado mas recientemente segun sus registros).
pub fn find_exe(configured: &str) -> Option<PathBuf> {
    let c = configured.trim();
    if !c.is_empty() {
        return Some(PathBuf::from(c)).filter(|p| p.is_file());
    }
    let candidate = |exe: PathBuf| {
        let used = std::fs::metadata(exe.with_file_name("logs").join("magpie.log"))
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        (imp::file_version(&exe), used, exe)
    };
    let mut found: Vec<magpie::Install> = imp::running_exe().into_iter().map(candidate).collect();
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(h) = env("USERPROFILE") {
        roots.extend(["Desktop", "Escritorio", "OneDrive\\Escritorio", "OneDrive\\Desktop", "scoop\\apps", "Downloads"].map(|d| h.join(d)));
    }
    if let Some(o) = env("OneDrive") {
        roots.extend([o.join("Escritorio"), o.join("Desktop")]);
    }
    if let Some(l) = env("LOCALAPPDATA") {
        roots.push(l.join("Programs"));
    }
    for k in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = env(k) {
            roots.push(p);
        }
    }
    for r in roots {
        let Ok(rd) = std::fs::read_dir(&r) else { continue };
        for e in rd.flatten() {
            if !e.file_name().to_string_lossy().to_lowercase().contains("magpie") {
                continue;
            }
            for exe in [e.path().join("Magpie.exe"), e.path().join("current").join("Magpie.exe")] {
                if exe.is_file() {
                    found.push(candidate(exe));
                }
            }
        }
    }
    magpie::newest_install(found)
}

/// `config.json` de esa instalacion de Magpie.
pub fn config_path(exe: &Path) -> Option<PathBuf> {
    let la = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    magpie::config_path(exe, &la)
}

pub fn is_running() -> bool {
    imp::magpie_pids().next().is_some()
}

/// Busca la ventana principal del juego entre sus procesos y la mide.
pub fn find_game_window(pids: &[u32]) -> Option<GameWindow> {
    imp::find_game_window(pids)
}

/// Cierra Magpie (si esta abierto) y lo vuelve a abrir en la bandeja, desde un proceso elevado.
pub fn restart(exe: &Path) -> Result<(), String> {
    imp::restart_elevated(exe)
}

/// Modo auxiliar: si el visor se lanzo con `--magpie-restart <exe>`, reinicia Magpie y devuelve el codigo de salida.
pub fn helper_main() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some(RESTART_ARG) {
        return None;
    }
    let Some(exe) = args.get(2).map(PathBuf::from).filter(|p| p.is_file()) else { return Some(2) };
    imp::kill_magpie();
    let started = std::process::Command::new(&exe).arg("-t").current_dir(exe.parent().unwrap_or(Path::new("."))).spawn();
    Some(if started.is_ok() { 0 } else { 3 })
}

/* ------------------------------------------------------------------ */
/* Eventos y preferencias                                              */
/* ------------------------------------------------------------------ */

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MagpieEvent {
    pub id: String,
    pub message: String,
    pub error: bool,
}

#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MagpieRectEvent {
    pub dest: visor_core::jp::ScreenRect,
    pub monitor: visor_core::jp::ScreenRect,
}

enum Outcome {
    /// Magpie ya estaba al dia (o el juego no lo usa).
    Unchanged,
    /// Se aplico el perfil y el escalado.
    Applied(String),
}

fn pref_of(st: &AppState, id: &str) -> Option<MagpiePref> {
    st.prefs.lock().unwrap().get(id).and_then(|p| p.magpie.clone())
}

fn fg_enabled(st: &AppState, id: &str) -> bool {
    st.prefs.lock().unwrap().get(id).and_then(|p| p.framegen.as_ref()).is_some_and(|fg| fg.enabled())
}

fn backend_of(st: &AppState) -> String {
    st.config.lock().unwrap().magpie_backend.clone()
}

fn store_pref(st: &AppState, id: &str, f: impl FnOnce(&mut MagpiePref)) {
    let mut p = st.prefs.lock().unwrap();
    if let Some(m) = p.get_mut(id).and_then(|t| t.magpie.as_mut()) {
        f(m);
        crate::state::log_db_err("preferencias de Magpie", st.db.with(|c| visor_core::db::data::pref_save(c, id, p.get(id))));
    }
}

fn emit_status(app: &AppHandle, id: &str, message: String, error: bool) {
    let _ = app.emit("magpie-status", MagpieEvent { id: id.to_string(), message, error });
}

/* ------------------------------------------------------------------ */
/* Modo externo de respaldo (config.json + Magpie.exe)                */
/* ------------------------------------------------------------------ */

fn sync_external(st: &AppState, game: &Game, ensure_running: bool, target: magpie::Target) -> Result<Outcome, String> {
    let Some(pref) = pref_of(st, &game.id) else { return Ok(Outcome::Unchanged) };
    let enabled = pref.enabled() && !fg_enabled(st, &game.id);
    if !enabled && !pref.managed {
        return Ok(Outcome::Unchanged);
    }
    let configured = st.config.lock().unwrap().magpie_exe.clone();
    let exe = find_exe(&configured).ok_or("No se encuentra Magpie.exe: indica su ruta en Ajustes")?;
    let cfg_path = config_path(&exe).ok_or("No se encuentra la configuracion de Magpie: abrelo una vez a mano")?;
    let mut cfg = magpie::load(&cfg_path).map_err(|e| e.to_string())?;
    let (changed, summary) = if enabled {
        let (Some(native), Some(monitor), Some(class), Some(wexe)) = (pref.native, pref.monitor, pref.class.clone(), pref.exe.clone()) else {
            return Ok(Outcome::Unchanged);
        };
        let plan = magpie::choose(native, monitor, magpie::forced_scale(&pref.mode), magpie::has_cunny(&exe), target);
        (magpie::apply(&mut cfg, &wexe, &class, &game.name, &plan), plan.summary(native))
    } else {
        let changed = pref.exe.as_deref().map(|e| magpie::disable(&mut cfg, e)).unwrap_or(false);
        (changed, "escalado desactivado".to_string())
    };
    if changed {
        magpie::save(&cfg_path, &cfg).map_err(|e| e.to_string())?;
    }
    let s2 = summary.clone();
    store_pref(st, &game.id, |m| {
        m.summary = enabled.then_some(s2);
        m.managed = enabled;
    });
    if changed {
        restart(&exe)?;
        return Ok(Outcome::Applied(summary));
    }
    let other_copy = imp::running_exe().map(|r| !r.as_os_str().eq_ignore_ascii_case(exe.as_os_str())).unwrap_or(false);
    if enabled && ensure_running && (!is_running() || other_copy) {
        restart(&exe)?;
    }
    Ok(Outcome::Unchanged)
}

/* ------------------------------------------------------------------ */
/* Medicion y coordinacion con follow_game                            */
/* ------------------------------------------------------------------ */

/// Espera a que la ventana del juego este en primer plano y estable (3 s con el mismo tamano) y la mide.
fn measure(pids: &Arc<Mutex<Vec<u32>>>, timeout: Duration) -> Option<GameWindow> {
    let t = Instant::now();
    let mut last: Option<(GameWindow, Instant)> = None;
    while t.elapsed() < timeout {
        std::thread::sleep(Duration::from_millis(700));
        let list = pids.lock().unwrap().clone();
        if list.is_empty() || !imp::foreground_in(&list) {
            continue;
        }
        let Some(w) = find_game_window(&list) else { continue };
        match &last {
            Some((p, since)) if p.hwnd == w.hwnd && p.native == w.native && p.class == w.class => {
                if since.elapsed() >= Duration::from_secs(3) {
                    return Some(w);
                }
            }
            _ => last = Some((w, Instant::now())),
        }
    }
    None
}

/// Asegura que la ventana este asentada en `target_device` (si hay) antes de medir el monitor definitivo.
fn settle_window_monitor(mut w: GameWindow, pids: &[u32], target_device: Option<&str>) -> GameWindow {
    let Some(dev) = target_device else { return w };
    let deadline = Instant::now() + Duration::from_millis(1600);
    while Instant::now() < deadline {
        if crate::display::of_window(w.hwnd).is_some_and(|m| m.device.eq_ignore_ascii_case(dev)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if crate::display::of_window(w.hwnd).is_some_and(|m| !m.device.eq_ignore_ascii_case(dev)) {
        crate::display::move_to_monitor(w.hwnd, dev);
        std::thread::sleep(Duration::from_millis(150));
    }
    find_game_window(pids).unwrap_or_else(|| {
        if let Some(m) = crate::display::of_window(w.hwnd) {
            w.monitor = m.size();
        }
        w
    })
}

/* ------------------------------------------------------------------ */
/* Sidecar integrado (VisorMagpie.exe por Named Pipe)                 */
/* ------------------------------------------------------------------ */

static SIDE_MGR: OnceLock<Mutex<SidecarState>> = OnceLock::new();

fn side_mgr() -> &'static Mutex<SidecarState> {
    SIDE_MGR.get_or_init(|| Mutex::new(SidecarState::default()))
}

#[derive(Default)]
struct SidecarState {
    running: Option<imp::RunningSidecar>,
    has_cunny: bool,
    elevated: bool,
    scaling_state: String,
    active_game_id: Option<String>,
    pending_uac: bool,
    last_error: Option<String>,
    reader_overlay_active: bool,
    exempt_overlay_hwnd: u64,
    scaled_rect: Option<(visor_core::jp::ScreenRect, visor_core::jp::ScreenRect)>,
}

/// Registra si el overlay nativo de lectura japonesa esta activo y su HWND exento de cortar el escalado.
/// Si el sidecar `VisorMagpie.exe` esta en marcha, actualiza la exencion en vivo por Named Pipe.
pub fn set_reader_overlay_state(active: bool, exempt_hwnd: u64) {
    let hwnd = if active { exempt_hwnd } else { 0 };
    if let Ok(mut m) = side_mgr().lock() {
        m.reader_overlay_active = active;
        m.exempt_overlay_hwnd = hwnd;
    }
    imp::sidecar_set_exempt_hwnd(hwnd);
}

/// Devuelve el rectangulo fisico efectivo `(area_escalada, monitor)` si Magpie esta escalando ahora mismo.
/// Prioriza el evento IPC en vivo del sidecar y recurre a las propiedades `Magpie.Dest*` de la ventana escalada.
pub fn active_scaled_rect() -> Option<(visor_core::jp::ScreenRect, visor_core::jp::ScreenRect)> {
    if let Ok(m) = side_mgr().lock() {
        if m.scaling_state == "scaling" {
            if let Some(pair) = m.scaled_rect {
                return Some(pair);
            }
        }
    }
    imp::read_magpie_window_rect()
}

fn game_is_novel(st: &AppState, game_id: &str) -> bool {
    st.games
        .lock()
        .unwrap()
        .iter()
        .find(|g| g.id == game_id)
        .is_some_and(|g| g.platform == visor_core::config::NOVELS_PLATFORM || g.platform == "vn")
}

fn game_uses_reader_overlay(st: &AppState, game_id: &str) -> bool {
    let is_jvn = st
        .games
        .lock()
        .unwrap()
        .iter()
        .find(|g| g.id == game_id)
        .is_some_and(|g| g.platform == visor_core::config::NOVELS_PLATFORM);
    if !is_jvn {
        return false;
    }
    crate::reader::overlay::should_use_overlay(st)
}

fn start_sidecar_for_window(app: &AppHandle, game_id: &str, w: &GameWindow, target: magpie::Target) -> Result<Option<String>, String> {
    let st = app.state::<AppState>();
    let Some(pref) = pref_of(&st, game_id) else { return Ok(None) };
    if !pref.enabled() || fg_enabled(&st, game_id) {
        stop_if_running();
        return Ok(None);
    }

    if is_running() {
        // Si Magpie.exe externo quedo abierto de antes, intentamos cerrarlo sin pedir UAC para que no choque con el sidecar.
        let _ = imp::try_close_external_magpie_non_elevated();
        if imp::external_scaling_window_open() {
            return Err(
                "Magpie.exe externo ya está escalando y choca con VisorMagpie (sidecar): ciérralo desde la bandeja y quítalo del inicio de Windows"
                    .into(),
            );
        }
    }

    let res_dir = app.path().resource_dir().ok();
    let exe = find_sidecar_binary(res_dir.as_deref())
        .ok_or_else(|| "No se encuentra VisorMagpie.exe (compila el sidecar o usa el modo externo de respaldo)".to_string())?;
    let cunny = magpie::has_cunny(&exe);

    let native = if magpie::should_accept_native(pref.native, w.native) {
        w.native
    } else {
        pref.native.unwrap_or(w.native)
    };
    let plan = magpie::choose(native, w.monitor, magpie::forced_scale(&pref.mode), cunny, target);
    let summary = plan.summary(native);

    store_pref(&st, game_id, |m| {
        m.native = Some(native);
        m.monitor = Some(w.monitor);
        m.class = Some(w.class.clone());
        m.exe = Some(w.exe.clone());
        m.summary = Some(summary.clone());
        m.managed = false;
    });

    let (ov_active, exempt_hwnd) = {
        let m = side_mgr().lock().unwrap();
        (m.reader_overlay_active, m.exempt_overlay_hwnd)
    };
    let use_reader_overlay = ov_active || game_uses_reader_overlay(&st, game_id);
    let is_novel = game_is_novel(&st, game_id);
    let max_fps = crate::display::refresh_rate(w.hwnd);
    let Some(options) = plan.to_sidecar_options_tuned(
        use_reader_overlay,
        (exempt_hwnd != 0).then_some(exempt_hwnd),
        is_novel,
        max_fps,
    ) else {
        stop_if_running();
        return Ok(Some(summary));
    };

    imp::sidecar_start(app, &exe, game_id, w.hwnd as u64, options)?;
    Ok(Some(summary))
}

/// Para el escalado activo sin cerrar el proceso sidecar (p. ej. antes de mover ventana o matar juego).
pub fn stop_if_running() {
    imp::sidecar_stop();
}

/// Se llama cuando termina la partida: detiene el escalado y cierra el sidecar para no consumir recursos en reposo.
pub fn on_game_exit() {
    shutdown();
}

/// Cierra limpiamente el sidecar `VisorMagpie.exe` si esta activo (al salir del visor o en panico).
pub fn shutdown() {
    imp::sidecar_shutdown();
}

/// Reaplica el modo de Magpie en caliente si el juego modificado esta abierto ahora mismo.
pub fn on_mode_changed(app: AppHandle, game_id: String) {
    let st = app.state::<AppState>();
    if backend_of(&st) != magpie::BACKEND_SIDECAR {
        return;
    }
    let active = st.active.lock().unwrap().clone();
    let Some(act) = active.filter(|a| a.id == game_id) else { return };
    let Some(pref) = pref_of(&st, &game_id) else { return };
    if !pref.enabled() || fg_enabled(&st, &game_id) {
        stop_if_running();
        return;
    }
    let pids = act.pids.lock().unwrap().clone();
    let Some(w) = find_game_window(&pids) else { return };
    stop_if_running();
    std::thread::sleep(Duration::from_millis(80));
    let target = if crate::stream::is_tablet_streaming() {
        magpie::Target::Tablet
    } else {
        magpie::Target::Pc
    };
    match start_sidecar_for_window(&app, &act.id, &w, target) {
        Ok(Some(s)) => emit_status(&app, &act.id, format!("Magpie: {s}"), false),
        Ok(None) => {}
        Err(e) => emit_status(&app, &act.id, e, true),
    }
}

/// Recalcula y reaplica el escalado cuando la partida ya abierta reconecta entre PC y tablet.
pub fn on_stream_reconnected(app: AppHandle, is_tablet: bool) {
    let st = app.state::<AppState>();
    if backend_of(&st) != magpie::BACKEND_SIDECAR {
        return;
    }
    let active = st.active.lock().unwrap().clone();
    let Some(act) = active else { return };
    let Some(pref) = pref_of(&st, &act.id) else { return };
    if !pref.enabled() || fg_enabled(&st, &act.id) {
        stop_if_running();
        return;
    }

    stop_if_running();
    std::thread::sleep(Duration::from_millis(120));

    let target_dev = if is_tablet {
        crate::display::virtual_monitor().map(|m| m.device)
    } else {
        app.get_webview_window("main")
            .and_then(|w| w.hwnd().ok())
            .and_then(|h| crate::display::of_window(h.0 as isize))
            .map(|m| m.device)
            .or_else(|| crate::display::monitors().into_iter().find(|m| m.primary).map(|m| m.device))
    };

    let pids = act.pids.lock().unwrap().clone();
    let Some(mut w) = find_game_window(&pids) else { return };
    if let Some(dev) = target_dev.as_deref() {
        w = settle_window_monitor(w, &pids, Some(dev));
    }
    let target = if is_tablet { magpie::Target::Tablet } else { magpie::Target::Pc };
    match start_sidecar_for_window(&app, &act.id, &w, target) {
        Ok(Some(s)) => emit_status(&app, &act.id, format!("Magpie: {s}"), false),
        Ok(None) => {}
        Err(e) => emit_status(&app, &act.id, e, true),
    }
}

/// Hilo de Magpie de una partida:
/// - Con el sidecar integrado (`sidecar`): espera a que la ventana aparezca estable y en su monitor destino,
///   y arranca el escalado en vivo por Named Pipe sin tocar `config.json`.
/// - Con el respaldo externo (`external`): aplica el perfil en `config.json` y mide para corregir si cambio.
pub fn on_launch(
    app: AppHandle,
    game: Game,
    pids: Arc<Mutex<Vec<u32>>>,
    monitor: Option<(u32, u32)>,
    target_device: Option<String>,
    target: magpie::Target,
) {
    let st = app.state::<AppState>();
    let use_sidecar = backend_of(&st) != magpie::BACKEND_EXTERNAL;
    let Some(mut pref) = pref_of(&st, &game.id) else { return };

    if fg_enabled(&st, &game.id) {
        if !use_sidecar && pref.managed {
            let _ = sync_external(&st, &game, false, target);
        }
        return;
    }

    if !use_sidecar {
        if !pref.enabled() && !pref.managed {
            return;
        }
        if let Some(m) = monitor.filter(|m| pref.enabled() && pref.monitor != Some(*m)) {
            store_pref(&st, &game.id, |p| p.monitor = Some(m));
            pref.monitor = Some(m);
        }
        let report = |r: Result<Outcome, String>| match r {
            Ok(Outcome::Applied(s)) => emit_status(&app, &game.id, format!("Magpie: {s}"), false),
            Ok(Outcome::Unchanged) => {}
            Err(e) => emit_status(&app, &game.id, e, true),
        };
        report(sync_external(&st, &game, true, target));
        if !pref.enabled() {
            return;
        }
        let Some(w) = measure(&pids, Duration::from_secs(120)) else { return };
        let native = if magpie::should_accept_native(pref.native, w.native) {
            w.native
        } else {
            pref.native.unwrap_or(w.native)
        };
        let same = pref.native == Some(native)
            && pref.monitor == Some(w.monitor)
            && pref.class.as_deref() == Some(w.class.as_str())
            && pref.exe.as_deref().map(|e| e.eq_ignore_ascii_case(&w.exe)).unwrap_or(false);
        if same {
            return;
        }
        store_pref(&st, &game.id, |m| {
            m.native = Some(native);
            m.monitor = Some(w.monitor);
            m.class = Some(w.class.clone());
            m.exe = Some(w.exe.clone());
        });
        report(sync_external(&st, &game, true, target));
        return;
    }

    if !pref.enabled() {
        return;
    }
    let Some(w) = measure(&pids, Duration::from_secs(120)) else { return };
    let list = pids.lock().unwrap().clone();
    let w = settle_window_monitor(w, &list, target_device.as_deref());
    match start_sidecar_for_window(&app, &game.id, &w, target) {
        Ok(Some(s)) => emit_status(&app, &game.id, format!("Magpie: {s}"), false),
        Ok(None) => {}
        Err(e) => emit_status(&app, &game.id, e, true),
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MagpieStatus {
    /// Ruta del ejecutable usado (`VisorMagpie.exe` o `Magpie.exe`, `""` si no se encuentra).
    pub exe: String,
    pub running: bool,
    /// Estan los modelos CuNNy2 (los mejores para novelas visuales).
    pub cunny: bool,
    /// Motor activo: `"sidecar"` o `"external"`.
    pub backend: String,
    /// `true` cuando el modo es `sidecar` pero sigue abierto un `Magpie.exe` externo que puede chocar.
    pub external_running: bool,
}

fn sidecar_error_message(code: &str, external_conflict: bool) -> String {
    match code {
        "ScalingFailedGeneral" if external_conflict => {
            "Magpie: Magpie.exe externo está abierto y choca con VisorMagpie (ciérralo desde la bandeja)".into()
        }
        "ScalingFailedGeneral" => "Magpie: error de inicialización al escalar (revisa visor-magpie.log)".into(),
        "CaptureFailed" => "Magpie: no se pudo capturar la ventana del juego".into(),
        "InvalidSourceWindow" => "Magpie: ventana del juego no válida para escalar".into(),
        "Maximized" => "Magpie: la ventana está maximizada o en pantalla completa".into(),
        "CreateFenceFailed" => "Magpie: la GPU no soporta CreateFence".into(),
        _ => format!("Magpie: {code}"),
    }
}

pub fn status(configured: &str, backend: &str, resource_dir: Option<&Path>) -> MagpieStatus {
    if backend == magpie::BACKEND_EXTERNAL {
        let exe = find_exe(configured);
        return MagpieStatus {
            cunny: exe.as_deref().map(magpie::has_cunny).unwrap_or(false),
            exe: exe.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            running: is_running(),
            backend: magpie::BACKEND_EXTERNAL.into(),
            external_running: false,
        };
    }
    let exe = find_sidecar_binary(resource_dir);
    MagpieStatus {
        cunny: exe.as_deref().map(magpie::has_cunny).unwrap_or(false),
        exe: exe.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        running: sidecar_pid().is_some(),
        backend: magpie::BACKEND_SIDECAR.into(),
        external_running: is_running(),
    }
}

/* ------------------------------------------------------------------ */
/* Implementacion Windows                                             */
/* ------------------------------------------------------------------ */

#[cfg(windows)]
mod imp {
    use super::{side_mgr, GameWindow, SIDECAR_GEN, SIDECAR_PID};
    use crate::state::AppState;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::Ordering;
    use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Manager};
    use visor_core::magpie::{SidecarCommand, SidecarEvent, SidecarStartOptions};
    use windows::core::{BOOL, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_CANCELLED, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HWND, LPARAM, RECT, WAIT_OBJECT_0,
    };
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, ReadFile, VerQueryValueW, WriteFile, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
        VS_FIXEDFILEINFO,
    };
    use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, ResetEvent, SetEvent, TerminateProcess,
        WaitForMultipleObjects, WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        PROCESS_TERMINATE,
    };
    use windows::Win32::UI::HiDpi::{GetWindowDpiAwarenessContext, SetThreadDpiAwarenessContext};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetClientRect, GetForegroundWindow, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        GW_OWNER, SW_HIDE,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    static PIPE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    struct RawHandle(HANDLE);
    unsafe impl Send for RawHandle {}
    unsafe impl Sync for RawHandle {}
    impl Drop for RawHandle {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    struct JobGuard(HANDLE);
    unsafe impl Send for JobGuard {}
    unsafe impl Sync for JobGuard {}
    impl Drop for JobGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    fn attach_kill_on_close_job(child: &Child) -> Option<JobGuard> {
        unsafe {
            let job = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .is_err()
            {
                let _ = CloseHandle(job);
                return None;
            }
            let proc_handle = HANDLE(child.as_raw_handle());
            let _ = AssignProcessToJobObject(job, proc_handle);
            Some(JobGuard(job))
        }
    }

    pub struct RunningSidecar {
        pipe: Arc<RawHandle>,
        write_lock: Mutex<()>,
        stop_event: Arc<RawHandle>,
        reader: Option<std::thread::JoinHandle<()>>,
        child: Option<Child>,
        pid: u32,
        elevated: bool,
        _job: Option<JobGuard>,
    }

    impl RunningSidecar {
        fn is_alive(&mut self) -> bool {
            if let Some(c) = self.child.as_mut() {
                return matches!(c.try_wait(), Ok(None));
            }
            if self.pid != 0 {
                return crate::quiet::pid_alive(self.pid) == Some(true);
            }
            false
        }

        fn send_cmd(&self, cmd: &SidecarCommand) -> Result<(), String> {
            thread_local! {
                static WRITE_EV: std::cell::RefCell<Option<RawHandle>> = const { std::cell::RefCell::new(None) };
            }
            let mut line = serde_json::to_string(cmd).map_err(|e| e.to_string())?;
            line.push('\n');
            let _g = self.write_lock.lock().unwrap();
            unsafe {
                let ev = WRITE_EV.with(|slot| -> Result<HANDLE, String> {
                    let mut opt = slot.borrow_mut();
                    if let Some(h) = opt.as_ref() {
                        let _ = ResetEvent(h.0);
                        return Ok(h.0);
                    }
                    let h = CreateEventW(None, true, false, None).map_err(|e| e.to_string())?;
                    *opt = Some(RawHandle(h));
                    Ok(h)
                })?;
                let mut ov = OVERLAPPED { hEvent: ev, ..Default::default() };
                let bytes = line.as_bytes();
                let mut written = 0u32;
                if let Err(e) = WriteFile(self.pipe.0, Some(bytes), Some(&mut written), Some(&mut ov)) {
                    if e.code() != ERROR_IO_PENDING.to_hresult() {
                        return Err(format!("Error enviando orden al sidecar: {e}"));
                    }
                    GetOverlappedResult(self.pipe.0, &ov, &mut written, true)
                        .map_err(|e2| format!("Error completando escritura al sidecar: {e2}"))?;
                }
            }
            Ok(())
        }

        fn close(&mut self) {
            let _ = self.send_cmd(&SidecarCommand::Shutdown);
            unsafe {
                let _ = SetEvent(self.stop_event.0);
                let _ = CancelIoEx(self.pipe.0, None);
            }
            if let Some(h) = self.reader.take() {
                let _ = h.join();
            }
            if let Some(mut c) = self.child.take() {
                let t0 = Instant::now();
                while t0.elapsed() < Duration::from_millis(1200) {
                    if matches!(c.try_wait(), Ok(Some(_))) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
                let _ = c.kill();
                let _ = c.wait();
            } else if self.pid != 0 {
                let t0 = Instant::now();
                while t0.elapsed() < Duration::from_millis(1200) {
                    if crate::quiet::pid_alive(self.pid) != Some(true) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(40));
                }
            }
        }
    }

    /// Señal de respuesta del sidecar tras enviar `start`: evita dormir 250 ms fijos cuando ya ha respondido.
    static START_SIGNAL: OnceLock<(Mutex<u64>, Condvar)> = OnceLock::new();

    fn start_signal() -> &'static (Mutex<u64>, Condvar) {
        START_SIGNAL.get_or_init(|| (Mutex::new(0), Condvar::new()))
    }

    fn notify_start_signal(gen: u64) {
        if let Ok(mut g) = start_signal().0.lock() {
            if gen >= *g {
                *g = gen;
                start_signal().1.notify_all();
            }
        }
    }

    fn spawn_sidecar_process(app: &AppHandle, exe: &Path, elevated: bool) -> Result<RunningSidecar, String> {
        let st = app.state::<AppState>();
        let cache_dir = st.cache_dir.join("magpie");
        let logs_dir = st.config_dir.join("logs");
        let _ = std::fs::create_dir_all(&cache_dir);
        let _ = std::fs::create_dir_all(&logs_dir);

        let my_pid = std::process::id();
        let seq = PIPE_SEQ.fetch_add(1, Ordering::Relaxed);
        let pipe_name = format!(r"\\.\pipe\visor-magpie-{my_pid}-{seq}");
        let pipe_w = wide(&pipe_name);

        let pipe = unsafe {
            let h = CreateNamedPipeW(
                PCWSTR(pipe_w.as_ptr()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                65536,
                65536,
                0,
                None,
            );
            if h.is_invalid() {
                return Err("No se pudo crear el canal IPC de Magpie".into());
            }
            Arc::new(RawHandle(h))
        };

        let conn_ev = unsafe { CreateEventW(None, true, false, None).map_err(|e| e.to_string())? };
        let _conn_guard = RawHandle(conn_ev);
        let mut conn_ov = OVERLAPPED { hEvent: conn_ev, ..Default::default() };
        let already_connected = unsafe {
            match ConnectNamedPipe(pipe.0, Some(&mut conn_ov)) {
                Ok(()) => true,
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => true,
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => false,
                Err(e) => return Err(format!("ConnectNamedPipe fallo: {e}")),
            }
        };

        let args_vec = [
            "--pipe".to_string(),
            pipe_name.clone(),
            "--cache-dir".to_string(),
            cache_dir.to_string_lossy().into_owned(),
            "--logs-dir".to_string(),
            logs_dir.to_string_lossy().into_owned(),
            "--parent-pid".to_string(),
            my_pid.to_string(),
        ];

        let mut child: Option<Child> = None;
        let mut job: Option<JobGuard> = None;
        let mut pid: u32 = 0;

        if !elevated {
            let mut cmd = Command::new(exe);
            cmd.args(&args_vec).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            cmd.creation_flags(CREATE_NO_WINDOW);
            if let Some(dir) = exe.parent() {
                cmd.current_dir(dir);
            }
            let c = cmd.spawn().map_err(|e| format!("No se pudo lanzar VisorMagpie: {e}"))?;
            pid = c.id();
            job = attach_kill_on_close_job(&c);
            SIDECAR_PID.store(pid, Ordering::Relaxed);
            child = Some(c);
        } else {
            let joined = args_vec
                .iter()
                .map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() })
                .collect::<Vec<_>>()
                .join(" ");
            let file_w = wide(&exe.to_string_lossy());
            let params_w = wide(&joined);
            let dir_w = exe.parent().map(|d| wide(&d.to_string_lossy()));
            let verb_w = wide("runas");
            let mut info = SHELLEXECUTEINFOW {
                cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                lpVerb: PCWSTR(verb_w.as_ptr()),
                lpFile: PCWSTR(file_w.as_ptr()),
                lpParameters: PCWSTR(params_w.as_ptr()),
                lpDirectory: dir_w.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
                nShow: SW_HIDE.0,
                ..Default::default()
            };
            unsafe {
                if let Err(e) = ShellExecuteExW(&mut info) {
                    return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
                        "No se dio permiso para escalar un juego elevado".into()
                    } else {
                        format!("No se pudo lanzar VisorMagpie elevado: {e}")
                    });
                }
            }
        }

        if !already_connected {
            let waited = unsafe { WaitForSingleObject(conn_ev, 8_000) };
            if waited != WAIT_OBJECT_0 {
                if let Some(mut c) = child.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                SIDECAR_PID.store(0, Ordering::Relaxed);
                return Err("VisorMagpie tardo demasiado en conectar el canal IPC".into());
            }
            let mut unused = 0u32;
            unsafe {
                GetOverlappedResult(pipe.0, &conn_ov, &mut unused, false)
                    .map_err(|e| format!("Error conectando con VisorMagpie: {e}"))?;
            }
        }

        if pid == 0 {
            let mut client_pid = 0u32;
            if unsafe { GetNamedPipeClientProcessId(pipe.0, &mut client_pid) }.is_ok() && client_pid != 0 {
                pid = client_pid;
                SIDECAR_PID.store(pid, Ordering::Relaxed);
            }
        }

        let stop_event = Arc::new(RawHandle(unsafe {
            CreateEventW(None, true, false, None).map_err(|e| e.to_string())?
        }));

        let (ready_tx, ready_rx) = mpsc::channel::<Result<bool, String>>();
        let pipe_r = Arc::clone(&pipe);
        let stop_r = Arc::clone(&stop_event);
        let app_r = app.clone();

        let reader = std::thread::Builder::new()
            .name("magpie-sidecar-ipc".into())
            .spawn(move || {
                let Ok(read_ev_h) = (unsafe { CreateEventW(None, true, false, None) }) else { return };
                let read_ev = RawHandle(read_ev_h);
                let mut ready_tx = Some(ready_tx);
                let mut pending = String::new();
                let mut buf = [0u8; 4096];
                let waits = [read_ev.0, stop_r.0];

                loop {
                    unsafe {
                        let _ = ResetEvent(read_ev.0);
                    }
                    let mut ov = OVERLAPPED { hEvent: read_ev.0, ..Default::default() };
                    let mut read_bytes = 0u32;
                    let ok = unsafe { ReadFile(pipe_r.0, Some(&mut buf), Some(&mut read_bytes), Some(&mut ov)) };
                    if let Err(e) = ok {
                        if e.code() != ERROR_IO_PENDING.to_hresult() {
                            break;
                        }
                        let res = unsafe { WaitForMultipleObjects(&waits, false, u32::MAX) };
                        if res != WAIT_OBJECT_0 {
                            break;
                        }
                        if unsafe { GetOverlappedResult(pipe_r.0, &ov, &mut read_bytes, false) }.is_err() {
                            break;
                        }
                    }
                    if read_bytes == 0 {
                        break;
                    }
                    pending.push_str(&String::from_utf8_lossy(&buf[..read_bytes as usize]));
                    while let Some(pos) = pending.find('\n') {
                        let line = pending[..pos].trim().to_string();
                        pending.drain(..=pos);
                        if line.is_empty() {
                            continue;
                        }
                        let Ok(ev) = serde_json::from_str::<SidecarEvent>(&line) else { continue };
                        match ev {
                            SidecarEvent::Ready { has_cunny, cache_enabled, .. } => {
                                if cache_enabled == Some(false) {
                                    crate::quickmenu::log("magpie: cache de shaders desactivada (fallo la junction NTFS)");
                                }
                                if let Some(tx) = ready_tx.take() {
                                    let _ = tx.send(Ok(has_cunny));
                                }
                            }
                            SidecarEvent::State { gen, state } => {
                                let cur_gen = SIDECAR_GEN.load(Ordering::Relaxed);
                                if gen == 0 || gen >= cur_gen.saturating_sub(1) {
                                    let notify = state == "scaling";
                                    if let Ok(mut m) = side_mgr().lock() {
                                        if state == "idle" {
                                            m.scaled_rect = None;
                                        }
                                        m.scaling_state = state;
                                    }
                                    if notify && gen != 0 {
                                        notify_start_signal(gen);
                                    }
                                }
                            }
                            SidecarEvent::Rect { gen, dest, monitor } => {
                                let cur_gen = SIDECAR_GEN.load(Ordering::Relaxed);
                                if gen == 0 || gen >= cur_gen.saturating_sub(1) {
                                    let d = dest.to_screen_rect();
                                    let mon = monitor.to_screen_rect();
                                    if d.is_valid() && mon.is_valid() {
                                        if let Ok(mut m) = side_mgr().lock() {
                                            m.scaled_rect = Some((d, mon));
                                        }
                                        let _ = tauri::Emitter::emit(
                                            &app_r,
                                            "magpie-rect",
                                            super::MagpieRectEvent { dest: d, monitor: mon },
                                        );
                                    }
                                }
                            }
                            SidecarEvent::Error { gen, code, message } => {
                                let cur_gen = SIDECAR_GEN.load(Ordering::Relaxed);
                                if gen != 0 && gen < cur_gen {
                                    continue;
                                }
                                let game_id = {
                                    let mut m = side_mgr().lock().unwrap();
                                    if code == "LowIntegrityLevel" {
                                        m.pending_uac = true;
                                    }
                                    m.last_error = Some(format!("{code}: {message}"));
                                    m.active_game_id.clone()
                                };
                                if code != "LowIntegrityLevel" {
                                    if let Some(id) = game_id {
                                        let conflict = external_scaling_window_open() || super::is_running();
                                        super::emit_status(&app_r, &id, super::sidecar_error_message(&code, conflict), true);
                                    }
                                }
                                if gen != 0 {
                                    notify_start_signal(gen);
                                }
                            }
                        }
                    }
                }
                if let Some(tx) = ready_tx.take() {
                    let _ = tx.send(Err("VisorMagpie cerro el canal IPC antes de estar listo".into()));
                }
            })
            .map_err(|e| e.to_string())?;

        let has_cunny = match ready_rx.recv_timeout(Duration::from_secs(6)) {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => {
                let mut tmp = RunningSidecar {
                    pipe,
                    write_lock: Mutex::new(()),
                    stop_event,
                    reader: Some(reader),
                    child,
                    pid,
                    elevated,
                    _job: job,
                };
                tmp.close();
                SIDECAR_PID.store(0, Ordering::Relaxed);
                return Err(e);
            }
            Err(_) => {
                let mut tmp = RunningSidecar {
                    pipe,
                    write_lock: Mutex::new(()),
                    stop_event,
                    reader: Some(reader),
                    child,
                    pid,
                    elevated,
                    _job: job,
                };
                tmp.close();
                SIDECAR_PID.store(0, Ordering::Relaxed);
                return Err("VisorMagpie no respondio a tiempo al arrancar".into());
            }
        };

        if let Ok(mut m) = side_mgr().lock() {
            m.has_cunny = has_cunny;
            m.elevated = elevated;
            m.pending_uac = false;
            m.last_error = None;
        }

        Ok(RunningSidecar {
            pipe,
            write_lock: Mutex::new(()),
            stop_event,
            reader: Some(reader),
            child,
            pid,
            elevated,
            _job: job,
        })
    }

    pub fn sidecar_start(
        app: &AppHandle,
        exe: &Path,
        game_id: &str,
        hwnd: u64,
        options: SidecarStartOptions,
    ) -> Result<(), String> {
        let mut need_elevated = false;
        for attempt in 0..2 {
            let gen = SIDECAR_GEN.fetch_add(1, Ordering::Relaxed) + 1;
            {
                let mut m = side_mgr().lock().unwrap();
                let alive = m.running.as_mut().is_some_and(|r| r.is_alive() && (!need_elevated || r.elevated));
                if !alive {
                    if let Some(mut old) = m.running.take() {
                        old.close();
                    }
                    SIDECAR_PID.store(0, Ordering::Relaxed);
                    drop(m);
                    let spawned = spawn_sidecar_process(app, exe, need_elevated)?;
                    let mut m2 = side_mgr().lock().unwrap();
                    m2.running = Some(spawned);
                    m2.active_game_id = Some(game_id.to_string());
                    m2.pending_uac = false;
                    m2.last_error = None;
                    let cmd = SidecarCommand::Start {
                        gen,
                        hwnd,
                        force: true,
                        options: options.clone(),
                    };
                    if let Some(r) = m2.running.as_ref() {
                        r.send_cmd(&cmd)?;
                    }
                } else {
                    m.active_game_id = Some(game_id.to_string());
                    m.pending_uac = false;
                    m.last_error = None;
                    let cmd = SidecarCommand::Start {
                        gen,
                        hwnd,
                        force: true,
                        options: options.clone(),
                    };
                    if let Some(r) = m.running.as_ref() {
                        r.send_cmd(&cmd)?;
                    }
                }
            }

            // Esperar confirmacion del sidecar (State::scaling o Error) con limite de 250 ms.
            {
                let (lock, cvar) = start_signal();
                let deadline = Instant::now() + Duration::from_millis(250);
                let mut seen = lock.lock().unwrap();
                while *seen < gen {
                    let rem = deadline.saturating_duration_since(Instant::now());
                    if rem.is_zero() {
                        break;
                    }
                    let (g2, res) = cvar.wait_timeout(seen, rem).unwrap_or_else(|e| e.into_inner());
                    seen = g2;
                    if res.timed_out() {
                        break;
                    }
                }
            }
            let uac = side_mgr().lock().unwrap().pending_uac;
            if uac && attempt == 0 && !need_elevated {
                need_elevated = true;
                continue;
            }
            if uac {
                return Err("El juego corre como administrador y Magpie no tiene permiso para escalarlo".into());
            }
            return Ok(());
        }
        Ok(())
    }

    pub fn sidecar_set_exempt_hwnd(hwnd: u64) {
        if let Ok(mut m) = side_mgr().lock() {
            if let Some(r) = m.running.as_mut() {
                if r.is_alive() {
                    let _ = r.send_cmd(&SidecarCommand::SetExemptHwnd { hwnd });
                }
            }
        }
    }

    /// Comprueba si ya existe una ventana de escalado `Window_Magpie_*` perteneciente a un proceso ajeno al sidecar.
    pub fn external_scaling_window_open() -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsWindowVisible};
        let cls = wide("Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22");
        let Ok(hwnd) = (unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) }) else {
            return false;
        };
        if hwnd.0.is_null() || unsafe { !IsWindowVisible(hwnd).as_bool() } {
            return false;
        }
        let owner = pid_of(hwnd);
        owner != 0 && Some(owner) != super::sidecar_pid()
    }

    /// Intenta cerrar `Magpie.exe` externo si no esta elevado (sin pedir UAC). Devuelve `true` si no queda ninguno.
    pub fn try_close_external_magpie_non_elevated() -> bool {
        let pids: Vec<u32> = magpie_pids().collect();
        if pids.is_empty() {
            return true;
        }
        let mut closed_any = false;
        for pid in pids {
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                    let _ = TerminateProcess(h, 0);
                    let _ = WaitForSingleObject(h, 1500);
                    let _ = CloseHandle(h);
                    closed_any = true;
                }
            }
        }
        if closed_any {
            std::thread::sleep(Duration::from_millis(120));
        }
        magpie_pids().next().is_none()
    }

    /// Lee `Magpie.DestLeft/Top/Right/Bottom` de una ventana activa de Magpie (respaldo externo o antes del evento IPC).
    pub fn read_magpie_window_rect() -> Option<(visor_core::jp::ScreenRect, visor_core::jp::ScreenRect)> {
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetPropW, GetWindowRect, IsWindowVisible};
        let cls = wide("Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22");
        let hwnd = unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) }.ok()?;
        if hwnd.0.is_null() || unsafe { !IsWindowVisible(hwnd).as_bool() } {
            return None;
        }
        let prop = |name: &str| -> i32 {
            let w = wide(name);
            unsafe { GetPropW(hwnd, PCWSTR(w.as_ptr())).0 as isize as i32 }
        };
        let dest = visor_core::jp::ScreenRect::new(
            prop("Magpie.DestLeft"),
            prop("Magpie.DestTop"),
            prop("Magpie.DestRight"),
            prop("Magpie.DestBottom"),
        );
        let mut wr = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut wr) }.is_err() {
            return None;
        }
        let mon = visor_core::jp::ScreenRect::new(wr.left, wr.top, wr.right, wr.bottom);
        if dest.is_valid() && mon.is_valid() {
            Some((dest, mon))
        } else {
            None
        }
    }

    pub fn sidecar_stop() {
        let gen = SIDECAR_GEN.fetch_add(1, Ordering::Relaxed) + 1;
        if let Ok(mut m) = side_mgr().lock() {
            if let Some(r) = m.running.as_mut() {
                if r.is_alive() {
                    let _ = r.send_cmd(&SidecarCommand::Stop { gen });
                } else {
                    m.running = None;
                    SIDECAR_PID.store(0, Ordering::Relaxed);
                }
            }
            m.scaling_state = "idle".into();
            m.scaled_rect = None;
        }
    }

    pub fn sidecar_shutdown() {
        if let Ok(mut m) = side_mgr().lock() {
            if let Some(mut r) = m.running.take() {
                r.close();
            }
            m.active_game_id = None;
            m.scaling_state.clear();
            m.scaled_rect = None;
            m.pending_uac = false;
        }
        SIDECAR_PID.store(0, Ordering::Relaxed);
    }

    pub fn magpie_pids() -> impl Iterator<Item = u32> {
        crate::procs::pids_by_name("Magpie.exe").into_iter()
    }

    /// Ruta completa del ejecutable de un proceso (funciona tambien con procesos elevados).
    pub fn exe_path(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            r.ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    pub fn running_exe() -> Option<PathBuf> {
        magpie_pids().find_map(exe_path).map(PathBuf::from).filter(|p| p.is_file())
    }

    /// Version del ejecutable segun sus recursos (mayor, menor, revision, compilacion).
    pub fn file_version(exe: &Path) -> Option<[u16; 4]> {
        let path = wide(&exe.to_string_lossy());
        unsafe {
            let size = GetFileVersionInfoSizeW(PCWSTR(path.as_ptr()), None);
            if size == 0 {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            GetFileVersionInfoW(PCWSTR(path.as_ptr()), None, size, data.as_mut_ptr().cast()).ok()?;
            let root = wide("\\");
            let (mut info, mut len) = (std::ptr::null_mut(), 0u32);
            if !VerQueryValueW(data.as_ptr().cast(), PCWSTR(root.as_ptr()), &mut info, &mut len).as_bool()
                || info.is_null()
                || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
            {
                return None;
            }
            let i = &*(info as *const VS_FIXEDFILEINFO);
            Some([
                (i.dwFileVersionMS >> 16) as u16,
                i.dwFileVersionMS as u16,
                (i.dwFileVersionLS >> 16) as u16,
                i.dwFileVersionLS as u16,
            ])
        }
    }

    fn top_windows() -> Vec<HWND> {
        unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
            (*(lp.0 as *mut Vec<HWND>)).push(hwnd);
            BOOL(1)
        }
        let mut v: Vec<HWND> = Vec::new();
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut Vec<HWND> as isize));
        }
        v
    }

    fn pid_of(hwnd: HWND) -> u32 {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        pid
    }

    /// Zona cliente tal y como la ve el propio juego (su resolucion real de render, aunque Windows la estire
    /// por no ser compatible con PPP altos).
    fn native_client(hwnd: HWND) -> Option<(u32, u32)> {
        unsafe {
            let prev = SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(hwnd));
            let mut r = RECT::default();
            let ok = GetClientRect(hwnd, &mut r).is_ok();
            if !prev.is_invalid() {
                SetThreadDpiAwarenessContext(prev);
            }
            (ok && r.right > 0 && r.bottom > 0).then_some((r.right as u32, r.bottom as u32))
        }
    }

    fn monitor_size(hwnd: HWND) -> Option<(u32, u32)> {
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) }
            .as_bool()
            .then(|| {
                let r = mi.rcMonitor;
                ((r.right - r.left) as u32, (r.bottom - r.top) as u32)
            })
    }

    pub fn find_game_window(pids: &[u32]) -> Option<GameWindow> {
        let mut best: Option<(u64, HWND)> = None;
        for h in top_windows() {
            let visible = unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() };
            let owned = unsafe { GetWindow(h, GW_OWNER) }.map(|o| !o.is_invalid()).unwrap_or(false);
            if !visible || owned || !pids.contains(&pid_of(h)) {
                continue;
            }
            let Some((w, hh)) = native_client(h) else { continue };
            if w < 320 || hh < 200 {
                continue;
            }
            let a = w as u64 * hh as u64;
            if best.map(|(b, _)| a > b).unwrap_or(true) {
                best = Some((a, h));
            }
        }
        let (_, h) = best?;
        let mut buf = [0u16; 256];
        let n = unsafe { GetClassNameW(h, &mut buf) };
        Some(GameWindow {
            hwnd: h.0 as isize,
            exe: exe_path(pid_of(h))?,
            class: String::from_utf16_lossy(&buf[..n.max(0) as usize]),
            native: native_client(h)?,
            monitor: monitor_size(h)?,
        })
    }

    /// La ventana en primer plano es de uno de esos procesos.
    pub fn foreground_in(pids: &[u32]) -> bool {
        let h = unsafe { GetForegroundWindow() };
        !h.is_invalid() && pids.contains(&pid_of(h))
    }

    pub fn kill_magpie() {
        for pid in magpie_pids() {
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) {
                    let _ = TerminateProcess(h, 0);
                    let _ = WaitForSingleObject(h, 5000);
                    let _ = CloseHandle(h);
                }
            }
        }
        let t = Instant::now();
        while magpie_pids().next().is_some() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    pub fn restart_elevated(exe: &Path) -> Result<(), String> {
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        let file = wide(&me.to_string_lossy());
        let params = wide(&format!("{} \"{}\"", super::RESTART_ARG, exe.display()));
        let verb = wide("runas");
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(params.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        unsafe {
            if let Err(e) = ShellExecuteExW(&mut info) {
                return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
                    "No se dio permiso para reiniciar Magpie".into()
                } else {
                    format!("No se pudo reiniciar Magpie: {e}")
                });
            }
            if info.hProcess.is_invalid() {
                return Ok(());
            }
            let waited = WaitForSingleObject(info.hProcess, 20_000);
            let mut code = 0u32;
            let _ = GetExitCodeProcess(info.hProcess, &mut code);
            let _ = CloseHandle(info.hProcess);
            if waited != WAIT_OBJECT_0 {
                return Err("Magpie tarda demasiado en reiniciarse".into());
            }
            match code {
                0 => Ok(()),
                _ => Err(format!("No se pudo abrir Magpie (codigo {code})")),
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::GameWindow;
    use std::path::{Path, PathBuf};
    use tauri::AppHandle;
    use visor_core::magpie::SidecarStartOptions;
    pub struct RunningSidecar;
    pub fn magpie_pids() -> impl Iterator<Item = u32> {
        std::iter::empty()
    }
    pub fn running_exe() -> Option<PathBuf> {
        None
    }
    pub fn file_version(_: &Path) -> Option<[u16; 4]> {
        None
    }
    pub fn find_game_window(_: &[u32]) -> Option<GameWindow> {
        None
    }
    pub fn foreground_in(_: &[u32]) -> bool {
        false
    }
    pub fn kill_magpie() {}
    pub fn restart_elevated(_: &Path) -> Result<(), String> {
        Err("Magpie solo existe en Windows".into())
    }
    pub fn sidecar_start(_: &AppHandle, _: &Path, _: &str, _: u64, _: SidecarStartOptions) -> Result<(), String> {
        Err("Magpie solo existe en Windows".into())
    }
    pub fn sidecar_set_exempt_hwnd(_: u64) {}
    pub fn external_scaling_window_open() -> bool {
        false
    }
    pub fn try_close_external_magpie_non_elevated() -> bool {
        true
    }
    pub fn read_magpie_window_rect() -> Option<(visor_core::jp::ScreenRect, visor_core::jp::ScreenRect)> {
        None
    }
    pub fn sidecar_stop() {}
    pub fn sidecar_shutdown() {}
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, WAIT_OBJECT_0};
    use windows::Win32::Storage::FileSystem::{ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

    #[test]
    fn file_version_reads_the_resources_of_an_exe() {
        let dir = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap();
        let v = imp::file_version(&dir.join("System32").join("kernel32.dll")).unwrap();
        assert!(v[0] >= 6, "{v:?}");
        assert_eq!(imp::file_version(&dir.join("no-existe.exe")), None);
    }

    #[test]
    fn sidecar_pipe_roundtrip_if_built() {
        let Some(exe) = find_sidecar_binary(None) else {
            return;
        };
        let tmp = std::env::temp_dir().join(format!("visor-magpie-test-{}", std::process::id()));
        let cache = tmp.join("cache");
        let logs = tmp.join("logs");
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::create_dir_all(&cache);
        let _ = std::fs::create_dir_all(&logs);

        let pipe_name = format!(r"\\.\pipe\visor-magpie-test-{}", std::process::id());
        let mut pipe_w: Vec<u16> = pipe_name.encode_utf16().collect();
        pipe_w.push(0);

        unsafe {
            let pipe = CreateNamedPipeW(
                PCWSTR(pipe_w.as_ptr()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                65536,
                65536,
                0,
                None,
            );
            assert!(!pipe.is_invalid(), "CreateNamedPipeW failed");

            let ev = CreateEventW(None, true, false, None).expect("CreateEventW");
            let mut ov = OVERLAPPED { hEvent: ev, ..Default::default() };
            let connected = match ConnectNamedPipe(pipe, Some(&mut ov)) {
                Ok(()) => true,
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => true,
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => false,
                Err(e) => panic!("ConnectNamedPipe: {e}"),
            };

            let mut cmd = Command::new(&exe);
            cmd.args([
                "--pipe",
                &pipe_name,
                "--cache-dir",
                &cache.to_string_lossy(),
                "--logs-dir",
                &logs.to_string_lossy(),
                "--parent-pid",
                &std::process::id().to_string(),
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000);
            if let Some(dir) = exe.parent() {
                cmd.current_dir(dir);
            }
            let mut child = cmd.spawn().expect("spawn VisorMagpie");

            if !connected {
                assert_eq!(WaitForSingleObject(ev, 8_000), WAIT_OBJECT_0, "pipe connect timeout");
                let mut unused = 0u32;
                GetOverlappedResult(pipe, &ov, &mut unused, false).expect("GetOverlappedResult connect");
            }
            let _ = CloseHandle(ev);

            let read_line = || -> String {
                let mut buf = [0u8; 4096];
                let mut n = 0u32;
                let rev = CreateEventW(None, true, false, None).expect("read event");
                let mut rov = OVERLAPPED { hEvent: rev, ..Default::default() };
                if let Err(e) = ReadFile(pipe, Some(&mut buf), Some(&mut n), Some(&mut rov)) {
                    assert_eq!(e.code(), ERROR_IO_PENDING.to_hresult(), "ReadFile failed: {e}");
                    assert_eq!(WaitForSingleObject(rev, 5_000), WAIT_OBJECT_0, "read timeout");
                    GetOverlappedResult(pipe, &rov, &mut n, false).expect("read overlapped");
                }
                let _ = CloseHandle(rev);
                String::from_utf8_lossy(&buf[..n as usize]).trim().to_string()
            };

            let send_line = |s: &str| {
                let wev = CreateEventW(None, true, false, None).expect("write event");
                let mut wov = OVERLAPPED { hEvent: wev, ..Default::default() };
                let mut n = 0u32;
                if let Err(e) = WriteFile(pipe, Some(s.as_bytes()), Some(&mut n), Some(&mut wov)) {
                    assert_eq!(e.code(), ERROR_IO_PENDING.to_hresult(), "WriteFile failed: {e}");
                    assert_eq!(WaitForSingleObject(wev, 3_000), WAIT_OBJECT_0, "write timeout");
                    GetOverlappedResult(pipe, &wov, &mut n, false).expect("write overlapped");
                }
                let _ = CloseHandle(wev);
            };

            let ready = read_line();
            let ev1: visor_core::magpie::SidecarEvent = serde_json::from_str(&ready).expect("ready JSON");
            match ev1 {
                visor_core::magpie::SidecarEvent::Ready { has_cunny, .. } => {
                    assert_eq!(has_cunny, magpie::has_cunny(&exe));
                }
                other => panic!("expected Ready, got {other:?}"),
            }

            let opts = magpie::choose((1280, 720), (2560, 1440), None, true, magpie::Target::Pc)
                .to_sidecar_options()
                .expect("plan options");
            let cmd = visor_core::magpie::SidecarCommand::Start {
                gen: 7,
                hwnd: 0,
                options: opts,
                force: false,
            };
            let cmd_line = format!("{}\n", serde_json::to_string(&cmd).unwrap());
            send_line(&cmd_line);
            let err_line = read_line();
            let ev2: visor_core::magpie::SidecarEvent = serde_json::from_str(&err_line).expect("error JSON");
            match ev2 {
                visor_core::magpie::SidecarEvent::Error { gen, code, .. } => {
                    assert_eq!(gen, 7);
                    assert_eq!(code, "InvalidSourceWindow");
                }
                other => panic!("expected InvalidSourceWindow Error, got {other:?}"),
            }

            send_line("{\"cmd\":\"shutdown\"}\n");
            let status = child.wait().expect("wait VisorMagpie");
            assert!(status.success(), "VisorMagpie exit status: {status}");
            let _ = CloseHandle(pipe);
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
