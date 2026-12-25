//! Capa Tauri: solo traduce comandos de la interfaz a llamadas a `visor-core`.
mod achievements;
mod achpop;
mod ai;
mod anki;
mod audio;
mod autostart;
mod backup;
mod client;
mod display;
mod fg;
mod glossary;
mod hud;
mod hw;
mod input;
mod installs;
mod launcher;
mod learnkey;
mod library;
mod lossless;
mod magpie;
mod mixer;
mod mouse;
mod nexus;
#[cfg(windows)]
mod nintendo;
mod novel;
mod nvapi;
mod outputs;
mod overlay;
mod pad;
mod bt_haptics;
mod pad_speaker;
mod peek;
mod perf;
mod platform;
mod preflight;
mod procs;
mod quickmenu;
mod quiet;
mod partida;
mod reader;
mod releases;
mod remote;
mod remote_call;
mod saves;
mod sgdb;
mod shots;
mod single;
mod snap;
mod state;
mod apollo;
mod stream;
mod stream_touch;
mod texthook;
mod tray;
mod trash;
mod voice;

use state::AppState;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use visor_core::capture::{combo_mask, combos_overlap, mouse_button_index};
use visor_core::config::Config;
use visor_core::db::{data as dbd, Db};
use visor_core::art::ArtKind;
use visor_core::games::{self, ManualGame};
use visor_core::gamedirs;
use visor_core::importer::{self, ArtCopy, ImportReport};
use visor_core::palette::PaletteCache;
use visor_core::scan::ScanOpts;
use visor_core::userdata::{self, HiddenEntry};
use visor_core::{catalog, relpath, scan, thumbs, Library};

/// El protocolo `asset:` solo sirve rutas dentro de un ambito. La raiz la elige el usuario en
/// tiempo de ejecucion, asi que se autoriza aqui (solo lectura de imagenes por la webview).
static PANIC_LOG: OnceLock<PathBuf> = OnceLock::new();

/// Si algo entra en panico (p.ej. durante el overlay sobre el juego), `panic = "abort"` mata la
/// app sin dejar rastro. Este gancho deja constancia en disco y en el log del menu antes de abortar.
fn install_panic_hook(config_dir: PathBuf) {
    let _ = PANIC_LOG.set(config_dir.join("panic.log"));
    std::panic::set_hook(Box::new(|info| {
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let location = info.location().map(|l| l.to_string()).unwrap_or_else(|| "?".into());
        let backtrace = std::backtrace::Backtrace::force_capture();
        let msg = format!("PANIC [{thread}] en {location}: {info}\n{backtrace}\n");
        quickmenu::log(&format!("panico [{thread}] en {location}: {info}"));
        magpie::shutdown();
        if let Some(p) = PANIC_LOG.get().and_then(|p| p.parent()) {
            stream::restore_cursor(p);
        }
        if let Some(p) = PANIC_LOG.get() {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
                let _ = f.write_all(format!("{} {msg}", chrono::Local::now().format("%H:%M:%S%.3f")).as_bytes());
            }
        }
    }));
}

fn allow_root(app: &AppHandle, root: &str) {
    let _ = app.asset_protocol_scope().allow_directory(Path::new(root), true);
}

/// Registra (o quita) los atajos globales: captura de pantalla, grabacion del audio del juego, cambio de salida de
/// audio y menu sobre el juego. Si uno falla se sigue con los demas y se devuelven todos los errores. Un atajo repetido solo se registra una vez.
pub(crate) fn apply_hotkeys(app: &AppHandle, capture: &str, record: &str, audio: &str, overlay: &str) -> Result<(), String> {
    use tauri_plugin_global_shortcut::Shortcut;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errs = Vec::new();
    let mut done: Vec<Shortcut> = Vec::new();
    for (key, what) in [(capture, "captura"), (record, "grabación"), (audio, "cambio de audio"), (overlay, "menú del juego")] {
        if key.trim().is_empty() {
            continue;
        }
        if let Ok(sc) = key.parse::<Shortcut>() {
            if done.contains(&sc) {
                continue;
            }
            done.push(sc);
        }
        if let Err(e) = gs.register(key) {
            errs.push(format!("No se pudo registrar el atajo de {what} {key}: {e}"));
        }
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs.join(" "))
    }
}

/// Dos atajos distintos no pueden ser el mismo (el segundo no se registraria).
pub(crate) fn hotkey_clash(a: &str, b: &str) -> bool {
    use tauri_plugin_global_shortcut::Shortcut;
    !a.trim().is_empty() && matches!((a.parse::<Shortcut>(), b.parse::<Shortcut>()), (Ok(x), Ok(y)) if x == y)
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
fn save_config(app: AppHandle, state: State<'_, AppState>, config: Config) -> Result<(), String> {
    if let Some(r) = &config.root {
        allow_root(&app, r);
    }
    let mut config = config;
    let (old_hotkey, old_record, old_audio, old_overlay) = {
        let c = state.config.lock().unwrap();
        (c.capture_hotkey.clone(), c.record_hotkey.clone(), c.audio_hotkey.clone(), c.overlay_hotkey.clone())
    };
    // Si el atajo nuevo no se puede registrar (otro programa lo usa), se mantiene el anterior y se avisa.
    let mut hotkey_err = None;
    if old_hotkey != config.capture_hotkey || old_record != config.record_hotkey || old_audio != config.audio_hotkey || old_overlay != config.overlay_hotkey {
        let clash = if hotkey_clash(&config.capture_hotkey, &config.record_hotkey) {
            Some("El atajo de grabación no puede ser el mismo que el de captura.")
        } else if hotkey_clash(&config.capture_hotkey, &config.audio_hotkey) || hotkey_clash(&config.record_hotkey, &config.audio_hotkey) {
            Some("El atajo de audio no puede repetir el de captura ni el de grabación.")
        } else if [&config.capture_hotkey, &config.record_hotkey, &config.audio_hotkey].iter().any(|k| hotkey_clash(k, &config.overlay_hotkey)) {
            Some("El atajo del menú no puede repetir el de captura, grabación ni audio.")
        } else {
            None
        };
        let r = match clash {
            Some(m) => Err(m.to_string()),
            None => apply_hotkeys(&app, &config.capture_hotkey, &config.record_hotkey, &config.audio_hotkey, &config.overlay_hotkey),
        };
        if let Err(e) = r {
            let _ = apply_hotkeys(&app, &old_hotkey, &old_record, &old_audio, &old_overlay);
            config.capture_hotkey = old_hotkey;
            config.record_hotkey = old_record;
            config.audio_hotkey = old_audio;
            config.overlay_hotkey = old_overlay;
            hotkey_err = Some(e);
        }
    }
    // Una combinacion que contiene a otra las dispararia a la vez; lo mismo con el raton.
    // Guardamos y actualizamos bajo el mismo lock para evitar carreras con `set_device_name` u otro `save_config`.
    let (keep_in_tray, start_with_windows, theme) = {
        let mut c = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let menu = combo_mask(&config.overlay_combo);
        if combos_overlap(menu, combo_mask(&config.capture_combo)) || combos_overlap(menu, combo_mask(&config.audio_combo)) {
            config.overlay_combo = c.overlay_combo.clone();
            config.capture_combo = c.capture_combo.clone();
            config.audio_combo = c.audio_combo.clone();
            hotkey_err = Some("La combinación del menú no puede compartir botones con la de captura ni con la de audio.".to_string());
        }
        if !config.overlay_mouse.is_empty() && config.overlay_mouse == config.capture_mouse {
            config.overlay_mouse = c.overlay_mouse.clone();
            config.capture_mouse = c.capture_mouse.clone();
            hotkey_err = Some("El botón del ratón del menú no puede ser el mismo que el de captura.".to_string());
        }
        // El codigo fijo del movil ya no se usa (el emparejamiento es por solicitud): se conserva el guardado, sin leerlo.
        config.remote_token = c.remote_token.clone();
        config.remote_id = c.remote_id.clone();
        // El nombre del equipo se cambia con `set_device_name` (reinicia el descubrimiento).
        config.device_name = c.device_name.clone();
        // Las capturas van siempre en la biblioteca: la interfaz no elige la raiz.
        config.root = c.root.clone();
        // En `Missing` no escribimos en la ruta de biblioteca (crearia la carpeta en un disco que no esta),
        // pero si persistimos en `local_config_file()` (`config_dir/config.json`) para conservar claves de IA y atajos locales.
        config.save(&state.local_config_file()).map_err(|e| e.to_string())?;
        state.combo_mask.store(combo_mask(&config.capture_combo), Ordering::Relaxed);
        state.audio_mask.store(combo_mask(&config.audio_combo), Ordering::Relaxed);
        state.overlay_mask.store(combo_mask(&config.overlay_combo), Ordering::Relaxed);
        state.mouse_button.store(mouse_button_index(&config.capture_mouse), Ordering::Relaxed);
        state.overlay_mouse.store(mouse_button_index(&config.overlay_mouse), Ordering::Relaxed);
        pad::set_bridge_enabled(config.nexus_pad_bridge);
        let keep_in_tray = config.keep_in_tray || config.start_with_windows;
        let start_with_windows = config.start_with_windows;
        let theme = config.theme.clone();
        *c = config;
        (keep_in_tray, start_with_windows, theme)
    };
    reader::overlay::set_theme(&app, &theme);
    remote::apply(&app);
    tray::sync(&app, keep_in_tray);
    autostart::sync(start_with_windows);
    hotkey_err.map_or(Ok(()), Err)
}

/// Detecta juegos y escanea toda la biblioteca (tambien lo oculto, marcado `hidden`), sincroniza el catalogo y
/// guarda la cache de acentos. Bloquea: llamarla fuera del hilo de la interfaz. La usan `scan_library` y el
/// servidor del movil, para que los dos vean lo mismo. Devuelve la biblioteca, los juegos detectados y la raiz.
pub(crate) fn scan_full(state: &AppState) -> (Library, Vec<games::Game>, Config) {
    let cfg = state.config.lock().unwrap().clone();
    let manual = state::log_db("juegos", state.db.with(dbd::manual_load));
    let stats = state.stats.lock().unwrap().clone();
    let hidden = state.hidden.lock().unwrap().clone();
    let prefs = state.prefs.lock().unwrap().clone();
    let sgdb_dir = state.sgdb_dir();
    let found = games::all_games(&manual);
    let root = cfg.root.as_deref().map(Path::new);
    let t0 = std::time::Instant::now();
    // El catalogo hace de cache: solo se abren las imagenes nuevas o modificadas para leer sus dimensiones.
    let cache = root.map(|r| state::log_db("catalogo", state.db.with(|c| catalog::load_cache(c, r))));
    let t1 = t0.elapsed();
    let console = state::log_db("nintendo", state.db.with(|c| visor_core::nintendo::merge::console_times(c, chrono::Local::now())));
    let console = (!console.is_empty()).then_some(console);
    let opts = ScanOpts {
        hidden: &hidden,
        // Se escanea todo (tambien lo oculto) para que el catalogo este completo; se filtra despues.
        show_hidden: true,
        prefs: Some(&prefs),
        palettes: Some(&state.palettes),
        sgdb_dir: Some(&sgdb_dir),
        shot_cache: cache.as_ref(),
        console: console.as_ref(),
    };
    let mut lib = scan::scan_library_ex(root, &cfg.platforms, &found, &stats, &opts);
    installs::fill_installed(state, &mut lib);
    let t2 = t0.elapsed();
    state.palettes.save(&state.palettes_file());
    if let Some(r) = root {
        let now = chrono::Local::now().timestamp_millis();
        state::log_db_err("catalogo", state.db.with(|c| catalog::sync(c, r, &lib, now)).map(|_| ()));
    }
    eprintln!("escaneo: cache {t1:?} · disco {:?} · catalogo {:?}", t2 - t1, t0.elapsed() - t2);
    (lib, found, cfg)
}

/// Detecta juegos y escanea la biblioteca en un hilo aparte para no bloquear la interfaz.
#[tauri::command]
async fn scan_library(app: AppHandle, state: State<'_, AppState>) -> Result<Library, String> {
    if let Some(r) = &state.config.lock().unwrap().root {
        allow_root(&app, r);
    }
    let app2 = app.clone();
    let (mut lib, found, cfg) = tauri::async_runtime::spawn_blocking(move || scan_full(&app2.state::<AppState>()))
        .await
        .map_err(|e| e.to_string())?;
    if !cfg.show_hidden {
        for p in lib.platforms.iter_mut() {
            p.titles.retain(|t| !t.hidden);
        }
    }
    {
        let refs: Vec<state::LibTitleRef> = lib
            .platforms
            .iter()
            .flat_map(|p| {
                p.titles.iter().map(move |t| state::LibTitleRef {
                    key: t.game_id.clone().unwrap_or_else(|| t.id.clone()),
                    game_id: t.game_id.clone(),
                    name: t.name.clone(),
                    folder: t.folder.clone(),
                    platform: p.id.clone(),
                })
            })
            .collect();
        *state.lib_titles.lock().unwrap() = refs;
    }
    *state.games.lock().unwrap() = found;
    achievements::spawn_library_sync(&app);
    if let Some(r) = cfg.root {
        save_snapshot(&state.cache_dir, &r, &lib);
        start_hasher(state.db.clone(), PathBuf::from(r), state.hashing.clone());
    }
    Ok(lib)
}

#[derive(serde::Serialize)]
struct SnapRef<'a> {
    root: &'a str,
    lib: &'a Library,
}

