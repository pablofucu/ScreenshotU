//! Detector automático de partidas por actividad de sesión: al terminar una partida (o al escanear la última
//! sesión registrada), busca carpetas con archivos nuevos o modificados durante `[start_ms, end_ms]` en las
//! ubicaciones habituales de Windows (AppData, LocalLow, Documentos, Saved Games, Steam/userdata, Public y
//! carpeta del juego), descarta ruido del sistema y puntúa las candidatas más probables para sugerirlas en 1 clic.
use super::{glob, literal_prefix, path_key, place_name, LocKind, SaveEnv};
use crate::games::norm_key;
use anyhow::Result;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// Migración que crea las tablas de sugerencias detectadas por sesión y rutas ignoradas globalmente.
pub const SCHEMA: &str = r#"
CREATE TABLE save_suggestions (
    game_id     TEXT NOT NULL,
    path        TEXT NOT NULL,
    place       TEXT NOT NULL,
    score       INTEGER NOT NULL DEFAULT 0,
    reason      TEXT NOT NULL DEFAULT '',
    files       INTEGER NOT NULL DEFAULT 0,
    size        INTEGER NOT NULL DEFAULT 0,
    modified_ms INTEGER NOT NULL DEFAULT 0,
    detected_ms INTEGER NOT NULL DEFAULT 0,
    dismissed   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (game_id, path)
);
CREATE TABLE save_ignore (
    path       TEXT PRIMARY KEY,
    created_ms INTEGER NOT NULL DEFAULT 0
);
"#;

/// Máximo de entradas recorridas por raíz para que el escaneo tarde pocos milisegundos.
const ROOT_ENTRY_CAP: usize = 25_000;
/// Tamaño máximo de archivo a considerar como posible partida (100 MB).
const MAX_SAVE_FILE_BYTES: u64 = 100 * 1024 * 1024;
/// Máximo de sugerencias devueltas por sesión.
const MAX_SUGGESTIONS: usize = 5;
/// Puntuación mínima para proponer una carpeta.
const MIN_SCORE: i32 = 30;

/// Carpetas de primer nivel de aplicaciones/sistema que nunca son partidas de un juego.
const SKIP_TOP_DIRS: &[&str] = &[
    "microsoft", "windows", "google", "mozilla", "bravesoftware", "chromium", "edge", "discord", "spotify",
    "nvidia", "nvidia corporation", "amd", "intel", "temp", "tmp", "packages", "crashdumps", "d3dscache",
    "programs", "npm", "npm-cache", "pip", "cargo", "rustup", "vscode", "code", "git", "github", "electron",
    "node", "adobe", "apple", "apple computer", "oracle", "jetbrains", "docker", "tailscale", "obs-studio",
    "obs", "telegram desktop", "whatsapp", "slack", "zoom", "teams", "onedrive", "dropbox", "icloud",
    "visor", "antigravity", "pnpm", "yarn", "cache", "caches", "logs", "thumbnails", "fontconfig",
    "squirreltemp", "elevateddiagnostics", "com.squirrel", "cef", "webview2", "ebwebview", "cursor",
    "claude", "openai", "python", "go", "uv", "bun", "deno", "steam", "epicgameslauncher", "gog.com",
    "ubisoft game launcher", "ea desktop", "origin", "battle.net", "riot games", "razer", "logitech",
    "corsair", "steelseries", "wallpaper_engine", "lossless scaling", "magpie", "apollo", "sunshine",
];

/// Segmentos de carpeta de caché, logs o temporales que se descartan a cualquier profundidad.
const SKIP_DIR_SEGMENTS: &[&str] = &[
    "cache", "caches", "shadercache", "shader_cache", "d3dscache", "dxvk", "vkcache", "pipelinecache",
    "gpu_cache", "gpucache", "code cache", "crash", "crashes", "crashdumps", "logs", "log", "temp", "tmp",
    "thumbnails", "htmlcache", "webcache", "telemetry", "analytics", "node_modules", ".git", "depcache",
    "blob_storage", "service worker", "indexeddb_cache", "dawnCache", "dawncache", "grshadercache",
    "appcache", "httpcache", "downloads", "depotcache", "steamapps", "redist", "_commonredist",
];

