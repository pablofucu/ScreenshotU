//! Orquesta una captura propia: elige el juego, captura, guarda el PNG en la biblioteca y avisa.
use crate::platform;
use crate::state::AppState;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use visor_core::capture::{self, UNCLASSIFIED_FOLDER, UNCLASSIFIED_PLATFORM};
use visor_core::games::{self, resolve_folder};

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub path: String,
    pub name: String,
    pub platform_id: String,
    pub folder: String,
}

static BUSY: AtomicBool = AtomicBool::new(false);
/// Tiempo minimo entre disparos de captura (evita dobles por rebote del raton o mando + atajo a la vez).
const DEBOUNCE_MS: u64 = 450;
static LAST_TRIGGER: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// Libera el indicador de «captura en curso» pase lo que pase.
struct Busy;
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

/// Lanza una captura en un hilo aparte (el atajo, el mando y el raton no deben bloquearse). Ignora
/// pulsaciones mientras hay otra captura en curso.
pub fn trigger(app: &AppHandle) {
    trigger_from_pad(app, 0);
}

/// Como [`trigger`], pero desde el mando: `pads` son los puertos XInput que hicieron la combinacion (vibran al capturar).
pub fn trigger_from_pad(app: &AppHandle, pads: u8) {
    {
        let mut last = LAST_TRIGGER.lock().unwrap();
        if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(DEBOUNCE_MS)) {
            return;
        }
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        *last = Some(std::time::Instant::now());
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let r = {
            let _busy = Busy;
            run(&app, pads)
        };
        match r {
            Ok(Some(s)) => {
                let _ = app.emit("capture-saved", s);
            }
            // Sin juego abierto: ni sonido, ni vibracion, ni miniatura; solo un aviso breve en el visor.
            Ok(None) => {
                let _ = app.emit("capture-error", "No hay ningún juego abierto: no se ha hecho la captura");
            }
            Err(e) => {
                eprintln!("captura fallida: {e}");
                let _ = app.notification().builder().title("Visor de capturas").body(format!("No se pudo capturar: {e}")).show();
                let _ = app.emit("capture-error", e);
            }
        }
    });
}

/// Guarda una imagen ya capturada (la foto del juego en pausa, desde el menu sobre el juego).
pub fn save_frozen(app: &AppHandle, g: platform::Grabbed) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let r = {
            let _busy = Busy;
            let at = chrono::Local::now().naive_local();
            let st = app.state::<AppState>();
            let cfg = st.config.lock().unwrap().clone();
            let active = st.active.lock().unwrap().clone();
            let played_on_pad = crate::pad_speaker::play_if_enabled(&app, "shutter");
            if cfg.capture_sound && !played_on_pad {
                platform::play_shutter();
            }
            if cfg.capture_rumble {
                crate::pad::haptic_shutter();
            }
            crate::nexus::flash_if_running(&app, "capture");
            save_grabbed(&app, &cfg, active, g, at)
        };
        match r {
            Ok(s) => {
                let _ = app.emit("capture-saved", s);
            }
            Err(e) => {
                eprintln!("captura fallida: {e}");
                let _ = app.emit("capture-error", e);
            }
        }
    });
}

pub(crate) fn exe_of(pid: u32) -> Option<String> {
    let mut sys = System::new();
    let p = Pid::from_u32(pid);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[p]), true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    sys.process(p).and_then(|p| p.exe()).map(|e| e.to_string_lossy().into_owned())
}

/// Carpeta de emergencia (Imagenes\Visor de capturas) para no perder la captura si la biblioteca no esta
/// configurada o no se puede escribir en ella (disco desconectado, sin permisos...).
fn fallback_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().picture_dir().ok().or_else(|| app.path().home_dir().ok()).map(|d| d.join("Visor de capturas"))
}

/// Devuelve la lista de juegos conocidos en este PC; en modo cliente la recarga desde la base local si aún no se pobló.
fn known_games(app: &AppHandle, st: &AppState) -> Vec<games::Game> {
    {
        let games_list = st.games.lock().unwrap();
        if !games_list.is_empty() {
            return games_list.clone();
        }
    }
    if crate::client::is_paired(app) {
        crate::client::refresh_local_games_cache(st);
        return st.games.lock().unwrap().clone();
    }
    Vec::new()
}

fn run(app: &AppHandle, pads: u8) -> Result<Option<Saved>, String> {
    let at = chrono::Local::now().naive_local();
    let st = app.state::<AppState>();
    let cfg = st.config.lock().unwrap().clone();
    let active = st.active.lock().unwrap().clone();
    let pids = active.as_ref().map(|a| a.pids.lock().unwrap().clone()).unwrap_or_default();

    if cfg.capture_only_games && active.is_none() {
        let fg = platform::foreground_info().map(|(pid, mut info)| {
            if !info.own {
                if let Some(exe) = exe_of(pid) {
                    let games_list = known_games(app, &st);
                    info.known_game = games::game_for_exe(&games_list, &exe).is_some();
                }
            }
            info
        });
        if !capture::should_capture(true, false, fg.as_ref()) {
            return Ok(None);
        }
    }

    let g = platform::grab(&pids, cfg.capture_magpie != "source")?;
    eprintln!("captura {}x{} por {}", g.width, g.height, g.method);
    // Los avisos salen en cuanto se tiene la imagen; guardar el PNG puede tardar un poco mas.
    let played_on_pad = crate::pad_speaker::play_if_enabled(app, "shutter");
    if cfg.capture_sound && !played_on_pad {
        platform::play_shutter();
    }
    crate::nexus::flash_if_running(app, "capture");
    if cfg.capture_rumble {
        if pads != 0 {
            crate::pad::haptic_shutter();
        } else {
            crate::pad::rumble(pads);
        }
    }
    // Con el menu sobre el juego abierto, la captura nueva entra en su rejilla.
    if cfg.capture_peek && !crate::quickmenu::is_open() {
        match capture::rgba_to_jpeg(g.width, g.height, &g.rgba, crate::peek::THUMB_W, 80) {
            Ok(jpeg) => crate::peek::show(app, &jpeg, g.width, g.height, g.fg_pid),
            Err(e) => eprintln!("miniatura de captura: {e}"),
        }
    }
    save_grabbed(app, &cfg, active, g, at).map(Some)
}