#[derive(serde::Deserialize)]
struct Snap {
    root: String,
    lib: Library,
}

/// Guarda la ultima biblioteca escaneada (en la cache local, no en la biblioteca) para enseñarla al instante al abrir.
fn save_snapshot(cache_dir: &Path, root: &str, lib: &Library) {
    let Ok(bytes) = serde_json::to_vec(&SnapRef { root, lib }) else { return };
    let file = cache_dir.join("library-snapshot.json");
    std::thread::spawn(move || {
        let tmp = file.with_extension("tmp");
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &file);
        }
    });
}

/// La biblioteca del ultimo escaneo, para pintar la interfaz sin esperar al disco. `None` si no hay o es de otra raiz.
#[tauri::command]
async fn cached_library(state: State<'_, AppState>) -> Result<Option<Library>, String> {
    let (cfg_root, show_hidden) = {
        let c = state.config.lock().unwrap();
        (c.root.clone(), c.show_hidden)
    };
    let Some(root) = cfg_root else { return Ok(None) };
    let file = state.cache_dir.join("library-snapshot.json");
    let snap = tauri::async_runtime::spawn_blocking(move || {
        let snap: Snap = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        (snap.root == root).then_some(snap.lib)
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(snap.map(|mut lib| {
        if !show_hidden {
            for p in lib.platforms.iter_mut() {
                p.titles.retain(|t| !t.hidden);
            }
        }
        lib
    }))
}

/// Calcula en segundo plano las huellas que falten en el catalogo (una sola tanda a la vez).
fn start_hasher(db: Arc<Db>, root: PathBuf, busy: Arc<std::sync::atomic::AtomicBool>) {
    if busy.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        // Lee capturas del disco: se corta si empieza una partida y sigue en la proxima tanda.
        let r = catalog::hash_pending(&db, &root, crate::quiet::in_game);
        busy.store(false, Ordering::SeqCst);
        match r {
            Ok(0) => {}
            Ok(n) => eprintln!("catalogo: {n} huellas nuevas"),
            Err(e) => eprintln!("catalogo: {e:#}"),
        }
    });
}

/// Favoritas en memoria (rutas absolutas). En la base se guardan portables (relativas a la raiz):
/// al cargar se pasan a portables las absolutas que caigan dentro de la raiz y se resuelven todas.
fn load_favorites(db: &Db, root: Option<&Path>) -> Vec<String> {
    if let Some(r) = root {
        state::log_db_err("favoritas", db.with(|c| dbd::favorites_relativize(c, r)).map(|_| ()));
    }
    state::log_db("favoritas", db.with(dbd::favorites_load)).iter().map(|p| relpath::resolved(root, p)).collect()
}

/// Raiz configurada, si la hay.
fn root_of(state: &AppState) -> Option<PathBuf> {
    state.config.lock().unwrap().root.as_ref().map(PathBuf::from)
}

