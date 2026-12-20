//! Partidas guardadas: donde guarda cada juego sus partidas y copias .zip para restaurarlas.
//!
//! Las ubicaciones salen de tres fuentes, por este orden: la base de Ludusavi ([`manifest`]), las reglas por
//! motor ([`engines`]: Ren'Py, RPG Maker, KiriKiri, Unity...) y las que el usuario anade a mano. Se recalculan
//! cada vez; en la base (tabla `save_paths`) solo se guardan las manuales y las detectadas que el usuario
//! desactiva. Las copias estan en [`archive`]. Los archivos del juego solo se leen, salvo al restaurar.
pub mod activity;
pub mod archive;
pub mod engines;
pub mod glob;
pub mod manifest;

use anyhow::Result;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub use manifest::Manifest;

/// Migracion que crea la tabla de rutas de partidas.
pub const SCHEMA: &str = r#"
-- Rutas de partidas por juego: las anadidas a mano (manual = 1) y las detectadas que el usuario desactivo.
CREATE TABLE save_paths (
    game_id TEXT NOT NULL,
    path    TEXT NOT NULL,
    kind    TEXT NOT NULL,
    manual  INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (game_id, path)
);
"#;

/// Migracion que crea la tabla de exclusiones glob para partidas guardadas.
pub const EXCLUSIONS_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS save_exclusions (
    game_id TEXT NOT NULL,
    pattern TEXT NOT NULL,
    PRIMARY KEY (game_id, pattern)
);
"#;

/// Identificador para exclusiones globales aplicadas a todos los juegos.
pub const GLOBAL_EXCLUSION_GAME: &str = "__global__";

/// Comprueba si una ruta relativa a una ubicacion coincide con algun patron de exclusion glob.
pub fn is_excluded_rel(rel: &str, exclusions: &[String]) -> bool {
    !exclusions.is_empty() && exclusions.iter().any(|pat| glob::match_rel_path(pat, rel))
}

/// Calcula una clave logica independiente del equipo (`<base>/save`, `<winLocalAppDataLow>/Studio/Game`,
/// `<steamUserdata>/<appid>/remote`) para emparejar ubicaciones en `remap` incluso si cambian usuario/disco.
pub fn logical_key_for(path: &str, env: &SaveEnv, game_dir: Option<&Path>) -> Option<String> {
    let clean = strip_verbatim(Path::new(path));
    let key = path_key(&clean.to_string_lossy());
    if key.is_empty() {
        return None;
    }
    let norm = clean.to_string_lossy().replace('\\', "/");
    if let Some(steam) = env.steam.as_deref() {
        let ud = path_key(&steam.join("userdata").to_string_lossy());
        if !ud.is_empty() && key.starts_with(&format!("{ud}/")) {
            let skip = ud.split('/').count();
            let rest: Vec<&str> = norm.split('/').skip(skip).collect();
            // `<uid>/<appid>/...` -> `<steamUserdata>/<appid>/...`
            if rest.len() >= 2 {
                return Some(format!("<steamUserdata>/{}", rest[1..].join("/").to_lowercase()));
            }
        }
    }
    let mut roots: Vec<(&str, &Path)> = vec![
        ("<winLocalAppDataLow>", &env.local_low),
        ("<winLocalAppData>", &env.local_appdata),
        ("<winAppData>", &env.appdata),
        ("<winSavedGames>", &env.saved_games),
        ("<winDocuments>", &env.documents),
        ("<winPublicDocuments>", &env.public_documents),
    ];
    if let Some(g) = game_dir {
        roots.push(("<base>", g));
    }
    let best = roots
        .iter()
        .map(|(tag, r)| (*tag, path_key(&r.to_string_lossy())))
        .filter(|(_, r)| !r.is_empty() && (key == *r || key.starts_with(&format!("{r}/"))))
        .max_by_key(|(_, r)| r.len());
    best.map(|(tag, r)| {
        let skip = r.split('/').count();
        let tail = norm.split('/').skip(skip).collect::<Vec<_>>().join("/").to_lowercase();
        if tail.is_empty() {
            tag.to_string()
        } else {
            format!("{tag}/{tail}")
        }
    })
}

