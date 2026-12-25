//! Comandos de partidas guardadas: deteccion (Ludusavi + motores + manuales), copias y restauracion, descarga de
//! la base de Ludusavi y copia automatica al cerrar un juego. La logica esta en `visor_core::saves`.
use crate::state::AppState;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

static GAME_LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
static ACTIVE_SAVE_JOBS: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_JOBS_CV: OnceLock<(Mutex<()>, Condvar)> = OnceLock::new();

/// Serializa todas las operaciones de copia/restauracion/sync de un mismo juego para evitar carreras.
pub(crate) fn with_game_save_lock<T>(game_id: &str, f: impl FnOnce() -> T) -> T {
    let lock = {
        let mut map = GAME_LOCKS.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner());
        map.entry(game_id.to_string()).or_insert_with(|| Arc::new(Mutex::new(()))).clone()
    };
    let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    f()
}

pub(crate) struct ActiveSaveJobGuard;

impl Drop for ActiveSaveJobGuard {
    fn drop(&mut self) {
        if ACTIVE_SAVE_JOBS.fetch_sub(1, Ordering::SeqCst) == 1 {
            let (m, cv) = ACTIVE_JOBS_CV.get_or_init(|| (Mutex::new(()), Condvar::new()));
            let _g = m.lock().unwrap_or_else(|e| e.into_inner());
            cv.notify_all();
        }
    }
}

pub(crate) fn begin_save_job() -> ActiveSaveJobGuard {
    ACTIVE_SAVE_JOBS.fetch_add(1, Ordering::SeqCst);
    ActiveSaveJobGuard
}

/// Espera hasta `timeout` a que terminen los hilos de copia/sync de partidas antes de cerrar la app.
pub(crate) fn wait_for_active_save_jobs(timeout: Duration) {
    if ACTIVE_SAVE_JOBS.load(Ordering::SeqCst) == 0 {
        return;
    }
    let (m, cv) = ACTIVE_JOBS_CV.get_or_init(|| (Mutex::new(()), Condvar::new()));
    let deadline = Instant::now() + timeout;
    let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
    while ACTIVE_SAVE_JOBS.load(Ordering::SeqCst) > 0 {
        let Some(rem) = deadline.checked_duration_since(Instant::now()) else { break };
        if rem.is_zero() {
            break;
        }
        let (ng, res) = cv.wait_timeout(g, rem).unwrap_or_else(|e| e.into_inner());
        g = ng;
        if res.timed_out() {
            break;
        }
    }
}
use tauri::{AppHandle, Emitter, Manager, State};
use visor_core::games::{Game, Launch, Source};
use visor_core::saves::archive::{self, CopyKind, CopyReq, RestoreReport, SaveCopy};
use visor_core::saves::manifest::{self as mf, IndexMeta};
use visor_core::saves::{self as core, LocKind, Manifest, SaveEnv, SaveLoc};

/// Carpetas del usuario: consulta las Known Folders reales de Windows (pueden estar en OneDrive u otro disco)
/// y resuelve la carpeta de Steam.
pub(crate) fn sys_env() -> SaveEnv {
    let mut env = SaveEnv::from_env();
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::{
            FOLDERID_Documents, FOLDERID_LocalAppData, FOLDERID_LocalAppDataLow, FOLDERID_PublicDocuments,
            FOLDERID_RoamingAppData, FOLDERID_SavedGames,
        };
        if let Some(d) = known_folder(&FOLDERID_Documents) {
            env.documents = d;
        }
        if let Some(d) = known_folder(&FOLDERID_SavedGames) {
            env.saved_games = d;
        }
        if let Some(d) = known_folder(&FOLDERID_LocalAppDataLow) {
            env.local_low = d;
        }
        if let Some(d) = known_folder(&FOLDERID_PublicDocuments) {
            env.public_documents = d;
        }
        if let Some(d) = known_folder(&FOLDERID_RoamingAppData) {
            env.appdata = d;
        }
        if let Some(d) = known_folder(&FOLDERID_LocalAppData) {
            env.local_appdata = d;
        }
        env.steam = steam_path();
    }
    env
}

#[cfg(windows)]
fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KNOWN_FOLDER_FLAG};
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

#[cfg(windows)]
fn steam_path() -> Option<PathBuf> {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Valve\\Steam"), w!("SteamPath"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)) };
    if r.is_err() {
        return None;
    }
    let n = (len as usize / 2).saturating_sub(1);
    let p = PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())]));
    p.is_dir().then_some(p)
}

/// Carpeta raiz de las copias: `<biblioteca>/Partidas`.
pub fn saves_root(state: &AppState) -> PathBuf {
    state.paths.saves.clone()
}

/// Base de Ludusavi en memoria (se lee del indice en cache la primera vez). `None` si aun no se descargo.
fn manifest(state: &AppState) -> Option<Arc<Manifest>> {
    let mut m = state.saves_manifest.lock().unwrap();
    if m.is_none() {
        *m = mf::load_index(&state.cache_dir).map(Arc::new);
    }
    m.clone()
}

fn game_of(state: &AppState, id: &str) -> Result<Game, String> {
    state.games.lock().unwrap().iter().find(|g| g.id == id).cloned().ok_or_else(|| "Ese juego ya no está en la lista".to_string())
}

/// Ejecutable para reconocer el juego (los emuladores no cuentan: su ejecutable es el del emulador).
fn exe_of(g: &Game) -> Option<PathBuf> {
    match (&g.source, &g.launch) {
        (Source::Manual, Launch::Exe { exe, .. }) if !exe.trim().is_empty() => Some(PathBuf::from(exe)),
        _ => None,
    }
}

/// Carpeta raíz del juego (directorio del ejecutable), para emparejar `logical_key` (`<base>/...`).
pub fn game_dir_of(g: &Game) -> Option<PathBuf> {
    exe_of(g).and_then(|p| p.parent().map(PathBuf::from))
}

fn detect(db: &visor_core::db::Db, manifest: Option<&Manifest>, g: &Game) -> core::Detection {
    let rows = crate::state::log_db("partidas", db.with(|c| core::rows_load(c, &g.id)));
    core::detect(&g.name, exe_of(g).as_deref(), manifest, &sys_env(), &rows)
}

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}
fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string()
}

