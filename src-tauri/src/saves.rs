//! Comandos de partidas guardadas: deteccion (Ludusavi + motores + manuales), copias y restauracion, descarga de
//! la base de Ludusavi y copia automatica al cerrar un juego. La logica esta en `visor_core::saves`.
use crate::state::AppState;
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use visor_core::games::{Game, Launch, Source};
use visor_core::saves::archive::{self, CopyKind, CopyReq, RestoreReport, SaveCopy};
use visor_core::saves::manifest::{self as mf, IndexMeta};
use visor_core::saves::{self as core, LocKind, Manifest, SaveEnv, SaveLoc};

/// Carpetas del usuario: las de entorno, con Documentos real (puede estar en OneDrive) y la carpeta de Steam.
pub(crate) fn sys_env() -> SaveEnv {
    let mut env = SaveEnv::from_env();
    #[cfg(windows)]
    {
        if let Some(d) = known_documents() {
            env.documents = d;
        }
        env.steam = steam_path();
    }
    env
}

#[cfg(windows)]
fn known_documents() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KNOWN_FOLDER_FLAG};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KNOWN_FOLDER_FLAG(0), None).ok()?;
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
pub struct SavesInfo {
    pub game_id: String,
    pub name: String,
    pub matched: Option<String>,
    pub engine: Option<String>,
    pub locs: Vec<SaveLoc>,
    pub suggestions: Vec<core::activity::SaveSuggestion>,
    pub has_last_session: bool,
    pub copies: Vec<SaveCopy>,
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
        .filter(|s| Path::new(&s.path).exists() && !locs.iter().any(|l| core::path_key(&l.path) == core::path_key(&s.path)))
        .collect()
}

