//! Deteccion profunda de AppID, carpetas de emuladores (GSE/Goldberg, CODEX, RUNE, SkidRow, TENOKE)
//! y archivos locales de Steam oficial.

use crate::framegen::lossless::{parse_steam_library_paths, parse_vdf_kv};
use crate::saves::SaveEnv;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::{DirEntry, WalkDir};

/// Origen de progreso de logros en disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeKind {
    /// `achievements.json` de Goldberg / GSE.
    GseJson,
    /// `achievements.ini` / `achiev.ini` / `achieve.dat` (RUNE, CODEX, SkidRow, SmartSteamEmu, ALI213).
    Ini,
    /// `UserGameStats_<uid>_<appid>.bin` de Steam oficial (Binary VDF).
    SteamUserStatsBin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeSource {
    pub path: PathBuf,
    pub kind: RuntimeKind,
    pub source_label: &'static str,
}

/// Indice ligero de juegos con logros presentes en disco (Steam oficial + carpetas de emuladores).
#[derive(Debug, Clone, Default)]
pub struct LocalSteamIndex {
    /// `(app_id, name, install_dir)` leidos de `appmanifest_*.acf`.
    pub manifests: Vec<(String, String, String)>,
    /// AppIDs que tienen `UserGameStats_*_<appid>.bin` en Steam.
    pub steam_stat_apps: Vec<String>,
    /// AppIDs que tienen archivo de logros en `GSE Saves`, `Goldberg`, `RUNE`, `CODEX` o `SkidRow`.
    pub emu_save_apps: Vec<String>,
}

/// Profundidad maxima al recorrer carpetas de juego (p. ej. Unreal `Engine/Binaries/ThirdParty/Steamworks/SteamvXXX/Win64/steam_settings/steam_appid.txt` llega a 8+).
const GAME_SCAN_MAX_DEPTH: usize = 10;

const SKIP_DIRS: &[&str] = &[
    "paks",
    "content",
    "assets",
    "shadercache",
    "movies",
    "videos",
    "audio",
    "sound",
    "textures",
    "node_modules",
    ".git",
    "__pycache__",
];

fn should_descend(entry: &DirEntry) -> bool {
    if entry.depth() == 0 || !entry.file_type().is_dir() {
        return true;
    }
    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
    !SKIP_DIRS.iter().any(|&s| s == name)
}

fn is_low_priority_path(rel_lower: &str) -> bool {
    rel_lower.contains("\\tools\\")
        || rel_lower.contains("/tools/")
        || rel_lower.contains("\\moduploader\\")
        || rel_lower.contains("/moduploader/")
        || rel_lower.contains("\\redist\\")
        || rel_lower.contains("/redist/")
        || rel_lower.contains("\\extras\\")
        || rel_lower.contains("/extras/")
        || rel_lower.starts_with("tools\\")
        || rel_lower.starts_with("tools/")
        || rel_lower.starts_with("redist\\")
        || rel_lower.starts_with("redist/")
}

/// Valida y extrae un AppID numerico positivo de `steam_appid.txt` (tolera NUL, BOM y espacios).
pub fn parse_appid_txt(s: &str) -> Option<String> {
    let cleaned = s.replace('\0', "").replace('\u{feff}', "");
    for line in cleaned.lines() {
        let t = line.trim();
        if !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(n) = t.parse::<u64>() {
                if n > 0 {
                    return Some(n.to_string());
                }
            }
        }
    }
    None
}