/// Carga exclusiones glob aplicables a `game_id` (las del propio juego + las globales `__global__`).
pub fn exclusions_load(c: &Connection, game_id: &str) -> Result<Vec<String>> {
    let mut st = c.prepare(
        "SELECT DISTINCT pattern FROM save_exclusions WHERE game_id = ?1 OR game_id = ?2 ORDER BY pattern",
    )?;
    let rows = st
        .query_map(params![game_id, GLOBAL_EXCLUSION_GAME], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Anade un patron de exclusion glob para un juego (o `GLOBAL_EXCLUSION_GAME`).
pub fn exclusion_add(c: &Connection, game_id: &str, pattern: &str) -> Result<()> {
    let pat = pattern.trim();
    if pat.is_empty() {
        return Ok(());
    }
    c.execute(
        "INSERT OR IGNORE INTO save_exclusions(game_id, pattern) VALUES (?1, ?2)",
        params![game_id, pat],
    )?;
    Ok(())
}

/// Elimina un patron de exclusion glob.
pub fn exclusion_remove(c: &Connection, game_id: &str, pattern: &str) -> Result<bool> {
    Ok(c.execute(
        "DELETE FROM save_exclusions WHERE game_id = ?1 AND pattern = ?2",
        params![game_id, pattern.trim()],
    )? > 0)
}

/// Archivos que se miden como mucho por ubicacion (para no recorrer discos enteros).
const MEASURE_CAP: usize = 50_000;
/// Coincidencias de un comodin que se tienen en cuenta.
pub const MATCH_CAP: usize = 2_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LocKind {
    /// Carpeta, archivo o patron con comodines.
    Path,
    /// Clave del registro de Windows (`HKEY_CURRENT_USER\...`).
    Registry,
}

impl LocKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LocKind::Path => "path",
            LocKind::Registry => "registry",
        }
    }
    pub fn parse(s: &str) -> LocKind {
        if s == "registry" {
            LocKind::Registry
        } else {
            LocKind::Path
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Ludusavi,
    Engine,
    Manual,
}

/// Una ubicacion de partidas con lo que ocupa ahora.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SaveLoc {
    pub path: String,
    pub kind: LocKind,
    pub origin: Origin,
    /// «Ren'Py», «Ludusavi · partidas», «Añadida a mano»...
    pub label: String,
    /// Nombre legible: «AppData › RenPy › DDLC-1454445547», «Carpeta del juego › game › saves».
    pub place: String,
    pub enabled: bool,
    pub exists: bool,
    pub files: usize,
    pub size: u64,
    /// Ultima modificacion (ms desde epoch), 0 si no se sabe.
    pub modified_ms: i64,
}

/// Carpetas del usuario que usan los marcadores de Ludusavi y los motores.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveEnv {
    pub home: PathBuf,
    pub appdata: PathBuf,
    pub local_appdata: PathBuf,
    pub local_low: PathBuf,
    pub documents: PathBuf,
    pub saved_games: PathBuf,
    pub public: PathBuf,
    pub public_documents: PathBuf,
    pub program_data: PathBuf,
    pub win_dir: PathBuf,
    pub user_name: String,
    /// Carpeta de Steam (para `<root>/userdata/...`), si esta instalado.
    pub steam: Option<PathBuf>,
}

impl SaveEnv {
    /// Desde las variables de entorno. En Windows la capa de Tauri sobreescribe con las Known Folders reales
    /// (pueden estar en OneDrive u otro volumen) y resuelve Steam.
    pub fn from_env() -> SaveEnv {
        let v = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let home = v("USERPROFILE").or_else(|| v("HOME")).unwrap_or_default();
        let public = v("PUBLIC").unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"));
        SaveEnv {
            appdata: v("APPDATA").unwrap_or_else(|| home.join("AppData/Roaming")),
            local_appdata: v("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData/Local")),
            local_low: home.join("AppData/LocalLow"),
            documents: home.join("Documents"),
            saved_games: home.join("Saved Games"),
            public_documents: public.join("Documents"),
            public,
            program_data: v("PROGRAMDATA").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData")),
            win_dir: v("WINDIR").unwrap_or_else(|| PathBuf::from(r"C:\Windows")),
            user_name: std::env::var("USERNAME").unwrap_or_default(),
            steam: None,
            home,
        }
    }
}

/// Lo que se sabe de las partidas de un juego.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    /// Juego de Ludusavi reconocido y como («Hades II (carpeta del juego)»).
    pub matched: Option<String>,
    /// Motor reconocido.
    pub engine: Option<String>,
    pub locs: Vec<SaveLoc>,
}

/// Fila de `save_paths`.
#[derive(Debug, Clone, PartialEq)]
pub struct PathRow {
    pub path: String,
    pub kind: LocKind,
    pub manual: bool,
    pub enabled: bool,
}

/// Quita el prefijo verbatim de Windows (`\\?\` o `\\?\UNC\`) si existe.
pub fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

/// Clave de comparacion de rutas (sin mayusculas, sin prefijo `\\?\` y con `/`).
pub fn path_key(p: &str) -> String {
    let clean = strip_verbatim(Path::new(p));
    let mut s = clean.to_string_lossy().replace('\\', "/").to_lowercase();
    while s.ends_with('/') {
        s.pop();
    }
    s
}

