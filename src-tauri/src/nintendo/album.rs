//! Sincronizacion del album de Nintendo Switch Online (rama ÁDN): pide la lista, baja las imagenes
//! nuevas a la carpeta de su juego dentro de la categoria Switch, las apunta en `switch_album` y avisa
//! a la interfaz. Solo de una en una y sin reintentos: si algo falla se prueba en la siguiente vuelta.
//!
//! Lo que se guarda en `meta`: `album.last_sync_ms`, `album.last_error`, `album.last_new`,
//! `album.videos` y `album.wait_until_ms` (espera pedida por un `Retry-After`).

use std::fs;
use std::io::{Read, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use visor_core::capture::unique_path;
use visor_core::db::data as dbd;
use visor_core::games::resolve_folder;
use visor_core::nintendo::album::{self, MediaItem, CHECK_EVERY, MAX_DOWNLOAD_BYTES};
use visor_core::nintendo::{store, FIRST_SYNC_DELAY, SWITCH_PLATFORM};
use visor_core::relpath;

use super::coral;
use super::nxapi::{agent, now_ms, AlbumError, Nxapi};
use super::secrets::{self, Secret};
use crate::state::AppState;

/// Evento tras cada vuelta (`Synced`).
pub const EVENT: &str = "album-synced";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Synced {
    /// Capturas nuevas bajadas en esta vuelta.
    pub new: usize,
    /// Carpetas (relativas a la raiz) donde han caido.
    pub folders: Vec<String>,
    pub error: Option<String>,
}

fn nxapi() -> &'static Mutex<Nxapi> {
    static N: OnceLock<Mutex<Nxapi>> = OnceLock::new();
    N.get_or_init(|| Mutex::new(Nxapi::new()))
}

fn sender() -> &'static Mutex<Option<Sender<()>>> {
    static S: OnceLock<Mutex<Option<Sender<()>>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(None))
}

/// Solo una sincronizacion a la vez (la del hilo o la del boton).
fn busy() -> &'static Mutex<()> {
    static B: OnceLock<Mutex<()>> = OnceLock::new();
    B.get_or_init(|| Mutex::new(()))
}

pub fn is_connected() -> bool {
    matches!(secrets::get(Secret::Album), Ok(Some(_)))
}

fn has_secret() -> bool {
    matches!(secrets::get(Secret::NxapiSecret), Ok(Some(s)) if !s.trim().is_empty())
}

/// Baja una captura con tope de tamano y comprobando `contentLength`.
fn download(m: &MediaItem) -> Result<Vec<u8>, AlbumError> {
    let resp = agent(60).get(&m.content_uri).call().map_err(|e| AlbumError::Transient(format!("descarga: {e}")))?;
    let mut buf = Vec::new();
    resp.into_reader().take(MAX_DOWNLOAD_BYTES + 1).read_to_end(&mut buf).map_err(|e| AlbumError::Transient(format!("descarga: {e}")))?;
    if buf.len() as u64 > MAX_DOWNLOAD_BYTES {
        return Err(AlbumError::Transient("descarga demasiado grande".into()));
    }
    if m.content_length > 0 && buf.len() as u64 != m.content_length {
        return Err(AlbumError::Transient("la descarga no tiene el tamaño que dice Nintendo".into()));
    }
    Ok(buf)
}

/// Escribe en `.part` y renombra: nunca deja un fichero a medias con nombre de captura.
fn write_new(dir: &Path, name: &str, bytes: &[u8], captured_ms: i64) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let dest = unique_path(dir, name);
    let part = dest.with_extension("jpg.part");
    {
        let mut f = fs::File::create(&part)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        let at = SystemTime::UNIX_EPOCH + Duration::from_millis(captured_ms.max(0) as u64);
        let _ = f.set_modified(at);
    }
    if let Err(e) = fs::rename(&part, &dest) {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    Ok(dest)
}