/// Extrae `AppId=...` (CODEX, RUNE, FLT, SmartSteamEmu, ALI213), `RealAppId=...` (`OnlineFix.ini`) o `id = ...` (`tenoke.ini`).
pub fn parse_emu_ini_appid(s: &str) -> Option<String> {
    let cleaned = s.replace('\0', "").replace('\u{feff}', "");
    let mut section = String::new();
    let mut fallback: Option<String> = None;
    for raw in cleaned.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let key = k.trim().to_ascii_lowercase();
        let is_real_appid = key == "realappid";
        let is_appid_key = is_real_appid
            || key == "appid"
            || key == "app_id"
            || (key == "id" && (section.is_empty() || section == "tenoke"));
        if !is_appid_key {
            continue;
        }
        // Quitar comentarios inline fuera de comillas (`id = 2864560 # Rune Factory`)
        let val_no_comment = v.split(['#', ';']).next().unwrap_or(v);
        let val = val_no_comment.trim().trim_matches('"').trim_matches('\'').trim();
        if !val.is_empty() && val.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(n) = val.parse::<u64>() {
                if n > 0 {
                    if is_real_appid {
                        return Some(n.to_string());
                    }
                    if fallback.is_none() {
                        fallback = Some(n.to_string());
                    }
                }
            }
        }
    }
    fallback
}

/// Extrae `(appid, name, installdir)` de un `appmanifest_<appid>.acf`.
pub fn parse_appmanifest_meta(acf: &str) -> Option<(String, String, String)> {
    let mut appid = None;
    let mut name = None;
    let mut installdir = None;
    for line in acf.lines() {
        let Some((k, v)) = parse_vdf_kv(line) else { continue };
        let clean = v.replace("\\\\", "\\");
        let kl = k.to_ascii_lowercase();
        if kl == "appid" && appid.is_none() {
            appid = parse_appid_txt(&clean);
        } else if kl == "name" && name.is_none() && !clean.trim().is_empty() {
            name = Some(clean.trim().to_string());
        } else if kl == "installdir" && installdir.is_none() && !clean.trim().is_empty() {
            installdir = Some(clean.trim().to_string());
        }
        if appid.is_some() && name.is_some() && installdir.is_some() {
            break;
        }
    }
    Some((appid?, name.unwrap_or_default(), installdir?))
}

/// Busca un archivo en un directorio ignorando mayusculas/minusculas en su nombre.
fn find_file_ci(dir: &Path, target_lower: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_file()
            && e.file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(target_lower))
        {
            return Some(p);
        }
    }
    None
}

/// Busca un subdirectorio en `dir` ignorando mayusculas/minusculas.
fn find_dir_ci(dir: &Path, target_lower: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir()
            && e.file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(target_lower))
        {
            return Some(p);
        }
    }
    None
}

fn read_appid_from_file(path: &Path, is_ini: bool) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let text = super::parsers::decode_text_bytes(&bytes);
    if is_ini {
        parse_emu_ini_appid(&text)
    } else {
        parse_appid_txt(&text)
    }
}

/// Bibliotecas Steam declaradas en `libraryfolders.vdf` (incluyendo `steam_root`).
pub fn steam_library_dirs(steam_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |p: PathBuf| {
        let key = p.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) && p.is_dir() {
            out.push(p);
        }
    };
    let vdf_path = steam_root.join("steamapps").join("libraryfolders.vdf");
    if let Ok(vdf) = fs::read_to_string(&vdf_path) {
        for p in parse_steam_library_paths(&vdf) {
            push(p);
        }
    }
    push(steam_root.to_path_buf());
    out
}

const STEAM_EMU_INIS: &[&str] = &[
    "steam_emu.ini",
    "rune.ini",
    "codex.ini",
    "tenoke.ini",
    "flt.ini",
    "smartsteamemu.ini",
    "ali213.ini",
    "configs.app.ini",
    "onlinefix.ini",
];

fn dir_has_steam_emu_ini(dir: &Path) -> bool {
    STEAM_EMU_INIS.iter().any(|ini| find_file_ci(dir, ini).is_some())
}