/// Extensiones que casi nunca son partidas guardadas.
const SKIP_EXTS: &[&str] = &[
    "log", "tmp", "temp", "dmp", "mdmp", "etl", "lock", "lck", "pid", "cache", "dxvk-cache", "toc",
    "pak", "exe", "dll", "pdb", "ico", "lnk", "msi", "cab", "cat", "sys", "drv", "bak", "part", "crdownload",
];

/// Extensiones típicas de partidas guardadas.
const SAVE_EXTS: &[&str] = &[
    "sav", "save", "dat", "bin", "sl2", "rvdata2", "rvdata", "rxdata", "ksd", "lsd", "json", "xml",
    "sol", "srm", "mc", "prof", "profile", "usf", "gds", "qst", "slot", "rpgsave", "rmmzsave", "es3",
    "bkp", "vdf", "ini", "cfg", "db", "sqlite", "sqlite3", "txt", "sv", "sav0", "sav1", "sav2",
];

/// Nombres de carpeta que indican partidas guardadas.
const SAVE_DIR_TOKENS: &[&str] = &[
    "save", "saves", "savedata", "save_data", "savegame", "savegames", "saved games", "saved",
    "slot", "slots", "profile", "profiles", "remote", "userdata", "progress",
];

/// Palabras demasiado genéricas para sumar puntos por coincidencia con el nombre del juego.
const GENERIC_TOKENS: &[&str] = &[
    "the", "and", "for", "with", "from", "game", "games", "edition", "definitive", "complete",
    "remastered", "hd", "deluxe", "ultimate", "demo", "win64", "win32", "bin", "binaries", "data",
    "shipping", "release", "client", "launcher", "play", "start", "app", "steam", "windows", "pc",
    "del", "las", "los", "una", "uno", "con", "por", "para",
];

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SaveSuggestion {
    pub path: String,
    pub place: String,
    pub score: i32,
    pub reason: String,
    pub files: usize,
    pub size: u64,
    pub modified_ms: i64,
    pub detected_ms: i64,
}

#[derive(Clone, Copy)]
struct ScanRoot<'a> {
    path: &'a Path,
    max_depth: usize,
    high_signal: bool,
    filter_top: bool,
    /// Profundidad mínima relativa a esta raíz para proponer o colapsar una carpeta (1 = subcarpeta directa).
    min_rel_depth: usize,
}

fn is_skipped_top(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    SKIP_TOP_DIRS.contains(&low.as_str()) || low.starts_with('.')
}

fn is_skipped_segment(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    SKIP_DIR_SEGMENTS.iter().any(|s| low == s.to_ascii_lowercase()) || low.ends_with("cache") || low.starts_with('.')
}

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Extrae tokens significativos del nombre del juego, ejecutable y carpeta de instalación.
fn game_tokens(game_name: &str, exe: Option<&Path>) -> (Vec<String>, Vec<String>) {
    let mut full_keys: Vec<String> = Vec::new();
    let mut words: Vec<String> = Vec::new();

    let mut add_source = |s: &str| {
        let nk = norm_key(s);
        if !nk.is_empty() && !GENERIC_TOKENS.contains(&nk.as_str()) {
            if (nk.is_ascii() && nk.len() >= 4) || (!nk.is_ascii() && nk.chars().count() >= 2) {
                if !full_keys.contains(&nk) {
                    full_keys.push(nk);
                }
            }
        }
        for part in s.split(|c: char| !c.is_alphanumeric()) {
            let low = part.to_lowercase();
            let ok_len = if low.is_ascii() { low.len() >= 4 } else { low.chars().count() >= 2 };
            if ok_len && !GENERIC_TOKENS.contains(&low.as_str()) && !words.contains(&low) {
                words.push(low);
            }
        }
    };

    add_source(game_name);
    if let Some(x) = exe {
        if let Some(stem) = x.file_stem().and_then(|s| s.to_str()) {
            add_source(stem);
        }
        if let Some(dir) = x.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()) {
            add_source(dir);
        }
    }
    (full_keys, words)
}