/// Parte fija de un patron: los componentes hasta el primero con comodines.
pub fn literal_prefix(pattern: &str) -> PathBuf {
    let norm = pattern.replace('\\', "/");
    let mut out: Vec<&str> = Vec::new();
    for c in norm.split('/') {
        if glob::has_magic(c) {
            break;
        }
        out.push(c);
    }
    let s = out.join("/");
    PathBuf::from(if s.ends_with(':') { format!("{s}/") } else { s })
}

/// Detecta las ubicaciones de un juego. `exe` es su ejecutable (los emuladores y las entradas de solo capturas
/// no tienen: para esos solo cuentan las manuales). Las detectadas que no existen no se devuelven.
pub fn detect(name: &str, exe: Option<&Path>, manifest: Option<&Manifest>, env: &SaveEnv, rows: &[PathRow]) -> Detection {
    detect_inner(name, exe, manifest, env, rows, false)
}

/// Como [`detect`], pero incluye tambien las ubicaciones detectadas que todavia no existen en disco.
/// Sirve para mapear e importar partidas en un equipo donde el juego aun no se ha abierto.
pub fn detect_all(name: &str, exe: Option<&Path>, manifest: Option<&Manifest>, env: &SaveEnv, rows: &[PathRow]) -> Detection {
    detect_inner(name, exe, manifest, env, rows, true)
}