/// Resuelve el AppID y la carpeta de instalacion oficial (`steamapps/common/<installdir>`)
/// si `game_dir` esta dentro de una libreria de Steam con su `appmanifest_<appid>.acf`.
fn find_steam_manifest_entry(game_dir: &Path, steam_root: &Path) -> Option<(String, PathBuf)> {
    let g_str = game_dir.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
    for lib in steam_library_dirs(steam_root) {
        let steamapps = lib.join("steamapps");
        let common = steamapps.join("common");
        let c_prefix = format!("{}\\", common.to_string_lossy().to_ascii_lowercase().replace('/', "\\").trim_end_matches('\\'));
        if !g_str.starts_with(&c_prefix) && g_str != c_prefix.trim_end_matches('\\') {
            continue;
        }
        let rel = g_str.strip_prefix(&c_prefix).unwrap_or("");
        let folder_name = rel.split('\\').next().unwrap_or("").trim();
        if folder_name.is_empty() {
            continue;
        }
        let Ok(rd) = fs::read_dir(&steamapps) else { continue };
        for e in rd.flatten() {
            let fname = e.file_name().to_string_lossy().to_ascii_lowercase();
            if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                if let Ok(txt) = fs::read_to_string(e.path()) {
                    if let Some((aid, _, installdir)) = parse_appmanifest_meta(&txt) {
                        if installdir.eq_ignore_ascii_case(folder_name) {
                            return Some((aid, common.join(&installdir)));
                        }
                    }
                }
            }
        }
    }
    None
}

/// Intenta resolver el AppID comparando `game_dir` con `steamapps/common/<installdir>` de Steam.
pub fn find_app_id_from_steam_manifest(game_dir: &Path, steam_root: &Path) -> Option<String> {
    find_steam_manifest_entry(game_dir, steam_root).map(|(aid, _)| aid)
}

/// Devuelve el AppID oficial de Steam si `exe_path` esta dentro de una libreria de Steam
/// con `appmanifest_<appid>.acf` y no tiene `.ini` de emulador junto al ejecutable ni en la raiz del juego.
pub fn find_official_steam_app_id_for_exe(exe_path: &Path, steam_root: &Path) -> Option<String> {
    let exe_dir = exe_path.parent()?;
    if dir_has_steam_emu_ini(exe_dir) {
        return None;
    }
    let (app_id, install_dir) = find_steam_manifest_entry(exe_dir, steam_root)?;
    if install_dir != exe_dir && dir_has_steam_emu_ini(&install_dir) {
        return None;
    }
    Some(app_id)
}

/// Localiza el AppID de un juego en disco (profundidad hasta 7, insensible a mayusculas y con soporte de INI/Steam).
pub fn find_app_id_with_steam(
    game_dir: &Path,
    exe_path: Option<&Path>,
    steam_root: Option<&Path>,
) -> Option<String> {
    // 1. Comprobaciones directas junto al ejecutable y la raiz del juego
    let mut direct_dirs: Vec<PathBuf> = Vec::new();
    if let Some(exe) = exe_path {
        if let Some(parent) = exe.parent() {
            direct_dirs.push(parent.to_path_buf());
        }
    }
    direct_dirs.push(game_dir.to_path_buf());
    if let Some(ss) = find_dir_ci(game_dir, "steam_settings") {
        direct_dirs.push(ss);
    }

    for dir in &direct_dirs {
        if let Some(f) = find_file_ci(dir, "steam_appid.txt") {
            if let Some(id) = read_appid_from_file(&f, false) {
                return Some(id);
            }
        }
    }
    for dir in &direct_dirs {
        for &ini in STEAM_EMU_INIS {
            if let Some(f) = find_file_ci(dir, ini) {
                if let Some(id) = read_appid_from_file(&f, true) {
                    return Some(id);
                }
            }
        }
    }

    // 2. Si vive dentro de una libreria oficial de Steam, leer appmanifest_<appid>.acf
    if let Some(root) = steam_root {
        if let Some(id) = find_app_id_from_steam_manifest(game_dir, root) {
            return Some(id);
        }
    }

    // 3. Busqueda en subcarpetas (Unreal Engine SteamvXXX/Win64, Unity Plugins/x86_64...)
    if !game_dir.is_dir() {
        return None;
    }
    let mut best: Option<(u8, usize, String)> = None;
    for entry in WalkDir::new(game_dir)
        .max_depth(GAME_SCAN_MAX_DEPTH)
        .into_iter()
        .filter_entry(should_descend)
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let fname = entry.file_name().to_string_lossy().to_ascii_lowercase();
        let is_txt = fname == "steam_appid.txt";
        let is_ini = !is_txt && STEAM_EMU_INIS.contains(&fname.as_str());
        if !is_txt && !is_ini {
            continue;
        }
        let Some(id) = read_appid_from_file(entry.path(), is_ini) else {
            continue;
        };
        let rel = entry
            .path()
            .strip_prefix(game_dir)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .to_ascii_lowercase();
        let prio = if is_low_priority_path(&rel) {
            3
        } else if is_txt && (rel.contains("steam_settings") || rel.contains("steamworks") || rel.contains("plugins")) {
            0
        } else if is_txt {
            1
        } else {
            2
        };
        let depth = entry.depth();
        if best
            .as_ref()
            .is_none_or(|(bp, bd, _)| (prio, depth) < (*bp, *bd))
        {
            best = Some((prio, depth, id));
        }
    }
    best.map(|(_, _, id)| id)
}

