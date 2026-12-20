//! Lanzamiento de juegos y vigilancia del proceso (tiempo de juego y juego «activo» para las capturas).
use crate::state::{Active, AppState};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Emitter, Manager};
use visor_core::games::{self, Game};

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameEvent {
    pub id: String,
    pub name: String,
    pub seconds: u64,
}

/// Abre una carpeta en el explorador de archivos.
pub fn open_folder(path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    let prog = "explorer";
    #[cfg(not(windows))]
    let prog = "xdg-open";
    Command::new(prog).arg(path).spawn().map(|_| ()).map_err(|e| format!("No se pudo abrir la carpeta: {e}"))
}

/// Abre el explorador con un archivo seleccionado.
pub fn reveal(path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("No se pudo abrir el explorador: {e}"))
    }
    #[cfg(not(windows))]
    {
        let dir = path.parent().unwrap_or(path);
        open_folder(dir)
    }
}

fn spawn_exe(exe: &str, args: &[String], workdir: Option<&str>) -> Result<Child, String> {
    let mut c = Command::new(exe);
    c.args(args);
    match workdir.map(std::path::Path::new).filter(|d| d.is_dir()) {
        Some(dir) => c.current_dir(dir),
        None => match std::path::Path::new(exe).parent().filter(|d| d.is_dir()) {
            Some(dir) => c.current_dir(dir),
            None => &mut c,
        },
    };
    c.spawn().map_err(|e| format!("No se pudo iniciar {exe}: {e}"))
}

/// HWND de la ventana principal del visor (0 si no hay).
pub fn main_hwnd(app: &AppHandle) -> isize {
    #[cfg(windows)]
    {
        app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize).unwrap_or(0)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        0
    }
}

/// Deja que el juego que se va a lanzar se ponga delante aunque tarde en abrir su ventana.
pub(crate) fn allow_foreground() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Lanza el juego en el monitor del visor, deja el visor detras y empieza a vigilar el proceso.
pub fn start(app: &AppHandle, game: Game) -> Result<(), String> {
    start_at(app, game, None, String::new())
}