/// Devuelve la ruta de la miniatura de una imagen (la genera si no existe).
#[tauri::command]
async fn get_thumb(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let dir = state.thumbs_dir();
    tauri::async_runtime::spawn_blocking(move || {
        thumbs::ensure_thumb_pooled(&dir, Path::new(&path))
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Clone, serde::Serialize)]
struct ThumbReady {
    src: String,
    thumb: String,
}

static PENDING_THUMBS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Lanza los lotes de precalentado aplazados durante la partida (desde `quiet::game_ended`).
pub(crate) fn flush_pending_thumbs(app: &AppHandle) {
    let paths = {
        let mut q = PENDING_THUMBS.lock().unwrap();
        if q.is_empty() {
            return;
        }
        std::mem::take(&mut *q)
    };
    let state = app.state::<AppState>();
    let app = app.clone();
    thumbs::prefetch(state.thumbs_dir(), paths, move |src, th| {
        let _ = app.emit(
            "thumb-ready",
            ThumbReady { src: src.to_string(), thumb: th.to_string_lossy().into_owned() },
        );
    });
}

/// Precalienta miniaturas en el pool de rayon; avisa con el evento `thumb-ready`.
/// Si hay un juego en marcha, guarda las rutas para no leer del disco durante la partida.
#[tauri::command]
fn prefetch_thumbs(app: AppHandle, state: State<'_, AppState>, paths: Vec<String>) {
    if quiet::in_game() {
        let mut q = PENDING_THUMBS.lock().unwrap();
        for p in paths {
            if !q.contains(&p) {
                q.push(p);
            }
        }
        return;
    }
    thumbs::prefetch(state.thumbs_dir(), paths, move |src, th| {
        let _ = app.emit(
            "thumb-ready",
            ThumbReady { src: src.to_string(), thumb: th.to_string_lossy().into_owned() },
        );
    });
}

#[tauri::command]
fn get_favorites(state: State<'_, AppState>) -> Vec<String> {
    state.favorites.lock().unwrap().clone()
}

#[tauri::command]
fn set_favorite(state: State<'_, AppState>, path: String, on: bool) -> Result<(), String> {
    let mut f = state.favorites.lock().unwrap();
    f.retain(|p| p != &path);
    if on {
        f.push(path.clone());
    }
    let key = relpath::stored(root_of(&state).as_deref(), &path);
    state.db.with(|c| dbd::favorite_set(c, &key, on)).map_err(|e| e.to_string())
}

/// Lanza un juego detectado por el ultimo escaneo.
#[tauri::command]
fn launch_game(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let game = state.games.lock().unwrap().iter().find(|g| g.id == id).cloned().ok_or("Juego no encontrado: vuelve a escanear")?;
    launcher::start(&app, game)
}

/// Generacion del aviso de meta pendiente: uno nuevo (otra partida) anula el anterior.
static GOAL_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Aviso sobre el juego cuando la partida en curso llegue a la meta diaria de lectura. La app calcula la hora (`at`,
/// ms reales) con las partidas de hoy; aqui se espera y, si la partida de `id` sigue en marcha, sale el cartel.
#[tauri::command]
fn goal_notice(app: AppHandle, id: String, at: i64, text: String, days: u32, key: String, sub: Option<String>) {
    let sub = sub.unwrap_or_default();
    let gen = GOAL_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = std::thread::Builder::new().name("goal-notice".into()).spawn(move || loop {
        if GOAL_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        let same = app.state::<AppState>().active.lock().unwrap().as_ref().map(|a| a.id == id).unwrap_or(false);
        if !same {
            return;
        }
        let now = chrono_now_ms();
        if now >= at {
            overlay::goal(&key, days, &text, &sub);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis((at - now).clamp(50, 5000) as u64));
    });
}

/// Abre en el explorador la carpeta de capturas de un titulo (solo dentro de la raiz configurada).
#[tauri::command]
fn open_folder(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let root = state.config.lock().unwrap().root.clone().ok_or("Sin carpeta raiz")?;
    let p = PathBuf::from(&path);
    if !games::path_inside(&path, &root) {
        return Err("Esa carpeta esta fuera de la biblioteca".into());
    }
    if !p.is_dir() {
        return Err("La carpeta aun no existe: se creara con la primera captura".into());
    }
    launcher::open_folder(&p)
}

#[cfg(windows)]
pub(crate) fn steam_root_path() -> Option<PathBuf> {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            w!("SteamPath"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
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

#[cfg(not(windows))]
pub(crate) fn steam_root_path() -> Option<PathBuf> {
    None
}

fn steam_manifest_meta(app_id: &str, steam_root: &Path) -> Option<(String, String)> {
    let fname = format!("appmanifest_{app_id}.acf");
    for lib in visor_core::achievements::detect::steam_library_dirs(steam_root) {
        let steamapps = lib.join("steamapps");
        let manifest = steamapps.join(&fname);
        if let Ok(txt) = std::fs::read_to_string(&manifest) {
            if let Some((_, name, installdir)) = visor_core::achievements::detect::parse_appmanifest_meta(&txt) {
                let dir = steamapps.join("common").join(&installdir);
                let dir_str = dir.is_dir().then(|| dir.to_string_lossy().into_owned()).unwrap_or_default();
                return Some((name, dir_str));
            }
        }
    }
    None
}

/// Si `exe_path` pertenece a un juego oficial instalado en una libreria de Steam (con `appmanifest_*.acf`
/// y sin `.ini` de emulador junto al ejecutable ni en la raiz del juego), devuelve `(app_id, name, install_dir)`.
fn official_steam_for_exe(exe_path: &Path) -> Option<(String, Option<String>, String)> {
    let steam_root = steam_root_path()?;
    let app_id = visor_core::achievements::detect::find_official_steam_app_id_for_exe(exe_path, &steam_root)?;
    let manifest = steam_manifest_meta(&app_id, &steam_root);
    let name = manifest.as_ref().map(|(n, _)| n.clone()).filter(|n| !n.is_empty());
    let install_dir = manifest
        .map(|(_, d)| d)
        .filter(|d| !d.is_empty())
        .or_else(|| exe_path.parent().map(|d| d.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Some((app_id, name, install_dir))
}

fn resolve_steam_entry(raw: &str) -> Result<(String, Option<String>, Option<String>), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Indica el AppID, la URI steam://rungameid/ o el ejecutable del juego de Steam".into());
    }
    let steam_root = steam_root_path();
    let p = Path::new(trimmed);
    let app_id = if let Some(id) = games::parse_steam_app_id(trimmed) {
        id
    } else if p.is_file() {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext == "url" {
            let content = std::fs::read_to_string(p).map_err(|e| format!("No se pudo leer el acceso directo .url: {e}"))?;
            games::parse_steam_app_id(&content).ok_or("El archivo .url no es un acceso directo de Steam")?
        } else {
            let dir = p.parent().unwrap_or(p);
            visor_core::achievements::detect::find_app_id_with_steam(dir, Some(p), steam_root.as_deref())
                .ok_or("No se encontró el AppID de Steam para ese ejecutable")?
        }
    } else {
        return Err("No se reconoció un AppID de Steam válido ni un archivo existente".into());
    };
    let manifest = steam_root.as_deref().and_then(|r| steam_manifest_meta(&app_id, r));
    let name = manifest.as_ref().map(|(n, _)| n.clone()).filter(|n| !n.is_empty());
    let install_dir = manifest
        .map(|(_, d)| d)
        .filter(|d| !d.is_empty())
        .or_else(|| {
            if p.is_file() && !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("url")) {
                p.parent().map(|d| d.to_string_lossy().into_owned())
            } else {
                None
            }
        });
    Ok((app_id, name, install_dir))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct NewGame {
    /// "exe" | "emulator" | "captures" | "steam"
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    exe: String,
    #[serde(default)]
    args: String,
    #[serde(default)]
    rom: String,
    #[serde(default)]
    platform: String,
    /// Grafismos opcionales que se COPIAN a la carpeta del juego.
    #[serde(default)]
    hero: String,
    #[serde(default)]
    logo: String,
    #[serde(default)]
    cover: String,
}

#[derive(serde::Serialize)]
struct AddReport {
    /// Avisos para el usuario (grafismos que ya existian, que no se pudieron copiar...).
    notes: Vec<String>,
}

/// Anade una entrada a la tabla de juegos (juego .exe, emulador + ROM, juego de Steam o solo capturas) y copia los grafismos elegidos a la carpeta del juego. Nunca mueve ni modifica los originales.
#[tauri::command]
fn add_game(state: State<'_, AppState>, game: NewGame) -> Result<AddReport, String> {
    let cfg = state.config.lock().unwrap().clone();
    let mut name = game.name.trim().to_string();
    let mut notes = Vec::new();
    let mut entry = ManualGame { name: name.clone(), kind: game.kind.clone(), platform: game.platform.clone(), ..Default::default() };
    match game.kind.as_str() {
        "exe" | "emulator" | "captures" | "steam" => {}
        _ => return Err("Tipo de juego desconocido".into()),
    }
    let plat = cfg.platforms.iter().find(|p| p.id == game.platform).ok_or("Plataforma desconocida")?.clone();
    match game.kind.as_str() {
        "exe" | "emulator" => {
            if name.is_empty() {
                return Err("Falta el nombre".into());
            }
            if !Path::new(&game.exe).is_file() {
                return Err("El ejecutable no existe".into());
            }
            if game.kind == "emulator" && !Path::new(&game.rom).is_file() {
                return Err("La ROM no existe".into());
            }
            entry.id = games::new_manual_id();
            if game.kind == "exe" {
                if let Some((app_id, _manifest_name, install_dir)) = official_steam_for_exe(Path::new(&game.exe)) {
                    entry.kind = "steam".into();
                    entry.exe = app_id.clone();
                    entry.args = game.args.clone();
                    entry.workdir = install_dir;
                    entry.rom = game.exe.clone();
                    launcher::ensure_steam_app_ready_if_closed(&app_id);
                    notes.push(format!("Detectado en Steam: se abrirá desde Steam (AppID {app_id})"));
                } else {
                    entry.exe = game.exe.clone();
                    entry.args = game.args.clone();
                    entry.rom = game.rom.clone();
                }
            } else {
                entry.exe = game.exe.clone();
                entry.args = game.args.clone();
                entry.rom = game.rom.clone();
            }
        }
        "steam" => {
            let (app_id, manifest_name, install_dir) = resolve_steam_entry(&game.exe)?;
            if name.is_empty() {
                if let Some(mn) = manifest_name {
                    name = mn;
                } else {
                    return Err("Falta el nombre".into());
                }
            }
            entry.id = games::new_manual_id();
            entry.name = name.clone();
            entry.exe = app_id.clone();
            entry.args = game.args.clone();
            entry.workdir = install_dir.unwrap_or_else(|| game.rom.trim().to_string());
            launcher::ensure_steam_app_ready_if_closed(&app_id);
        }
        _ => {
            if name.is_empty() {
                return Err("Falta el nombre".into());
            }
            entry.id = games::new_manual_id();
        }
    }
    let arts = [(ArtKind::Hero, &game.hero, "hero"), (ArtKind::Logo, &game.logo, "logo"), (ArtKind::Cover, &game.cover, "portada")];
    let want_dir = game.kind == "captures" || arts.iter().any(|(_, p, _)| !p.is_empty());
    if want_dir {
        let root = cfg.root.clone().ok_or("Elige primero la carpeta de la biblioteca")?;
        let root_p = Path::new(&root);
        let dir = importer::title_dir(root_p, &plat.folder, &games::sanitize_folder_name(&name));
        if !importer::is_within_root(root_p, &dir) {
            return Err("La carpeta de capturas no existe o esta fuera de la biblioteca".into());
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la carpeta del juego: {e}"))?;
        for (kind, src, label) in arts {
            if src.is_empty() {
                continue;
            }
            match importer::copy_art(&dir, kind, Path::new(src)) {
                Ok(ArtCopy::Copied(_)) => {}
                Ok(ArtCopy::Exists) => notes.push(format!("Ya habia un {label} en la carpeta: no se sobrescribe")),
                Err(e) => notes.push(format!("{label}: {e}")),
            }
        }
    }
    state.db.with(|c| dbd::manual_add(c, &entry)).map_err(|e| e.to_string())?;
    // Si coincide con un titulo en Deseados (por Steam AppID o nombre), lo quita automaticamente de Deseados.
    let now = chrono_now_ms();
    let _ = state.db.with(|c| {
        let steam_id = (game.kind == "steam" && !entry.exe.trim().is_empty()).then_some(entry.exe.trim());
        if let Some(sid) = steam_id {
            let _ = visor_core::releases::set_title_ext_ids(c, &entry.id, Some(sid), None, None, now);
        }
        let sids: Vec<String> = steam_id.map(|s| vec![s.to_string()]).unwrap_or_default();
        let _ = visor_core::releases::reconcile_wishlist(c, &sids, &[], &[], &[entry.name.clone()]);
        Ok::<(), anyhow::Error>(())
    });
    Ok(AddReport { notes })
}

/// Busca juegos en las subcarpetas de un directorio (una por juego) para el asistente de carpeta de juegos.
#[tauri::command]
async fn scan_games_dir(state: State<'_, AppState>, dir: String) -> Result<gamedirs::DirScan, String> {
    let existing = state.db.with(dbd::manual_load).map_err(|e| e.to_string())?;
    if !Path::new(&dir).is_dir() {
        return Err("Esa carpeta no existe".into());
    }
    tauri::async_runtime::spawn_blocking(move || gamedirs::scan_game_dirs(Path::new(&dir), &existing))
        .await
        .map_err(|e| e.to_string())
}

/// Oculta o muestra un titulo. Solo escribe en la base; los archivos del juego no se tocan.
#[tauri::command]
fn set_hidden(state: State<'_, AppState>, id: String, name: String, platform: String, hidden: bool) -> Result<(), String> {
    let mut l = state.hidden.lock().unwrap();
    let entry = HiddenEntry { id, name, platform };
    userdata::set_hidden(&mut l, entry.clone(), hidden);
    state.db.with(|c| dbd::hidden_set(c, &entry, hidden)).map_err(|e| e.to_string())
}

/// Fija (o quita con `None`) el color de acento manual de un titulo.
#[tauri::command]
fn set_accent_override(state: State<'_, AppState>, id: String, color: Option<String>) -> Result<(), String> {
    let mut p = state.prefs.lock().unwrap();
    userdata::set_accent(&mut p, &id, color.as_deref())?;
    state.db.with(|c| dbd::pref_save(c, &id, p.get(&id))).map_err(|e| e.to_string())
}

/// Recuerda el orden de capturas de un titulo.
#[tauri::command]
fn set_sort_pref(state: State<'_, AppState>, id: String, mode: String) -> Result<(), String> {
    let mut p = state.prefs.lock().unwrap();
    userdata::set_sort(&mut p, &id, &mode)?;
    state.db.with(|c| dbd::pref_save(c, &id, p.get(&id))).map_err(|e| e.to_string())
}

/// Guarda en la base la fila de estado de un titulo tal y como esta en memoria (o la borra si ya no tiene estado).
fn save_status_row(state: &AppState, p: &userdata::TitlePrefs, id: &str, now: i64) -> Result<(), String> {
    let cur = p.get(id).and_then(|x| x.status.as_deref().map(|s| (s.to_string(), x.finished_ms, x.rating, x.list_pos, x.snooze_ms)));
    state
        .db
        .with(|c| {
            dbd::status_save(c, id, cur.as_ref().map(|(s, f, ..)| (s.as_str(), *f)), now)?;
            if let Some((_, _, r, l, sn)) = &cur {
                dbd::status_extra_save(c, id, *r, *l, *sn)?;
            }
            Ok::<(), anyhow::Error>(())
        })
        .map_err(|e| e.to_string())
}

/// Estado de un titulo ("none" | "pending" | "playing" | "finished" | "dropped"). Terminado guarda la fecha
/// (`finished_ms`, la de hoy si no se da) y una nota de 1 a 5 (`rating`; 0 o sin valor = sin nota).
#[tauri::command]
fn set_title_status(state: State<'_, AppState>, id: String, status: String, finished_ms: Option<i64>, rating: Option<i64>) -> Result<(), String> {
    let now = chrono_now_ms();
    let mut p = state.prefs.lock().unwrap();
    userdata::set_status(&mut p, &id, &status, now)?;
    if status == "finished" {
        userdata::set_finish(&mut p, &id, finished_ms, rating);
    }
    save_status_row(&state, &p, &id, now)
}

/// Orden manual de los pendientes: los ids en el orden en que van (de izquierda a derecha en «Mi lista»).
#[tauri::command]
fn set_pending_order(state: State<'_, AppState>, ids: Vec<String>) -> Result<(), String> {
    let mut p = state.prefs.lock().unwrap();
    let order = userdata::set_pending_order(&mut p, &ids);
    state.db.with(|c| dbd::pending_order_save(c, &order)).map_err(|e| e.to_string())
}

/// «Dejarlo» ante el aviso de juegos parados: no se vuelve a preguntar por ellos hasta que se jueguen otra vez.
#[tauri::command]
fn snooze_stalled(state: State<'_, AppState>, ids: Vec<String>) -> Result<(), String> {
    let now = chrono_now_ms();
    let mut p = state.prefs.lock().unwrap();
    let done = userdata::set_snooze(&mut p, &ids, now);
    state.db.with(|c| dbd::snooze_save(c, &done, now)).map_err(|e| e.to_string())
}

/// Cifras de un juego que no viajan con la biblioteca (lanzamientos, primer inicio, tiempo interactivo).
#[tauri::command]
fn game_stats(state: State<'_, AppState>, id: String) -> Result<dbd::GameStatsDb, String> {
    state.db.with(|c| dbd::game_stats(c, &id)).map_err(|e| e.to_string())
}

/// Fecha de lanzamiento puesta a mano (año; mes y dia opcionales). `year` sin valor la quita.
#[tauri::command]
fn set_release_date(state: State<'_, AppState>, id: String, year: Option<i32>, month: Option<u32>, day: Option<u32>) -> Result<(), String> {
    let mut p = state.prefs.lock().unwrap();
    let date = year.map(|year| userdata::ReleaseDate { year, month, day, auto: false });
    userdata::set_release(&mut p, &id, date)?;
    let cur = p.get(&id).and_then(|x| x.release);
    state.db.with(|c| dbd::release_save(c, &id, cur.as_ref())).map_err(|e| e.to_string())
}

fn chrono_now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Elige el escalado con Magpie de un juego ("off" | "auto" | "2x" | "4x"). Si el juego esta abierto con el
/// sidecar integrado, reaplica el escalado al vuelo.
#[tauri::command]
fn set_magpie_mode(app: AppHandle, state: State<'_, AppState>, id: String, mode: String) -> Result<(), String> {
    {
        let mut p = state.prefs.lock().unwrap();
        userdata::set_magpie_mode(&mut p, &id, &mode)?;
        state.db.with(|c| dbd::pref_save(c, &id, p.get(&id))).map_err(|e| e.to_string())?;
    }
    let a = app.clone();
    std::thread::spawn(move || magpie::on_mode_changed(a, id));
    Ok(())
}

/// Donde esta Magpie, si esta abierto, si tiene los modelos CuNNy2 y que motor esta activo.
#[tauri::command]
async fn magpie_status(app: AppHandle, state: State<'_, AppState>) -> Result<magpie::MagpieStatus, String> {
    let (configured, backend) = {
        let c = state.config.lock().unwrap();
        (c.magpie_exe.clone(), c.magpie_backend.clone())
    };
    let res_dir = app.path().resource_dir().ok();
    tauri::async_runtime::spawn_blocking(move || magpie::status(&configured, &backend, res_dir.as_deref()))
        .await
        .map_err(|e| e.to_string())
}

/// Estado de la app «Juego actual» en Apollo (si se encuentra, si esta creada y si esta al dia).
#[tauri::command]
async fn stream_app_status(state: State<'_, AppState>) -> Result<apollo::ApolloStatus, String> {
    let port = state.config.lock().unwrap().remote_port;
    tauri::async_runtime::spawn_blocking(move || apollo::status(port)).await.map_err(|e| e.to_string())
}

/// Crea o actualiza «Juego actual» en Apollo y reinicia su servicio (pide permisos de administrador).
#[tauri::command]
async fn stream_app_install(state: State<'_, AppState>) -> Result<apollo::ApolloStatus, String> {
    let port = state.config.lock().unwrap().remote_port;
    tauri::async_runtime::spawn_blocking(move || apollo::install(port)).await.map_err(|e| e.to_string())?
}

/// Colecciones guardadas (agrupaciones virtuales de juegos de una categoria; antes sagas).
#[tauri::command]
fn get_collections(state: State<'_, AppState>) -> Vec<visor_core::sagas::Saga> {
    state::log_db("sagas", state.db.with(dbd::sagas_load))
}

/// Guarda la lista completa de colecciones y devuelve la lista saneada. No toca capturas.
#[tauri::command]
fn save_collections(state: State<'_, AppState>, collections: Vec<visor_core::sagas::Saga>) -> Result<Vec<visor_core::sagas::Saga>, String> {
    let clean = visor_core::sagas::sanitize(&collections);
    state.db.with(|c| dbd::sagas_replace(c, &clean)).map_err(|e| e.to_string())?;
    Ok(clean)
}

/// Una sola vez, con la biblioteca ya cargada: pasa las sagas antiguas (sin categoria) a colecciones de la
/// categoria donde tienen mas juegos (o las divide si mezclan). `platforms` = id de juego -> id de categoria.
#[tauri::command]
fn convert_collections(state: State<'_, AppState>, platforms: std::collections::HashMap<String, String>) -> Result<Vec<visor_core::sagas::Saga>, String> {
    state.db.with(|c| dbd::sagas_convert_legacy(c, &platforms)).map_err(|e| e.to_string())
}

#[derive(Clone, serde::Serialize)]
struct Progress {
    done: usize,
    total: usize,
}

/// Copia imagenes a la carpeta de un titulo (nombre `Carpeta_AAAA-MM-DD_HH-MM-SS.ext`). Emite `import-progress`.
#[tauri::command]
async fn import_shots(app: AppHandle, state: State<'_, AppState>, dir: String, paths: Vec<String>) -> Result<ImportReport, String> {
    let root = state.config.lock().unwrap().root.clone().ok_or("Elige primero la carpeta de la biblioteca")?;
    tauri::async_runtime::spawn_blocking(move || {
        let sources: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        importer::import_shots(Path::new(&root), Path::new(&dir), &sources, |done, total| {
            let _ = app.emit("import-progress", Progress { done, total });
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(serde::Serialize)]
struct MoveReport {
    /// Pares (ruta anterior, ruta nueva).
    moved: Vec<(String, String)>,
    failed: Vec<String>,
}

/// Mueve capturas a la carpeta de otro titulo, siempre dentro de la raiz de la biblioteca.
#[tauri::command]
fn move_shots(state: State<'_, AppState>, paths: Vec<String>, target_dir: String) -> Result<MoveReport, String> {
    let root = state.config.lock().unwrap().root.clone().ok_or("Sin carpeta raiz")?;
    let root_p = Path::new(&root);
    let mut rep = MoveReport { moved: Vec::new(), failed: Vec::new() };
    for p in paths {
        match importer::move_shot(root_p, Path::new(&p), Path::new(&target_dir)) {
            Ok(n) => rep.moved.push((p, n.to_string_lossy().into_owned())),
            Err(e) => rep.failed.push(format!("{}: {e}", Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(p.clone()))),
        }
    }
    // Las favoritas y la fila del catalogo (con su huella) siguen a la captura.
    let mut f = state.favorites.lock().unwrap();
    for (old, new) in &rep.moved {
        let (old_k, new_k) = (relpath::stored(Some(root_p), old), relpath::stored(Some(root_p), new));
        if let Some(i) = f.iter().position(|x| x == old) {
            f[i] = new.clone();
            state.db.with(|c| dbd::favorite_rename(c, &old_k, &new_k)).map_err(|e| e.to_string())?;
        }
        state::log_db_err("catalogo", state.db.with(|c| catalog::rename(c, &old_k, &new_k)));
    }
    Ok(rep)
}

#[derive(serde::Serialize)]
pub(crate) struct TrashReport {
    /// Rutas que ya no estan (a la Papelera, o ya no existian).
    trashed: Vec<String>,
    failed: Vec<String>,
}

/// Manda capturas a la Papelera de Windows (nunca borrado definitivo), solo dentro de la raiz. Quita tambien sus
/// favoritas, su fila del catalogo y su entrada de la biblioteca guardada para pintar al arrancar, sin reescanear.
#[tauri::command]
async fn trash_shots(state: State<'_, AppState>, paths: Vec<String>) -> Result<TrashReport, String> {
    let root = PathBuf::from(state.config.lock().unwrap().root.clone().ok_or("Sin carpeta raiz")?);
    let (root2, paths2) = (root.clone(), paths.clone());
    let rep = tauri::async_runtime::spawn_blocking(move || {
        let mut rep = TrashReport { trashed: Vec::new(), failed: Vec::new() };
        for p in paths2 {
            let pb = PathBuf::from(&p);
            let name = pb.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
            if !importer::is_within_root(&root2, &pb) {
                rep.failed.push(format!("{name}: no esta en la biblioteca"));
            } else if !pb.exists() {
                rep.trashed.push(p);
            } else {
                match trash::to_recycle_bin(&pb) {
                    Ok(()) => rep.trashed.push(p),
                    Err(e) => rep.failed.push(format!("{name}: {e}")),
                }
            }
        }
        rep
    })
    .await
    .map_err(|e| e.to_string())?;
    if rep.trashed.is_empty() {
        return Ok(rep);
    }
    {
        let mut f = state.favorites.lock().unwrap();
        f.retain(|x| !rep.trashed.contains(x));
    }
    let keys: Vec<String> = rep.trashed.iter().map(|p| relpath::stored(Some(&root), p)).collect();
    state::log_db_err("favoritas", state.db.with(|c| keys.iter().try_for_each(|k| dbd::favorite_set(c, k, false))));
    state::log_db_err("catalogo", state.db.with(|c| keys.iter().try_for_each(|k| catalog::remove(c, k))));
    forget_in_snapshot(&state.cache_dir, &root.to_string_lossy(), &rep.trashed);
    Ok(rep)
}

/// Quita capturas de la biblioteca guardada del ultimo escaneo (la que se pinta al abrir).
fn forget_in_snapshot(cache_dir: &Path, root: &str, gone: &[String]) {
    let file = cache_dir.join("library-snapshot.json");
    let (root, gone) = (root.to_string(), gone.to_vec());
    std::thread::spawn(move || {
        let Some(mut snap) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Snap>(&b).ok()) else { return };
        if snap.root != root {
            return;
        }
        for t in snap.lib.platforms.iter_mut().flat_map(|p| p.titles.iter_mut()) {
            t.shots.retain(|s| !gone.contains(&s.path));
        }
        if let Ok(bytes) = serde_json::to_vec(&SnapRef { root: &snap.root, lib: &snap.lib }) {
            let tmp = file.with_extension("tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &file);
            }
        }
    });
}

/// Muestra una captura en el Explorador (solo dentro de la raiz).
#[tauri::command]
fn reveal_in_explorer(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let root = state.config.lock().unwrap().root.clone().ok_or("Sin carpeta raiz")?;
    let p = PathBuf::from(&path);
    if !importer::is_within_root(Path::new(&root), &p) || !p.exists() {
        return Err("Ese archivo no esta en la biblioteca".into());
    }
    launcher::reveal(&p)
}

/// Quita una entrada manual de la tabla de juegos (no toca ningun archivo del usuario).
#[tauri::command]
fn remove_game(state: State<'_, AppState>, id: String) -> Result<(), String> {
    if !state.db.with(|c| dbd::manual_remove(c, &id)).map_err(|e| e.to_string())? {
        return Err("Solo se pueden quitar los juegos anadidos a mano".into());
    }
    Ok(())
}

/// Cambia el ejecutable y/o la carpeta de trabajo de un juego .exe anadido a mano, cuando se quiera (`None` = no se
/// toca; `workdir` vacio = volver a la carpeta del ejecutable). Solo escribe en la base y en la lista en memoria.
#[tauri::command]
fn set_game_paths(state: State<'_, AppState>, id: String, exe: Option<String>, workdir: Option<String>) -> Result<(), String> {
    let exe = exe.map(|e| e.trim().to_string());
    let workdir = workdir.map(|w| w.trim().to_string());
    if let Some(e) = &exe {
        if !Path::new(e).is_file() {
            return Err("El ejecutable no existe".into());
        }
    }
    if let Some(w) = workdir.as_deref().filter(|w| !w.is_empty()) {
        if !Path::new(w).is_dir() {
            return Err("La carpeta no existe".into());
        }
    }
    let list = state.db.with(dbd::manual_load).map_err(|e| e.to_string())?;
    let g = list.iter().find(|g| g.id == id).ok_or("Solo se pueden cambiar los juegos .exe anadidos a mano")?;
    if g.kind != "exe" && g.kind != "steam" {
        return Err("Solo se pueden cambiar los juegos .exe o de Steam".into());
    }
    let mut updated = g.clone();
    if let Some(e) = exe {
        updated.kind = "exe".into();
        updated.exe = e;
        updated.rom.clear();
        state
            .db
            .with(|c| dbd::manual_set_launch(c, &id, &updated.kind, &updated.exe, &updated.workdir, &updated.rom))
            .map_err(|e| e.to_string())?;
    }
    if let Some(w) = workdir {
        updated.workdir = w.clone();
        state.db.with(|c| dbd::manual_set_paths(c, &id, None, Some(&w))).map_err(|e| e.to_string())?;
    }
    let fresh = games::manual_to_game(&updated).ok_or("Juego no válido")?;
    if let Some(cached) = state.games.lock().unwrap().iter_mut().find(|x| x.id == id) {
        cached.launch = fresh.launch;
        cached.install_dir = fresh.install_dir;
    }
    Ok(())
}

/// Configura el lanzamiento de un juego YA presente en la biblioteca seleccionando su `.exe`:
/// - `via_steam = false`: detecta automaticamente Steam si el juego no estaba ya en modo Steam (asi añadir un `.exe`
///   dentro de `steamapps/common` siempre funciona); si ya era Steam, respeta el cambio explicito a `.exe` directo.
/// - `via_steam = true`: detecta automáticamente el AppID de Steam desde el `.exe` elegido (sin escribir IDs) y lanza con `steam://rungameid/`.
#[tauri::command]
fn set_game_launch(
    state: State<'_, AppState>,
    id: Option<String>,
    name: String,
    platform: String,
    folder: String,
    exe: String,
    via_steam: bool,
) -> Result<String, String> {
    let exe_trimmed = exe.trim().to_string();
    if !Path::new(&exe_trimmed).is_file() {
        return Err("El ejecutable elegido no existe".into());
    }
    let list = state.db.with(dbd::manual_load).map_err(|e| e.to_string())?;
    let existing = id.as_deref().and_then(|gid| list.iter().find(|g| g.id == gid).cloned());
    if existing.as_ref().is_some_and(|g| g.kind == "emulator") {
        return Err("No se puede sustituir un juego de emulador".into());
    }
    let force_direct = !via_steam && existing.as_ref().is_some_and(|g| g.kind == "steam");
    let auto_steam = if !via_steam && !force_direct {
        official_steam_for_exe(Path::new(&exe_trimmed))
    } else {
        None
    };
    let (new_kind, new_exe, new_workdir, new_rom, msg) = if via_steam {
        let (app_id, _, install_dir) = resolve_steam_entry(&exe_trimmed)?;
        let dir = install_dir
            .or_else(|| Path::new(&exe_trimmed).parent().map(|p| p.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let label = format!("Lanzamiento por Steam activado (AppID {app_id})");
        ("steam".to_string(), app_id, dir, exe_trimmed.clone(), label)
    } else if let Some((app_id, _, dir)) = auto_steam {
        let label = format!("Detectado en Steam: se abrirá desde Steam (AppID {app_id})");
        ("steam".to_string(), app_id, dir, exe_trimmed.clone(), label)
    } else {
        ("exe".to_string(), exe_trimmed.clone(), String::new(), String::new(), "Ejecutable actualizado".to_string())
    };

    let updated = if let Some(mut g) = existing {
        if new_kind == "steam" {
            launcher::ensure_steam_app_ready_if_closed(&new_exe);
        }
        let wd = if new_kind == "steam" { new_workdir } else { g.workdir.clone() };
        state
            .db
            .with(|c| dbd::manual_set_launch(c, &g.id, &new_kind, &new_exe, &wd, &new_rom))
            .map_err(|e| e.to_string())?;
        g.kind = new_kind;
        g.exe = new_exe;
        g.workdir = wd;
        g.rom = new_rom;
        g
    } else {
        let clean_name = name.trim().to_string();
        if clean_name.is_empty() {
            return Err("Falta el nombre del juego".into());
        }
        let entry = ManualGame {
            id: games::new_manual_id(),
            name: clean_name,
            kind: new_kind,
            exe: new_exe,
            args: String::new(),
            rom: new_rom,
            platform,
            folder: (!folder.trim().is_empty()).then(|| folder.trim().to_string()),
            workdir: new_workdir,
        };
        if entry.kind == "steam" {
            launcher::ensure_steam_app_ready_if_closed(&entry.exe);
        }
        state.db.with(|c| dbd::manual_add(c, &entry)).map_err(|e| e.to_string())?;
        entry
    };

    let fresh = games::manual_to_game(&updated).ok_or("Juego no válido")?;
    let mut cached_list = state.games.lock().unwrap();
    if let Some(cached) = cached_list.iter_mut().find(|x| x.id == fresh.id) {
        cached.launch = fresh.launch;
        cached.install_dir = fresh.install_dir;
    } else {
        cached_list.push(fresh);
    }
    Ok(msg)
}

/// Pasa un juego anadido a mano a otra categoria: mueve su carpeta de capturas (si existe) y cambia su
/// plataforma. El id no cambia, asi que horas, estado, sagas y frases lo siguen solos.
#[tauri::command]
fn move_game_platform(state: State<'_, AppState>, id: String, platform: String) -> Result<(), String> {
    let cfg = state.config.lock().unwrap().clone();
    let new_plat = cfg.platforms.iter().find(|p| p.id == platform).ok_or("Categoria desconocida")?.clone();
    let list = state.db.with(dbd::manual_load).map_err(|e| e.to_string())?;
    let g = list.iter().find(|g| g.id == id).ok_or("Solo se pueden mover los juegos anadidos a mano")?;
    if g.platform == platform {
        return Err("Ya esta en esa categoria".into());
    }
    let old_plat = cfg.platforms.iter().find(|p| p.id == g.platform).ok_or("Categoria de origen desconocida")?;
    let folder = g.folder.clone().filter(|f| !f.trim().is_empty()).unwrap_or_else(|| games::sanitize_folder_name(&g.name));

    let mut moved: Option<(PathBuf, PathBuf)> = None;
    if let Some(root) = cfg.root.as_deref() {
        let root_p = Path::new(root);
        let src = importer::title_dir(root_p, &old_plat.folder, &folder);
        if src.is_dir() {
            let dst = importer::title_dir(root_p, &new_plat.folder, &folder);
            if dst.exists() {
                return Err(format!("Ya hay una carpeta «{folder}» en {}", new_plat.name));
            }
            if !importer::is_within_root(root_p, &src) || !importer::is_within_root(root_p, &dst) {
                return Err("La carpeta esta fuera de la biblioteca".into());
            }
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("No se pudo crear la carpeta de la categoria: {e}"))?;
            }
            std::fs::rename(&src, &dst).map_err(|e| format!("No se pudo mover la carpeta (¿esta abierta en otro programa?): {e}"))?;
            moved = Some((src, dst));
        }
    }
    if let Err(e) = state.db.with(|c| dbd::manual_set_platform(c, &id, &platform)) {
        if let Some((src, dst)) = &moved {
            let _ = std::fs::rename(dst, src);
        }
        return Err(e.to_string());
    }
    for h in state.hidden.lock().unwrap().iter_mut().filter(|h| h.id == id) {
        h.platform = platform.clone();
    }
    if let (Some((src, dst)), Some(root)) = (&moved, cfg.root.as_deref()) {
        let root_p = Path::new(root);
        let (old_k, new_k) = (relpath::stored(Some(root_p), &src.to_string_lossy()), relpath::stored(Some(root_p), &dst.to_string_lossy()));
        state::log_db_err("catalogo", state.db.with(|c| dbd::dir_moved(c, &old_k, &new_k)));
        for f in state.favorites.lock().unwrap().iter_mut() {
            if let Some(rest) = relpath::to_rel(root_p, f).and_then(|r| r.strip_prefix(&format!("{old_k}/")).map(str::to_string)) {
                *f = relpath::to_abs(root_p, &format!("{new_k}/{rest}"));
            }
        }
    }
    Ok(())
}

/// Hace una captura ahora (igual que el atajo o el mando).
#[tauri::command]
fn capture_now(app: AppHandle) {
    snap::trigger(&app);
}

/// Suspende el PC (espera corta para que la respuesta llegue a quien lo pidio).
/// Se despierta con Wake-on-LAN desde la tablet.
#[tauri::command]
fn suspend_pc() -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(3));
            // SetSuspendState(Hibernate=0, ForceCritical=1, DisableWakeEvent=0): suspende, no hiberna.
            let _ = std::process::Command::new("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .spawn();
        });
        Ok(())
    }
    #[cfg(not(windows))]
    Err("Suspender el PC solo funciona en Windows".into())
}

/// MAC de la tarjeta de red fisica activa (para que la tablet pueda despertar el PC con Wake-on-LAN).
#[tauri::command]
fn pc_mac() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let o = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", "(Get-NetAdapter -Physical | Where-Object Status -eq 'Up' | Sort-Object ifIndex | Select-Object -First 1).MacAddress"])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        let m = String::from_utf8_lossy(&o.stdout).trim().replace('-', ":").to_lowercase();
        if m.len() == 17 { Some(m) } else { None }
    }
    #[cfg(not(windows))]
    None
}

/// Salidas de audio de Windows (reproduccion) activas, con la predeterminada marcada.
#[tauri::command]
async fn audio_outputs() -> Result<Vec<outputs::AudioOutput>, String> {
    tauri::async_runtime::spawn_blocking(outputs::list).await.map_err(|e| e.to_string())?
}

/// Pone una salida como predeterminada de Windows. Devuelve la lista actualizada.
#[tauri::command]
async fn set_audio_output(app: AppHandle, id: String) -> Result<Vec<outputs::AudioOutput>, String> {
    tauri::async_runtime::spawn_blocking(move || outputs::select(&app, &id)).await.map_err(|e| e.to_string())?
}

/// Ajustes espera una combinacion del mando (`on`) o deja de esperarla. El hilo del mando emite `learn-pad`.
#[tauri::command]
fn learn_pad(state: State<'_, AppState>, on: bool) {
    state.learning_pad.store(on, Ordering::Relaxed);
}

/// Ajustes espera un atajo F1-F24 (`on`) o deja de esperarlo. Un gancho de teclado emite `learn-key` ("F6", "Ctrl+F6")
/// sin tragarse la tecla; sirve para teclas inyectadas que la webview no recibe bien.
#[tauri::command]
fn learn_key(app: AppHandle, on: bool) {
    learnkey::set(&app, on);
}

/// Suelta el atajo global mientras Ajustes espera una tecla (si no, Windows se la come) y lo vuelve a
/// registrar despues.
#[tauri::command]
fn hotkey_suspend(app: AppHandle, state: State<'_, AppState>, suspend: bool) -> Result<(), String> {
    if suspend {
        let _ = app.global_shortcut().unregister_all();
        Ok(())
    } else {
        let (key, rec, audio, overlay) = {
            let c = state.config.lock().unwrap();
            (c.capture_hotkey.clone(), c.record_hotkey.clone(), c.audio_hotkey.clone(), c.overlay_hotkey.clone())
        };
        apply_hotkeys(&app, &key, &rec, &audio, &overlay)
    }
}

static MOVING_MONITOR: AtomicBool = AtomicBool::new(false);

/// Lleva la ventana del visor (a pantalla completa si lo estaba) a un monitor.
pub(crate) fn move_window_to(w: &tauri::WebviewWindow, m: &display::Monitor) {
    MOVING_MONITOR.store(true, Ordering::SeqCst);
    let full = w.is_fullscreen().unwrap_or(false);
    if full {
        let _ = w.set_fullscreen(false);
    }
    let _ = w.set_position(tauri::PhysicalPosition::new(m.x + 40, m.y + 40));
    if full {
        let _ = w.set_fullscreen(true);
    }
    let _ = w.set_focus();
    MOVING_MONITOR.store(false, Ordering::SeqCst);
}

/// Texto del monitor donde esta el visor para Ajustes («1 de 2 · 2560×1440 · principal»).
#[tauri::command]
fn window_monitor(app: AppHandle) -> String {
    let mons = display::monitors();
    let cur = display::of_window(launcher::main_hwnd(&app));
    match cur.and_then(|c| mons.iter().position(|m| m.device == c.device).map(|i| (i, c))) {
        Some((i, c)) => c.label(i, mons.len()),
        None => "Desconocido".into(),
    }
}

/// Pasa el visor al monitor siguiente (`dir` = 1) o anterior (-1) y lo recuerda para la proxima vez.
#[tauri::command]
fn next_monitor(app: AppHandle, state: State<'_, AppState>, dir: i32) -> String {
    let mons = display::monitors();
    let Some(w) = app.get_webview_window("main") else { return String::new() };
    if mons.len() > 1 {
        let cur = display::of_window(launcher::main_hwnd(&app));
        let i = cur.and_then(|c| mons.iter().position(|m| m.device == c.device)).unwrap_or(0) as i32;
        let n = mons.len() as i32;
        let m = &mons[((i + dir) % n + n) as usize % mons.len()];
        move_window_to(&w, m);
        display::save_window_monitor(&state.config_dir, &m.device);
        let open = !tray::is_hidden() && w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false);
        nexus::force_sync_visor_window_state(&app, open);
    }
    window_monitor(app)
}

#[tauri::command]
fn exit_app(app: AppHandle) {
    app.exit(0);
}

/// Cierra "main" como si el usuario hubiera pulsado la X: a la bandeja si esta activado, si no, del todo.
#[tauri::command]
fn close_main(app: AppHandle) {
    tray::close_main(&app);
}

/// Minimiza "main" a la barra de tareas (boton de la barra superior y Ajustes).
#[tauri::command]
fn minimize_main(app: AppHandle) {
    tray::minimize_main(&app);
}

/// Modo auxiliar (reiniciar Magpie elevado). Lo llama `main` antes de abrir la aplicacion.
pub fn helper_main() -> Option<i32> {
    stream::helper_main().or_else(magpie::helper_main).or_else(apollo::helper_main)
}

/// Visor de prueba: datos aislados junto al ejecutable (`test_data`/`test_library`), `--test` o un ejecutable
/// con «prueba»/«test» en el nombre.
pub(crate) fn is_test_env() -> bool {
    let exe = std::env::current_exe().ok();
    exe.as_ref()
        .and_then(|p| p.parent())
        .map(|d| d.join("test_data").is_dir() || d.join("test_library").is_dir())
        .unwrap_or(false)
        || std::env::args().any(|a| a == "--test")
        || exe
            .as_ref()
            .and_then(|e| e.file_name().and_then(|n| n.to_str()).map(|s| s.to_lowercase().contains("prueba") || s.to_lowercase().contains("test")))
            .unwrap_or(false)
}

/// Estabiliza el renderizado GPU de WebView2 en Windows (especialmente en TV 4K @ 60 Hz sobre NVIDIA):
/// - `SkiaGraphite`: en Chromium 158+ sobre NVIDIA/4K provoca paradas, ~310 MB más de VRAM y parpadeos con
///   backdrop-filter; GaneshGL sigue acelerado por GPU y es estable.
/// - `--disable-lcd-text`: usa suavizado en escala de grises uniforme en todas las capas, eliminando el parpadeo
///   de subpíxeles ClearType sobre señales HDMI YCbCr 4:2:0 (TV 4K a 60 Hz) y los saltos ClearType ↔ escala de
///   grises al promover/demover capas GPU.
/// Se mantienen DirectComposition y partial-swap nativos de WebView2 (desactivarlos empeora la gestión de tiles).
#[cfg(any(windows, test))]
fn merge_webview2_args(cur: &str) -> String {
    const DISABLE_FEATURES: &[&str] = &["SkiaGraphite"];
    const EXTRA_FLAGS: &[&str] = &["--disable-lcd-text"];

    let mut tokens: Vec<String> = cur.split_whitespace().map(str::to_string).collect();

    if let Some(tok) = tokens.iter_mut().find(|t| t.starts_with("--disable-features=")) {
        let existing: Vec<&str> = tok["--disable-features=".len()..]
            .split(',')
            .filter(|s| !s.is_empty())
            .collect();
        let mut merged: Vec<String> = existing.iter().map(|s| (*s).to_string()).collect();
        for &feat in DISABLE_FEATURES {
            if !existing.contains(&feat) {
                merged.push(feat.to_string());
            }
        }
        *tok = format!("--disable-features={}", merged.join(","));
    } else {
        tokens.push(format!("--disable-features={}", DISABLE_FEATURES.join(",")));
    }

    for &flag in EXTRA_FLAGS {
        let enable_alt = flag.replacen("--disable-", "--enable-", 1);
        if !tokens.iter().any(|t| t == flag || t == &enable_alt) {
            tokens.push(flag.to_string());
        }
    }

    tokens.join(" ")
}

#[cfg(windows)]
fn configure_webview2_args() {
    const KEY: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";
    let cur = std::env::var(KEY).unwrap_or_default();
    let next = merge_webview2_args(&cur);
    if next != cur {
        // Seguro aquí: se llama al inicio de `run()` antes de crear WebView2 ni hilos propios.
        std::env::set_var(KEY, next);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Ya hay un visor abierto: se le ha pedido que se ponga delante y este no arranca.
    let Some(instance_event) = single::acquire() else { return };
    #[cfg(windows)]
    configure_webview2_args();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let (rec, out, menu) = {
                        let st = app.state::<AppState>();
                        let c = st.config.lock().unwrap();
                        (c.record_hotkey.clone(), c.audio_hotkey.clone(), c.overlay_hotkey.clone())
                    };
                    let is = |k: &str| k.parse::<tauri_plugin_global_shortcut::Shortcut>().map(|r| &r == shortcut).unwrap_or(false);
                    // El del menu necesita tambien saber cuando se suelta: mantenerlo fuerza el cierre del juego.
                    if is(&menu) {
                        match event.state() {
                            ShortcutState::Pressed => {
                                if crate::client::is_paired(app) && crate::client::moonlight_in_foreground() {
                                    crate::client::toggle_remote_overlay(app);
                                } else if !quickmenu::idle_trigger(app) {
                                    quickmenu::trigger_down(app, quickmenu::Src::Key, 0)
                                }
                            }
                            ShortcutState::Released => quickmenu::trigger_up(app, quickmenu::Src::Key),
                        }
                        return;
                    }
                    // El atajo de grabacion empieza/para el audio del juego, el de audio cambia de salida;
                    // cualquier otro captura la pantalla (ignorando repeticiones del teclado mientras se mantiene pulsado).
                    if is(&rec) {
                        if event.state() == ShortcutState::Pressed {
                            audio::toggle(app, None);
                        }
                    } else if is(&out) {
                        if event.state() == ShortcutState::Pressed {
                            outputs::cycle_with_feedback(app, 0);
                        }
                    } else {
                        static CAPTURE_HELD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                        match event.state() {
                            ShortcutState::Pressed => {
                                if !CAPTURE_HELD.swap(true, std::sync::atomic::Ordering::SeqCst) {
                                    if crate::client::is_paired(app) && crate::client::moonlight_in_foreground() {
                                        crate::client::trigger_remote_capture(app);
                                    } else {
                                        snap::trigger(app);
                                    }
                                }
                            }
                            ShortcutState::Released => {
                                CAPTURE_HELD.store(false, std::sync::atomic::Ordering::SeqCst);
                            }
                        }
                    }
                })
                .build(),
        )
        .setup(move |app| {
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()));
            let is_test_env = is_test_env();

            let (config_dir, cache_dir) = if let Ok(custom) = std::env::var("VISOR_CONFIG_DIR") {
                let p = PathBuf::from(custom);
                let c = p.join("cache");
                (p, c)
            } else if is_test_env {
                let d = exe_dir.unwrap_or_else(|| PathBuf::from("."));
                let cfg = d.join("test_data");
                let cache = cfg.join("cache");
                let _ = std::fs::create_dir_all(&cfg);
                let _ = std::fs::create_dir_all(&cache);
                let test_lib = d.join("test_library");
                let _ = std::fs::create_dir_all(&test_lib);
                if !cfg.join("biblioteca.json").is_file() {
                    let p = visor_core::library::Pointer {
                        dir: test_lib.to_string_lossy().into_owned(),
                        previous: String::new(),
                    };
                    let _ = visor_core::library::write_pointer(&cfg, &p);
                }
                eprintln!("[MODO PRUEBA ACTIVADO] Usando datos aislados en: {}", cfg.display());
                (cfg, cache)
            } else {
                (app.path().app_config_dir()?, app.path().app_cache_dir()?)
            };
            // Donde estan los datos: la biblioteca, lo de antes (asistente pendiente) o una biblioteca que no se encuentra.
            // Lo que el modo partida dejase aplicado (Wallpaper Engine detenido) si la app se cerro a media partida.
            partida::recover(&config_dir);
            fg::recover_on_startup(&config_dir);
            let (lib_mode, lib_dir) = library::resolve(&config_dir);
            let early = library::early_paths(&lib_mode, &lib_dir, &config_dir, &cache_dir);
            let mut notices: Vec<backup::Notice> = Vec::new();
            // Una restauracion preparada se aplica ANTES de leer la configuracion y abrir la base.
            if lib_mode != state::LibMode::Missing {
                if let Some(r) = visor_core::backup::apply_pending_restore(&early.data, &early.glossary) {
                    notices.push(backup::restore_notice(r.map_err(|e| format!("{e:#}"))));
                }
            }
            let mut config = if lib_mode == state::LibMode::Missing {
                Config::load(&config_dir.join(visor_core::library::CONFIG_FILE))
            } else {
                Config::load(&early.config_file())
            };
            pad::set_bridge_enabled(config.nexus_pad_bridge);
            let paths = match lib_mode {
                state::LibMode::Legacy => visor_core::library::DataPaths::legacy(&config_dir, &cache_dir, &config),
                _ => early,
            };
            config.root = match lib_mode {
                state::LibMode::Library => paths.captures.as_ref().map(|p| p.to_string_lossy().into_owned()),
                state::LibMode::Missing => None,
                state::LibMode::Legacy => config.root,
            };
            if let Some(n) = library::copied_notice(&config_dir) {
                notices.push(n);
            }
            // Base de datos (la primera vez importa los JSON antiguos, que se quedan como respaldo). Si no se
            // puede abrir, se sigue con una base en memoria: la app funciona pero esta sesion no guarda nada.
            let mut db_in_memory = false;
            let db = if lib_mode == state::LibMode::Missing {
                db_in_memory = true;
                notices.push(library::missing_notice(&lib_dir));
                Db::open_memory()?
            } else {
                match Db::open(&paths.data) {
                    Ok(d) => {
                        // Un visor.db solo lo abre un equipo (dos PCs por red lo corrompen).
                        let me = visor_core::library::machine_id(&config_dir);
                        let adopt = library::take_adopt(&config_dir);
                        match d.with(|c| visor_core::library::claim(c, &me, adopt)) {
                            Ok(Some(_)) => {
                                db_in_memory = true;
                                notices.push(library::other_pc_notice());
                                drop(d);
                                Db::open_memory()?
                            }
                            Ok(None) => d,
                            Err(e) => {
                                eprintln!("dueño de visor.db: {e:#}");
                                d
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("No se pudo abrir visor.db: {e:#}. Los datos de esta sesion no se guardaran.");
                        db_in_memory = true;
                        notices.push(backup::db_failed_notice(&format!("{e:#}")));
                        Db::open_memory()?
                    }
                }
            };
            let db = Arc::new(db);
            let favorites = load_favorites(&db, config.root.as_deref().map(Path::new));
            let stats = state::log_db("estadisticas", db.with(dbd::stats_load));
            let hidden = state::log_db("ocultos", db.with(dbd::hidden_load));
            let prefs = state::log_db("preferencias", db.with(dbd::prefs_load));
            let sgdb_store = state::log_db("sgdb", db.with(dbd::sgdb_load));
            let palettes = Arc::new(PaletteCache::load(&cache_dir.join("palettes.json")));
            if let Some(r) = &config.root {
                allow_root(app.handle(), r);
            }
            let _ = app.asset_protocol_scope().allow_directory(&cache_dir, true);
            // Grafismos de SteamGridDB y capturas y audio del glosario (la pantalla de repaso los enseña con el protocolo asset).
            let _ = app.asset_protocol_scope().allow_directory(&paths.art, true);
            let _ = app.asset_protocol_scope().allow_directory(&paths.glossary, true);
            let hotkey = config.capture_hotkey.clone();
            let rec_hotkey = config.record_hotkey.clone();
            let audio_hotkey = config.audio_hotkey.clone();
            let overlay_hotkey = config.overlay_hotkey.clone();
            let overlay_mask = combo_mask(&config.overlay_combo);
            let overlay_mouse = mouse_button_index(&config.overlay_mouse);
            let mask = combo_mask(&config.capture_combo);
            let audio_mask = combo_mask(&config.audio_combo);
            let mouse = mouse_button_index(&config.capture_mouse);
            let auto_backup = config.auto_backup && !db_in_memory;
            let (db_for_backup, dir_for_backup) = (db.clone(), paths.db_backups.clone());
            app.manage(AppState {
                config_dir,
                paths,
                lib_mode,
                lib_dir,
                lib_busy: std::sync::atomic::AtomicBool::new(false),
                notices: Mutex::new(notices),
                cache_dir,
                db,
                config: Mutex::new(config),
                favorites: Mutex::new(favorites),
                games: Mutex::new(Vec::new()),
                lib_titles: Mutex::new(Vec::new()),
                ach_sync_busy: std::sync::atomic::AtomicBool::new(false),
                stats: Mutex::new(stats),
                hidden: Mutex::new(hidden),
                prefs: Mutex::new(prefs),
                palettes,
                active: Mutex::new(None),
                combo_mask: std::sync::atomic::AtomicU32::new(mask),
                audio_mask: std::sync::atomic::AtomicU32::new(audio_mask),
                overlay_mask: std::sync::atomic::AtomicU32::new(overlay_mask),
                mouse_button: std::sync::atomic::AtomicU8::new(mouse),
                overlay_mouse: std::sync::atomic::AtomicU8::new(overlay_mouse),
                learning_pad: std::sync::atomic::AtomicBool::new(false),
                sgdb: Arc::new(Mutex::new(sgdb_store)),
                sgdb_busy: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                hashing: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                saves_manifest: Mutex::new(None),
                saves_busy: std::sync::atomic::AtomicBool::new(false),
                remote: Mutex::new(None),
                remote_error: Mutex::new(None),
            });
            let is_client = client::ClientCfg::load(&app.state::<AppState>().config_dir).is_some();
            if is_client {
                client::refresh_local_games_cache(&app.state::<AppState>());
                let pending_dir = client::pending_shots_root(&app.state::<AppState>());
                let _ = app.asset_protocol_scope().allow_directory(&pending_dir, true);
            }
            // Servidor para la app movil y servicios del host: solo cuando este equipo no esta en modo cliente.
            stream::init(app.handle());
            if !is_client {
                remote::forward_events(app.handle());
                remote::apply(app.handle());
            }
            install_panic_hook(app.state::<AppState>().config_dir.clone());
            // Si el visor se cerro con el juego en pausa, el juego sigue congelado.
            quickmenu::recover(app.handle());
            stream::recover_cursor(&app.state::<AppState>().config_dir);
            if let Err(e) = apply_hotkeys(app.handle(), &hotkey, &rec_hotkey, &audio_hotkey, &overlay_hotkey) {
                eprintln!("{e}");
            }
            // Copia automatica de la base (cada 7 dias, se conservan 5), en segundo plano para no retrasar el arranque.
            if auto_backup && !is_client {
                std::thread::spawn(move || {
                    // Nunca durante una partida: espera a que termine.
                    while quiet::in_game() {
                        std::thread::sleep(std::time::Duration::from_secs(30));
                    }
                    state::log_db_err("copia automatica", visor_core::backup::auto_backup_today(&db_for_backup, &dir_for_backup).map(|_| ()));
                });
            }
            overlay::init(app.handle());
            if !is_test_env {
                client::spawn_sync(app.handle().clone());
            }
            if !is_test_env && !is_client {
                nintendo::sync::spawn(app.handle().clone());
                nintendo::album::spawn(app.handle().clone());
            }
            // Si el visor se cerro a mitad de partida, el monitor principal sigue cambiado: se restaura.
            let st = app.state::<AppState>();
            display::restore_primary(&st.config_dir);
            // Se abre en el monitor del cursor (si esta activado en Ajustes) o en el de la ultima vez.
            if let Some(w) = app.get_webview_window("main") {
                if is_test_env {
                    let _ = w.set_title("Visor de capturas · [PRUEBA DE LOGROS - BASE AISLADA]");
                }
                let on_cursor = st.config.lock().unwrap().open_on_cursor;
                let target = on_cursor.then(display::of_cursor).flatten().or_else(|| {
                    let saved = display::saved_window_monitor(&st.config_dir)?;
                    display::monitors().into_iter().find(|m| m.device.eq_ignore_ascii_case(&saved))
                });
                if let Some(m) = target {
                    let _ = w.set_position(tauri::PhysicalPosition::new(m.x + 40, m.y + 40));
                }
                let _ = w.set_fullscreen(true);
                // Arranque de Windows (`--background`): solo el icono de la bandeja; si no se pudo crear, se abre normal.
                if autostart::is_background() && tray::start_hidden(app.handle()) {
                    // la ventana se queda oculta
                } else {
                    let _ = w.show();
                    crate::platform::focus_window(&w);
                }
            }
            // Que la entrada de arranque apunte siempre a este ejecutable (el visor puede haberse movido o actualizado).
            if st.config.lock().unwrap().start_with_windows {
                autostart::sync(true);
            }
            if st.config.lock().unwrap().keep_in_tray || st.config.lock().unwrap().start_with_windows {
                tray::ensure(app.handle());
            }
            novel::init(app.handle());
            saves::spawn_auto_manifest_refresh(app.handle());
            nexus::recover_on_startup(app.handle());
            pad::spawn(app.handle().clone());
            mouse::spawn(app.handle().clone());
            // Abrir el visor otra vez lo trae delante en vez de abrir otro.
            single::listen(app.handle().clone(), instance_event);
            // El bucle principal atiende el atajo de teclado y las ventanas: a la par del juego aunque el proceso baje.
            quiet::keep_responsive();
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() != "main" {
                return;
            }
            match e {
                // Recordar el monitor si el usuario mueve el visor (p. ej. Win+Mayus+flecha).
                tauri::WindowEvent::Moved(_) => {
                    if let (Some(st), Some(m)) = (w.try_state::<AppState>(), display::of_window(launcher::main_hwnd(w.app_handle()))) {
                        display::save_window_monitor(&st.config_dir, &m.device);
                    }
                }
                // Minimizar o restaurar desde la barra de tareas, Win+D o botones del sistema:
                // sincroniza el LED de Mute y el modo raton del mando al instante.
                tauri::WindowEvent::Resized(_) => {
                    if !MOVING_MONITOR.load(Ordering::SeqCst) {
                        let open = !tray::is_hidden() && w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false);
                        nexus::sync_visor_window_state(w.app_handle(), open);
                    }
                }
                // Cerrar "main" (Alt+F4, barra de tareas...) no sale de la app por si sola: hay otras
                // ventanas (overlay, menu rapido...) que la mantendrian viva sin icono visible. Se decide
                // aqui si se va a la bandeja o se sale del todo.
                // Volver al visor durante la partida despierta su interfaz al momento.
                tauri::WindowEvent::Focused(true) => {
                    quiet::main_focused(w.app_handle());
                    let open = !tray::is_hidden() && w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false);
                    nexus::sync_visor_window_state(w.app_handle(), open);
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    tray::close_main(w.app_handle());
                }
                // Red de seguridad: sin "main" no debe quedar proceso en segundo plano sin icono.
                tauri::WindowEvent::Destroyed => {
                    w.app_handle().exit(0);
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            #[cfg(windows)]
            nintendo::nintendo_refresh,
            nintendo::import::nintendo_import_preview,
            nintendo::import::nintendo_import_apply,
            nintendo::import::nintendo_link,
            nintendo::import::nintendo_set_ignored,
            nintendo::sync::nintendo_sync_now,
            nintendo::sync::nintendo_title_times,
            nintendo::login::nintendo_login_start,
            nintendo::login::nintendo_album_login_start,
            nintendo::album::album_status,
            nintendo::album::album_set_secret,
            nintendo::album::album_sync_now,
            nintendo::album::album_logout,
            nintendo::login::nintendo_login_paste,
            nintendo::login::nintendo_status,
            nintendo::login::nintendo_logout,
            window_monitor,
            next_monitor,
            get_config,
            save_config,
            scan_library,
            cached_library,
            get_thumb,
            prefetch_thumbs,
            get_favorites,
            set_favorite,
            launch_game,
            goal_notice,
            open_folder,
            add_game,
            scan_games_dir,
            set_hidden,
            set_accent_override,
            set_sort_pref,
            set_magpie_mode,
            set_title_status,
            set_release_date,
            releases::releases_list,
            releases::releases_add,
            releases::releases_update,
            releases::releases_remove,
            releases::releases_search,
            releases::releases_discover,
            releases::releases_refresh,
            releases::releases_open_url,
            releases::releases_reorder_wishlist,
            releases::releases_reconcile_library,
            releases::releases_send_to_pending,
            game_stats,
            set_pending_order,
            snooze_stalled,
            backup::backup_create,
            backup::restore_prepare,
            backup::restore_cancel,
            backup::restore_apply,
            backup::startup_notices,
            library::library_info,
            library::library_plan,
            library::library_copy,
            library::library_use,
            library::library_restart,
            saves::saves_info,
            saves::saves_set_enabled,
            saves::saves_add,
            saves::saves_remove,
            saves::saves_accept_suggestion,
            saves::saves_dismiss_suggestion,
            saves::saves_scan_last_session,
            saves::saves_scan_library,
            saves::saves_backup,
            saves::saves_restore,
            saves::saves_restore_file,
            saves::saves_copy_files,
            saves::saves_set_note,
            saves::saves_set_pinned,
            saves::saves_delete_copy,
            saves::saves_export_copy,
            saves::saves_import_preview,
            saves::saves_import,
            saves::saves_open_dir,
            saves::saves_emulator_templates,
            saves::saves_verify,
            saves::saves_audit_pc,
            saves::saves_status,
            saves::saves_update_manifest,
            remote::remote_info,
            remote::pair_pending,
            remote::pair_approve,
            remote::pair_reject,
            remote::pair_ticket_new,
            remote::pair_ticket_cancel,
            remote::host_addrs,
            remote::apollo_creds_set,
            remote::apollo_creds_clear,
            remote::apollo_web_state,
            remote::devices_list,
            remote::device_rename,
            remote::device_revoke,
            remote::set_device_name,
            client::client_info,
            client::client_endpoint,
            client::client_add_addr,
            client::client_discover,
            client::client_pair_request,
            client::client_pair_wait,
            client::client_pair_cancel,
            client::client_pair_ticket,
            client::client_stream_pair,
            client::client_mark_unpaired,
            client::client_unpair,
            client::client_open_stream,
            client::client_close_stream,
            client::client_wake,
            client::client_set_moonlight,
            client::client_add_game,
            client::client_local_games,
            client::client_local_settings,
            client::client_save_local_settings,
            client::client_launch,
            client::client_remove_game,
            client::client_sync,
            client::client_copy_info,
            client::client_copy_dest_info,
            client::client_copy_game,
            client::client_copy_cancel,
            client::client_sync_save,
            client::client_sync_all_saves,
            client::client_save_sync_status,
            client::client_local_saves_info,
            client::client_local_saves_add,
            client::client_local_saves_remove,
            client::client_thumb_local,
            client::client_thumb_mirror,
            client::client_pending_shots,
            magpie_status,
            fg::fg_hardware_info,
            fg::fg_scan_game,
            fg::fg_game_overview,
            fg::fg_set_pref,
            fg::fg_lossless_status,
            fg::fg_preflight_check,
            fg::fg_lossless_restore_backup,
            fg::fg_session_status,
            fg::fg_lossless_toggle,
            fg::fg_lossless_retry,
            fg::fg_create_ls_task,
            fg::fg_opti_packages_status,
            fg::fg_opti_download_packages,
            fg::fg_opti_sync_compat,
            fg::fg_opti_remove_packages,
            fg::fg_opti_install,
            fg::fg_opti_repair,
            fg::fg_opti_uninstall,
            fg::fg_hud_status,
            fg::fg_hud_set_pinned,
            fg::fg_hud_set_prefs,
            stream_app_status,
            stream_app_install,
            get_collections,
            save_collections,
            convert_collections,
            import_shots,
            move_shots,
            trash_shots,
            reveal_in_explorer,
            remove_game,
            move_game_platform,
            set_game_paths,
            set_game_launch,
            capture_now,
            sgdb::sgdb_auto,
            sgdb::sgdb_search,
            sgdb::sgdb_images,
            sgdb::sgdb_info,
            sgdb::sgdb_link,
            sgdb::sgdb_apply,
            sgdb::sgdb_local,
            sgdb::sgdb_clear,
            learn_pad,
            pad::pad_haptic,
            bt_haptics::bt_haptics_start,
            bt_haptics::bt_haptics_stop,
            bt_haptics::bt_haptics_status,
            bt_haptics::bt_haptics_test_pattern,
            pad_speaker::pad_speaker_cue,
            pad_speaker::pad_speaker_status,
            quickmenu::quickmenu_state,
            quickmenu::quickmenu_close,
            quickmenu::quickmenu_close_game,
            quickmenu::quickmenu_painted,
            quickmenu::quickmenu_set_context,
            partida::partida_candidates,
            partida::partida_status,
            partida::windows_game_info,
            partida::open_windows_setting,
            quickmenu::quickmenu_capture,
            quickmenu::quickmenu_trash,
            quickmenu::quickmenu_rumble,
            quickmenu::quickmenu_audio,
            quickmenu::quickmenu_set_volume,
            quickmenu::quickmenu_set_mute,
            quickmenu::quickmenu_set_mic_mute,
            quickmenu::quickmenu_select_output,
            quickmenu::quickmenu_select_input,
            quickmenu::quickmenu_set_app_volume,
            quickmenu::quickmenu_set_app_mute,
            audio_outputs,
            suspend_pc,
            pc_mac,
            set_audio_output,
            hotkey_suspend,
            learn_key,
            exit_app,
            close_main,
            minimize_main,
            texthook::commands::th_status,
            texthook::commands::th_select_thread,
            texthook::commands::th_select_name_thread,
            texthook::commands::th_insert_code,
            texthook::commands::th_remove_hook,
            texthook::commands::th_search_text,
            texthook::commands::th_search_cancel,
            texthook::commands::th_reinject,
            texthook::commands::th_detach,
            glossary::phrases_list,
            glossary::phrases_get,
            glossary::phrases_update,
            glossary::phrases_grade,
            glossary::phrases_delete,
            glossary::phrases_due_count,
            glossary::phrases_media_dir,
            anki::anki_test,
            anki::anki_create_deck,
            anki::anki_apply_style,
            anki::anki_fields,
            anki::anki_guess_map,
            ai::ai_list_gemini_models,
            novel::novel_get_prefs,
            novel::novel_save_prefs,
            novel::novel_open_reader,
            novel::novel_reader_url,
            novel::novel_yomitan_css,
            reader::overlay::reader_overlay_get_state,
            reader::overlay::reader_overlay_set_interactive,
            reader::overlay::reader_overlay_save_rect,
            reader::overlay::reader_overlay_open,
            reader::overlay::reader_overlay_close,
            reader::overlay::reader_overlay_switch_mode,
            reader::overlay::reader_overlay_open_hook,
            novel::readstats::readstats_get,
            novel::readstats::readstats_live,
            achievements::get_game_achievements,
            achievements::get_achievements_summary,
            achievements::week_achievements,
            achievements::achievements_overview,
            achievements::set_achievements_card_variant,
            achievements::get_achievements_card_variant,
            achievements::detect_game_steamworks,
            nexus::nexus_status,
            nexus::nexus_start,
            nexus::nexus_stop,
            nexus::nexus_restart,
            nexus::nexus_lifecycle_selftest,
            nexus::nexus_controllers,
            nexus::nexus_disconnect_bt,
            nexus::nexus_link_profile,
            nexus::nexus_slots,
            nexus::nexus_configure_slot,
            nexus::nexus_device_options,
            nexus::nexus_set_device_options,
            nexus::nexus_profiles,
            nexus::nexus_create_profile,
            nexus::nexus_duplicate_profile,
            nexus::nexus_rename_profile,
            nexus::nexus_delete_profile,
            nexus::nexus_detect_dualsense,
            nexus::nexus_apply_profile,
            nexus::nexus_rumble,
            nexus::nexus_lightbar,
            nexus::nexus_lightbar_clear,
            nexus::nexus_lightbar_config,
            nexus::nexus_set_lightbar_config,
            nexus::nexus_lightbar_reset,
            nexus::nexus_lightbar_set_atmos,
            nexus::nexus_lightbar_runtime,
            nexus::nexus_lightbar_status,
            nexus::nexus_lightbar_identify,
            nexus::nexus_lightbar_meter,
            nexus::nexus_lightbar_flash,
            nexus::nexus_quickswitch_get,
            nexus::nexus_quickswitch_set,
            nexus::nexus_quickswitch_cycle,
            nexus::nexus_osk_inject_text,
            nexus::nexus_osk_inject_key,
            nexus::nexus_triggers_get,
            nexus::nexus_triggers_set,
            nexus::nexus_triggers_preset,
            nexus::nexus_triggers_test,
            nexus::nexus_haptics_get,
            nexus::nexus_haptics_set,
            nexus::nexus_haptics_test,
            nexus::nexus_haptics_telemetry,
            nexus::nexus_has_pending_checkpoint,
            nexus::nexus_setup_status,
            nexus::nexus_setup_install_core,
            nexus::nexus_setup_resume,
            nexus::nexus_setup_install_optional,
            nexus::nexus_setup_repair_broker,
            nexus::nexus_setup_set_hidhide,
            nexus::nexus_setup_reclaim_steam,
            nexus::nexus_setup_read_log,
            nexus::nexus_setup_restart_windows,
            nexus::nexus_native_status,
            nexus::nexus_game_pad_info,
            nexus::nexus_audio_devices,
            nexus::nexus_set_game_pad,
            nexus::nexus_set_pad_prefs,
            nexus::nexus_profile_editor_get,
            nexus::nexus_profile_editor_set_mapping,
            nexus::nexus_profile_editor_clear_mapping,
            nexus::nexus_profile_editor_save_special_action,
            nexus::nexus_profile_editor_delete_special_action,
            nexus::nexus_profile_editor_live_input,
            nexus::nexus_profile_tuning_get,
            nexus::nexus_profile_tuning_set,
            nexus::nexus_nintendo_status,
            nexus::nexus_nintendo_set_config,
            nexus::nexus_nintendo_joycon_link,
            nexus::nexus_nintendo_joycon_unlink,
            nexus::nexus_nintendo_switch2_pair_ble,
            nexus::nexus_nintendo_calibrate,
            nexus::nexus_network_status,
            nexus::nexus_network_set_config,
            nexus::nexus_network_open_game_bar,
            nexus::nexus_diag_readings,
            nexus::nexus_diag_health_start,
            nexus::nexus_diag_health_stop,
            nexus::nexus_diag_health_status,
            nexus::nexus_diag_feedback_test,
            nexus::nexus_diag_xinput,
            nexus::nexus_diag_logs_get,
            nexus::nexus_diag_logs_clear,
            nexus::nexus_diag_backups_list,
            nexus::nexus_diag_backups_create,
            nexus::nexus_diag_backups_restore,
            nexus::nexus_diag_reset_queue,
            nexus::nexus_diag_export_zip
        ])
        .build(tauri::generate_context!())
        .expect("error al ejecutar la aplicacion")
        .run(|app, ev| {
            match ev {
                tauri::RunEvent::ExitRequested { .. } => {
                    saves::wait_for_active_save_jobs(std::time::Duration::from_secs(8));
                }
                tauri::RunEvent::Exit => {
                    reader::overlay::destroy(app);
                    magpie::shutdown();
                    nexus::shutdown();
                    quickmenu::resume_on_exit(app);
                    if let Some(st) = app.try_state::<AppState>() {
                        stream::restore_cursor(&st.config_dir);
                    }
                }
                _ => {}
            }
        });
}

#[cfg(test)]
mod webview2_args_tests {
    use super::merge_webview2_args;

    #[test]
    fn empty_env_sets_all_stability_flags() {
        let out = merge_webview2_args("");
        assert_eq!(out, "--disable-features=SkiaGraphite --disable-lcd-text");
    }

    #[test]
    fn merges_into_existing_disable_features_without_duplicates() {
        let out = merge_webview2_args("--disable-features=Foo,SkiaGraphite --foo=bar");
        assert_eq!(
            out,
            "--disable-features=Foo,SkiaGraphite --foo=bar --disable-lcd-text"
        );
        assert_eq!(merge_webview2_args(&out), out);
    }

    #[test]
    fn respects_explicit_enable_override() {
        let out = merge_webview2_args("--enable-lcd-text");
        assert!(out.contains("--enable-lcd-text"));
        assert!(!out.contains("--disable-lcd-text"));
        assert!(out.contains("SkiaGraphite"));
    }
}