/// Variante clasica sin ruta de Steam explicita (conserva compatibilidad con llamadas simples).
pub fn find_app_id(game_dir: &Path, exe_path: Option<&Path>) -> Option<String> {
    find_app_id_with_steam(game_dir, exe_path, None)
}

/// Busca el fichero de definiciones de schema (`steam_settings/achievements.json`, insensible a mayusculas).
pub fn find_schema_file(game_dir: &Path) -> Option<PathBuf> {
    if let Some(ss) = find_dir_ci(game_dir, "steam_settings") {
        if let Some(ach) = find_file_ci(&ss, "achievements.json") {
            return Some(ach);
        }
    }
    if !game_dir.is_dir() {
        return None;
    }
    for entry in WalkDir::new(game_dir)
        .max_depth(GAME_SCAN_MAX_DEPTH)
        .into_iter()
        .filter_entry(should_descend)
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_dir()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("steam_settings"))
        {
            if let Some(ach) = find_file_ci(entry.path(), "achievements.json") {
                return Some(ach);
            }
        }
    }
    None
}

/// Busca `tenoke.ini` dentro de la carpeta del juego (profundidad hasta 7).
pub fn find_tenoke_ini(game_dir: &Path) -> Option<PathBuf> {
    if let Some(f) = find_file_ci(game_dir, "tenoke.ini") {
        return Some(f);
    }
    if !game_dir.is_dir() {
        return None;
    }
    for entry in WalkDir::new(game_dir)
        .max_depth(GAME_SCAN_MAX_DEPTH)
        .into_iter()
        .filter_entry(should_descend)
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_file()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("tenoke.ini"))
        {
            return Some(entry.path().to_path_buf());
        }
    }
    None
}

fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

/// Detecta si una `steam_api*.dll` corresponde a Goldberg clásico (1,1–2,0 MB) o GSE/gbe_fork (>= 3,5 MB).
pub fn is_goldberg_dll(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else { return false };
    let len = meta.len();
    if len >= 3_500_000 {
        return true;
    }
    if len < 900_000 {
        return false;
    }
    let Ok(bytes) = fs::read(path) else { return false };
    contains_ascii_ci(&bytes, b"steam_settings")
        || contains_ascii_ci(&bytes, b"Goldberg SteamEmu")
        || contains_ascii_ci(&bytes, b"GSE Saves")
        || contains_ascii_ci(&bytes, b"gbe_fork")
}

/// Comprueba si `dir` ya contiene un `achievements.json` no vacío y parseable con al menos 1 logro.
pub fn has_valid_achievements_json(dir: &Path) -> bool {
    let Some(p) = find_file_ci(dir, "achievements.json") else {
        return false;
    };
    let Ok(meta) = fs::metadata(&p) else { return false };
    if meta.len() <= 2 {
        return false;
    }
    let Ok(bytes) = fs::read(&p) else { return false };
    let txt = super::parsers::decode_text_bytes(&bytes);
    super::parsers::parse_schema_json("0", &txt, None)
        .map(|l| !l.is_empty())
        .unwrap_or(false)
}