fn is_covered_by_any(dir: &Path, patterns: &[String]) -> bool {
    let d_key = path_key(&dir.to_string_lossy());
    patterns.iter().any(|p| {
        let p_key = path_key(p);
        if d_key == p_key || d_key.starts_with(&format!("{p_key}/")) {
            return true;
        }
        if glob::has_magic(p) {
            let pref = literal_prefix(p);
            if !pref.as_os_str().is_empty() && glob::inside_or_same(dir, &pref) {
                return true;
            }
        }
        false
    })
}

struct DirHit {
    root_idx: usize,
    mod_files: usize,
    save_ext_files: usize,
    total_size: u64,
    latest_ms: i64,
}

/// Escanea las carpetas habituales de partidas buscando archivos modificados durante `[start_ms, end_ms]`.
pub fn scan_session(
    game_name: &str,
    exe: Option<&Path>,
    env: &SaveEnv,
    start_ms: i64,
    end_ms: i64,
    known_paths: &[String],
    ignored_paths: &[String],
    detected_ms: i64,
) -> Vec<SaveSuggestion> {
    if end_ms <= 0 || start_ms <= 0 || end_ms < start_ms {
        return Vec::new();
    }
    let win_start = start_ms.saturating_sub(2_000);
    let win_end = end_ms.saturating_add(5_000);

    let local_low = env.home.join("AppData/LocalLow");
    let saved_games = env.home.join("Saved Games");
    let my_games = env.documents.join("My Games");
    let public_docs = env.public.join("Documents");
    let steam_userdata = env.steam.as_ref().map(|s| s.join("userdata"));
    let game_dir = exe.and_then(Path::parent).map(Path::to_path_buf);

    let mut roots: Vec<ScanRoot> = vec![
        ScanRoot { path: &local_low, max_depth: 5, high_signal: true, filter_top: true, min_rel_depth: 1 },
        ScanRoot { path: &saved_games, max_depth: 5, high_signal: true, filter_top: true, min_rel_depth: 1 },
        ScanRoot { path: &my_games, max_depth: 5, high_signal: true, filter_top: false, min_rel_depth: 1 },
        ScanRoot { path: &env.appdata, max_depth: 5, high_signal: false, filter_top: true, min_rel_depth: 1 },
        ScanRoot { path: &env.local_appdata, max_depth: 5, high_signal: false, filter_top: true, min_rel_depth: 1 },
        ScanRoot { path: &env.documents, max_depth: 4, high_signal: false, filter_top: true, min_rel_depth: 1 },
        ScanRoot { path: &public_docs, max_depth: 5, high_signal: false, filter_top: true, min_rel_depth: 1 },
    ];
    if let Some(ref su) = steam_userdata {
        roots.push(ScanRoot { path: su, max_depth: 5, high_signal: true, filter_top: false, min_rel_depth: 2 });
    }
    if let Some(ref gd) = game_dir {
        roots.push(ScanRoot { path: gd, max_depth: 4, high_signal: true, filter_top: false, min_rel_depth: 1 });
    }

    let mut excluded: Vec<String> = Vec::with_capacity(known_paths.len() + ignored_paths.len());
    excluded.extend(known_paths.iter().cloned());
    excluded.extend(ignored_paths.iter().cloned());

    let mut hits: BTreeMap<PathBuf, DirHit> = BTreeMap::new();
    let mut visited_dirs: HashSet<String> = HashSet::new();

    for (root_idx, root) in roots.iter().enumerate() {
        if !root.path.is_dir() {
            continue;
        }
        let mut count = 0usize;
        let walker = WalkDir::new(root.path).min_depth(1).max_depth(root.max_depth).follow_links(false);
        let mut it = walker.into_iter();
        while let Some(entry) = it.next() {
            count += 1;
            if count > ROOT_ENTRY_CAP {
                break;
            }
            let Ok(e) = entry else { continue };
            let depth = e.depth();
            let name = e.file_name().to_string_lossy();

            if e.file_type().is_dir() {
                // Evitar recorrer My Games dos veces (ya tiene su propia raíz de alta señal).
                if root.path == env.documents && depth == 1 && name.eq_ignore_ascii_case("My Games") {
                    it.skip_current_dir();
                    continue;
                }
                if (depth == 1 && root.filter_top && is_skipped_top(&name)) || is_skipped_segment(&name) {
                    it.skip_current_dir();
                    continue;
                }
                if is_covered_by_any(e.path(), &excluded) {
                    it.skip_current_dir();
                    continue;
                }
                let dk = path_key(&e.path().to_string_lossy());
                if !visited_dirs.insert(dk) {
                    it.skip_current_dir();
                    continue;
                }
                continue;
            }

            if !e.file_type().is_file() {
                continue;
            }
            let ext = ext_of(e.path());
            if SKIP_EXTS.contains(&ext.as_str()) {
                continue;
            }
            let Ok(md) = e.metadata() else { continue };
            if md.len() == 0 || md.len() > MAX_SAVE_FILE_BYTES {
                continue;
            }
            let mtime = crate::scan::mtime_ms(&md);
            if mtime < win_start || mtime > win_end {
                continue;
            }
            let Some(parent) = e.path().parent() else { continue };
            let rel_depth = parent.strip_prefix(root.path).map(|r| r.components().count()).unwrap_or(0);
            if rel_depth < root.min_rel_depth {
                continue;
            }
            if is_covered_by_any(parent, &excluded) {
                continue;
            }

            let is_save_ext = SAVE_EXTS.contains(&ext.as_str()) || ext.is_empty();
            let h = hits.entry(parent.to_path_buf()).or_insert(DirHit {
                root_idx,
                mod_files: 0,
                save_ext_files: 0,
                total_size: 0,
                latest_ms: 0,
            });
            h.mod_files += 1;
            if is_save_ext {
                h.save_ext_files += 1;
            }
            h.total_size = h.total_size.saturating_add(md.len());
            h.latest_ms = h.latest_ms.max(mtime);
        }
    }

    if hits.is_empty() {
        return Vec::new();
    }

    // Colapsar carpetas hijas dentro de una carpeta padre que también tuvo actividad (ej. SaveData/slot1 y SaveData/slot2 -> SaveData).
    let dirs: Vec<PathBuf> = hits.keys().cloned().collect();
    let mut collapsed: BTreeMap<PathBuf, DirHit> = BTreeMap::new();
    for d in dirs {
        let Some(hit) = hits.remove(&d) else { continue };
        let root = &roots[hit.root_idx];
        // Si un ancestro de `d` (con profundidad >= min_rel_depth) ya está en `collapsed`, fusionar en ese ancestro.
        let mut target = d.clone();
        for anc in d.ancestors().skip(1) {
            let Ok(rel) = anc.strip_prefix(root.path) else { break };
            if rel.components().count() < root.min_rel_depth {
                break;
            }
            if collapsed.contains_key(anc) {
                target = anc.to_path_buf();
                break;
            }
        }
        let entry = collapsed.entry(target).or_insert(DirHit {
            root_idx: hit.root_idx,
            mod_files: 0,
            save_ext_files: 0,
            total_size: 0,
            latest_ms: 0,
        });
        entry.mod_files += hit.mod_files;
        entry.save_ext_files += hit.save_ext_files;
        entry.total_size = entry.total_size.saturating_add(hit.total_size);
        entry.latest_ms = entry.latest_ms.max(hit.latest_ms);
    }

    let (full_keys, words) = game_tokens(game_name, exe);
    let mut out: Vec<SaveSuggestion> = Vec::new();

    for (dir, hit) in collapsed {
        let root = &roots[hit.root_idx];
        let rel_str = dir.strip_prefix(root.path).unwrap_or(&dir).to_string_lossy().replace('\\', "/");
        let segs: Vec<String> = rel_str.split('/').filter(|s| !s.is_empty()).map(str::to_string).collect();
        let norm_segs: Vec<String> = segs.iter().map(|s| norm_key(s)).collect();
        let low_segs: Vec<String> = segs.iter().map(|s| s.to_lowercase()).collect();

        let name_match = norm_segs.iter().any(|ns| {
            full_keys.iter().any(|fk| ns == fk || ns.contains(fk) || (ns.len() >= 4 && fk.contains(ns)))
        }) || low_segs.iter().any(|ls| words.iter().any(|w| ls.contains(w)));

        let save_dir_match = low_segs.iter().any(|ls| {
            SAVE_DIR_TOKENS.iter().any(|t| ls == t || ls.contains("save"))
        });

        let has_save_ext = hit.save_ext_files > 0;

        let mut score: i32 = 20;
        let mut reasons: Vec<&'static str> = vec!["Modificado en partida"];

        if name_match {
            score += 45;
            reasons.push("coincide con el juego");
        }
        if save_dir_match {
            score += 25;
            reasons.push("carpeta de partidas");
        }
        if has_save_ext {
            score += 15;
        }
        if root.high_signal {
            score += 15;
        }
        if hit.mod_files >= 2 || hit.total_size <= 5 * 1024 * 1024 {
            score += 10;
        }
        if !root.high_signal && !name_match && !save_dir_match {
            score -= 35;
        }

        if score < MIN_SCORE {
            continue;
        }

        let path_str = dir.to_string_lossy().replace('\\', "/");
        let place = place_name(&path_str, LocKind::Path, env, game_dir.as_deref());
        out.push(SaveSuggestion {
            path: path_str,
            place,
            score,
            reason: reasons.join(" · "),
            files: hit.mod_files,
            size: hit.total_size,
            modified_ms: hit.latest_ms,
            detected_ms,
        });
    }

    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| b.modified_ms.cmp(&a.modified_ms)));
    out.truncate(MAX_SUGGESTIONS);
    out
}