/// Subdirectorios numericos reales dentro de `<steam>/userdata` (excluyendo `0` y `ac`).
pub fn steam_userdata_ids(steam: &Path) -> Vec<String> {
    let ud = steam.join("userdata");
    let Ok(rd) = fs::read_dir(&ud) else { return Vec::new() };
    let mut ids: Vec<String> = rd
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.is_empty() && name != "0" && name.chars().all(|c| c.is_ascii_digit()) {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    ids.sort();
    ids
}

/// Expande un patron que contenga `/userdata/*/` a rutas concretas por cada UID real en `<steam>/userdata`.
fn expand_userdata_star(pattern: &str, env: &SaveEnv) -> Option<Vec<String>> {
    let norm = pattern.replace('\\', "/");
    let low = norm.to_ascii_lowercase();
    let idx = low.find("/userdata/*/")?;
    let steam = env.steam.as_deref()?;
    let ids = steam_userdata_ids(steam);
    let prefix = &norm[..idx + "/userdata/".len()];
    let suffix = &norm[idx + "/userdata/*/".len()..];
    Some(ids.into_iter().map(|uid| format!("{prefix}{uid}/{suffix}")).collect())
}

fn detect_inner(name: &str, exe: Option<&Path>, manifest: Option<&Manifest>, env: &SaveEnv, rows: &[PathRow], include_missing: bool) -> Detection {
    let mut out = Detection::default();
    let mut cands: Vec<(String, LocKind, Origin, String)> = Vec::new();
    // Carpeta del juego, para nombrar las rutas que caen dentro.
    let mut game_dir: Option<PathBuf> = exe.and_then(Path::parent).map(Path::to_path_buf);
    // Manifiesto secundario `.ludusavi.yaml` en la carpeta del juego tiene mayor prioridad que el indice global.
    if let Some((local_entry, local_base)) = manifest::find_local_override(name, exe) {
        game_dir = Some(local_base.clone());
        let steam_id = exe.and_then(manifest::detect_steam_appid).or_else(|| local_entry.steam.first().copied());
        let m = manifest::Match { entry: &local_entry, base: local_base, how: ".ludusavi.yaml", steam_id };
        out.matched = Some(format!("{} (.ludusavi.yaml)", m.entry.title));
        for r in manifest::resolve(&m, env) {
            let what = if r.tags.iter().any(|t| t == "save") {
                "partidas"
            } else if r.tags.iter().any(|t| t == "config") {
                "configuración"
            } else {
                "datos"
            };
            cands.push((r.pattern, r.kind, Origin::Ludusavi, format!("Ludusavi · {what}")));
        }
    } else if let Some(m) = manifest.and_then(|m| m.find(name, exe)) {
        if !m.base.as_os_str().is_empty() {
            game_dir = Some(m.base.clone());
        }
        out.matched = Some(format!("{} ({})", m.entry.title, m.how));
        for r in manifest::resolve(&m, env) {
            let what = if r.tags.iter().any(|t| t == "save") {
                "partidas"
            } else if r.tags.iter().any(|t| t == "config") {
                "configuración"
            } else {
                "datos"
            };
            cands.push((r.pattern, r.kind, Origin::Ludusavi, format!("Ludusavi · {what}")));
        }
    }
    if let Some(x) = exe {
        let (eng, locs) = engines::detect(x, name, env);
        out.engine = eng.map(str::to_string);
        for l in locs {
            cands.push((l.pattern, l.kind, Origin::Engine, l.engine.to_string()));
        }
    }
    // En detect_all (`include_missing = true`), expandir `/userdata/*/` a UIDs concretos (o descartar si no hay UID)
    // para no devolver nunca un `*` literal que Windows rechazaria al restaurar.
    if include_missing {
        let mut expanded: Vec<(String, LocKind, Origin, String)> = Vec::with_capacity(cands.len());
        for (path, kind, origin, label) in cands {
            if kind == LocKind::Path {
                if let Some(concrete) = expand_userdata_star(&path, env) {
                    for p in concrete {
                        expanded.push((p, kind, origin, label.clone()));
                    }
                    continue;
                }
            }
            expanded.push((path, kind, origin, label));
        }
        cands = expanded;
    }
    // Detectadas: sin repetir ni incluir una que ya este dentro de otra.
    let mut kept: Vec<SaveLoc> = Vec::new();
    for (path, kind, origin, label) in cands {
        let loc = measure(path, kind, origin, label);
        if !include_missing && !loc.exists {
            continue;
        }
        let covered = kept.iter().any(|k| {
            k.kind == loc.kind
                && (path_key(&k.path) == path_key(&loc.path)
                    || (loc.kind == LocKind::Path && !glob::has_magic(&k.path) && glob::inside_or_same(&literal_prefix(&loc.path), Path::new(&k.path))))
        });
        if covered {
            continue;
        }
        // Una nueva que contiene a otras anteriores las sustituye.
        if loc.kind == LocKind::Path && !glob::has_magic(&loc.path) {
            kept.retain(|k| k.kind != LocKind::Path || !glob::inside_or_same(&literal_prefix(&k.path), Path::new(&loc.path)));
        }
        kept.push(loc);
    }
    for r in rows.iter().filter(|r| r.manual) {
        if !kept.iter().any(|k| path_key(&k.path) == path_key(&r.path)) {
            kept.push(measure(r.path.clone(), r.kind, Origin::Manual, "Añadida a mano".into()));
        }
    }
    for k in kept.iter_mut() {
        if let Some(r) = rows.iter().find(|r| path_key(&r.path) == path_key(&k.path)) {
            k.enabled = r.enabled;
        }
        k.place = place_name(&k.path, k.kind, env, game_dir.as_deref());
    }
    out.locs = kept;
    out
}

/// Mide una ubicacion (existe, archivos, tamano y ultima modificacion).
pub fn measure(path: String, kind: LocKind, origin: Origin, label: String) -> SaveLoc {
    measure_with_exclusions(path, kind, origin, label, &[])
}

/// Como `measure`, omitiendo archivos que coincidan con `exclusions`.
pub fn measure_with_exclusions(path: String, kind: LocKind, origin: Origin, label: String, exclusions: &[String]) -> SaveLoc {
    let mut loc = SaveLoc { path, kind, origin, label, place: String::new(), enabled: true, exists: false, files: 0, size: 0, modified_ms: 0 };
    if kind == LocKind::Registry {
        loc.exists = registry::exists(&loc.path);
        return loc;
    }
    let clean_path = strip_verbatim(Path::new(&loc.path)).to_string_lossy().into_owned();
    let anchor = if glob::has_magic(&clean_path) {
        literal_prefix(&clean_path)
    } else if Path::new(&clean_path).is_dir() {
        PathBuf::from(&clean_path)
    } else {
        Path::new(&clean_path).parent().map(Path::to_path_buf).unwrap_or_default()
    };
    for m in glob::expand(&loc.path, MATCH_CAP) {
        if fs::symlink_metadata(&m).map(|md| md.file_type().is_symlink()).unwrap_or(false) {
            continue;
        }
        loc.exists = true;
        for e in WalkDir::new(&m)
            .follow_links(false)
            .into_iter()
            .flatten()
            .filter(|e| !e.file_type().is_symlink() && e.file_type().is_file())
            .take(MEASURE_CAP)
        {
            if !exclusions.is_empty() {
                let rel = e
                    .path()
                    .strip_prefix(&anchor)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| e.file_name().to_string_lossy().into_owned());
                if is_excluded_rel(&rel, exclusions) {
                    continue;
                }
            }
            let Ok(md) = e.metadata() else { continue };
            loc.files += 1;
            loc.size += md.len();
            loc.modified_ms = loc.modified_ms.max(crate::scan::mtime_ms(&md));
        }
    }
    loc
}