/// Indica si el directorio del juego contiene alguna `steam_api.dll`, `steam_api64.dll` u `OnlineFix.ini`.
pub fn has_steam_integration(game_dir: &Path) -> bool {
    if !game_dir.is_dir() {
        return false;
    }
    for entry in WalkDir::new(game_dir)
        .max_depth(GAME_SCAN_MAX_DEPTH)
        .into_iter()
        .filter_entry(should_descend)
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == "steam_api64.dll" || name == "steam_api.dll" || name == "onlinefix.ini" {
            let rel = entry
                .path()
                .strip_prefix(game_dir)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .to_ascii_lowercase();
            if !is_low_priority_path(&rel) {
                return true;
            }
        }
    }
    false
}

/// Devuelve todas las carpetas `steam_settings` de un juego Goldberg/GSE que necesitan inyección
/// de `achievements.json` (porque falta, está vacío de 0 bytes o corrupto).
pub fn find_gse_injection_targets(game_dir: &Path) -> Vec<PathBuf> {
    if !game_dir.is_dir() {
        return Vec::new();
    }
    let mut settings_dirs: Vec<PathBuf> = Vec::new();
    let mut gse_dll_dirs: Vec<PathBuf> = Vec::new();

    for entry in WalkDir::new(game_dir)
        .max_depth(GAME_SCAN_MAX_DEPTH)
        .into_iter()
        .filter_entry(should_descend)
        .filter_map(|e| e.ok())
    {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if entry.file_type().is_dir() && name == "steam_settings" {
            let rel = entry
                .path()
                .strip_prefix(game_dir)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .to_ascii_lowercase();
            if !is_low_priority_path(&rel) {
                settings_dirs.push(entry.path().to_path_buf());
            }
        } else if entry.file_type().is_file() && (name == "steam_api64.dll" || name == "steam_api.dll") {
            let rel = entry
                .path()
                .strip_prefix(game_dir)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .to_ascii_lowercase();
            if !is_low_priority_path(&rel) && is_goldberg_dll(entry.path()) {
                if let Some(p) = entry.path().parent() {
                    gse_dll_dirs.push(p.to_path_buf());
                }
            }
        }
    }

    let mut targets: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |p: PathBuf| {
        let key = p.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            targets.push(p);
        }
    };

    // 1. Priorizar carpetas `steam_settings` situadas junto a una DLL de Goldberg/GSE.
    for dll_dir in &gse_dll_dirs {
        let candidate = find_dir_ci(dll_dir, "steam_settings").unwrap_or_else(|| dll_dir.join("steam_settings"));
        if !has_valid_achievements_json(&candidate) {
            push(candidate);
        }
    }

    // 2. Cualquier otra `steam_settings` con señales de Goldberg clásico o gbe_fork sin `achievements.json` válido.
    for dir in &settings_dirs {
        if has_valid_achievements_json(dir) {
            continue;
        }
        let has_gse_cfg = find_file_ci(dir, "configs.app.ini").is_some()
            || find_file_ci(dir, "configs.user.ini").is_some()
            || find_file_ci(dir, "configs.main.ini").is_some()
            || find_file_ci(dir, "steam_interfaces.txt").is_some()
            || find_file_ci(dir, "offline.txt").is_some()
            || find_file_ci(dir, "disable_networking.txt").is_some()
            || find_file_ci(dir, "dlc.txt").is_some()
            || find_file_ci(dir, "steam_appid.txt").is_some()
            || find_file_ci(dir, "achievements.json").is_some()
            || dir.parent().is_some_and(|p| gse_dll_dirs.iter().any(|d| d == p));
        if has_gse_cfg {
            push(dir.clone());
        }
    }

    targets
}