fn enabled_locs(locs: &[SaveLoc]) -> Vec<(String, LocKind)> {
    locs.iter().filter(|l| l.enabled && l.exists).map(|l| (l.path.clone(), l.kind)).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentSaveState {
    pub exists: bool,
    pub files: usize,
    pub size: u64,
    pub modified_ms: i64,
    pub content_fingerprint: Option<String>,
    /// Ruta del `.zip` de `copies` cuyo contenido coincide byte a byte con el disco actual (`None` si hay cambios sin copiar).
    pub matched_copy_file: Option<String>,
    /// Hay archivos en disco que no coinciden con ninguna copia del historial.
    pub unsaved_changes: bool,
    /// Ultima copia restaurada o aplicada explicitamente (`None` si nunca se aplico ninguna).
    pub last_applied_file: Option<String>,
    pub last_applied_ms: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavesInfo {
    pub game_id: String,
    pub name: String,
    pub matched: Option<String>,
    pub engine: Option<String>,
    pub locs: Vec<SaveLoc>,
    pub suggestions: Vec<core::activity::SaveSuggestion>,
    pub has_last_session: bool,
    pub copies: Vec<SaveCopy>,
    /// Estado actual de la partida en disco (que copia coincide, si hay cambios sin guardar y cual se aplico por ultima vez).
    pub current: CurrentSaveState,
    /// Carpeta de las copias de este juego.
    pub dir: String,
    /// Juegos en la base de Ludusavi (0 = sin descargar).
    pub manifest_games: usize,
    /// Tiene ejecutable con el que reconocerlo (si no, solo valen las rutas manuales).
    pub has_exe: bool,
    /// Copias automaticas que se conservan (ademas de las fijadas).
    pub keep: usize,
}

fn active_suggestions(db: &visor_core::db::Db, game_id: &str, locs: &[SaveLoc]) -> Vec<core::activity::SaveSuggestion> {
    let raw = crate::state::log_db("partidas", db.with(|c| core::activity::suggestions_load(c, game_id)));
    raw.into_iter()
        .filter(|s| {
            let ok_exists = if core::activity::suggestion_kind(&s.path) == LocKind::Registry {
                core::registry::exists(&s.path)
            } else {
                Path::new(&s.path).exists()
            };
            ok_exists && !locs.iter().any(|l| core::path_key(&l.path) == core::path_key(&s.path))
        })
        .collect()
}

#[tauri::command]
pub async fn saves_info(state: State<'_, AppState>, id: String) -> Result<SavesInfo, String> {
    let g = game_of(&state, &id)?;
    let (db, m) = (state.db.clone(), manifest(&state));
    let dir = archive::game_dir(&saves_root(&state), &g.id, &g.name);
    let cache_dir = state.cache_dir.clone();
    let keep = state.config.lock().unwrap().saves_keep_auto.max(1) as usize;
    tauri::async_runtime::spawn_blocking(move || {
        let det = detect(&db, m.as_deref(), &g);
        let suggestions = active_suggestions(&db, &g.id, &det.locs);
        let has_last_session = db.with(|c| core::activity::last_session_window(c, &g.id)).ok().flatten().is_some();
        let copies = archive::list(&dir);
        let active_locs = enabled_locs(&det.locs);
        let excl = db.with(|c| core::exclusions_load(c, &g.id)).unwrap_or_default();
        let cur_cfp = if !active_locs.is_empty() {
            archive::current_content_fingerprint_with_exclusions(&active_locs, &cache_dir, &excl).ok().flatten()
        } else {
            None
        };
        let active_meta: Vec<&SaveLoc> = det.locs.iter().filter(|l| l.enabled && l.exists).collect();
        let cur_files: usize = active_meta.iter().map(|l| l.files).sum();
        let cur_size: u64 = active_meta.iter().map(|l| l.size).sum();
        let cur_modified_ms: i64 = active_meta.iter().map(|l| l.modified_ms).max().unwrap_or(0);
        let cur_exists = !active_meta.is_empty() && active_meta.iter().any(|l| l.files > 0 || l.kind == LocKind::Registry);
        let matched_copy_file = cur_cfp
            .as_deref()
            .and_then(|cfp| archive::find_copy_by_content_fp_in(&copies, cfp))
            .map(|c| c.file.clone());
        let last_applied = copies.iter().filter(|c| c.applied_ms > 0).max_by_key(|c| c.applied_ms);
        let current = CurrentSaveState {
            exists: cur_exists,
            files: cur_files,
            size: cur_size,
            modified_ms: cur_modified_ms,
            unsaved_changes: cur_exists && cur_cfp.is_some() && matched_copy_file.is_none(),
            content_fingerprint: cur_cfp,
            matched_copy_file,
            last_applied_file: last_applied.map(|c| c.file.clone()),
            last_applied_ms: last_applied.map(|c| c.applied_ms).unwrap_or(0),
        };
        SavesInfo {
            game_id: g.id.clone(),
            name: g.name.clone(),
            matched: det.matched,
            engine: det.engine,
            locs: det.locs,
            suggestions,
            has_last_session,
            copies,
            current,
            dir: dir.to_string_lossy().into_owned(),
            manifest_games: m.map(|m| m.len()).unwrap_or(0),
            has_exe: exe_of(&g).is_some(),
            keep,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn saves_set_enabled(state: State<'_, AppState>, id: String, path: String, kind: String, enabled: bool) -> Result<(), String> {
    state.db.with(|c| core::row_set_enabled(c, &id, &path, LocKind::parse(&kind), enabled)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn saves_add(state: State<'_, AppState>, id: String, path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err(format!("No existe {path}"));
    }
    state.db.with(|c| core::row_add_manual(c, &id, &path, LocKind::Path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn saves_remove(state: State<'_, AppState>, id: String, path: String) -> Result<bool, String> {
    state.db.with(|c| core::row_remove_manual(c, &id, &path)).map_err(|e| e.to_string())
}

/// Acepta una sugerencia detectada por actividad en 1 clic: la añade a `save_paths` y, si la copia
/// automática está activada, hace la primera copia de seguridad al momento.
#[tauri::command]
pub async fn saves_accept_suggestion(state: State<'_, AppState>, id: String, path: String) -> Result<Option<SaveCopy>, String> {
    let is_reg = core::activity::suggestion_kind(&path) == LocKind::Registry;
    if is_reg {
        if !core::registry::exists(&path) {
            return Err(format!("No existe la clave del registro {path}"));
        }
    } else if !Path::new(&path).exists() {
        return Err(format!("No existe {path}"));
    }
    let g = game_of(&state, &id)?;
    state.db.with(|c| core::activity::suggestion_accept(c, &id, &path)).map_err(|e| e.to_string())?;
    if !state.config.lock().unwrap().saves_auto {
        return Ok(None);
    }
    let (db, m) = (state.db.clone(), manifest(&state));
    let dir = archive::game_dir(&saves_root(&state), &g.id, &g.name);
    tauri::async_runtime::spawn_blocking(move || {
        with_game_save_lock(&g.id, || {
            let locs = enabled_locs(&detect(&db, m.as_deref(), &g).locs);
            if locs.is_empty() {
                return Ok(None);
            }
            let st = stamp();
            let req = CopyReq { dir: &dir, game_id: &g.id, game_name: &g.name, locs: &locs, kind: CopyKind::Auto, now_ms: now_ms(), stamp: &st, skip_if_same: true };
            let res = archive::create(&req).map_err(|e| format!("{e:#}"))?;
            if res.is_some() {
                archive::prune(&dir, archive::KEEP_AUTO);
            }
            Ok(res)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Descarta una sugerencia para este juego (o globalmente para todos los juegos si `global = true`).
#[tauri::command]
pub fn saves_dismiss_suggestion(state: State<'_, AppState>, id: String, path: String, global: bool) -> Result<(), String> {
    state.db.with(|c| core::activity::suggestion_dismiss(c, &id, &path, global, now_ms())).map_err(|e| e.to_string())
}

/// Escanea manualmente las carpetas modificadas durante las últimas sesiones registradas de un juego (hasta 3).
#[tauri::command]
pub async fn saves_scan_last_session(state: State<'_, AppState>, id: String) -> Result<Vec<core::activity::SaveSuggestion>, String> {
    let g = game_of(&state, &id)?;
    let (db, m) = (state.db.clone(), manifest(&state));
    tauri::async_runtime::spawn_blocking(move || {
        let windows = db.with(|c| core::activity::recent_session_windows(c, &g.id, 3)).map_err(|e| e.to_string())?;
        if windows.is_empty() {
            return Err("Este juego aún no tiene ninguna partida registrada en este equipo".to_string());
        }
        let det = detect(&db, m.as_deref(), &g);
        let known: Vec<String> = det.locs.iter().map(|l| l.path.clone()).collect();
        let ignored = db.with(|c| core::activity::ignored_for_game(c, &g.id)).unwrap_or_default();
        let env = sys_env();
        let now = now_ms();
        for (start_ms, end_ms) in windows {
            let found = core::activity::scan_session(&g.name, exe_of(&g).as_deref(), &env, start_ms, end_ms, &known, &ignored, now);
            if !found.is_empty() {
                let _ = db.with(|c| core::activity::suggestions_save(c, &g.id, &found));
                break;
            }
        }
        Ok(active_suggestions(&db, &g.id, &det.locs))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySavesScanReport {
    pub games_checked: usize,
    pub games_detected: usize,
    pub newly_backed_up: usize,
    pub games_with_suggestions: usize,
    pub total_suggestions: usize,
}

fn scan_library_blocking(
    games: &[Game],
    db: &visor_core::db::Db,
    manifest: Option<&Manifest>,
    saves_dir: &Path,
    backup_missing: bool,
) -> LibrarySavesScanReport {
    let env = sys_env();
    let now = now_ms();
    let mut rep = LibrarySavesScanReport::default();
    for g in games {
        if g.source != Source::Manual {
            continue;
        }
        rep.games_checked += 1;
        let det = detect(db, manifest, g);
        let locs = enabled_locs(&det.locs);
        if !locs.is_empty() {
            rep.games_detected += 1;
            if backup_missing {
                let dir = archive::game_dir(saves_dir, &g.id, &g.name);
                if archive::list(&dir).is_empty() {
                    let st = stamp();
                    let req = CopyReq {
                        dir: &dir,
                        game_id: &g.id,
                        game_name: &g.name,
                        locs: &locs,
                        kind: CopyKind::Auto,
                        now_ms: now_ms(),
                        stamp: &st,
                        skip_if_same: true,
                    };
                    if let Ok(Some(_)) = archive::create(&req) {
                        archive::prune(&dir, archive::KEEP_AUTO);
                        rep.newly_backed_up += 1;
                    }
                }
            }
            continue;
        }
        // Sin ubicaciones detectadas: probar escaneo retroactivo sobre sus últimas sesiones registradas.
        let windows = db.with(|c| core::activity::recent_session_windows(c, &g.id, 3)).unwrap_or_default();
        if windows.is_empty() {
            continue;
        }
        let known: Vec<String> = det.locs.iter().map(|l| l.path.clone()).collect();
        let ignored = db.with(|c| core::activity::ignored_for_game(c, &g.id)).unwrap_or_default();
        for (start_ms, end_ms) in windows {
            let found = core::activity::scan_session(&g.name, exe_of(g).as_deref(), &env, start_ms, end_ms, &known, &ignored, now);
            if !found.is_empty() {
                let _ = db.with(|c| core::activity::suggestions_save(c, &g.id, &found));
                break;
            }
        }
        let active = active_suggestions(db, &g.id, &det.locs);
        if !active.is_empty() {
            rep.games_with_suggestions += 1;
            rep.total_suggestions += active.len();
        }
    }
    rep
}

/// Analiza todos los juegos de PC ya presentes en la biblioteca: aplica las reglas nuevas de detección,
/// crea la primera copia automática a los que aún no tenían copia (si `backup_missing = true`) y genera
/// sugerencias retroactivas a partir de las sesiones ya registradas para los juegos sin detectar.
#[tauri::command]
pub async fn saves_scan_library(state: State<'_, AppState>, backup_missing: bool) -> Result<LibrarySavesScanReport, String> {
    let games = state.games.lock().unwrap().clone();
    let db = state.db.clone();
    let m = manifest(&state);
    let root = saves_root(&state);
    tauri::async_runtime::spawn_blocking(move || scan_library_blocking(&games, &db, m.as_deref(), &root, backup_missing))
        .await
        .map_err(|e| e.to_string())
}

/// Copia manual de las ubicaciones activas.
#[tauri::command]
pub async fn saves_backup(state: State<'_, AppState>, id: String) -> Result<SaveCopy, String> {
    let g = game_of(&state, &id)?;
    let (db, m) = (state.db.clone(), manifest(&state));
    let dir = archive::game_dir(&saves_root(&state), &g.id, &g.name);
    tauri::async_runtime::spawn_blocking(move || {
        with_game_save_lock(&g.id, || {
            let locs = enabled_locs(&detect(&db, m.as_deref(), &g).locs);
            if locs.is_empty() {
                return Err("No hay ninguna ubicación de partidas activa con archivos".to_string());
            }
            let st = stamp();
            let excl = db.with(|c| core::exclusions_load(c, &g.id)).unwrap_or_default();
            let env = sys_env();
            let gdir = exe_of(&g).and_then(|e| e.parent().map(Path::to_path_buf));
            let req = CopyReq { dir: &dir, game_id: &g.id, game_name: &g.name, locs: &locs, kind: CopyKind::Manual, now_ms: now_ms(), stamp: &st, skip_if_same: false };
            let opts = archive::CopyOptions { exclusions: &excl, zstd: true, env: Some(&env), game_dir: gdir.as_deref() };
            archive::create_with_options(&req, &opts).map_err(|e| format!("{e:#}"))?.ok_or_else(|| "Las ubicaciones están vacías: no hay nada que copiar".to_string())
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Valida que la ruta externa elegida para importar sea un `.zip` local (no UNC ni directorio).
fn valid_import_zip(file: &str) -> Result<PathBuf, String> {
    if file.starts_with(r"\\") || file.starts_with("//") {
        return Err("Solo se pueden importar copias desde discos locales".into());
    }
    let p = PathBuf::from(file);
    if !p.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
        return Err("El archivo elegido no es una copia .zip".into());
    }
    Ok(p)
}

/// Restaura una copia del juego (no con el juego abierto). Antes guarda lo que hay.
#[tauri::command]
pub async fn saves_restore(state: State<'_, AppState>, id: String, file: String, clean_new: Option<bool>) -> Result<RestoreReport, String> {
    if state.active.lock().unwrap().as_ref().map(|a| a.id == id).unwrap_or(false) {
        return Err("Cierra el juego antes de restaurar sus partidas".into());
    }
    let (dir, zip) = copy_of(&state, &id, &file)?;
    let clean = clean_new.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        with_game_save_lock(&id, || {
            let env = sys_env();
            archive::restore_with_options(&zip, &dir, now_ms(), &stamp(), clean, Some(&env)).map_err(|e| format!("{e:#}"))
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ubicaciones activas de este juego en este equipo, aunque aun no existan (para importar una copia de otro PC).
fn here_locs(db: &visor_core::db::Db, m: Option<&Manifest>, g: &Game) -> Vec<(String, LocKind)> {
    let rows = crate::state::log_db("partidas", db.with(|c| core::rows_load(c, &g.id)));
    core::detect_all(&g.name, exe_of(g).as_deref(), m, &sys_env(), &rows)
        .locs
        .into_iter()
        .filter(|l| l.enabled)
        .map(|l| (l.path, l.kind))
        .collect()
}

/// Lo que haria importar aqui una copia hecha en otro equipo (a que carpetas de aqui va cada ubicacion).
#[tauri::command]
pub async fn saves_import_preview(state: State<'_, AppState>, id: String, file: String) -> Result<archive::ImportPlan, String> {
    let g = game_of(&state, &id)?;
    let zip = valid_import_zip(&file)?;
    let (db, m) = (state.db.clone(), manifest(&state));
    tauri::async_runtime::spawn_blocking(move || {
        archive::plan_import(&zip, &here_locs(&db, m.as_deref(), &g)).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Restaura aqui una copia de otro equipo (antes guarda lo que hay aqui, como la restauracion normal).
#[tauri::command]
pub async fn saves_import(state: State<'_, AppState>, id: String, file: String) -> Result<RestoreReport, String> {
    if state.active.lock().unwrap().as_ref().map(|a| a.id == id).unwrap_or(false) {
        return Err("Cierra el juego antes de restaurar sus partidas".into());
    }
    let g = game_of(&state, &id)?;
    let zip = valid_import_zip(&file)?;
    let (db, m) = (state.db.clone(), manifest(&state));
    let dir = archive::game_dir(&saves_root(&state), &g.id, &g.name);
    tauri::async_runtime::spawn_blocking(move || {
        with_game_save_lock(&g.id, || {
            let here = here_locs(&db, m.as_deref(), &g);
            let env = sys_env();
            archive::restore_import_with_options(&zip, &dir, &here, now_ms(), &stamp(), true, Some(&env)).map_err(|e| format!("{e:#}"))
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Carpeta de copias del juego y ruta de una de ellas (hijo directo `.zip` dentro de esa carpeta).
fn copy_of(state: &AppState, id: &str, file: &str) -> Result<(PathBuf, PathBuf), String> {
    let g = game_of(state, id)?;
    let dir = archive::game_dir(&saves_root(state), &g.id, &g.name);
    let req = Path::new(file);
    if req.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
        return Err("Esa copia no es de este juego".into());
    }
    let real_dir = std::fs::canonicalize(&dir).map_err(|_| "Esa copia no es de este juego".to_string())?;
    let real_file = std::fs::canonicalize(req).map_err(|_| "Esa copia no es de este juego".to_string())?;
    if real_file.parent() != Some(real_dir.as_path())
        || !real_file.is_file()
        || !real_file.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return Err("Esa copia no es de este juego".into());
    }
    let name = real_file.file_name().ok_or_else(|| "Esa copia no es de este juego".to_string())?;
    Ok((dir.clone(), dir.join(name)))
}

/// Restaura un solo archivo de una copia (antes guarda lo que hay, como la restauracion completa).
#[tauri::command]
pub async fn saves_restore_file(state: State<'_, AppState>, id: String, file: String, entry: String) -> Result<RestoreReport, String> {
    if state.active.lock().unwrap().as_ref().map(|a| a.id == id).unwrap_or(false) {
        return Err("Cierra el juego antes de restaurar sus partidas".into());
    }
    let (dir, zip) = copy_of(&state, &id, &file)?;
    tauri::async_runtime::spawn_blocking(move || {
        with_game_save_lock(&id, || archive::restore_one(&zip, &dir, now_ms(), &stamp(), &entry).map_err(|e| format!("{e:#}")))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn saves_set_note(state: State<'_, AppState>, id: String, file: String, note: String) -> Result<(), String> {
    let (dir, zip) = copy_of(&state, &id, &file)?;
    archive::set_meta(&dir, &zip, Some(&note), None).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn saves_set_pinned(state: State<'_, AppState>, id: String, file: String, pinned: bool) -> Result<(), String> {
    let (dir, zip) = copy_of(&state, &id, &file)?;
    archive::set_meta(&dir, &zip, None, Some(pinned)).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn saves_delete_copy(state: State<'_, AppState>, id: String, file: String) -> Result<(), String> {
    let (dir, zip) = copy_of(&state, &id, &file)?;
    with_game_save_lock(&id, || archive::delete_copy(&dir, &zip).map_err(|e| format!("{e:#}")))
}

/// Copia el .zip de la copia a `dest` (elegido con el dialogo de guardar de la interfaz), reempaquetando a Deflate
/// si estaba comprimida en Zstd para compatibilidad con el Explorador de Windows.
#[tauri::command]
pub async fn saves_export_copy(state: State<'_, AppState>, id: String, file: String, dest: String) -> Result<(), String> {
    let (_, zip) = copy_of(&state, &id, &file)?;
    tauri::async_runtime::spawn_blocking(move || archive::export_deflate(&zip, Path::new(&dest)).map_err(|e| format!("No se pudo exportar la copia: {e:#}")))
        .await
        .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyLocInfo {
    pub path: String,
    pub kind: LocKind,
    /// Nombre corto legible («AppData › RenPy › Juego»).
    pub place: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyFilesInfo {
    pub locs: Vec<CopyLocInfo>,
    pub files: Vec<archive::CopyFile>,
}

/// Archivos de una copia comparados con los de ahora.
#[tauri::command]
pub async fn saves_copy_files(state: State<'_, AppState>, id: String, file: String) -> Result<CopyFilesInfo, String> {
    let (_, zip) = copy_of(&state, &id, &file)?;
    let g = game_of(&state, &id)?;
    let (db, m) = (state.db.clone(), manifest(&state));
    tauri::async_runtime::spawn_blocking(move || {
        let excl = db.with(|c| core::exclusions_load(c, &g.id)).unwrap_or_default();
        let r = archive::compare_with_exclusions(&zip, &excl).map_err(|e| format!("{e:#}"))?;
        // Los nombres cortos salen de las ubicaciones detectadas; si ya no se detecta alguna, de la carpeta del juego.
        let det = detect(&db, m.as_deref(), &g);
        let env = sys_env();
        let gdir = exe_of(&g).and_then(|e| e.parent().map(Path::to_path_buf));
        let locs = r
            .locs
            .into_iter()
            .map(|l| {
                let place = det
                    .locs
                    .iter()
                    .find(|d| core::path_key(&d.path) == core::path_key(&l.path))
                    .map(|d| d.place.clone())
                    .unwrap_or_else(|| core::place_name(&l.path, l.kind, &env, gdir.as_deref()));
                CopyLocInfo { path: l.path, kind: l.kind, place }
            })
            .collect();
        Ok(CopyFilesInfo { locs, files: r.files })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Abre en el Explorador la carpeta de copias del juego.
#[tauri::command]
pub fn saves_open_dir(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let g = game_of(&state, &id)?;
    let dir = archive::game_dir(&saves_root(&state), &g.id, &g.name);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::launcher::open_folder(&dir)
}

/// Plantilla rapida de carpeta de partidas para juegos emulados.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorTemplate {
    pub name: String,
    pub path: String,
    pub exists: bool,
}

/// Rutas frecuentes de emuladores resueltas para el equipo actual (para el cajon «Dónde guarda»).
#[tauri::command]
pub fn saves_emulator_templates() -> Vec<EmulatorTemplate> {
    let env = sys_env();
    let candidates: [(&str, PathBuf); 7] = [
        ("RetroArch", env.appdata.join("RetroArch/saves")),
        ("Dolphin", env.documents.join("Dolphin Emulator/GC")),
        ("PCSX2", env.documents.join("PCSX2/memcards")),
        ("RPCS3", env.appdata.join("rpcs3/dev_hdd0/home/00000001/savedata")),
        ("Ryujinx", env.appdata.join("Ryujinx/bis/user/save")),
        ("PPSSPP", env.documents.join("PPSSPP/PSP/SAVEDATA")),
        ("Cemu", env.appdata.join("Cemu/mlc01/usr/save")),
    ];
    candidates
        .into_iter()
        .map(|(name, p)| EmulatorTemplate {
            name: name.to_string(),
            exists: p.exists(),
            path: p.to_string_lossy().replace('\\', "/"),
        })
        .collect()
}

/// Verifica integridad CRC32/Zstd y `copia.json` de las copias de un juego (o de toda la carpeta de partidas si `id` es `None`).
#[tauri::command]
pub async fn saves_verify(state: State<'_, AppState>, id: Option<String>) -> Result<archive::VerifyReport, String> {
    let target = match id {
        Some(gid) => {
            let g = game_of(&state, &gid)?;
            archive::game_dir(&saves_root(&state), &g.id, &g.name)
        }
        None => saves_root(&state),
    };
    tauri::async_runtime::spawn_blocking(move || archive::verify_dir(&target))
        .await
        .map_err(|e| e.to_string())
}

/// Partida detectada en el PC por auditoria de `ludusavi-index.json`.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditHit {
    pub title: String,
    pub in_library: bool,
    pub has_backup: bool,
    pub paths: Vec<String>,
}

/// Cruza `ludusavi-index.json` contra el disco local para encontrar partidas en el PC que aun no tienen respaldo
/// o no estan en la biblioteca (ignora rutas que dependen de `<base>`).
#[tauri::command]
pub async fn saves_audit_pc(state: State<'_, AppState>) -> Result<Vec<AuditHit>, String> {
    let Some(m) = manifest(&state) else {
        return Err("Descarga primero la base de Ludusavi en Ajustes › Partidas".into());
    };
    let games = state.games.lock().unwrap().clone();
    let root = saves_root(&state);
    tauri::async_runtime::spawn_blocking(move || {
        let env = sys_env();
        let lib_keys: HashMap<String, &Game> = games
            .iter()
            .map(|g| (visor_core::games::norm_key(&g.name), g))
            .collect();
        let mut hits = Vec::new();
        for entry in m.entries() {
            let mut found_paths = Vec::new();
            let dummy = mf::Match { entry, base: PathBuf::new(), how: "audit", steam_id: entry.steam.first().copied() };
            for f in &entry.files {
                if f.path.contains("<base>") || f.path.contains("<root>") {
                    continue;
                }
                let Some(resolved) = mf::fill(&f.path, &dummy, &env) else { continue };
                if core::glob::has_magic(&resolved) {
                    if !core::glob::expand(&resolved, 4).is_empty() {
                        found_paths.push(resolved);
                    }
                } else if Path::new(&resolved).exists() {
                    found_paths.push(resolved);
                }
            }
            if found_paths.is_empty() {
                continue;
            }
            let key = visor_core::games::norm_key(&entry.title);
            let (in_library, has_backup) = match lib_keys.get(&key) {
                Some(g) => {
                    let dir = archive::game_dir(&root, &g.id, &g.name);
                    (true, !archive::list(&dir).is_empty())
                }
                None => (false, false),
            };
            if !has_backup {
                hits.push(AuditHit { title: entry.title.clone(), in_library, has_backup, paths: found_paths });
            }
            if hits.len() >= 200 {
                break;
            }
        }
        Ok(hits)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavesStatus {
    pub games: usize,
    pub fetched_ms: i64,
    pub default_dir: String,
    pub busy: bool,
}

fn status_of(state: &AppState) -> SavesStatus {
    let meta = mf::load_meta(&state.cache_dir).unwrap_or_default();
    SavesStatus {
        games: meta.games,
        fetched_ms: meta.fetched_ms,
        default_dir: state.paths.saves.to_string_lossy().into_owned(),
        busy: state.saves_busy.load(Ordering::SeqCst),
    }
}

#[tauri::command]
pub fn saves_status(state: State<'_, AppState>) -> SavesStatus {
    status_of(&state)
}

const MANIFEST_AUTO_REFRESH_MS: i64 = 7 * 24 * 60 * 60 * 1000;

fn fetch_manifest_blocking(cache: &Path) -> Result<Option<Vec<mf::MEntry>>, String> {
    let old = mf::load_meta(cache).filter(|_| cache.join(mf::INDEX_FILE).is_file());
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(120)).build();
    let mut req = agent.get(mf::MANIFEST_URL);
    if let Some(e) = old.as_ref().and_then(|m| m.etag.as_deref()) {
        req = req.set("If-None-Match", e);
    }
    let resp = req.call().map_err(|e| format!("No se pudo descargar la base de Ludusavi: {e}"))?;
    let mut meta = old.unwrap_or_default();
    meta.fetched_ms = now_ms();
    if resp.status() == 304 {
        mf::save_meta(cache, &meta).map_err(|e| e.to_string())?;
        return Ok(None);
    }
    let etag = resp.header("ETag").map(str::to_string);
    let mut yaml = String::new();
    resp.into_reader().read_to_string(&mut yaml).map_err(|e| format!("Descarga interrumpida: {e}"))?;
    let idx = mf::build_index(&yaml).map_err(|e| format!("{e:#}"))?;
    mf::save_index(cache, &idx, &IndexMeta { etag, fetched_ms: meta.fetched_ms, games: idx.len() }).map_err(|e| e.to_string())?;
    Ok(Some(idx))
}

/// Descarga (o actualiza, si cambio) la base de Ludusavi y la resume en el indice de la cache.
#[tauri::command]
pub async fn saves_update_manifest(state: State<'_, AppState>) -> Result<SavesStatus, String> {
    if state.saves_busy.swap(true, Ordering::SeqCst) {
        return Err("Ya se está descargando la base de Ludusavi".into());
    }
    let cache = state.cache_dir.clone();
    let r = tauri::async_runtime::spawn_blocking(move || fetch_manifest_blocking(&cache))
        .await
        .map_err(|e| e.to_string());
    state.saves_busy.store(false, Ordering::SeqCst);
    if let Some(idx) = r?? {
        *state.saves_manifest.lock().unwrap() = Some(Arc::new(Manifest::new(idx)));
    }
    Ok(status_of(&state))
}

/// Al arrancar la app: si la base de Ludusavi no existe o lleva más de 7 días sin comprobarse,
/// la refresca silenciosamente en segundo plano (usando ETag para no bajar nada si no cambió) y sin molestar en partida.
/// Después lanza un barrido retroactivo ligero sobre los juegos ya en la biblioteca para detectar partidas nuevas
/// y sugerencias de sesiones ya jugadas.
pub fn spawn_auto_manifest_refresh(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        let st = app.state::<AppState>();
        if st.active.lock().unwrap().is_some() {
            return;
        }
        let cache = st.cache_dir.clone();
        let needs_refresh = match mf::load_meta(&cache).filter(|_| cache.join(mf::INDEX_FILE).is_file()) {
            None => true,
            Some(meta) => now_ms().saturating_sub(meta.fetched_ms) >= MANIFEST_AUTO_REFRESH_MS,
        };
        if needs_refresh && !st.saves_busy.swap(true, Ordering::SeqCst) {
            let res = fetch_manifest_blocking(&cache);
            st.saves_busy.store(false, Ordering::SeqCst);
            if let Ok(Some(idx)) = res {
                *st.saves_manifest.lock().unwrap() = Some(Arc::new(Manifest::new(idx)));
            }
        }
        if st.active.lock().unwrap().is_some() {
            return;
        }
        let games = st.games.lock().unwrap().clone();
        if games.is_empty() {
            return;
        }
        let saves_auto = st.config.lock().unwrap().saves_auto;
        let m = manifest(&st);
        let root = saves_root(&st);
        let rep = scan_library_blocking(&games, &st.db, m.as_deref(), &root, saves_auto);
        if rep.newly_backed_up > 0 || rep.games_with_suggestions > 0 {
            let _ = app.emit("saves-library-scan", rep);
        }
    });
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SavesCopied {
    id: String,
    name: String,
    message: String,
    error: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SavesSuggested {
    id: String,
    name: String,
    count: usize,
    top_place: String,
}

/* ---------- Watcher en tiempo real y escáner de Registro durante la sesión ---------- */

const MAX_WATCHED_PATHS: usize = 5_000;

struct ActiveWatcher {
    _watcher: notify::RecommendedWatcher,
    paths: Arc<Mutex<HashSet<PathBuf>>>,
    last_write_ms: Arc<AtomicI64>,
}

static SESSION_WATCHER: OnceLock<Mutex<Option<ActiveWatcher>>> = OnceLock::new();
static CHECKPOINT_STOP: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();

/// Arranca un watcher ligero (`ReadDirectoryChangesW`) sobre las raices habituales de partidas
/// mientras dura la sesion de un juego de PC.
pub fn start_session_watcher(game: &Game) {
    if game.source != Source::Manual {
        return;
    }
    use notify::{Config as NotifyConfig, EventKind, RecursiveMode, Watcher};
    let env = sys_env();
    let mut roots: Vec<PathBuf> = vec![
        env.local_low.clone(),
        env.saved_games.clone(),
        env.documents.join("My Games"),
        env.appdata.clone(),
        env.local_appdata.clone(),
        env.documents.clone(),
    ];
    if let Some(gd) = exe_of(game).and_then(|e| e.parent().map(Path::to_path_buf)) {
        roots.insert(0, gd);
    }
    let paths = Arc::new(Mutex::new(HashSet::<PathBuf>::new()));
    let last_write_ms = Arc::new(AtomicI64::new(0));
    let paths_cb = Arc::clone(&paths);
    let last_cb = Arc::clone(&last_write_ms);
    let Ok(mut watcher) = notify::RecommendedWatcher::new(
        move |res: notify::Result<notify::Event>| {
            let Ok(ev) = res else { return };
            if !matches!(ev.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                return;
            }
            for p in ev.paths {
                if core::activity::should_ignore_watched_path(&p) || !core::activity::is_meaningful_save_file(&p) {
                    continue;
                }
                last_cb.store(chrono::Local::now().timestamp_millis(), Ordering::Relaxed);
                let mut set = paths_cb.lock().unwrap_or_else(|e| e.into_inner());
                if set.len() < MAX_WATCHED_PATHS {
                    set.insert(p);
                }
            }
        },
        NotifyConfig::default(),
    ) else {
        return;
    };
    for r in roots {
        if r.is_dir() {
            let _ = watcher.watch(&r, RecursiveMode::Recursive);
        }
    }
    let mut slot = SESSION_WATCHER.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner());
    *slot = Some(ActiveWatcher { _watcher: watcher, paths, last_write_ms });
}

/// Ultimo instante (epoch ms) en que el watcher vio una escritura real durante la partida actual (0 si ninguna).
pub fn watcher_last_write_ms() -> i64 {
    let slot = SESSION_WATCHER.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner());
    slot.as_ref().map(|w| w.last_write_ms.load(Ordering::Relaxed)).unwrap_or(0)
}

/// Arranca checkpoints automaticos periodicos durante la partida (`saves_session_checkpoints_min > 0`).
/// Solo crea una copia si hubo escrituras nuevas detectadas por el watcher y llevan >= 3 s estables.
pub fn start_session_checkpoints(app: &AppHandle, game: &Game) {
    if game.source != Source::Manual {
        return;
    }
    let st = app.state::<AppState>();
    let (interval_min, keep_auto, max_auto_mb) = {
        let cfg = st.config.lock().unwrap();
        (cfg.saves_session_checkpoints_min, cfg.saves_keep_auto.max(1) as usize, cfg.saves_max_auto_mb as u64)
    };
    if interval_min == 0 {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut slot = CHECKPOINT_STOP.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = slot.replace(Arc::clone(&stop)) {
            prev.store(true, Ordering::Relaxed);
        }
    }
    let app = app.clone();
    let g = game.clone();
    let interval_ms = (interval_min as i64) * 60_000;
    let _ = std::thread::Builder::new().name("saves-checkpoint".into()).spawn(move || {
        let mut last_cp_ms = now_ms();
        let mut last_cp_write_ms = watcher_last_write_ms();
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_secs(5));
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let now = now_ms();
            let last_w = watcher_last_write_ms();
            // Exigir: escrituras nuevas + intervalo cumplido + >= 3 s sin escrituras (stable-read check).
            if last_w <= last_cp_write_ms || now.saturating_sub(last_cp_ms) < interval_ms || now.saturating_sub(last_w) < 3_000 {
                continue;
            }
            let _job = begin_save_job();
            with_game_save_lock(&g.id, || {
                let st = app.state::<AppState>();
                let m = manifest(&st);
                let det = detect(&st.db, m.as_deref(), &g);
                let locs = enabled_locs(&det.locs);
                if locs.is_empty() {
                    return;
                }
                let total_size: u64 = det.locs.iter().filter(|l| l.enabled && l.exists).map(|l| l.size).sum();
                if max_auto_mb > 0 && total_size > max_auto_mb * 1024 * 1024 {
                    return;
                }
                let excl = st.db.with(|c| core::exclusions_load(c, &g.id)).unwrap_or_default();
                let env = sys_env();
                let gdir = exe_of(&g).and_then(|e| e.parent().map(Path::to_path_buf));
                let dir = archive::game_dir(&saves_root(&st), &g.id, &g.name);
                let s = stamp();
                let req = CopyReq {
                    dir: &dir,
                    game_id: &g.id,
                    game_name: &g.name,
                    locs: &locs,
                    kind: CopyKind::Auto,
                    now_ms: now_ms(),
                    stamp: &s,
                    skip_if_same: true,
                };
                let opts = archive::CopyOptions { exclusions: &excl, zstd: true, env: Some(&env), game_dir: gdir.as_deref() };
                if let Ok(Some(c)) = archive::create_with_options(&req, &opts) {
                    let _ = archive::set_meta(&dir, Path::new(&c.file), Some("Checkpoint"), None);
                    archive::prune(&dir, keep_auto);
                }
            });
            last_cp_ms = now_ms();
            last_cp_write_ms = last_w;
        }
    });
}

/// Detiene el watcher de sesion (y el hilo de checkpoints si estaba activo) y devuelve las rutas modificadas capturadas.
pub fn stop_session_watcher() -> Vec<PathBuf> {
    if let Some(prev) = CHECKPOINT_STOP.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner()).take() {
        prev.store(true, Ordering::Relaxed);
    }
    let mut slot = SESSION_WATCHER.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(|e| e.into_inner());
    let Some(w) = slot.take() else { return Vec::new() };
    let set = w.paths.lock().unwrap_or_else(|e| e.into_inner());
    set.iter().cloned().collect()
}

/// Enumera subclaves de 1º y 2º nivel bajo `HKCU\Software` con su `lpftLastWriteTime` en epoch ms.
#[cfg(windows)]
fn scan_hkcu_software_keys() -> Vec<(String, i64)> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryInfoKeyW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };

    fn ft_to_ms(ft: FILETIME) -> i64 {
        let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
        // Epoch Windows (1601-01-01) -> Unix (1970-01-01) en intervalos de 100 ns.
        const DIFF_100NS: u64 = 116_444_736_000_000_000;
        if ticks < DIFF_100NS {
            0
        } else {
            ((ticks - DIFF_100NS) / 10_000) as i64
        }
    }

    fn enum_subkeys(parent: HKEY) -> Vec<(String, i64)> {
        let mut out = Vec::new();
        let mut idx = 0u32;
        let mut buf = [0u16; 256];
        loop {
            let mut len = buf.len() as u32;
            let mut ft = FILETIME::default();
            let res = unsafe {
                RegEnumKeyExW(
                    parent,
                    idx,
                    Some(windows::core::PWSTR(buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    Some(&mut ft),
                )
            };
            if res.is_err() {
                break;
            }
            let name = String::from_utf16_lossy(&buf[..len as usize]);
            out.push((name, ft_to_ms(ft)));
            idx += 1;
            if idx > 4096 {
                break;
            }
        }
        out
    }

    let mut sw: HKEY = HKEY::default();
    let sub: Vec<u16> = "Software\0".encode_utf16().collect();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), Some(0), KEY_READ, &mut sw) }.is_err() {
        return Vec::new();
    }
    let mut result = Vec::new();
    for (top_name, top_ms) in enum_subkeys(sw) {
        let top_full = format!(r"HKEY_CURRENT_USER\Software\{top_name}");
        result.push((top_full.clone(), top_ms));
        let mut child: HKEY = HKEY::default();
        let cname: Vec<u16> = top_name.encode_utf16().chain(std::iter::once(0)).collect();
        if unsafe { RegOpenKeyExW(sw, PCWSTR(cname.as_ptr()), Some(0), KEY_READ, &mut child) }.is_ok() {
            let mut ft_child = FILETIME::default();
            let _ = unsafe {
                RegQueryInfoKeyW(child, None, None, None, None, None, None, None, None, None, None, Some(&mut ft_child))
            };
            let child_ms = ft_to_ms(ft_child);
            if child_ms > top_ms {
                if let Some(last) = result.last_mut() {
                    last.1 = child_ms;
                }
            }
            for (sub_name, sub_ms) in enum_subkeys(child) {
                result.push((format!(r"{top_full}\{sub_name}"), sub_ms));
            }
            let _ = unsafe { RegCloseKey(child) };
        }
    }
    let _ = unsafe { RegCloseKey(sw) };
    result
}

#[cfg(not(windows))]
fn scan_hkcu_software_keys() -> Vec<(String, i64)> {
    Vec::new()
}

/// Al cerrar un juego: si esta activada la copia automatica y sus partidas cambiaron, hace una copia y poda las
/// automaticas antiguas. Si no habia ubicaciones conocidas (o solo cambiaron logs/dumps), busca carpetas y claves
/// del Registro modificadas durante `[start_ms, end_ms]` y guarda sugerencias en 1 clic. En un hilo aparte.
pub fn after_session(app: &AppHandle, game: &Game, start_ms: i64, end_ms: i64, watched_paths: Vec<PathBuf>) {
    let st = app.state::<AppState>();
    let (keep_auto, keep_antes, max_auto_mb) = {
        let cfg = st.config.lock().unwrap();
        (cfg.saves_keep_auto.max(1) as usize, cfg.saves_keep_antes.max(1) as usize, cfg.saves_max_auto_mb as u64)
    };
    let saves_auto = st.config.lock().unwrap().saves_auto;
    let (app, g) = (app.clone(), game.clone());
    let job = begin_save_job();
    std::thread::spawn(move || {
        let _job = job;
        with_game_save_lock(&g.id, || {
            let st = app.state::<AppState>();
            let m = manifest(&st);
            let det = detect(&st.db, m.as_deref(), &g);
            let locs = enabled_locs(&det.locs);
            let excl = st.db.with(|c| core::exclusions_load(c, &g.id)).unwrap_or_default();
            let env = sys_env();
            let gdir = exe_of(&g).and_then(|e| e.parent().map(Path::to_path_buf));
            let total_size: u64 = det.locs.iter().filter(|l| l.enabled && l.exists).map(|l| l.size).sum();
            let mut copied = false;
            if saves_auto && !locs.is_empty() {
                if max_auto_mb > 0 && total_size > max_auto_mb * 1024 * 1024 {
                    let _ = app.emit(
                        "saves-copied",
                        SavesCopied {
                            id: g.id.clone(),
                            name: g.name.clone(),
                            message: format!(
                                "Las partidas de {} superan el límite automático de {} MB: haz copia manual o añade exclusiones",
                                g.name, max_auto_mb
                            ),
                            error: true,
                        },
                    );
                } else {
                    let dir = archive::game_dir(&saves_root(&st), &g.id, &g.name);
                    let s = stamp();
                    let req = CopyReq { dir: &dir, game_id: &g.id, game_name: &g.name, locs: &locs, kind: CopyKind::Auto, now_ms: now_ms(), stamp: &s, skip_if_same: true };
                    let opts = archive::CopyOptions { exclusions: &excl, zstd: true, env: Some(&env), game_dir: gdir.as_deref() };
                    match archive::create_with_options(&req, &opts) {
                        Ok(None) => {}
                        Ok(Some(_)) => {
                            copied = true;
                            archive::prune(&dir, keep_auto);
                            archive::prune_antes(&dir, keep_antes);
                            let _ = app.emit("saves-copied", SavesCopied { id: g.id.clone(), name: g.name.clone(), message: format!("Partidas de {} copiadas", g.name), error: false });
                        }
                        Err(e) => {
                            let _ = app.emit("saves-copied", SavesCopied { id: g.id.clone(), name: g.name.clone(), message: format!("No se pudieron copiar las partidas de {}: {e:#}", g.name), error: true });
                        }
                    }
                }
            }
            // Detector automático por actividad de sesión (juegos de PC sin ubicaciones, sin cambios o solo cambios de logs/dumps).
            let meaningful_known = !locs.is_empty() && core::activity::has_meaningful_known_changes(&locs, start_ms, end_ms);
            if g.source == Source::Manual && (locs.is_empty() || !meaningful_known || (saves_auto && !copied)) && end_ms > start_ms {
                let known: Vec<String> = det.locs.iter().map(|l| l.path.clone()).collect();
                let ignored = st.db.with(|c| core::activity::ignored_for_game(c, &g.id)).unwrap_or_default();
                let env = sys_env();
                let now = now_ms();
                let mut found = if !watched_paths.is_empty() {
                    core::activity::score_watched_paths(&g.name, exe_of(&g).as_deref(), &env, &watched_paths, &known, &ignored, now)
                } else {
                    Vec::new()
                };
                if found.is_empty() {
                    found = core::activity::scan_session(&g.name, exe_of(&g).as_deref(), &env, start_ms, end_ms, &known, &ignored, now);
                }
                let reg_keys = scan_hkcu_software_keys();
                let reg_found = core::activity::score_registry_keys(&g.name, exe_of(&g).as_deref(), &env, &reg_keys, start_ms, end_ms, &known, &ignored, now);
                found.extend(reg_found);
                found.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| b.modified_ms.cmp(&a.modified_ms)));
                found.truncate(5);
                if !found.is_empty() {
                    if let Ok(saved) = st.db.with(|c| core::activity::suggestions_save(c, &g.id, &found)) {
                        if saved > 0 {
                            let _ = app.emit(
                                "saves-suggested",
                                SavesSuggested {
                                    id: g.id.clone(),
                                    name: g.name.clone(),
                                    count: saved,
                                    top_place: found[0].place.clone(),
                                },
                            );
                        }
                    }
                }
            }
        });
    });
}

/* ------------------------------------------------------------------ */
/* Sincronización de partidas entre PCs en 1 clic (Ola 3)               */
/* ------------------------------------------------------------------ */

pub(crate) fn local_now_ms() -> i64 {
    now_ms()
}

pub(crate) fn local_stamp() -> String {
    stamp()
}

pub(crate) fn has_manifest(state: &AppState) -> bool {
    manifest(state).is_some()
}

pub(crate) fn reload_manifest(state: &AppState) {
    *state.saves_manifest.lock().unwrap() = mf::load_index(&state.cache_dir).map(Arc::new);
}

pub(crate) fn local_detect(state: &AppState, g: &Game) -> core::Detection {
    let m = manifest(state);
    detect(&state.db, m.as_deref(), g)
}

pub(crate) fn local_enabled_locs(state: &AppState, g: &Game) -> Vec<(String, LocKind)> {
    enabled_locs(&local_detect(state, g).locs)
}

pub(crate) fn local_here_locs(state: &AppState, g: &Game) -> Vec<(String, LocKind)> {
    let m = manifest(state);
    here_locs(&state.db, m.as_deref(), g)
}

fn resolve_game_for_sync(state: &AppState, id: &str) -> Result<Game, String> {
    game_of(state, id).or_else(|_| crate::installs::resolve_game(state, id).ok_or_else(|| "Ese juego no está en el PC principal".to_string()))
}

/// Resumen en lote de la ultima copia archivada de cada juego (sin recomprimir en vivo).
pub fn host_saves_summary(
    state: &AppState,
    ids: Option<&[String]>,
) -> Result<std::collections::BTreeMap<String, visor_core::remote::SaveSummaryItem>, String> {
    let all_games = state.games.lock().unwrap().clone();
    let root = saves_root(state);
    let mut out = std::collections::BTreeMap::new();
    let targets: Vec<Game> = match ids {
        Some(list) => list
            .iter()
            .filter_map(|id| all_games.iter().find(|g| g.id == *id).cloned().or_else(|| crate::installs::resolve_game(state, id)))
            .collect(),
        None => all_games,
    };
    for g in targets {
        let dir = archive::game_dir(&root, &g.id, &g.name);
        let copies = archive::list(&dir);
        let latest = archive::latest_active_in(&copies);
        let item = match latest {
            Some(c) => {
                let p = PathBuf::from(&c.file);
                let man = archive::read_manifest(&p).ok();
                visor_core::remote::SaveSummaryItem {
                    exists: true,
                    created_ms: c.created_ms.max(c.applied_ms),
                    files: c.files,
                    bytes: man.as_ref().map(|m| m.bytes).unwrap_or(c.size),
                    fingerprint: man.as_ref().map(|m| m.fingerprint.clone()).unwrap_or_default(),
                    content_fingerprint: man.and_then(|m| m.content_fingerprint).unwrap_or_default(),
                }
            }
            None => visor_core::remote::SaveSummaryItem::default(),
        };
        out.insert(g.id, item);
    }
    Ok(out)
}

/// Prepara y devuelve la copia `.zip` activa actual de un juego en el host (si el disco tiene cambios nuevos,
/// crea una copia al vuelo; si el disco coincide por SHA-256 con una copia existente, reutiliza esa sin duplicar).
pub fn host_latest_zip(state: &AppState, id: &str) -> Result<Option<visor_core::remote::SaveLatest>, String> {
    let g = resolve_game_for_sync(state, id)?;
    with_game_save_lock(&g.id, || {
        if state.active.lock().unwrap().as_ref().is_some_and(|a| a.id == g.id) {
            return Err("Cierra el juego en el PC principal antes de traer sus partidas".into());
        }
        let dir = archive::game_dir(&saves_root(state), &g.id, &g.name);
        let locs = local_enabled_locs(state, &g);
        let excl = state.db.with(|c| core::exclusions_load(c, &g.id)).unwrap_or_default();
        let cur_cfp = if !locs.is_empty() {
            archive::current_content_fingerprint_with_exclusions(&locs, &state.cache_dir, &excl).ok().flatten()
        } else {
            None
        };
        if let Some(ref cfp) = cur_cfp {
            if let Some(matched) = archive::find_copy_by_content_fp(&dir, cfp) {
                return Ok(Some(visor_core::remote::SaveLatest {
                    zip: PathBuf::from(matched.file),
                    created_ms: matched.created_ms.max(matched.applied_ms),
                    files: matched.files,
                }));
            }
        }
        if !locs.is_empty() {
            let s = stamp();
            let env = sys_env();
            let gdir = game_dir_of(&g);
            let req = CopyReq {
                dir: &dir,
                game_id: &g.id,
                game_name: &g.name,
                locs: &locs,
                kind: CopyKind::Auto,
                now_ms: now_ms(),
                stamp: &s,
                skip_if_same: true,
            };
            let opts = archive::CopyOptions {
                exclusions: &excl,
                zstd: true,
                env: Some(&env),
                game_dir: gdir.as_deref(),
            };
            match archive::create_with_options(&req, &opts) {
                Ok(Some(created)) => {
                    archive::prune(&dir, archive::KEEP_AUTO);
                    return Ok(Some(visor_core::remote::SaveLatest {
                        zip: PathBuf::from(created.file),
                        created_ms: created.created_ms,
                        files: created.files,
                    }));
                }
                Ok(None) => {}
                Err(e) => return Err(format!("No se pudo preparar la partida en el PC principal: {e:#}")),
            }
        }
        let Some(c) = archive::active_copy(&dir, cur_cfp.as_deref()) else {
            return Ok(None);
        };
        Ok(Some(visor_core::remote::SaveLatest {
            zip: PathBuf::from(c.file),
            created_ms: c.created_ms.max(c.applied_ms),
            files: c.files,
        }))
    })
}

/// Mueve un archivo temporal a `dest`, usando copia + borrado si estan en discos distintos.
fn move_file_into(src: &Path, dest: &Path) -> Result<(), std::io::Error> {
    match std::fs::rename(src, dest) {
        Ok(()) => Ok(()),
        Err(_) => {
            std::fs::copy(src, dest)?;
            let _ = std::fs::remove_file(src);
            Ok(())
        }
    }
}

/// Recibe un `.zip` de partidas enviado por un PC cliente desde disco (streaming), lo guarda como copia y opcionalmente lo restaura en el host.
pub fn host_receive_zip_file(app: &AppHandle, device_name: &str, id: &str, tmp: &Path, restore: bool, force: bool) -> Result<serde_json::Value, String> {
    let st = app.state::<AppState>();
    let g = resolve_game_for_sync(&st, id)?;
    with_game_save_lock(&g.id, || {
        let dir = archive::game_dir(&saves_root(&st), &g.id, &g.name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo preparar la carpeta de partidas: {e}"))?;

        let env = sys_env();
        let gdir = game_dir_of(&g);
        let here = local_here_locs(&st, &g);
        let plan = archive::plan_import_with_env(tmp, &here, Some(&env), gdir.as_deref())
            .map_err(|e| format!("La copia recibida no es válida: {e:#}"))?;
        let can_map = plan.locs.iter().any(|l| l.mapped);

        // Si hay conflicto y no viene con `force`, no se archiva todavia para no duplicar copias ni envenenar `host_latest_zip`.
        if restore && !force && plan.local_newer && can_map {
            return Ok(serde_json::json!({
                "saved": false,
                "restored": false,
                "hostNewer": true,
                "newestHostMs": plan.newest_local_ms,
                "newestClientMs": plan.newest_copy_ms,
                "files": plan.files,
            }));
        }

        let running = restore && st.active.lock().unwrap().as_ref().is_some_and(|a| a.id == g.id);

        // Deduplica contra todo el historial por `content_fingerprint` (inmune a mtime/DOS).
        let cfp = archive::content_fingerprint_of(tmp);
        let legacy_fp = archive::fingerprint_of(tmp);
        let existing = cfp
            .as_deref()
            .and_then(|f| archive::find_copy_by_content_fp(&dir, f))
            .or_else(|| {
                legacy_fp.as_deref().and_then(|f| {
                    archive::list(&dir).into_iter().find(|c| {
                        c.kind != CopyKind::Antes && archive::fingerprint_of(Path::new(&c.file)).as_deref() == Some(f)
                    })
                })
            });
        let src_device = if device_name.trim().is_empty() { "Otro PC".to_string() } else { device_name.trim().to_string() };
        let dest = match existing {
            Some(c) => PathBuf::from(c.file),
            None => {
                let s = stamp();
                let mut name = format!("{s}-manual.zip");
                let mut n = 2;
                while dir.join(&name).exists() {
                    name = format!("{s}-manual-{n}.zip");
                    n += 1;
                }
                let d = dir.join(&name);
                move_file_into(tmp, &d).map_err(|e| format!("No se pudo archivar la copia recibida: {e}"))?;
                let _ = archive::set_source(&dir, &d, &src_device);
                d
            }
        };

        if !restore {
            return Ok(serde_json::json!({
                "saved": true,
                "restored": false,
                "hostNewer": false,
                "file": dest.to_string_lossy(),
                "files": plan.files,
            }));
        }

        if running {
            return Ok(serde_json::json!({
                "saved": true,
                "restored": false,
                "hostNewer": false,
                "gameRunning": true,
                "file": dest.to_string_lossy(),
                "files": plan.files,
                "message": "Copia guardada en el PC principal, pero el juego está abierto allí: ciérralo para restaurarla",
            }));
        }

        if !can_map {
            return Ok(serde_json::json!({
                "saved": true,
                "restored": false,
                "hostNewer": false,
                "file": dest.to_string_lossy(),
                "files": plan.files,
                "message": "Copia guardada en el PC principal (no se encontró una ubicación local para restaurar automáticamente)",
            }));
        }

        // Si el disco del host ya tiene exactamente el mismo contenido SHA-256, no reescribimos ni creamos `Antes`.
        let host_locs = local_enabled_locs(&st, &g);
        let excl = st.db.with(|c| core::exclusions_load(c, &g.id)).unwrap_or_default();
        let disk_cfp = if !host_locs.is_empty() {
            archive::current_content_fingerprint_with_exclusions(&host_locs, &st.cache_dir, &excl).ok().flatten()
        } else {
            None
        };
        let applied_at = now_ms();
        if cfp.is_some() && disk_cfp == cfp {
            let _ = archive::mark_applied(&dir, &dest, applied_at);
            return Ok(serde_json::json!({
                "saved": true,
                "restored": true,
                "hostNewer": false,
                "files": plan.files,
                "registry": 0,
                "file": dest.to_string_lossy(),
                "message": "La partida en el PC principal ya era idéntica",
            }));
        }

        let rep = archive::restore_import_with_env(&dest, &dir, &here, applied_at, &stamp(), true, Some(&env), gdir.as_deref())
            .map_err(|e| format!("{e:#}"))?;
        let _ = archive::mark_applied(&dir, &dest, applied_at.saturating_add(1));
        let _ = app.emit(
            "saves-copied",
            SavesCopied {
                id: g.id.clone(),
                name: g.name.clone(),
                message: format!("Partida de {} recibida desde {}", g.name, src_device),
                error: false,
            },
        );
        Ok(serde_json::json!({
            "saved": true,
            "restored": true,
            "hostNewer": false,
            "files": rep.files,
            "registry": rep.registry,
            "file": dest.to_string_lossy(),
        }))
    })
}

/// Recibe un `.zip` de partidas en memoria (respaldo para rutas no-streaming).
pub fn host_receive_zip(app: &AppHandle, device_name: &str, id: &str, bytes: &[u8], restore: bool, force: bool) -> Result<serde_json::Value, String> {
    let st = app.state::<AppState>();
    let tmp = st.cache_dir.join(format!("tmp-upload-{}-{}.zip", std::process::id(), now_ms()));
    if let Some(p) = tmp.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    std::fs::write(&tmp, bytes).map_err(|e| format!("No se pudo guardar la copia recibida: {e}"))?;
    let res = host_receive_zip_file(app, device_name, id, &tmp, restore, force);
    let _ = std::fs::remove_file(&tmp);
    res
}