/// Una vuelta completa. Devuelve cuantas capturas nuevas han caido y en que carpetas.
fn sync_once(app: &AppHandle) -> Result<Synced, AlbumError> {
    let _guard = busy().lock().unwrap_or_else(|e| e.into_inner());
    let state = app.state::<AppState>();
    let db = state.db.clone();
    let now = now_ms();
    let wait_until: i64 = db.with(|c| dbd::meta_get(c, "album.wait_until_ms")).ok().flatten().and_then(|s| s.parse().ok()).unwrap_or(0);
    if wait_until > now {
        return Err(AlbumError::Wait { until_ms: wait_until, msg: "se reanuda sola más tarde".into() });
    }
    if !is_connected() {
        return Err(AlbumError::NotConnected);
    }
    if !has_secret() {
        return Err(AlbumError::NoSecret("no está guardada".into()));
    }
    let (root, platform_folder) = {
        let cfg = state.config.lock().unwrap();
        let root = cfg.root.clone().ok_or_else(|| AlbumError::Transient("elige primero la carpeta de la biblioteca".into()))?;
        let plat = cfg.platforms.iter().find(|p| p.id == SWITCH_PLATFORM).map(|p| p.folder.clone()).unwrap_or_else(|| "Switch".into());
        (PathBuf::from(root), plat)
    };
    let items = {
        let mut nx = nxapi().lock().unwrap_or_else(|e| e.into_inner());
        coral::media_list(&mut nx)?
    };
    let seen = db.with(album::seen_ids).map_err(|e| AlbumError::Transient(e.to_string()))?;
    // Fichas y carpetas de Switch, para llevar cada captura a su juego aunque el titulo no este enlazado.
    let candidates = super::import::switch_candidates(&state).map_err(AlbumError::Transient)?;
    let sel = album::select_new(&items, &seen, now);
    let plat_dir = root.join(visor_core::games::resolve_folder(&root, &platform_folder));
    let mut out = Synced { new: 0, folders: Vec::new(), error: None };
    for m in &sel.fetch {
        let title = m.nx_id.as_deref().and_then(|id| db.with(|c| store::title_get(c, id)).ok().flatten());
        let target = album::target_folder(title.as_ref(), m.nx_id.as_deref(), &m.app_name, &candidates);
        let folder = resolve_folder(&plat_dir, &target.folder);
        let dir = plat_dir.join(&folder);
        // Una captura que falla no para las demas: se apunta el error y se prueba en la siguiente vuelta.
        let bytes = match download(m) {
            Ok(b) => b,
            Err(e) => {
                out.error = Some(e.to_string());
                continue;
            }
        };
        let path = write_new(&dir, &album::file_name(&folder, m.captured_ms), &bytes, m.captured_ms)
            .map_err(|e| AlbumError::Transient(format!("no se pudo guardar la captura: {e}")))?;
        let rel = relpath::stored(Some(&root), &path.to_string_lossy());
        db.with(|c| {
            album::mark_fetched(c, m, &rel, now_ms())?;
            if target.link {
                if let Some(id) = &m.nx_id {
                    store::title_set_link(c, id, target.game_id.as_deref(), Some(&folder))?;
                }
            }
            Ok::<_, anyhow::Error>(())
        })
        .map_err(|e| AlbumError::Transient(e.to_string()))?;
        out.new += 1;
        let rel_dir = format!("{platform_folder}/{folder}");
        if !out.folders.contains(&rel_dir) {
            out.folders.push(rel_dir);
        }
    }
    let _ = db.with(|c| {
        dbd::meta_set(c, "album.last_sync_ms", &now_ms().to_string())?;
        dbd::meta_set(c, "album.last_new", &out.new.to_string())?;
        dbd::meta_set(c, "album.videos", &sel.videos.to_string())?;
        dbd::meta_set(c, "album.last_error", out.error.as_deref().unwrap_or(""))
    });
    Ok(out)
}

/// Vuelta con su registro: guarda el error (y la espera pedida) en `meta` y avisa a la interfaz.
fn run(app: &AppHandle) -> Synced {
    let db = app.state::<AppState>().db.clone();
    // El dia se cuenta desde el ultimo intento: si falla no se insiste cada hora (nxapi no quiere reintentos).
    let _ = db.with(|c| dbd::meta_set(c, "album.last_try_ms", &now_ms().to_string()));
    let r = catch_unwind(AssertUnwindSafe(|| sync_once(app))).unwrap_or_else(|_| Err(AlbumError::Transient("fallo interno".into())));
    let ev = match r {
        Ok(s) => s,
        Err(e) => {
            if let AlbumError::Wait { until_ms, .. } = &e {
                let _ = db.with(|c| dbd::meta_set(c, "album.wait_until_ms", &until_ms.to_string()));
            }
            if matches!(e, AlbumError::NoSecret(_)) {
                nxapi().lock().unwrap_or_else(|e| e.into_inner()).clear();
            }
            let msg = e.to_string();
            let _ = db.with(|c| dbd::meta_set(c, "album.last_error", &msg));
            Synced { new: 0, folders: Vec::new(), error: Some(msg) }
        }
    };
    eprintln!("[album] nuevas={} error={:?}", ev.new, ev.error);
    let _ = app.emit(EVENT, ev.clone());
    ev
}