/// Si el juego usa Goldberg/GSE pero le falta `steam_settings/achievements.json`, devuelve la primera carpeta
/// donde debe escribirse `achievements.json` para que el emulador registre logros en futuras partidas.
pub fn find_gse_injection_target(game_dir: &Path) -> Option<PathBuf> {
    find_gse_injection_targets(game_dir).into_iter().next()
}

/// Busca el esquema binario de Steam (`UserGameStatsSchema_<appid>.bin`), si existe en disco.
pub fn find_steam_schema_bin(app_id: &str, env: &SaveEnv) -> Option<PathBuf> {
    let steam = env.steam.as_ref()?;
    let p = steam
        .join("appcache")
        .join("stats")
        .join(format!("UserGameStatsSchema_{app_id}.bin"));
    p.is_file().then_some(p)
}

/// Busca todos los ficheros de progreso (runtime) conocidos para un AppID en todas las fuentes soportadas.
pub fn find_runtime_sources(app_id: &str, game_dir: &Path, env: &SaveEnv) -> Vec<RuntimeSource> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |path: PathBuf, kind: RuntimeKind, source_label: &'static str| {
        if !path.is_file() {
            return;
        }
        let key = path.to_string_lossy().to_ascii_lowercase();
        if seen.insert(key) {
            out.push(RuntimeSource { path, kind, source_label });
        }
    };

    // 1. Carpetas `steam_settings` dentro del juego (`configs.user.ini` -> `local_save_path`, y `UserData` local)
    if game_dir.is_dir() {
        for entry in WalkDir::new(game_dir)
            .max_depth(GAME_SCAN_MAX_DEPTH)
            .into_iter()
            .filter_entry(should_descend)
            .filter_map(|e| e.ok())
        {
            if !entry.file_type().is_dir() {
                continue;
            }
            let dname = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if dname == "steam_settings" {
                if let Some(ini) = find_file_ci(entry.path(), "configs.user.ini") {
                    if let Ok(bytes) = fs::read(&ini) {
                        let content = super::parsers::decode_text_bytes(&bytes);
                        for raw in content.lines() {
                            let t = raw.trim();
                            if t.is_empty() || t.starts_with('#') || t.starts_with(';') || t.starts_with("//") {
                                continue;
                            }
                            if let Some((k, v)) = t.split_once('=') {
                                let key = k.trim().to_ascii_lowercase();
                                let val = v
                                    .split(['#', ';'])
                                    .next()
                                    .unwrap_or(v)
                                    .trim()
                                    .trim_matches('"')
                                    .trim_matches('\'')
                                    .trim();
                                if val.is_empty() {
                                    continue;
                                }
                                if key == "local_save_path" {
                                    push(game_dir.join(val).join(app_id).join("achievements.json"), RuntimeKind::GseJson, "gse");
                                    if let Some(parent) = entry.path().parent() {
                                        push(parent.join(val).join(app_id).join("achievements.json"), RuntimeKind::GseJson, "gse");
                                    }
                                } else if key == "saves_folder_name" {
                                    push(env.appdata.join(val).join(app_id).join("achievements.json"), RuntimeKind::GseJson, "gse");
                                }
                            }
                        }
                    }
                }
            } else if dname == "userdata" {
                if let Ok(users) = fs::read_dir(entry.path()) {
                    for u in users.flatten() {
                        if u.path().is_dir() {
                            push(u.path().join(app_id).join("achievements.json"), RuntimeKind::GseJson, "gse");
                        }
                    }
                }
            }
        }
        // Carpetas locales habituales en la raiz del juego
        push(game_dir.join("saves").join(app_id).join("achievements.json"), RuntimeKind::GseJson, "gse");
        push(game_dir.join("GSE Saves").join(app_id).join("achievements.json"), RuntimeKind::GseJson, "gse");
    }

    // 2. GSE / Goldberg en %APPDATA%
    push(env.appdata.join("GSE Saves").join(app_id).join("achievements.json"), RuntimeKind::GseJson, "gse");
    push(env.appdata.join("Goldberg SteamEmu Saves").join(app_id).join("achievements.json"), RuntimeKind::GseJson, "goldberg");

    // 3. RUNE y CODEX en C:\Users\Public\Documents\Steam y %APPDATA%\Steam
    let pub_steam = env.public.join("Documents").join("Steam");
    push(pub_steam.join("RUNE").join(app_id).join("achievements.ini"), RuntimeKind::Ini, "rune");
    push(pub_steam.join("CODEX").join(app_id).join("achievements.ini"), RuntimeKind::Ini, "codex");
    push(env.appdata.join("Steam").join("RUNE").join(app_id).join("achievements.ini"), RuntimeKind::Ini, "rune");
    push(env.appdata.join("Steam").join("CODEX").join(app_id).join("achievements.ini"), RuntimeKind::Ini, "codex");

    // 4. SkidRow / SmartSteamEmu / EMPRESS
    let skid = env.documents.join("SkidRow").join(app_id);
    push(skid.join("SteamEmu").join("UserStats").join("achiev.ini"), RuntimeKind::Ini, "skidrow");
    push(skid.join("achieve.dat"), RuntimeKind::Ini, "skidrow");
    let sse = env.appdata.join("SmartSteamEmu").join(app_id);
    push(sse.join("achievements.ini"), RuntimeKind::Ini, "sse");
    push(sse.join("UserStats").join("achiev.ini"), RuntimeKind::Ini, "sse");
    push(env.public.join("Documents").join("EMPRESS").join(app_id).join("remote").join(app_id).join("achievements.json"), RuntimeKind::GseJson, "empress");
    push(env.appdata.join("EMPRESS").join(app_id).join("achievements.json"), RuntimeKind::GseJson, "empress");

    // 5. Steam oficial: <steam>/appcache/stats/UserGameStats_<account>_<appid>.bin
    if let Some(steam) = &env.steam {
        let stats_dir = steam.join("appcache").join("stats");
        let suffix = format!("_{app_id}.bin");
        if let Ok(rd) = fs::read_dir(&stats_dir) {
            let mut bins: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                            n.starts_with("UserGameStats_")
                                && !n.starts_with("UserGameStatsSchema_")
                                && n.ends_with(&suffix)
                        })
                })
                .collect();
            bins.sort();
            for b in bins {
                push(b, RuntimeKind::SteamUserStatsBin, "steam");
            }
        }
    }

    out
}