/// Guarda una captura en la carpeta de su juego (o en la de emergencia) y la apunta para el menu sobre el juego.
fn save_grabbed(app: &AppHandle, cfg: &visor_core::config::Config, active: Option<crate::state::Active>, g: platform::Grabbed, at: chrono::NaiveDateTime) -> Result<Saved, String> {
    let st = app.state::<AppState>();
    // Miniatura para el menu, antes de que el guardado se quede con la imagen.
    let menu_thumb = active.is_some().then(|| capture::rgba_to_jpeg(g.width, g.height, &g.rgba, 320, 78).ok()).flatten();
    let remember = |path: &str| {
        if let Some(j) = &menu_thumb {
            crate::quickmenu::push_shot(app, path.to_string(), j, chrono::Local::now().timestamp_millis());
        }
    };

    // A que juego pertenece: el lanzado desde el visor; si no, el del proceso capturado si esta dentro de
    // la carpeta de un juego conocido; si no, «Sin clasificar».
    let (game_id, platform_id, wanted, display) = match active {
        Some(a) => (Some(a.id), a.platform, a.folder, a.name),
        None => {
            let games_list = known_games(app, &st);
            let hit = g.fg_pid.and_then(exe_of).and_then(|exe| games::game_for_exe(&games_list, &exe).cloned());
            match hit {
                Some(game) => (Some(game.id), game.platform, game.folder, game.name),
                None => (None, UNCLASSIFIED_PLATFORM.to_string(), UNCLASSIFIED_FOLDER.to_string(), UNCLASSIFIED_FOLDER.to_string()),
            }
        }
    };

    // En un PC cliente emparejado: TODA captura local va a la cola `pending-shots` para mostrarse en la
    // galeria offline y subirse automaticamente al PC principal (aunque este equipo conserve una carpeta
    // local de `biblioteca.json` / `cfg.root` donde vive su `visor.db`).
    if crate::client::is_paired(app) {
        let gid = game_id.as_deref().unwrap_or(crate::client::UNCLASSIFIED_GAME_ID);
        let (width, height, rgba) = (g.width, g.height, g.rgba);
        let saved_path = crate::client::queue_local_shot(app, gid, &wanted, at, width, height, rgba)?;
        let shown = saved_path.to_string_lossy().into_owned();
        remember(&shown);
        return Ok(Saved { path: shown, name: display, platform_id, folder: wanted });
    }

    // Destino en la biblioteca: Raiz/<Plataforma>/<Juego>.
    let mut why = String::new();
    let lib_dest = match (&cfg.root, cfg.platforms.iter().find(|p| p.id == platform_id).or_else(|| cfg.platforms.first())) {
        (Some(root), Some(plat)) if Path::new(root).is_dir() => {
            let root_p = Path::new(root);
            let plat_folder = resolve_folder(root_p, &plat.folder);
            let folder = resolve_folder(&root_p.join(&plat_folder), &wanted);
            Some((capture::destination_dir(root_p, &plat_folder, &folder), plat.id.clone(), folder))
        }
        (None, _) => {
            why = "no hay carpeta de biblioteca".into();
            None
        }
        (Some(root), _) => {
            why = format!("no se encuentra {root}");
            None
        }
    };

    let (width, height, rgba) = (g.width, g.height, g.rgba);
    if let Some((dir, plat_id, folder)) = lib_dest {
        let path = capture::unique_path(&dir, &capture::capture_filename(&folder, at));
        // Se guarda una copia por si falla y hay que intentarlo en la carpeta de emergencia.
        match capture::save_rgba_png(&path, width, height, rgba.clone()) {
            Ok(()) => {
                // Sin notificacion del sistema en capturas normales: ya avisan el obturador, la vibracion, la miniatura
                // en la esquina y el cartel interno; el toast de Windows metia un segundo sonido y podia hacer parpadear el juego.
                let shown = path.to_string_lossy().into_owned();
                remember(&shown);
                return Ok(Saved { path: shown, name: display, platform_id: plat_id, folder });
            }
            Err(e) => why = format!("no se pudo guardar en la biblioteca: {e}"),
        }
    }

    let dir = fallback_dir(app).ok_or_else(|| format!("No se pudo guardar ({why})"))?;
    let path = capture::unique_path(&dir, &capture::capture_filename(&wanted, at));
    capture::save_rgba_png(&path, width, height, rgba).map_err(|e| format!("No se pudo guardar ({why}; {e})"))?;
    let shown = path.to_string_lossy().into_owned();
    let _ = app
        .notification()
        .builder()
        .title("Visor de capturas")
        .body(format!("Captura guardada en {} ({why})", dir.display()))
        .show();
    remember(&shown);
    Ok(Saved { path: shown, name: format!("{display} (en {})", dir.display()), platform_id: platform_id.clone(), folder: wanted })
}