/* ---------- persistencia en SQLite ---------- */

/// Carga las sugerencias activas (no descartadas) de un juego, ordenadas por puntuación.
pub fn suggestions_load(c: &Connection, game_id: &str) -> Result<Vec<SaveSuggestion>> {
    let mut st = c.prepare(
        "SELECT path, place, score, reason, files, size, modified_ms, detected_ms
         FROM save_suggestions
         WHERE game_id = ?1 AND dismissed = 0
         ORDER BY score DESC, modified_ms DESC",
    )?;
    let rows = st
        .query_map([game_id], |r| {
            Ok(SaveSuggestion {
                path: r.get(0)?,
                place: r.get(1)?,
                score: r.get(2)?,
                reason: r.get(3)?,
                files: r.get::<_, i64>(4)?.max(0) as usize,
                size: r.get::<_, i64>(5)?.max(0) as u64,
                modified_ms: r.get(6)?,
                detected_ms: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Rutas ya descartadas para este juego + rutas ignoradas globalmente.
pub fn ignored_for_game(c: &Connection, game_id: &str) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    {
        let mut st = c.prepare("SELECT path FROM save_suggestions WHERE game_id = ?1 AND dismissed = 1")?;
        for r in st.query_map([game_id], |r| r.get::<_, String>(0))? {
            out.push(r?);
        }
    }
    {
        let mut st = c.prepare("SELECT path FROM save_ignore")?;
        for r in st.query_map([], |r| r.get::<_, String>(0))? {
            out.push(r?);
        }
    }
    Ok(out)
}

/// Guarda las nuevas sugerencias de un juego (mantiene las descartadas para no repetirlas).
/// Devuelve cuántas sugerencias nuevas o actualizadas quedan activas.
pub fn suggestions_save(c: &Connection, game_id: &str, items: &[SaveSuggestion]) -> Result<usize> {
    let mut saved = 0usize;
    for s in items {
        // Si ya fue descartada para este juego, no resucitarla.
        let dismissed: Option<i64> = c
            .query_row(
                "SELECT dismissed FROM save_suggestions WHERE game_id = ?1 AND lower(replace(path, '\\', '/')) = ?2",
                params![game_id, path_key(&s.path)],
                |r| r.get(0),
            )
            .ok();
        if dismissed == Some(1) {
            continue;
        }
        c.execute(
            "INSERT INTO save_suggestions(game_id, path, place, score, reason, files, size, modified_ms, detected_ms, dismissed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0)
             ON CONFLICT(game_id, path) DO UPDATE SET
                place = excluded.place,
                score = max(save_suggestions.score, excluded.score),
                reason = excluded.reason,
                files = excluded.files,
                size = excluded.size,
                modified_ms = excluded.modified_ms,
                detected_ms = excluded.detected_ms",
            params![
                game_id,
                s.path,
                s.place,
                s.score,
                s.reason,
                s.files as i64,
                s.size as i64,
                s.modified_ms,
                s.detected_ms
            ],
        )?;
        saved += 1;
    }
    Ok(saved)
}

/// Acepta una sugerencia: la añade a `save_paths` (como manual activa) y la elimina de `save_suggestions`.
pub fn suggestion_accept(c: &Connection, game_id: &str, path: &str) -> Result<()> {
    super::row_add_manual(c, game_id, path, LocKind::Path)?;
    c.execute(
        "DELETE FROM save_suggestions WHERE game_id = ?1 AND lower(replace(path, '\\', '/')) = ?2",
        params![game_id, path_key(path)],
    )?;
    Ok(())
}

/// Descarta una sugerencia para este juego (y opcionalmente la ignora globalmente para todos los juegos).
pub fn suggestion_dismiss(c: &Connection, game_id: &str, path: &str, global: bool, now_ms: i64) -> Result<()> {
    c.execute(
        "UPDATE save_suggestions SET dismissed = 1 WHERE game_id = ?1 AND lower(replace(path, '\\', '/')) = ?2",
        params![game_id, path_key(path)],
    )?;
    if global {
        let key = path.replace('\\', "/");
        c.execute(
            "INSERT OR IGNORE INTO save_ignore(path, created_ms) VALUES (?1, ?2)",
            params![key, now_ms],
        )?;
        c.execute(
            "UPDATE save_suggestions SET dismissed = 1 WHERE lower(replace(path, '\\', '/')) = ?1",
            params![path_key(path)],
        )?;
    }
    Ok(())
}

/// Últimas `limit` sesiones registradas en `sessions` para un juego (`(start_ms, end_ms)`), más recientes primero.
pub fn recent_session_windows(c: &Connection, game_id: &str, limit: usize) -> Result<Vec<(i64, i64)>> {
    let mut st = c.prepare(
        "SELECT start_ms, end_ms FROM sessions WHERE game_id = ?1 AND end_ms > start_ms ORDER BY end_ms DESC LIMIT ?2",
    )?;
    let rows = st
        .query_map(params![game_id, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Última sesión registrada en `sessions` para un juego (`(start_ms, end_ms)`).
pub fn last_session_window(c: &Connection, game_id: &str) -> Result<Option<(i64, i64)>> {
    Ok(recent_session_windows(c, game_id, 1)?.into_iter().next())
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
            documents: home.join("Documents"),
            public: home.join("Public"),
            program_data: home.join("ProgramData"),
            win_dir: home.join("Windows"),
            user_name: "yo".into(),
            steam: Some(home.join("Steam")),
        }
    }

    fn touch(p: &Path, bytes: &[u8]) -> i64 {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
        let md = fs::metadata(p).unwrap();
        crate::scan::mtime_ms(&md)
    }

    #[test]
    fn finds_and_scores_session_modified_folders_filtering_noise() {
        let d = tempfile::tempdir().unwrap();
        let e = env(&d.path().join("home"));
        let game_dir = d.path().join("Games/Layton");
        let exe = game_dir.join("LaytonSteam.exe");
        touch(&exe, b"exe");

        // Carpeta real de partidas en LocalLow (nueva, sin estar en Ludusavi).
        let save_file = e.home.join("AppData/LocalLow/LEVEL5 Inc/Layton/SaveData/slot01.sav");
        let t = touch(&save_file, b"savedata-bytes");

        // Ruido que debe descartarse: navegador, caché y archivo .log.
        touch(&e.local_appdata.join("Google/Chrome/User Data/Default/Cookies"), b"abc");
        touch(&e.local_appdata.join("Layton/ShaderCache/pipe.bin"), b"abc");
        touch(&e.appdata.join("RandomApp/app.log"), b"log");

        // Carpeta de app aleatoria sin relación con el juego ni nombre de partidas en Roaming.
        touch(&e.appdata.join("SomeBackgroundTool/state.xyz"), b"12345");

        let found = scan_session(
            "Professor Layton",
            Some(&exe),
            &e,
            t - 10_000,
            t + 10_000,
            &[],
            &[],
            t + 12_000,
        );
        assert_eq!(found.len(), 1, "solo debe sugerir la carpeta de Layton: {found:?}");
        assert!(found[0].path.ends_with("AppData/LocalLow/LEVEL5 Inc/Layton/SaveData"));
        assert!(found[0].score >= 90);
        assert!(found[0].reason.contains("coincide con el juego"));
        assert!(found[0].reason.contains("carpeta de partidas"));

        // Si ya está conocida o ignorada, no vuelve a salir.
        let skipped = scan_session(
            "Professor Layton",
            Some(&exe),
            &e,
            t - 10_000,
            t + 10_000,
            &[found[0].path.clone()],
            &[],
            t + 12_000,
        );
        assert!(skipped.is_empty());
    }

    #[test]
    fn persists_accepts_and_dismisses_suggestions() {
        let db = crate::db::Db::open_memory().unwrap();
        let item = SaveSuggestion {
            path: "C:/Users/yo/AppData/LocalLow/LEVEL5/Layton/SaveData".into(),
            place: "LocalLow › LEVEL5 › Layton › SaveData".into(),
            score: 110,
            reason: "Modificado en partida · coincide con el juego".into(),
            files: 2,
            size: 1024,
            modified_ms: 1000,
            detected_ms: 2000,
        };
        db.with(|c| {
            assert_eq!(suggestions_save(c, "g1", &[item.clone()])?, 1);
            assert_eq!(suggestions_load(c, "g1")?.len(), 1);
            // Aceptar la pasa a save_paths como manual y la quita de sugerencias.
            suggestion_accept(c, "g1", &item.path)?;
            assert!(suggestions_load(c, "g1")?.is_empty());
            let rows = super::super::rows_load(c, "g1")?;
            assert_eq!(rows.len(), 1);
            assert!(rows[0].manual && rows[0].enabled);

            // Descartar globalmente evita que reaparezca en otro juego.
            suggestions_save(c, "g2", &[item.clone()])?;
            suggestion_dismiss(c, "g2", &item.path, true, 3000)?;
            assert!(suggestions_load(c, "g2")?.is_empty());
            let ign = ignored_for_game(c, "g3")?;
            assert!(ign.iter().any(|p| path_key(p) == path_key(&item.path)));
            Ok::<(), anyhow::Error>(())
        })
        .unwrap();
    }
}