#[tauri::command]
pub async fn saves_info(state: State<'_, AppState>, id: String) -> Result<SavesInfo, String> {
    let g = game_of(&state, &id)?;
    let (db, m) = (state.db.clone(), manifest(&state));
    let dir = archive::game_dir(&saves_root(&state), &g.id, &g.name);
    tauri::async_runtime::spawn_blocking(move || {
        let det = detect(&db, m.as_deref(), &g);
        let suggestions = active_suggestions(&db, &g.id, &det.locs);
        let has_last_session = db.with(|c| core::activity::last_session_window(c, &g.id)).ok().flatten().is_some();
        SavesInfo {
            game_id: g.id.clone(),
            name: g.name.clone(),
            matched: det.matched,
            engine: det.engine,
            locs: det.locs,
            suggestions,
            has_last_session,
            copies: archive::list(&dir),
            dir: dir.to_string_lossy().into_owned(),
            manifest_games: m.map(|m| m.len()).unwrap_or(0),
            has_exe: exe_of(&g).is_some(),
            keep: archive::KEEP_AUTO,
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
    if !Path::new(&path).exists() {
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
        let locs = enabled_locs(&detect(&db, m.as_deref(), &g).locs);
        if locs.is_empty() {
            return Err("No hay ninguna ubicación de partidas activa con archivos".to_string());
        }
        let st = stamp();
        let req = CopyReq { dir: &dir, game_id: &g.id, game_name: &g.name, locs: &locs, kind: CopyKind::Manual, now_ms: now_ms(), stamp: &st, skip_if_same: false };
        archive::create(&req).map_err(|e| format!("{e:#}"))?.ok_or_else(|| "Las ubicaciones están vacías: no hay nada que copiar".to_string())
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
pub async fn saves_restore(state: State<'_, AppState>, id: String, file: String) -> Result<RestoreReport, String> {
    if state.active.lock().unwrap().as_ref().map(|a| a.id == id).unwrap_or(false) {
        return Err("Cierra el juego antes de restaurar sus partidas".into());
    }
    let (dir, zip) = copy_of(&state, &id, &file)?;
    tauri::async_runtime::spawn_blocking(move || archive::restore(&zip, &dir, now_ms(), &stamp()).map_err(|e| format!("{e:#}")))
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
        let here = here_locs(&db, m.as_deref(), &g);
        archive::restore_import(&zip, &dir, &here, now_ms(), &stamp()).map_err(|e| format!("{e:#}"))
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
    tauri::async_runtime::spawn_blocking(move || archive::restore_one(&zip, &dir, now_ms(), &stamp(), &entry).map_err(|e| format!("{e:#}")))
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
    archive::delete_copy(&dir, &zip).map_err(|e| format!("{e:#}"))
}

/// Copia el .zip de la copia a `dest` (elegido con el dialogo de guardar de la interfaz).
#[tauri::command]
pub async fn saves_export_copy(state: State<'_, AppState>, id: String, file: String, dest: String) -> Result<(), String> {
    let (_, zip) = copy_of(&state, &id, &file)?;
    tauri::async_runtime::spawn_blocking(move || std::fs::copy(&zip, &dest).map(|_| ()).map_err(|e| format!("No se pudo exportar la copia: {e}")))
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
        let r = archive::compare(&zip).map_err(|e| format!("{e:#}"))?;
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

/// Al cerrar un juego: si esta activada la copia automatica y sus partidas cambiaron, hace una copia y poda las
/// automaticas antiguas. Si no habia ubicaciones conocidas (o ninguna cambio durante la partida), busca carpetas
/// modificadas durante `[start_ms, end_ms]` y guarda sugerencias en 1 clic. En un hilo aparte.
pub fn after_session(app: &AppHandle, game: &Game, start_ms: i64, end_ms: i64) {
    let st = app.state::<AppState>();
    let saves_auto = st.config.lock().unwrap().saves_auto;
    let (app, g) = (app.clone(), game.clone());
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let m = manifest(&st);
        let det = detect(&st.db, m.as_deref(), &g);
        let locs = enabled_locs(&det.locs);
        let mut copied = false;
        if saves_auto && !locs.is_empty() {
            let dir = archive::game_dir(&saves_root(&st), &g.id, &g.name);
            let s = stamp();
            let req = CopyReq { dir: &dir, game_id: &g.id, game_name: &g.name, locs: &locs, kind: CopyKind::Auto, now_ms: now_ms(), stamp: &s, skip_if_same: true };
            match archive::create(&req) {
                Ok(None) => {}
                Ok(Some(_)) => {
                    copied = true;
                    archive::prune(&dir, archive::KEEP_AUTO);
                    let _ = app.emit("saves-copied", SavesCopied { id: g.id.clone(), name: g.name.clone(), message: format!("Partidas de {} copiadas", g.name), error: false });
                }
                Err(e) => {
                    let _ = app.emit("saves-copied", SavesCopied { id: g.id.clone(), name: g.name.clone(), message: format!("No se pudieron copiar las partidas de {}: {e:#}", g.name), error: true });
                }
            }
        }
        // Detector automático por actividad de sesión (juegos de PC sin ubicaciones o sin cambios en las conocidas).
        if g.source == Source::Manual && (locs.is_empty() || (saves_auto && !copied)) && end_ms > start_ms {
            let known: Vec<String> = det.locs.iter().map(|l| l.path.clone()).collect();
            let ignored = st.db.with(|c| core::activity::ignored_for_game(c, &g.id)).unwrap_or_default();
            let found = core::activity::scan_session(&g.name, exe_of(&g).as_deref(), &sys_env(), start_ms, end_ms, &known, &ignored, now_ms());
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

/// Prepara y devuelve la copia `.zip` más reciente de un juego en el host (si hay cambios locales, crea una copia al vuelo).
pub fn host_latest_zip(state: &AppState, id: &str) -> Result<Option<visor_core::remote::SaveLatest>, String> {
    let g = resolve_game_for_sync(state, id)?;
    if state.active.lock().unwrap().as_ref().is_some_and(|a| a.id == g.id) {
        return Err("Cierra el juego en el PC principal antes de traer sus partidas".into());
    }
    let dir = archive::game_dir(&saves_root(state), &g.id, &g.name);
    let locs = local_enabled_locs(state, &g);
    if !locs.is_empty() {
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
        match archive::create(&req) {
            Ok(Some(_)) => {
                archive::prune(&dir, archive::KEEP_AUTO);
            }
            Ok(None) => {}
            Err(e) => return Err(format!("No se pudo preparar la partida en el PC principal: {e:#}")),
        }
    }
    let Some(c) = archive::list(&dir).into_iter().next() else {
        return Ok(None);
    };
    Ok(Some(visor_core::remote::SaveLatest { zip: PathBuf::from(c.file), created_ms: c.created_ms, files: c.files }))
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
    let dir = archive::game_dir(&saves_root(&st), &g.id, &g.name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo preparar la carpeta de partidas: {e}"))?;

    let here = local_here_locs(&st, &g);
    let plan = archive::plan_import(tmp, &here).map_err(|e| format!("La copia recibida no es válida: {e:#}"))?;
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

    // Deduplica por huella para no guardar el mismo .zip dos veces.
    let fp = archive::fingerprint_of(tmp);
    let existing = fp.as_deref().and_then(|f| {
        archive::list(&dir).into_iter().find(|c| archive::fingerprint_of(Path::new(&c.file)).as_deref() == Some(f))
    });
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
            let note = if device_name.trim().is_empty() { "Desde otro PC".to_string() } else { format!("Desde {}", device_name.trim()) };
            let _ = archive::set_meta(&dir, &d, Some(&note), None);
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

    let rep = archive::restore_import(&dest, &dir, &here, now_ms(), &stamp()).map_err(|e| format!("{e:#}"))?;
    let _ = app.emit(
        "saves-copied",
        SavesCopied {
            id: g.id.clone(),
            name: g.name.clone(),
            message: format!("Partida de {} recibida desde {}", g.name, if device_name.trim().is_empty() { "otro PC" } else { device_name.trim() }),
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