/// Asegura que Steam no intercepte el mando (Steam Input) ni inyecte su overlay en `app_id`.
/// Si `localconfig.vdf` ya esta bien, vuelve al instante sin tocar Steam. Si hace falta editarlo y
/// Steam esta abierto, solo lo cierra cuando `allow_restart` es `true` (al pulsar Jugar).
fn ensure_steam_app_ready_inner(app_id: &str, allow_restart: bool) {
    #[cfg(windows)]
    {
        let Some(steam_root) = crate::steam_root_path() else { return };
        let configs = visor_core::steam_vdf::find_localconfig_paths(&steam_root);
        let pending: Vec<std::path::PathBuf> = configs
            .into_iter()
            .filter(|p| match visor_core::steam_vdf::localconfig_needs_patch(p, app_id) {
                Ok(needs) => needs,
                Err(e) => {
                    crate::quickmenu::log(&format!("steam_vdf: no se pudo revisar {}: {e}", p.display()));
                    false
                }
            })
            .collect();
        if pending.is_empty() {
            return;
        }
        let is_steam_running = || {
            let mut sys = System::new();
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
            sys.processes().values().any(|p| p.name().eq_ignore_ascii_case("steam.exe"))
        };
        if is_steam_running() {
            if !allow_restart {
                return;
            }
            let steam_exe = steam_root.join("steam.exe");
            if steam_exe.is_file() {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let _ = Command::new(&steam_exe)
                    .arg("-shutdown")
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
                let deadline = Instant::now() + Duration::from_secs(15);
                while is_steam_running() && Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
            if is_steam_running() {
                crate::quickmenu::log(&format!(
                    "steam_vdf: Steam no se cerro a tiempo; se omite el ajuste para {app_id}"
                ));
                return;
            }
        }
        for p in pending {
            match visor_core::steam_vdf::ensure_localconfig_steam_safe(&p, app_id) {
                Ok(true) => crate::quickmenu::log(&format!(
                    "steam_vdf: desactivados Steam Input y overlay para {app_id} en {}",
                    p.display()
                )),
                Ok(false) => {}
                Err(e) => crate::quickmenu::log(&format!(
                    "steam_vdf: fallo al ajustar {app_id} en {}: {e}",
                    p.display()
                )),
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (app_id, allow_restart);
    }
}

pub(crate) fn ensure_steam_app_ready_if_closed(app_id: &str) {
    ensure_steam_app_ready_inner(app_id, false);
}

fn spawn_steam(app_id: &str, args: &str) -> Result<(), String> {
    ensure_steam_app_ready_inner(app_id, true);
    let url = games::steam_launch_url(app_id, args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("No se pudo lanzar Steam ({url}): {e}"))
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("No se pudo lanzar Steam ({url}): {e}"))
    }
}

/// `screen`: monitor donde abrirlo; sin el, el del visor. `device`: quien juega (`''` = este equipo).
pub(crate) fn start_at(app: &AppHandle, game: Game, screen: Option<crate::display::Monitor>, device: String) -> Result<(), String> {
    let st = app.state::<AppState>();
    if let Some(a) = st.active.lock().unwrap().as_ref() {
        return Err(format!("Ya hay un juego en marcha: {}", a.name));
    }
    let steam_launch = match &game.launch {
        games::Launch::Steam { app_id, args, .. } => {
            let parsed = games::parse_steam_app_id(app_id).ok_or_else(|| format!("AppID de Steam no valido: {app_id}"))?;
            Some((parsed, args.clone()))
        }
        _ => None,
    };
    let exe_cmd = if steam_launch.is_none() {
        let (exe, args) = game.launch.command().ok_or("Este juego no tiene ejecutable")?;
        if !std::path::Path::new(&exe).is_file() {
            return Err(format!("No existe el ejecutable: {exe}"));
        }
        Some((exe, args))
    } else {
        None
    };
    if crate::client::is_paired(app) {
        crate::client::mark_dirty_on_launch(app, &game.id);
    }
    crate::saves::start_session_watcher(&game);
    crate::saves::start_session_checkpoints(app, &game);
    // Diagnostico del tactil (solo si existe `stream_touch_diag`); se para en `game-exited`.
    crate::stream_touch::start();
    // El juego se abre en el monitor del visor: si no es el principal, pasa a serlo mientras dure la partida
    // (los juegos a pantalla completa siempre salen en el principal).
    let ours = main_hwnd(app);
    // La pantalla virtual desaparece con la sesion: no se apunta como monitor del visor.
    let streaming = screen.is_some();
    let target = screen.or_else(|| crate::display::of_window(ours));
    if let Some(t) = &target {
        if !streaming {
            crate::display::save_window_monitor(&st.config_dir, &t.device);
        }
        if let Err(e) = crate::display::make_primary(&st.config_dir, &t.device) {
            eprintln!("{e}");
        }
    }
    allow_foreground();
    let fg_launch = exe_cmd.as_ref().and_then(|(exe, _)| {
        crate::fg::before_game_launch(
            app,
            &game,
            std::path::Path::new(exe),
            target.as_ref().map(|t| t.device.as_str()),
        )
    });
    crate::nexus::before_game_launch(app, &game);
    let spawn_res: Result<Option<Child>, String> = if let Some((app_id, args)) = steam_launch {
        spawn_steam(&app_id, &args).map(|()| None)
    } else {
        let (exe, args) = exe_cmd.as_ref().unwrap();
        spawn_exe(exe, args, game.launch.workdir()).map(Some)
    };
    let child: Option<Child> = match spawn_res {
        Ok(c) => c,
        Err(e) => {
            crate::nexus::on_game_exit(app);
            if let Some(fg) = fg_launch {
                crate::fg::abort_launch(fg);
            }
            crate::display::restore_primary(&st.config_dir);
            return Err(e);
        }
    };
    {
        let mut stats = st.stats.lock().unwrap();
        let now = now_ms();
        games::mark_started(&mut stats, &game.id, now);
        crate::state::log_db_err("inicio de partida", st.db.with(|c| visor_core::db::data::stat_mark_started(c, &game.id, now)));
    }
    let pids = Arc::new(Mutex::new(child.as_ref().map(|c| vec![c.id()]).unwrap_or_default()));
    *st.active.lock().unwrap() = Some(Active {
        id: game.id.clone(),
        name: game.name.clone(),
        platform: game.platform.clone(),
        folder: game.folder.clone(),
        since: now_ms(),
        pids: pids.clone(),
        device,
    });
    crate::quiet::game_started();
    {
        let gm_cfg = st.config.lock().unwrap().game_mode.clone();
        let initial_pids = pids.lock().unwrap().clone();
        crate::partida::game_started(&st.config_dir, &game.id, initial_pids, gm_cfg);
    }
    let _ = app.emit("game-started", GameEvent { id: game.id.clone(), name: game.name.clone(), seconds: 0 });
    crate::quickmenu::prewarm(app);
    crate::hud::reset_for_new_game();
    {
        let presentmon_exe = st.config.lock().unwrap().presentmon_exe.clone();
        let game_exe_name = exe_cmd
            .as_ref()
            .and_then(|(exe, _)| std::path::Path::new(exe).file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        crate::perf::start(
            app.clone(),
            crate::perf::PerfSessionContext {
                game_id: game.id.clone(),
                game_exe_name,
                pids: pids.clone(),
                presentmon_exe,
                fg: fg_launch.as_ref().map(|f| f.telemetry.clone()),
            },
        );
    }
    // El visor se queda abierto justo detras del juego (sin minimizar).
    {
        let (app2, id2, pids2) = (app.clone(), game.id.clone(), pids.clone());
        let device = target.as_ref().map(|t| t.device.clone());
        std::thread::spawn(move || {
            let alive = || app2.state::<AppState>().active.lock().unwrap().as_ref().map(|a| a.id == id2).unwrap_or(false);
            crate::display::follow_game(ours, device, pids2, alive)
        });
    }
    let monitor = target.as_ref().map(|t| t.size());
    let target_device = target.as_ref().map(|t| t.device.clone());
    let magpie_target = if streaming { visor_core::magpie::Target::Tablet } else { visor_core::magpie::Target::Pc };
    let skip_magpie = {
        let prefs = st.prefs.lock().unwrap();
        let tp = prefs.get(&game.id);
        let fg_on = tp.and_then(|p| p.framegen.as_ref()).is_some_and(|fg| fg.enabled());
        let magpie_managed = tp.and_then(|p| p.magpie.as_ref()).is_some_and(|m| m.managed);
        let external = st.config.lock().unwrap().magpie_backend == visor_core::magpie::BACKEND_EXTERNAL;
        fg_on && !(external && magpie_managed)
    };
    if !skip_magpie {
        let (app2, game2, pids2) = (app.clone(), game.clone(), pids.clone());
        std::thread::spawn(move || crate::magpie::on_launch(app2, game2, pids2, monitor, target_device, magpie_target));
    }
    if let Some(fg) = fg_launch {
        crate::fg::after_game_spawned(app.clone(), pids.clone(), fg);
    }
    if game.platform == visor_core::config::NOVELS_PLATFORM {
        let (app2, game2, pids2) = (app.clone(), game.clone(), pids.clone());
        std::thread::spawn(move || crate::novel::on_launch(app2, game2, pids2));
    }
    {
        let (app2, game2) = (app.clone(), game.clone());
        std::thread::spawn(move || crate::achievements::on_launch(app2, game2));
    }
    let app2 = app.clone();
    let tele = Arc::new(Telemetry::default());
    {
        let (mouse, keys) = {
            let c = st.config.lock().unwrap();
            (c.input_mouse, c.input_keys)
        };
        *tele.input.lock().unwrap() = crate::input::start(mouse, keys, tele.game_fg.clone());
    }
    {
        let t2 = tele.clone();
        std::thread::spawn(move || pad_counter(t2));
    }
    std::thread::spawn(move || watch(app2, game, child, pids, tele));
    Ok(())
}

/// Sin entrada durante este tiempo, el juego deja de contar como interactivo (5 min).
const AFK_MS: u64 = 300_000;

/// Lo que miden los hilos de la partida y recoge el vigilante al terminar.
#[derive(Default)]
struct Telemetry {
    /// El juego esta delante (lo fija el vigilante cada segundo): solo entonces se cuentan pulsaciones.
    game_fg: Arc<AtomicBool>,
    /// Captura de raton y teclado (Raw Input), si esta activada en Ajustes.
    input: Mutex<Option<crate::input::Handle>>,
    stop: AtomicBool,
    /// Ultima vez que se toco un mando (ms desde epoch; 0 = nunca).
    last_pad_ms: AtomicI64,
    /// Pulsaciones de mando con el juego delante y pico por minuto (mas pulsaciones en una ventana de 60 s).
    pad: AtomicU64,
    peak_ppm: AtomicU64,
}

/// Lee el mando cada pocos ms (una pulsacion rapida dura menos que el ciclo del vigilante): cuenta pulsaciones y
/// anota cuando se toco por ultima vez. Termina cuando el vigilante da la partida por acabada.
fn pad_counter(t: Arc<Telemetry>) {
    let mut pad = crate::pad::Activity::new();
    let mut recent: std::collections::VecDeque<Instant> = std::collections::VecDeque::new();
    while !t.stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(15));
        let p = pad.poll();
        if p.active {
            t.last_pad_ms.store(now_ms(), Ordering::Relaxed);
        }
        // Lo que se pulsa en el menu sobre el juego no es jugar.
        if p.presses > 0 && t.game_fg.load(Ordering::Relaxed) && !crate::quickmenu::is_open() {
            t.pad.fetch_add(p.presses as u64, Ordering::Relaxed);
            let now = Instant::now();
            recent.extend(std::iter::repeat(now).take(p.presses as usize));
            while recent.front().map(|x| now.duration_since(*x) > Duration::from_secs(60)).unwrap_or(false) {
                recent.pop_front();
            }
            t.peak_ppm.fetch_max(recent.len() as u64, Ordering::Relaxed);
        }
    }
}