/// Variante simple para compatibilidad (`SaveEnv::from_env()`).
pub fn find_runtime_files(app_id: &str, game_dir: &Path) -> Vec<PathBuf> {
    let env = SaveEnv::from_env();
    find_runtime_sources(app_id, game_dir, &env)
        .into_iter()
        .map(|s| s.path)
        .collect()
}

/// Construye un indice rapido (solo listados de carpeta y `.acf`) de juegos con datos de Steam/emulador en este PC.
pub fn scan_local_steam_index(env: &SaveEnv) -> LocalSteamIndex {
    let mut idx = LocalSteamIndex::default();
    let mut seen_steam = HashSet::new();
    let mut seen_emu = HashSet::new();

    if let Some(steam) = &env.steam {
        for lib in steam_library_dirs(steam) {
            let steamapps = lib.join("steamapps");
            if let Ok(rd) = fs::read_dir(&steamapps) {
                for e in rd.flatten() {
                    let fname = e.file_name().to_string_lossy().to_ascii_lowercase();
                    if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                        if let Ok(txt) = fs::read_to_string(e.path()) {
                            if let Some(meta) = parse_appmanifest_meta(&txt) {
                                idx.manifests.push(meta);
                            }
                        }
                    }
                }
            }
        }
        let stats_dir = steam.join("appcache").join("stats");
        if let Ok(rd) = fs::read_dir(&stats_dir) {
            for e in rd.flatten() {
                let fname = e.file_name().to_string_lossy().to_string();
                if let Some(rest) = fname
                    .strip_prefix("UserGameStats_")
                    .and_then(|r| r.strip_suffix(".bin"))
                {
                    if !fname.starts_with("UserGameStatsSchema_") {
                        if let Some((_, aid)) = rest.rsplit_once('_') {
                            if !aid.is_empty() && aid.bytes().all(|b| b.is_ascii_digit()) && seen_steam.insert(aid.to_string()) {
                                idx.steam_stat_apps.push(aid.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    let collect_dir = |base: &Path, filename_candidates: &[&str], out: &mut Vec<String>, seen: &mut HashSet<String>| {
        let Ok(rd) = fs::read_dir(base) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let aid = e.file_name().to_string_lossy().to_string();
            if aid.is_empty() || !aid.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let has_file = filename_candidates.iter().any(|rel| p.join(rel).is_file());
            if has_file && seen.insert(aid.clone()) {
                out.push(aid);
            }
        }
    };

    collect_dir(&env.appdata.join("GSE Saves"), &["achievements.json"], &mut idx.emu_save_apps, &mut seen_emu);
    collect_dir(&env.appdata.join("Goldberg SteamEmu Saves"), &["achievements.json"], &mut idx.emu_save_apps, &mut seen_emu);
    let pub_steam = env.public.join("Documents").join("Steam");
    collect_dir(&pub_steam.join("RUNE"), &["achievements.ini"], &mut idx.emu_save_apps, &mut seen_emu);
    collect_dir(&pub_steam.join("CODEX"), &["achievements.ini"], &mut idx.emu_save_apps, &mut seen_emu);
    collect_dir(&env.appdata.join("Steam").join("RUNE"), &["achievements.ini"], &mut idx.emu_save_apps, &mut seen_emu);
    collect_dir(&env.appdata.join("Steam").join("CODEX"), &["achievements.ini"], &mut idx.emu_save_apps, &mut seen_emu);
    collect_dir(&env.documents.join("SkidRow"), &["SteamEmu/UserStats/achiev.ini", "achieve.dat"], &mut idx.emu_save_apps, &mut seen_emu);

    idx
}

/// Clasifica un juego en uno de los cuatro grupos segun su integracion de Steamworks.
pub fn classify_game(game_dir: &Path, exe_path: Option<&Path>) -> super::GameDetection {
    let mut dll_state = "missing".to_string();
    let mut has_dll = false;
    let mut is_valve = false;
    let mut is_emu = false;

    if game_dir.is_dir() {
        for entry in WalkDir::new(game_dir)
            .max_depth(GAME_SCAN_MAX_DEPTH)
            .into_iter()
            .filter_entry(should_descend)
            .filter_map(|e| e.ok())
        {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name == "steam_api64.dll" || name == "steam_api.dll" {
                has_dll = true;
                if is_goldberg_dll(entry.path()) {
                    is_emu = true;
                    dll_state = "emulator".to_string();
                } else if let Ok(meta) = entry.metadata() {
                    let size = meta.len();
                    if size <= 900 * 1024 {
                        is_valve = true;
                        dll_state = "valve".to_string();
                    } else {
                        dll_state = "unknown".to_string();
                    }
                }
                break;
            }
        }
    }

    let has_settings = find_dir_ci(game_dir, "steam_settings").is_some()
        || (game_dir.is_dir()
            && WalkDir::new(game_dir)
                .max_depth(GAME_SCAN_MAX_DEPTH)
                .into_iter()
                .filter_entry(should_descend)
                .filter_map(|e| e.ok())
                .any(|e| {
                    e.file_type().is_dir()
                        && e.file_name()
                            .to_str()
                            .is_some_and(|n| n.eq_ignore_ascii_case("steam_settings"))
                }));

    let app_id = find_app_id(game_dir, exe_path);

    let group = if has_settings || is_emu {
        2
    } else if is_valve {
        1
    } else if has_dll {
        2
    } else {
        4
    };

    super::GameDetection {
        group,
        dll_state,
        calls_steam: has_dll || has_settings,
        has_settings,
        app_id,
    }
}