/// Nombre legible de una ubicacion: la carpeta conocida en la que empieza y el resto separado por «›».
pub fn place_name(path: &str, kind: LocKind, env: &SaveEnv, game_dir: Option<&Path>) -> String {
    let join = |head: &str, rest: &str, sep: char| -> String {
        std::iter::once(head).chain(rest.split(sep)).filter(|c| !c.is_empty()).collect::<Vec<_>>().join(" › ")
    };
    if kind == LocKind::Registry {
        let p = path.replace('/', "\\");
        let up = p.to_uppercase();
        let rest = [r"HKEY_CURRENT_USER\SOFTWARE\", r"HKEY_CURRENT_USER\"].iter().find(|x| up.starts_with(**x)).map(|x| &p[x.len()..]).unwrap_or(&p);
        return join("Registro", rest, '\\');
    }
    let mut roots: Vec<(&str, &Path)> = vec![
        ("LocalLow", &env.local_low),
        ("AppData Local", &env.local_appdata),
        ("AppData", &env.appdata),
        ("Documentos", &env.documents),
        ("Partidas guardadas", &env.saved_games),
        ("Usuario", &env.home),
    ];
    if let Some(s) = env.steam.as_deref() {
        roots.push(("Steam", s));
    }
    if let Some(g) = game_dir {
        roots.push(("Carpeta del juego", g));
    }
    let key = path_key(path);
    let norm = path.replace('\\', "/");
    // Gana la carpeta conocida mas larga que contenga la ruta (las claves son ASCII en minusculas: se corta por
    // numero de componentes, no de bytes).
    let best = roots
        .iter()
        .map(|(n, r)| (*n, path_key(&r.to_string_lossy())))
        .filter(|(_, r)| !r.is_empty() && (key == *r || key.starts_with(&format!("{r}/"))))
        .max_by_key(|(_, r)| r.len());
    match best {
        Some((n, r)) => {
            let skip = r.split('/').count();
            join(n, &norm.split('/').skip(skip).collect::<Vec<_>>().join("/"), '/')
        }
        None => join("", &norm, '/'),
    }
}

/* ---------- tabla save_paths ---------- */

pub fn rows_load(c: &Connection, game_id: &str) -> Result<Vec<PathRow>> {
    let mut st = c.prepare("SELECT path, kind, manual, enabled FROM save_paths WHERE game_id = ?1 ORDER BY rowid")?;
    let rows = st
        .query_map([game_id], |r| Ok(PathRow { path: r.get(0)?, kind: LocKind::parse(&r.get::<_, String>(1)?), manual: r.get::<_, i64>(2)? != 0, enabled: r.get::<_, i64>(3)? != 0 }))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Activa o desactiva una ubicacion (detectada o manual).
pub fn row_set_enabled(c: &Connection, game_id: &str, path: &str, kind: LocKind, enabled: bool) -> Result<()> {
    let existing: Option<(String, bool)> = rows_load(c, game_id)?.into_iter().find(|r| path_key(&r.path) == path_key(path)).map(|r| (r.path, r.manual));
    match existing {
        Some((p, true)) => {
            c.execute("UPDATE save_paths SET enabled = ?3 WHERE game_id = ?1 AND path = ?2", params![game_id, p, enabled])?;
        }
        Some((p, false)) if enabled => {
            // Detectada y activada otra vez: es lo normal, no hace falta recordarla.
            c.execute("DELETE FROM save_paths WHERE game_id = ?1 AND path = ?2", params![game_id, p])?;
        }
        Some(_) => {}
        None if !enabled => {
            c.execute("INSERT INTO save_paths(game_id, path, kind, manual, enabled) VALUES (?1, ?2, ?3, 0, 0)", params![game_id, path, kind.as_str()])?;
        }
        None => {}
    }
    Ok(())
}

/// Anade una ruta manual (si ya estaba, la activa).
pub fn row_add_manual(c: &Connection, game_id: &str, path: &str, kind: LocKind) -> Result<()> {
    if let Some(r) = rows_load(c, game_id)?.into_iter().find(|r| path_key(&r.path) == path_key(path)) {
        c.execute("UPDATE save_paths SET manual = 1, enabled = 1 WHERE game_id = ?1 AND path = ?2", params![game_id, r.path])?;
        return Ok(());
    }
    c.execute("INSERT INTO save_paths(game_id, path, kind, manual, enabled) VALUES (?1, ?2, ?3, 1, 1)", params![game_id, path, kind.as_str()])?;
    Ok(())
}

/// Quita una ruta manual. Devuelve si habia alguna.
pub fn row_remove_manual(c: &Connection, game_id: &str, path: &str) -> Result<bool> {
    let Some(r) = rows_load(c, game_id)?.into_iter().find(|r| r.manual && path_key(&r.path) == path_key(path)) else { return Ok(false) };
    Ok(c.execute("DELETE FROM save_paths WHERE game_id = ?1 AND path = ?2", params![game_id, r.path])? > 0)
}

/* ---------- registro de Windows (con reg.exe, sin ventana) ---------- */

pub mod registry {
    use anyhow::{bail, Result};
    use std::path::Path;
    use std::process::{Command, Stdio};

    const BLOCKED_SUBKEYS: &[&str] = &[
        r"hkey_current_user\software\classes",
        r"hkey_current_user\software\policies",
        r"hkey_current_user\software\environment",
        r"hkey_current_user\software\microsoft\windows\currentversion\run",
        r"hkey_current_user\software\microsoft\windows\currentversion\runonce",
        r"hkey_current_user\software\microsoft\windows\currentversion\runservices",
        r"hkey_current_user\software\microsoft\windows nt\currentversion\winlogon",
    ];

    fn reg(args: &[&std::ffi::OsStr]) -> std::io::Result<std::process::ExitStatus> {
        let mut c = Command::new("reg");
        c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        c.status()
    }

    /// Normaliza una clave de registro (`HKCU\` -> `HKEY_CURRENT_USER\`, sin barra final).
    pub fn normalize_key(key: &str) -> String {
        let s = key.trim().replace('/', "\\");
        let s = s.trim_end_matches('\\');
        if s.len() >= 5 && s[..5].eq_ignore_ascii_case("hkcu\\") {
            format!("HKEY_CURRENT_USER\\{}", &s[5..])
        } else if s.eq_ignore_ascii_case("hkcu") {
            "HKEY_CURRENT_USER".to_string()
        } else {
            s.to_string()
        }
    }

    /// Decodifica un archivo `.reg` (UTF-16 LE con BOM o UTF-8) a texto.
    pub fn decode_reg_text(bytes: &[u8]) -> Result<String> {
        if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
            if bytes.len() % 2 != 0 {
                bail!("archivo .reg UTF-16 truncado");
            }
            let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            String::from_utf16(&units).map_err(|_| anyhow::anyhow!("archivo .reg UTF-16 no válido"))
        } else {
            let s = std::str::from_utf8(bytes).map_err(|_| anyhow::anyhow!("archivo .reg no es UTF-16 LE ni UTF-8"))?;
            Ok(s.trim_start_matches('\u{feff}').to_string())
        }
    }

    /// Prefijos de valores de pantalla/sesion automaticos de Unity PlayerPrefs que varian entre PCs
    /// y no deben disparar conflictos ni cambios falsos en huella/comparacion.
    const UNITY_NOISE_PREFIXES: &[&str] = &[
        "\"screenmanager ",
        "\"unitygraphicsquality",
        "\"unityselectmonitor",
        "\"unity.player_session",
    ];

    /// Normaliza saltos de linea de un `.reg` a `\n` en UTF-8 y filtra valores efimeros de pantalla de Unity
    /// para calcular una huella estable entre equipos.
    pub fn normalize_reg_bytes(bytes: &[u8]) -> Vec<u8> {
        match decode_reg_text(bytes) {
            Ok(txt) => txt
                .replace("\r\n", "\n")
                .replace('\r', "\n")
                .lines()
                .filter(|line| {
                    let low = line.trim_start().to_ascii_lowercase();
                    !UNITY_NOISE_PREFIXES.iter().any(|p| low.starts_with(p))
                })
                .collect::<Vec<_>>()
                .join("\n")
                .into_bytes(),
            Err(_) => bytes.to_vec(),
        }
    }

    /// Valida estrictamente que un `.reg` solo toca `expected_key` (o sus descendientes) dentro de `HKCU\Software\`.
    pub fn validate_reg_file(bytes: &[u8], expected_key: &str) -> Result<()> {
        let norm_expected = normalize_key(expected_key);
        let low_expected = norm_expected.to_ascii_lowercase();
        let prefix_sw = r"hkey_current_user\software\";
        if !low_expected.starts_with(prefix_sw) || low_expected.len() <= prefix_sw.len() {
            bail!("clave de registro fuera de HKCU\\Software: {expected_key}");
        }
        for blocked in BLOCKED_SUBKEYS {
            if low_expected == *blocked || low_expected.starts_with(&format!("{blocked}\\")) {
                bail!("clave de registro restringida: {expected_key}");
            }
        }
        let text = decode_reg_text(bytes)?;
        let expected_sub = format!("{low_expected}\\");
        let mut saw_header = false;
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if !line.starts_with('[') {
                continue;
            }
            if !line.ends_with(']') {
                bail!("cabecera .reg mal formada: {line}");
            }
            let inner = &line[1..line.len() - 1];
            let inner = inner.strip_prefix('-').unwrap_or(inner);
            let norm_hdr = normalize_key(inner).to_ascii_lowercase();
            for blocked in BLOCKED_SUBKEYS {
                if norm_hdr == *blocked || norm_hdr.starts_with(&format!("{blocked}\\")) {
                    bail!("el archivo .reg intenta tocar una clave restringida: {inner}");
                }
            }
            if norm_hdr != low_expected && !norm_hdr.starts_with(&expected_sub) {
                bail!("el archivo .reg contiene una clave fuera del ámbito esperado ({expected_key}): {inner}");
            }
            saw_header = true;
        }
        if !saw_header {
            bail!("el archivo .reg no contiene ninguna clave válida");
        }
        Ok(())
    }

    pub fn exists(key: &str) -> bool {
        cfg!(windows) && reg(&["query".as_ref(), key.as_ref()]).map(|s| s.success()).unwrap_or(false)
    }

    /// Exporta la clave (con sus subclaves) a un .reg.
    pub fn export(key: &str, dest: &Path) -> Result<()> {
        let clean = super::strip_verbatim(dest);
        let st = reg(&["export".as_ref(), key.as_ref(), clean.as_os_str(), "/y".as_ref()])?;
        if !st.success() {
            bail!("no se pudo exportar la clave del registro {key}");
        }
        Ok(())
    }

    /// Borra la clave del registro antes de importar (si existe) para evitar valores residuales.
    pub fn delete_key(key: &str) -> Result<()> {
        if !cfg!(windows) || !exists(key) {
            return Ok(());
        }
        let st = reg(&["delete".as_ref(), key.as_ref(), "/f".as_ref()])?;
        if !st.success() && exists(key) {
            bail!("no se pudo limpiar la clave del registro {key}");
        }
        Ok(())
    }

    pub fn import(file: &Path) -> Result<()> {
        let clean = super::strip_verbatim(file);
        let st = reg(&["import".as_ref(), clean.as_os_str()])?;
        if !st.success() {
            bail!("no se pudo importar {} al registro", file.display());
        }
        Ok(())
    }

    /// Valida el `.reg` contra `expected_key`, limpia la clave previa y lo importa.
    pub fn import_validated(file: &Path, expected_key: &str) -> Result<()> {
        let bytes = std::fs::read(file)?;
        validate_reg_file(&bytes, expected_key)?;
        delete_key(expected_key)?;
        import(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn env(home: &Path) -> SaveEnv {
        SaveEnv {
            home: home.to_path_buf(),
            appdata: home.join("AppData/Roaming"),
            local_appdata: home.join("AppData/Local"),
            local_low: home.join("AppData/LocalLow"),
            documents: home.join("Documents"),
            saved_games: home.join("Saved Games"),
            public: home.join("Public"),
            public_documents: home.join("Public/Documents"),
            program_data: home.join("ProgramData"),
            win_dir: home.join("Windows"),
            user_name: "yo".into(),
            steam: None,
        }
    }

    #[test]
    fn friendly_place_names() {
        let e = SaveEnv { steam: Some(PathBuf::from("C:/Steam")), ..env(Path::new("C:/Users/yo")) };
        let g = Path::new("D:/Juegos/DDLC");
        let p = |s: &str, k| place_name(s, k, &e, Some(g));
        assert_eq!(p("C:/Users/yo/AppData/Roaming/RenPy/DDLC-1", LocKind::Path), "AppData › RenPy › DDLC-1");
        assert_eq!(p(r"C:\Users\yo\AppData\LocalLow\Team\Game", LocKind::Path), "LocalLow › Team › Game");
        assert_eq!(p("D:/Juegos/DDLC/game/saves", LocKind::Path), "Carpeta del juego › game › saves");
        assert_eq!(p("D:/Juegos/DDLC/Save*.rvdata2", LocKind::Path), "Carpeta del juego › Save*.rvdata2");
        assert_eq!(p("C:/Steam/userdata/*/1/remote", LocKind::Path), "Steam › userdata › * › 1 › remote");
        assert_eq!(p("E:/Otro/sitio", LocKind::Path), "E: › Otro › sitio");
        assert_eq!(p(r"HKEY_CURRENT_USER\Software\Team Salvato\DDLC", LocKind::Registry), "Registro › Team Salvato › DDLC");
    }

    #[test]
    fn prefixes_and_keys() {
        assert_eq!(literal_prefix("C:/a/b/*.sav"), PathBuf::from("C:/a/b"));
        assert_eq!(literal_prefix("C:/*/x"), PathBuf::from("C:/"));
        assert_eq!(path_key(r"C:\A\B\"), "c:/a/b");
    }

    #[test]
    fn merges_sources_dedupes_and_applies_rows() {
        let d = tempfile::tempdir().unwrap();
        let g = d.path().join("kk");
        fs::create_dir_all(g.join("savedata")).unwrap();
        fs::write(g.join("data.xp3"), b"x").unwrap();
        fs::write(g.join("savedata/01.ksd"), b"12345").unwrap();
        let exe = g.join("kk.exe");
        let e = env(&d.path().join("home"));
        let det = detect("kk", Some(&exe), None, &e, &[]);
        assert_eq!(det.engine.as_deref(), Some("KiriKiri"));
        assert_eq!(det.locs.len(), 1, "la carpeta savedata solo una vez: {:?}", det.locs);
        let l = &det.locs[0];
        assert_eq!((l.origin, l.files, l.size, l.enabled), (Origin::Engine, 1, 5, true));
        // Filas: una detectada desactivada y una manual (que no existe: tambien sale).
        let db = crate::db::Db::open_memory().unwrap();
        db.with(|c| {
            row_set_enabled(c, "g", &l.path, LocKind::Path, false).unwrap();
            row_add_manual(c, "g", "Z:/no/existe", LocKind::Path).unwrap();
        });
        let rows = db.with(|c| rows_load(c, "g")).unwrap();
        let det = detect("kk", Some(&exe), None, &e, &rows);
        assert_eq!(det.locs.len(), 2);
        assert!(!det.locs[0].enabled);
        assert_eq!((det.locs[1].origin, det.locs[1].exists), (Origin::Manual, false));
        // Reactivar una detectada borra su fila; quitar la manual tambien.
        db.with(|c| row_set_enabled(c, "g", &l.path.to_uppercase(), LocKind::Path, true)).unwrap();
        assert!(db.with(|c| row_remove_manual(c, "g", "z:\\no\\existe")).unwrap());
        assert!(db.with(|c| rows_load(c, "g")).unwrap().is_empty());
    }

    #[test]
    fn outer_folder_replaces_inner_ones() {
        let d = tempfile::tempdir().unwrap();
        let g = d.path().join("rm");
        fs::write(d.path().join("x"), b"").unwrap();
        fs::create_dir_all(g.join("www/js")).unwrap();
        fs::write(g.join("www/js/rpg_core.js"), b"").unwrap();
        fs::create_dir_all(g.join("www/save")).unwrap();
        fs::write(g.join("www/save/file1.rpgsave"), b"abc").unwrap();
        let det = detect("rm", Some(&g.join("Game.exe")), None, &env(d.path()), &[]);
        // Motor (www/save) y carpeta generica (www/save, a dos niveles) son la misma.
        assert_eq!(det.locs.len(), 1);
        assert_eq!(det.locs[0].label, "RPG Maker MV");
    }

    #[test]
    fn detect_all_includes_missing_engine_paths() {
        let d = tempfile::tempdir().unwrap();
        let g = d.path().join("DDLC");
        fs::create_dir_all(g.join("renpy")).unwrap();
        fs::create_dir_all(g.join("game")).unwrap();
        fs::write(g.join("game/options.rpy"), "define config.save_directory = \"DDLC-999\"\n").unwrap();
        let exe = g.join("DDLC.exe");
        let e = env(&d.path().join("home"));
        // Sin abrir el juego todavia: detect() no devuelve nada, detect_all() si.
        assert!(detect("DDLC", Some(&exe), None, &e, &[]).locs.is_empty());
        let all = detect_all("DDLC", Some(&exe), None, &e, &[]);
        assert_eq!(all.locs.len(), 2);
        assert!(all.locs.iter().all(|l| !l.exists));
        assert!(all.locs.iter().any(|l| l.path.ends_with("game/saves")));
        assert!(all.locs.iter().any(|l| l.path.ends_with("RenPy/DDLC-999")));
    }

    #[test]
    fn detect_all_expands_userdata_without_literal_star() {
        let d = tempfile::tempdir().unwrap();
        let steam = d.path().join("Steam");
        fs::create_dir_all(steam.join("userdata/0")).unwrap();
        fs::create_dir_all(steam.join("userdata/ac")).unwrap();
        fs::create_dir_all(steam.join("userdata/12345678")).unwrap();
        let g = d.path().join("MiJuego");
        fs::create_dir_all(&g).unwrap();
        fs::write(g.join("steam_appid.txt"), "55555\n").unwrap();
        let exe = g.join("MiJuego.exe");
        let mut e = env(&d.path().join("home"));
        e.steam = Some(steam);
        let all = detect_all("MiJuego", Some(&exe), None, &e, &[]);
        assert!(all.locs.iter().any(|l| l.path.ends_with("userdata/12345678/55555/remote")));
        assert!(!all.locs.iter().any(|l| l.path.contains('*')), "detect_all no debe devolver * literal: {:?}", all.locs);
    }
}