/// El juego (uno de `pids`) esta delante (ni el visor ni otra aplicacion).
fn game_in_front(pids: &[u32]) -> bool {
    crate::platform::foreground_info().map(|(pid, info)| !info.own && pids.contains(&pid)).unwrap_or(false)
}

/// Milisegundos desde la ultima entrada de teclado, raton o mando (`None` si el sistema no lo informa).
fn current_idle_ms(t: &Telemetry) -> Option<u64> {
    let kb = crate::platform::idle_ms();
    let pad = match t.last_pad_ms.load(Ordering::Relaxed) {
        0 => None,
        at => Some((now_ms() - at).max(0) as u64),
    };
    match (kb, pad) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/// Vigila el juego cada pocos segundos: cuenta el tiempo, mantiene los PIDs y avisa al terminar.
fn watch(app: AppHandle, game: Game, mut child: Option<Child>, pids: Arc<Mutex<Vec<u32>>>, tele: Arc<Telemetry>) {
    let own = std::process::id();
    let dir = game.install_dir.clone();
    let (ignore_suspend, idle_cutoff_ms) = {
        let st = app.state::<AppState>();
        let cfg = st.config.lock().unwrap();
        (cfg.playtime_ignore_suspend, cfg.playtime_idle_minutes as u64 * 60_000)
    };
    let mut sys = System::new();
    let launched = Instant::now();
    let mut first_seen: Option<Instant> = None;
    let mut misses = 0u32;
    // Cierre forzado: momento en que el vigilante lo vio. Con el, la sesion termina sin esperar a las 3 lecturas.
    let mut forced_at: Option<Instant> = None;
    // Tiempo jugado por tramos: descarta saltos por suspension y pausas tras `idle_cutoff_ms` sin entrada.
    // El tiempo interactivo cuenta si el juego esta delante y ha habido entrada hace menos de `AFK_MS`.
    let mut last_tick = Instant::now();
    let mut tracker: Option<games::SessionTracker> = None;
    let mut last_lap = Instant::now();
    // PIDs del juego en la vuelta anterior y numero de vuelta (para la vuelta completa cada 2 s).
    let mut known: Vec<u32> = Vec::new();
    let mut lap_n: u32 = 0;
    loop {
        let lap = last_lap.elapsed();
        if lap > Duration::from_secs(1) {
            crate::quickmenu::log(&format!("vigilante: vuelta lenta {} ms", lap.as_millis()));
        }
        last_lap = Instant::now();
        std::thread::sleep(Duration::from_millis(250));
        lap_n = lap_n.wrapping_add(1);
        // Via rapida: si todos los procesos conocidos del juego siguen vivos no se enumera el sistema entero. Una vuelta
        // completa cada 2 s busca hijos nuevos; si alguno muere, no se puede comprobar o se pidio cerrar, completa ya.
        let quick = !known.is_empty()
            && lap_n % 8 != 0
            && !crate::quickmenu::force_requested()
            && known.iter().all(|p| crate::quiet::pid_alive(*p) == Some(true));
        let mut found: Vec<u32> = Vec::new();
        if quick {
            found = known.clone();
        } else {
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
            );
            if let Some(d) = dir.as_deref() {
                for (pid, p) in sys.processes() {
                    if pid.as_u32() == own {
                        continue;
                    }
                    if p.exe().map(|e| games::path_inside(&e.to_string_lossy(), d)).unwrap_or(false) {
                        found.push(pid.as_u32());
                    }
                }
            }
            if let Some(c) = child.as_mut() {
                if matches!(c.try_wait(), Ok(None)) && !found.contains(&c.id()) {
                    found.push(c.id());
                }
            }
            loop {
                let before = found.len();
                for (pid, p) in sys.processes() {
                    let id = pid.as_u32();
                    if id != own && !found.contains(&id) && p.parent().map(|pp| found.contains(&pp.as_u32())).unwrap_or(false) {
                        found.push(id);
                    }
                }
                if found.len() == before {
                    break;
                }
            }
        }
        if crate::quickmenu::force_requested() {
            if !found.is_empty() && first_seen.is_none() {
                first_seen = Some(Instant::now());
                last_tick = Instant::now();
                tracker = Some(games::SessionTracker::new(now_ms(), ignore_suspend, idle_cutoff_ms));
            }
            let at = *forced_at.get_or_insert_with(|| {
                crate::quickmenu::log("vigilante: cierre forzado visto");
                Instant::now()
            });
            if found.is_empty() {
                crate::quickmenu::log("vigilante: sin procesos del juego, la sesion termina");
                break;
            }
            if at.elapsed() >= Duration::from_secs(2) {
                for pid in &found {
                    crate::quickmenu::log(&format!("sigue vivo a los 2 s: {pid} ({})", crate::snap::exe_of(*pid).unwrap_or_default()));
                }
                crate::quickmenu::log("vigilante: sale del bucle por tiempo (2 s), la sesion termina igualmente");
                break;
            }
            // Otra vez todo lo que siga vivo, con sus descendientes (un proceso nacido despues de la lista).
            let mut all = found.clone();
            loop {
                let before = all.len();
                for (pid, p) in sys.processes() {
                    let id = pid.as_u32();
                    if id != own && !all.contains(&id) && p.parent().map(|pp| all.contains(&pp.as_u32())).unwrap_or(false) {
                        all.push(id);
                    }
                }
                if all.len() == before {
                    break;
                }
            }
            for pid in all {
                if !crate::quickmenu::terminate_pid(pid) {
                    crate::quickmenu::log(&format!("terminate {pid}: fallo"));
                }
            }
            if let Some(c) = child.as_mut() {
                if matches!(c.try_wait(), Ok(None)) {
                    let _ = c.kill();
                }
            }
            continue;
        }
        if found.is_empty() {
            known.clear();
            if first_seen.is_some() {
                misses += 1;
                if misses >= 3 {
                    break; // ~0,75 s sin ningun proceso: la partida termino
                }
            } else if launched.elapsed() > Duration::from_secs(180) || (dir.is_none() && child.is_none() && launched.elapsed() > Duration::from_secs(60)) {
                break; // nunca llego a verse el proceso
            }
        } else {
            misses = 0;
            if first_seen.is_none() {
                first_seen = Some(Instant::now());
                last_tick = Instant::now();
                tracker = Some(games::SessionTracker::new(now_ms(), ignore_suspend, idle_cutoff_ms));
            }
            if last_tick.elapsed() >= Duration::from_secs(1) {
                let dt = last_tick.elapsed().as_millis() as i64;
                last_tick = Instant::now();
                let front = game_in_front(&found);
                tele.game_fg.store(front, Ordering::Relaxed);
                let idle = current_idle_ms(&tele);
                let interactive = front && idle.map(|ms| ms < AFK_MS).unwrap_or(false) && !crate::quickmenu::is_open();
                if let Some(tr) = tracker.as_mut() {
                    tr.tick(now_ms(), dt, idle, interactive);
                }
                crate::quiet::tick(&app, front);
            }
            if found != known {
                let extra: Vec<u32> = found.iter().copied().filter(|p| !known.contains(p)).collect();
                if !extra.is_empty() {
                    let st = app.state::<AppState>();
                    crate::partida::boost_game_pids(&st.config_dir, extra);
                }
            }
            known = found.clone();
            *pids.lock().unwrap() = found;
        }
    }
    if forced_at.is_none() {
        crate::quickmenu::log("vigilante: la partida termino por si sola");
    }
    crate::magpie::on_game_exit();
    crate::quickmenu::destroy(&app);
    crate::hud::reset_for_new_game();
    // En un hilo propio: nada del menu puede impedir guardar la sesion.
    let _ = std::thread::Builder::new().name("perf-stop".into()).spawn(crate::perf::stop);
    tele.stop.store(true, Ordering::Relaxed);
    tele.game_fg.store(false, Ordering::Relaxed);
    let captured = match tele.input.lock().unwrap().take() {
        Some(h) => {
            let c = h.counts();
            h.stop();
            c
        }
        None => Default::default(),
    };
    // Con cierre forzado la sesion acaba cuando se pidio, no cuando acabo la espera.
    let end_wall_ms = match forced_at {
        Some(t) => now_ms() - t.elapsed().as_millis() as i64,
        None => now_ms(),
    };
    let end_dt_ms = last_tick.elapsed().as_millis() as i64;
    let end_idle = current_idle_ms(&tele);
    let segments = tracker.map(|tr| tr.finish(end_wall_ms, end_dt_ms, end_idle)).unwrap_or_default();
    let seconds: u64 = segments.iter().map(|s| ((s.end_ms - s.start_ms) / 1000).max(0) as u64).sum();
    let st = app.state::<AppState>();
    if !segments.is_empty() {
        let mut stats = st.stats.lock().unwrap();
        let input = visor_core::db::data::InputCounts {
            pad: tele.pad.load(Ordering::Relaxed) as i64,
            peak_ppm: tele.peak_ppm.load(Ordering::Relaxed) as i64,
            ..captured
        };
        let empty_input = visor_core::db::data::InputCounts::default();
        let device = st.active.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|a| a.id == game.id).map(|a| a.device.clone()).unwrap_or_default();
        for (i, seg) in segments.iter().enumerate() {
            games::add_session(&mut stats, &game.id, seg.start_ms, seg.end_ms);
            let seg_input = if i == segments.len() - 1 { &input } else { &empty_input };
            crate::state::log_db_err(
                "partida",
                st.db.with(|c| visor_core::db::data::stat_add_session_on(c, &game.id, seg.start_ms, seg.end_ms, seg.active_ms, seg_input, &device, None).map(|_| ())),
            );
        }
    }
    {
        let mut a = st.active.lock().unwrap_or_else(|e| e.into_inner());
        if a.as_ref().map(|a| a.id == game.id).unwrap_or(false) {
            *a = None;
        }
    }
    crate::quickmenu::clear_forced();
    // Primero se devuelve el monitor principal y despues se trae el visor: cambiar la pantalla con la ventana ya
    // delante deja la webview en negro y sin responder.
    crate::display::restore_primary(&st.config_dir);
    // La interfaz se despierta antes de traerla delante (con la pantalla ya devuelta).
    crate::quiet::game_ended(&app);
    crate::partida::game_ended(&st.config_dir);
    crate::fg::on_game_exited();
    crate::nexus::on_game_exit(&app);
    if let Some(w) = app.get_webview_window("main").filter(|_| !crate::tray::is_hidden()) {
        allow_foreground();
        let _ = w.unminimize();
        let _ = w.show();
        crate::platform::focus_window(&w);
    }
    if game.platform == visor_core::config::NOVELS_PLATFORM {
        crate::novel::on_exit(&app, &game.id);
    }
    let watched_paths = crate::saves::stop_session_watcher();
    if let (Some(first), Some(last)) = (segments.first(), segments.last()) {
        crate::saves::after_session(&app, &game, first.start_ms, last.end_ms, watched_paths);
    }
    if crate::client::is_paired(&app) {
        crate::client::after_local_session(&app, &game);
    }
    crate::achievements::sync_after_session(&app, &game);
    let _ = app.emit("game-exited", GameEvent { id: game.id, name: game.name, seconds });
}