/// Hilo: se despierta al minuto de abrir y luego cada hora; con «Traer las capturas solas» trae el album
/// una vez al dia (si el ultimo intento fue hace 24 h o mas). «Traer ahora» siempre trae.
pub fn spawn(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<()>();
    *sender().lock().unwrap() = Some(tx);
    let _ = std::thread::Builder::new().name("album-sync".into()).spawn(move || {
        let mut wait = FIRST_SYNC_DELAY;
        loop {
            let manual = match rx.recv_timeout(wait) {
                Ok(()) => true,
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            while rx.try_recv().is_ok() {}
            wait = CHECK_EVERY;
            // La descarga automatica escribe en el disco de la biblioteca: con una partida en marcha se reintenta en 5 min.
            if !manual && crate::quiet::in_game() {
                wait = Duration::from_secs(300);
                continue;
            }
            let state = app.state::<AppState>();
            let auto = state.config.lock().unwrap().nintendo_album_auto;
            let last_try = state.db.with(|c| dbd::meta_get(c, "album.last_try_ms")).ok().flatten().and_then(|s| s.parse::<i64>().ok());
            if (manual || (auto && album::is_due(last_try, now_ms()))) && is_connected() {
                run(&app);
            }
        }
    });
}

/// Estado para Ajustes.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumStatus {
    pub connected: bool,
    pub has_secret: bool,
    pub last_sync_ms: Option<i64>,
    pub last_error: String,
    pub last_new: i64,
    pub videos: i64,
    pub fetched: i64,
    pub wait_until_ms: Option<i64>,
}

#[tauri::command]
pub fn album_status(state: State<'_, AppState>) -> AlbumStatus {
    let get = |k: &str| state.db.with(|c| dbd::meta_get(c, k)).ok().flatten().unwrap_or_default();
    let num = |k: &str| get(k).parse::<i64>().ok();
    AlbumStatus {
        connected: is_connected(),
        has_secret: has_secret(),
        last_sync_ms: num("album.last_sync_ms"),
        last_error: get("album.last_error"),
        last_new: num("album.last_new").unwrap_or(0),
        videos: num("album.videos").unwrap_or(0),
        fetched: state.db.with(album::fetched_count).unwrap_or(0),
        wait_until_ms: num("album.wait_until_ms").filter(|t| *t > now_ms()),
    }
}

/// Guarda el shared secret de nxapi-auth (o lo borra si viene vacio).
#[tauri::command]
pub fn album_set_secret(secret: String) -> Result<(), String> {
    nxapi().lock().unwrap_or_else(|e| e.into_inner()).clear();
    let s = secret.trim();
    if s.is_empty() {
        secrets::delete(Secret::NxapiSecret).map_err(|e| e.to_string())
    } else {
        secrets::set(Secret::NxapiSecret, s).map_err(|e| e.to_string())
    }
}

/// Pide una vuelta ya (la hace el hilo; el resultado llega por `album-synced`).
#[tauri::command]
pub fn album_sync_now() {
    if let Some(tx) = sender().lock().unwrap().as_ref() {
        let _ = tx.send(());
    }
}

/// Desconecta el album: borra la cuenta, el token de Coral y los de nxapi en memoria. El shared
/// secret se queda (es de la app, no de la cuenta).
#[tauri::command]
pub fn album_logout(state: State<'_, AppState>) -> Result<(), String> {
    nxapi().lock().unwrap_or_else(|e| e.into_inner()).clear();
    coral::forget();
    let _ = state.db.with(|c| dbd::meta_set(c, "album.last_error", ""));
    secrets::delete(Secret::Album).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_with_capture_date_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("visor-album-{}", now_ms()));
        let ms = 1_764_700_000_000;
        let a = write_new(&dir, "Kirby_x.jpg", b"uno", ms).unwrap();
        let b = write_new(&dir, "Kirby_x.jpg", b"dos", ms).unwrap();
        assert_ne!(a, b, "mismo nombre: no se pisa");
        assert_eq!(fs::read(&a).unwrap(), b"uno");
        let m = fs::metadata(&a).unwrap().modified().unwrap();
        assert_eq!(m.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as i64, ms);
        assert!(fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().path().to_string_lossy().ends_with(".part")));
        let _ = fs::remove_dir_all(&dir);
    }
}
