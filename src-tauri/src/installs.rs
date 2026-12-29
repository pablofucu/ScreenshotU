//! Host multi-PC: juegos instalados en los PCs cliente y partidas que esos clientes juegan en local.
//!
//! El cliente nunca crea categorias ni ids: busca el titulo del host en una categoria que ya existe
//! (`match_title`) y lo apunta como instalado (`register_install`); si no existe, el host lo crea como juego
//! «solo capturas» en esa misma categoria, sin crear carpetas.
use serde::Deserialize;
use std::path::Path;
use visor_core::db::data as dbd;
use visor_core::games::{self, Launch, ManualGame};
use visor_core::installs::{self, Candidate, Install, MatchItem, MatchQuery, RemoteSession};
use visor_core::jp::phrases::Phrase;
use visor_core::readsync::{self, RemoteRead};
use visor_core::remote::Caller;
use visor_core::scan::{InstalledOn, Library};

use crate::state::AppState;

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn pc_caller(caller: &Caller) -> Result<&str, String> {
    if caller.device_id.is_empty() || caller.kind != "pc" {
        return Err("Solo un PC emparejado puede apuntar juegos instalados".into());
    }
    Ok(&caller.device_id)
}

/// Ultima biblioteca guardada (la que ve la interfaz al abrir); si no hay, se escanea.
fn library(state: &AppState) -> (Library, Vec<games::Game>) {
    #[derive(Deserialize)]
    struct Snap {
        root: String,
        lib: Library,
    }
    let root = state.config.lock().unwrap().root.clone();
    let snap = std::fs::read(state.cache_dir.join("library-snapshot.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Snap>(&b).ok())
        .filter(|s| Some(&s.root) == root.as_ref());
    match snap {
        Some(s) => {
            let manual = crate::state::log_db("juegos", state.db.with(dbd::manual_load));
            (s.lib, games::all_games(&manual))
        }
        None => {
            let (lib, found, _) = crate::scan_full(state);
            (lib, found)
        }
    }
}

fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Titulos de la categoria `platform` con lo que sirve para reconocerlos.
fn items(state: &AppState, platform: &str) -> Vec<MatchItem> {
    let (lib, found) = library(state);
    let Some(p) = lib.platforms.iter().find(|p| p.id == platform) else { return Vec::new() };
    p.titles
        .iter()
        .map(|t| {
            let g = t.game_id.as_ref().and_then(|id| found.iter().find(|g| &g.id == id));
            let exe_name = match g.map(|g| &g.launch) {
                Some(Launch::Exe { exe, .. }) => file_name(exe),
                Some(Launch::Emulator { rom, .. }) => file_name(rom),
                _ => String::new(),
            };
            let steam_app_id = t.game_id.as_deref().and_then(|id| id.strip_prefix("steam:")).map(str::to_string);
            MatchItem { id: t.id.clone(), name: t.name.clone(), folder: t.folder.clone(), exe_name, steam_app_id }
        })
        .collect()
}

fn check_platform(state: &AppState, platform: &str) -> Result<(), String> {
    if state.config.lock().unwrap().platforms.iter().any(|p| p.id == platform) {
        Ok(())
    } else {
        Err("Esa categoria no existe en el PC principal".into())
    }
}

/// Candidatos del host (solo de esa categoria) para un juego que el cliente quiere añadir.
pub fn match_title(state: &AppState, platform: &str, q: &MatchQuery) -> Result<Vec<Candidate>, String> {
    check_platform(state, platform)?;
    Ok(installs::match_title(&items(state, platform), q))
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RegisterArgs {
    /// Titulo del host elegido; `None` = crear uno nuevo en `platform`.
    pub game_id: Option<String>,
    pub platform: String,
    pub name: String,
    pub exe_name: String,
    pub folder_name: String,
    pub size_bytes: i64,
}

/// Apunta que el PC que llama tiene instalado el juego. Devuelve el id del titulo en el host.
pub fn register_install(state: &AppState, caller: &Caller, a: RegisterArgs) -> Result<String, String> {
    let device = pc_caller(caller)?;
    let id = match a.game_id.filter(|g| !g.trim().is_empty()) {
        Some(id) => id,
        None => {
            check_platform(state, &a.platform)?;
            let name = a.name.trim().to_string();
            if name.is_empty() {
                return Err("Falta el nombre".into());
            }
            let entry = ManualGame {
                id: games::new_manual_id(),
                name,
                kind: "captures".into(),
                platform: a.platform.clone(),
                ..Default::default()
            };
            state.db.with(|c| dbd::manual_add(c, &entry)).map_err(|e| e.to_string())?;
            entry.id
        }
    };
    let row = Install {
        game_id: id.clone(),
        device_id: device.to_string(),
        exe_name: a.exe_name,
        folder_name: a.folder_name,
        size_bytes: a.size_bytes.max(0),
        ..Default::default()
    };
    state.db.with(|c| installs::upsert(c, &row, now_ms())).map_err(|e| e.to_string())?;
    Ok(id)
}

pub fn unregister_install(state: &AppState, caller: &Caller, game_id: &str) -> Result<bool, String> {
    let device = pc_caller(caller)?;
    state.db.with(|c| installs::remove(c, game_id, device)).map_err(|e| e.to_string())
}

/// Guarda las partidas locales que sube un cliente. Devuelve los `uid` guardados (el cliente los marca enviados).
/// Solo se aceptan juegos que ese PC tiene apuntados como instalados.
pub fn sessions_upload(state: &AppState, caller: &Caller, sessions: Vec<RemoteSession>) -> Result<Vec<String>, String> {
    let device = pc_caller(caller)?;
    let mut ok = Vec::new();
    for s in sessions.iter().take(500) {
        let saved = state
            .db
            .with(|c| anyhow::Ok(installs::has(c, &s.game_id, device)? && installs::put_remote_session(c, device, s)?))
            .map_err(|e| e.to_string())?;
        if saved {
            ok.push(s.uid.clone());
        }
    }
    if !ok.is_empty() {
        // Las partidas de los clientes cuentan en el tiempo de juego del host: se recarga lo que hay en memoria.
        if let Ok(stats) = state.db.with(dbd::stats_load) {
            *state.stats.lock().unwrap() = stats;
        }
    }
    Ok(ok)
}

/// Guarda las sesiones de lectura que sube un cliente (texthook de un juego instalado alli). Devuelve los `uid` guardados.
pub fn reads_upload(state: &AppState, caller: &Caller, reads: Vec<RemoteRead>) -> Result<Vec<String>, String> {
    let device = pc_caller(caller)?;
    let now = now_ms();
    let offset = visor_core::jp::readstats::local_offset_min(now);
    let mut ok = Vec::new();
    for r in reads.iter().take(500) {
        let saved = state
            .db
            .with(|c| anyhow::Ok(installs::has(c, &r.game_id, device)? && readsync::put_remote_read(c, device, r, offset)?))
            .map_err(|e| e.to_string())?;
        if saved {
            ok.push(r.uid.clone());
        }
    }
    Ok(ok)
}

#[derive(Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhrasesUploaded {
    /// `[gameId, id]` de las frases guardadas.
    pub saved: Vec<(String, String)>,
    /// Archivos de media de esas frases que el host aun no tiene (el cliente los sube con `phrase_media_upload`).
    pub missing: Vec<String>,
}

fn phrase_media_dir(state: &AppState) -> std::path::PathBuf {
    state.paths.glossary.join("media")
}

/// Guarda las frases del glosario que sube un cliente (se juntan con las que ya tenga el host).
pub fn phrases_upload(state: &AppState, caller: &Caller, phrases: Vec<Phrase>) -> Result<PhrasesUploaded, String> {
    let device = pc_caller(caller)?;
    let now = now_ms();
    let offset = visor_core::jp::readstats::local_offset_min(now);
    let dir = phrase_media_dir(state);
    let mut out = PhrasesUploaded::default();
    for p in phrases.into_iter().take(200) {
        let key = (p.game_id.clone(), p.id.clone());
        let media = readsync::media_of(&p);
        let saved = state
            .db
            .with(|c| anyhow::Ok(installs::has(c, &p.game_id, device)? && { readsync::put_remote_phrase(c, p, offset)?; true }))
            .map_err(|e| e.to_string())?;
        if saved {
            out.saved.push(key);
            for m in media {
                if readsync::media_path(&dir, &m).is_some_and(|f| !f.exists()) && !out.missing.contains(&m) {
                    out.missing.push(m);
                }
            }
        }
    }
    Ok(out)
}

/// Guarda un archivo de media de una frase (`name` = nombre de archivo, `data` en base64). No pisa uno que ya exista.
pub fn phrase_media_upload(state: &AppState, caller: &Caller, name: &str, data: &str) -> Result<bool, String> {
    pc_caller(caller)?;
    let dir = phrase_media_dir(state);
    let f = readsync::media_path(&dir, name).ok_or("Nombre de archivo no válido")?;
    if f.exists() {
        return Ok(false);
    }
    let bytes = readsync::decode_media(data).map_err(|e| format!("media no válida: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tmp = f.with_extension("visor-part");
    std::fs::write(&tmp, &bytes).and_then(|_| std::fs::rename(&tmp, &f)).map_err(|e| e.to_string())?;
    Ok(true)
}

#[derive(Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CardsUploaded {
    /// `id` de las tarjetas guardadas en el host.
    pub saved: Vec<String>,
    /// Archivos de media (`shot`, `audio`) que faltan en el host (se suben con `phrase_media_upload`).
    pub missing: Vec<String>,
}

/// Guarda en el host las tarjetas `anki_cards` subidas por un PC cliente para volcarlas a AnkiWeb desde aquí.
pub fn anki_cards_upload(
    app: &tauri::AppHandle,
    state: &AppState,
    caller: &Caller,
    cards: Vec<visor_core::jp::cards::QueuedCard>,
) -> Result<CardsUploaded, String> {
    let device = pc_caller(caller)?;
    let now = now_ms();
    let dir = phrase_media_dir(state);
    let mut out = CardsUploaded::default();
    for card in cards.into_iter().take(200) {
        let media = visor_core::jp::cards::card_media_of(&card);
        let saved_id = state
            .db
            .with(|c| visor_core::jp::cards::card_put_from_client(c, device, &card, now))
            .map_err(|e| e.to_string())?;
        if let Some(id) = saved_id {
            out.saved.push(id);
            for m in media {
                if readsync::media_path(&dir, &m).is_some_and(|f| !f.exists()) && !out.missing.contains(&m) {
                    out.missing.push(m);
                }
            }
        }
    }
    if !out.saved.is_empty() {
        crate::anki::broadcast_state(app);
    }
    Ok(out)
}

/// Dispara el volcado de la cola del host hacia AnkiConnect + AnkiWeb tras recibir tarjetas de un PC cliente.
pub fn anki_cards_flush(app: &tauri::AppHandle, caller: &Caller, allow_launch: bool) -> Result<crate::anki::SyncReport, String> {
    pc_caller(caller)?;
    crate::anki::flush_from_client(app, allow_launch)
}

/// Rellena `installed_on` de los titulos con los PCs cliente que los tienen instalados.
pub fn fill_installed(state: &AppState, lib: &mut Library) {
    let Ok((by, names)) = state.db.with(|c| anyhow::Ok((installs::by_game(c)?, visor_core::devices::names(c)?))) else { return };
    if by.is_empty() {
        return;
    }
    for t in lib.platforms.iter_mut().flat_map(|p| p.titles.iter_mut()) {
        if let Some(devs) = by.get(&t.id) {
            t.installed_on = devs
                .iter()
                .map(|d| InstalledOn { device_id: d.clone(), name: names.get(d).cloned().unwrap_or_default() })
                .collect();
        }
    }
}

/// Juego del host que un PC cliente quiere copiar entero (fase 3b): su carpeta y su ejecutable relativo.
/// `id` es el del titulo (el que ve el cliente) o el del juego. Solo juegos con ejecutable propio.
/// Se cachea 30 s en memoria para no releer ni parsear `library-snapshot.json` en cada archivo descargado.
pub fn install_source(state: &AppState, caller: &Caller, id: &str) -> Result<visor_core::gamecopy::InstallSource, String> {
    pc_caller(caller)?;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, (std::time::Instant, visor_core::gamecopy::InstallSource)>>> =
        std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    {
        let g = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, src)) = g.get(id) {
            if at.elapsed() < std::time::Duration::from_secs(30) {
                return Ok(src.clone());
            }
        }
    }
    let res = install_source_uncached(state, id)?;
    {
        let mut g = cache.lock().unwrap_or_else(|e| e.into_inner());
        if g.len() > 32 {
            g.retain(|_, (at, _)| at.elapsed() < std::time::Duration::from_secs(30));
        }
        g.insert(id.to_string(), (std::time::Instant::now(), res.clone()));
    }
    Ok(res)
}

fn install_source_uncached(state: &AppState, id: &str) -> Result<visor_core::gamecopy::InstallSource, String> {
    // Camino rapido en memoria si `state.games` ya tiene ese id exacto; si es un id de titulo distinto, cae a `library()`.
    let in_mem = state.games.lock().unwrap().iter().find(|g| g.id == id).cloned();
    let (title_name, g) = match in_mem {
        Some(g) => (None, g),
        None => {
            let (lib, found) = library(state);
            let title = lib.platforms.iter().flat_map(|p| p.titles.iter()).find(|t| t.id == id);
            let gid = title.and_then(|t| t.game_id.clone()).unwrap_or_else(|| id.to_string());
            let g = found.iter().find(|g| g.id == gid).cloned().ok_or("Ese juego no está en el PC principal")?;
            (title.map(|t| t.name.clone()), g)
        }
    };
    let (exe, args, workdir) = match &g.launch {
        Launch::Exe { exe, args, workdir } => (exe.clone(), args.clone(), workdir.clone()),
        Launch::Emulator { .. } => return Err("Los juegos de emulador no se copian: copia la ROM y añádela a mano".into()),
        _ => return Err("Este juego no tiene un ejecutable que copiar (p. ej. es de Steam)".into()),
    };
    let exe_p = Path::new(&exe);
    let norm_path = |p: &Path| {
        let mut s = p.to_string_lossy().replace('\\', "/").to_lowercase();
        while s.len() > 1 && s.ends_with('/') {
            s.pop();
        }
        s
    };
    let exe_norm = norm_path(exe_p);
    let inside_ci = |dir: &Path| {
        let dn = norm_path(dir);
        !dn.is_empty() && (exe_norm == dn || exe_norm.starts_with(&format!("{dn}/")))
    };
    // La carpeta del juego: la de instalacion o la de trabajo si contienen el ejecutable; si no, la del ejecutable.
    let dir = [g.install_dir.clone().unwrap_or_default(), workdir.clone()]
        .into_iter()
        .filter(|d| !d.is_empty())
        .map(std::path::PathBuf::from)
        .find(|d| inside_ci(d))
        .or_else(|| exe_p.parent().map(Path::to_path_buf))
        .ok_or("No se sabe en qué carpeta está el juego")?;
    // Nunca una unidad entera (`D:\`) ni una carpeta de primer nivel compartida por muchos juegos.
    if dir.components().count() < 3 {
        return Err(format!("La carpeta del juego es demasiado general para copiarla: {}", dir.display()));
    }
    let rel_from = |target: &Path| -> Option<String> {
        let dn = norm_path(target);
        let base = norm_path(&dir);
        if dn == base {
            return Some(String::new());
        }
        if !dn.starts_with(&format!("{base}/")) {
            return None;
        }
        let skip = dir.components().count();
        let rel: std::path::PathBuf = target.components().skip(skip).collect();
        Some(rel.to_string_lossy().replace('\\', "/"))
    };
    let rel_exe = rel_from(exe_p).filter(|s| !s.is_empty()).ok_or("El ejecutable no está dentro de la carpeta del juego")?;
    let rel_workdir = if workdir.trim().is_empty() {
        String::new()
    } else {
        rel_from(Path::new(workdir.trim())).unwrap_or_default()
    };
    Ok(visor_core::gamecopy::InstallSource {
        dir,
        exe: rel_exe,
        args,
        workdir: rel_workdir,
        name: title_name.unwrap_or_else(|| g.name.clone()),
        platform: g.platform.clone(),
    })
}

/// Busca un juego del host por id de juego o id de titulo (sin crear nada).
pub fn resolve_game(state: &AppState, id: &str) -> Option<games::Game> {
    if let Some(g) = state.games.lock().unwrap().iter().find(|g| g.id == id).cloned() {
        return Some(g);
    }
    let (lib, found) = library(state);
    let hit = lib
        .platforms
        .iter()
        .find_map(|p| p.titles.iter().find(|t| t.id == id || t.game_id.as_deref() == Some(id)).map(|t| (p, t)));
    if let Some((p, t)) = hit {
        if let Some(gid) = t.game_id.as_deref() {
            if let Some(g) = found.into_iter().find(|g| g.id == gid) {
                return Some(g);
            }
        } else {
            // Titulo de solo carpeta (sin entrada en `manual_games`): permite guardar/recibir copias manuales sin cambiar su id.
            return Some(games::Game {
                id: t.id.clone(),
                name: t.name.clone(),
                source: games::Source::Manual,
                platform: p.id.clone(),
                folder: t.folder.clone(),
                launch: Launch::None,
                install_dir: None,
                cover: None,
                hero: None,
                logo: None,
                removable: false,
            });
        }
        return None;
    }
    found.into_iter().find(|g| g.id == id)
}

/// Recibe una captura hecha jugando en local en un PC cliente y la guarda en la carpeta del juego en el host
/// (idempotente por SHA-256 contra el catalogo; nunca crea categorias nuevas).
pub fn shot_upload(app: &tauri::AppHandle, caller: &Caller, id: &str, name: &str, expected_sha256: &str, bytes: &[u8]) -> Result<serde_json::Value, String> {
    use tauri::{Emitter, Manager};
    pc_caller(caller)?;
    let st = app.state::<AppState>();

    let clean_name = Path::new(name)
        .file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = Path::new(&clean_name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if clean_name.is_empty() || !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
        return Err("Nombre o formato de captura no válido".into());
    }

    let actual_sha = visor_core::catalog::sha256_bytes(bytes);
    if !expected_sha256.is_empty() && !expected_sha256.eq_ignore_ascii_case(&actual_sha) {
        return Err("La captura llegó dañada (SHA-256 distinto)".into());
    }
    if st.db.with(|c| visor_core::catalog::has_sha256(c, &actual_sha)).unwrap_or(false) {
        return Ok(serde_json::json!({ "ok": true, "deduplicated": true, "sha256": actual_sha }));
    }

    let cfg = st.config.lock().unwrap().clone();
    let Some(root) = cfg.root.as_deref().filter(|r| !r.trim().is_empty() && Path::new(r).is_dir()) else {
        return Err("El PC principal no tiene carpeta de biblioteca disponible".into());
    };
    let root_p = Path::new(root);

    // Resuelve plataforma y carpeta del titulo dentro de las categorias ya existentes (nunca crea categorias).
    let (platform_id, wanted_folder, display_name) = {
        let (lib, found) = library(&st);
        if let Some((p, t)) = lib.platforms.iter().find_map(|p| p.titles.iter().find(|t| t.id == id || t.game_id.as_deref() == Some(id)).map(|t| (p, t))) {
            (p.id.clone(), t.folder.clone(), t.name.clone())
        } else if let Some(g) = found.iter().find(|g| g.id == id) {
            (g.platform.clone(), g.folder.clone(), g.name.clone())
        } else {
            (visor_core::capture::UNCLASSIFIED_PLATFORM.to_string(), visor_core::capture::UNCLASSIFIED_FOLDER.to_string(), visor_core::capture::UNCLASSIFIED_FOLDER.to_string())
        }
    };
    let Some(plat) = cfg.platforms.iter().find(|p| p.id == platform_id).or_else(|| cfg.platforms.first()) else {
        return Err("No hay ninguna categoría configurada en el PC principal".into());
    };
    let plat_folder = games::resolve_folder(root_p, &plat.folder);
    let folder = games::resolve_folder(&root_p.join(&plat_folder), &wanted_folder);
    let dir = visor_core::capture::destination_dir(root_p, &plat_folder, &folder);
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo preparar la carpeta de capturas: {e}"))?;

    let target = visor_core::capture::unique_path(&dir, &clean_name);
    let tmp = target.with_extension(format!("visor-part-{}", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| format!("No se pudo escribir la captura: {e}"))?;
    if let Err(e) = std::fs::rename(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("No se pudo guardar la captura: {e}"));
    }

    let shown = target.to_string_lossy().into_owned();
    let _ = app.emit(
        "capture-saved",
        crate::snap::Saved {
            path: shown.clone(),
            name: display_name,
            platform_id: plat.id.clone(),
            folder,
        },
    );
    Ok(serde_json::json!({ "ok": true, "deduplicated": false, "path": shown, "sha256": actual_sha }))
}
