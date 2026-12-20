//! Base de partidas de Ludusavi (<https://github.com/mtkennerly/ludusavi-manifest>, datos de PCGamingWiki).
//!
//! El `manifest.yaml` original pesa unos 18 MB: al descargarlo se resume en un indice JSON con solo lo que
//! sirve en Windows (rutas de archivos y registro, carpetas de instalacion, ejecutables e ids de Steam) y es
//! ese indice el que se carga. Para reconocer un juego se prueba, por este orden: el id de Steam
//! (`steam_appid.txt` junto al juego), el nombre de la carpeta de instalacion, el ejecutable y el nombre.
use super::{LocKind, SaveEnv};
use crate::games::norm_key;
use anyhow::{Context, Result};
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

/// Direccion del manifiesto.
pub const MANIFEST_URL: &str = "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/refs/heads/data/data/manifest.yaml";
/// Indice resumido y sus datos de descarga, dentro de la carpeta de cache.
pub const INDEX_FILE: &str = "ludusavi-index.json";
pub const META_FILE: &str = "ludusavi-meta.json";

/// Ejecutables con nombres tan comunes que no identifican un juego por si solos.
const GENERIC_EXES: &[&str] = &[
    "game.exe", "launcher.exe", "start.exe", "play.exe", "rpg_rt.exe", "nw.exe", "main.exe", "app.exe", "run.exe",
    "setup.exe", "client.exe", "game-win64-shipping.exe", "unitycrashhandler64.exe", "renpy.exe", "lib.exe",
];

/* ---------- formato del manifiesto (solo lo que se usa) ---------- */

#[derive(Deserialize, Default)]
struct RawWhen {
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    store: Option<String>,
}
#[derive(Deserialize, Default)]
struct RawPath {
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    when: Vec<RawWhen>,
}
#[derive(Deserialize, Default)]
struct RawLaunch {
    #[serde(default)]
    when: Vec<RawWhen>,
}
#[derive(Deserialize, Default)]
struct RawSteam {
    #[serde(default)]
    id: Option<u32>,
}
#[derive(Deserialize, Default)]
struct RawId {
    #[serde(default, rename = "steamExtra")]
    steam_extra: Vec<u32>,
}
#[derive(Deserialize, Default)]
struct RawGame {
    #[serde(default)]
    alias: Option<String>,
    #[serde(default)]
    files: BTreeMap<String, Option<RawPath>>,
    #[serde(default)]
    registry: BTreeMap<String, Option<RawPath>>,
    #[serde(default, rename = "installDir")]
    install_dir: BTreeMap<String, IgnoredAny>,
    #[serde(default)]
    launch: BTreeMap<String, Option<Vec<RawLaunch>>>,
    #[serde(default)]
    steam: Option<RawSteam>,
    #[serde(default)]
    id: Option<RawId>,
}

fn for_windows(when: &[RawWhen]) -> bool {
    when.is_empty() || when.iter().any(|w| w.os.as_deref().map(|o| o == "windows").unwrap_or(true))
}

fn is_relative_dot_path(p: &str) -> bool {
    p.starts_with("./") || p.starts_with("../") || p.starts_with(".\\") || p.starts_with("..\\")
}

/// Resuelve cadenas `alias` en el manifiesto hasta profundidad maxima 4, rechazando ciclos.
fn resolve_alias<'a>(
    raw: &'a BTreeMap<String, Option<RawGame>>,
    start_title: &'a str,
    start_game: &'a RawGame,
) -> Option<&'a RawGame> {
    let mut cur = start_game;
    let mut seen = std::collections::HashSet::new();
    seen.insert(start_title);
    for _ in 0..4 {
        let Some(target) = cur.alias.as_deref() else {
            return Some(cur);
        };
        if !seen.insert(target) {
            return None; // ciclo
        }
        let next = raw.get(target).and_then(|o| o.as_ref())?;
        cur = next;
    }
    if cur.alias.is_some() {
        return None; // profundidad > 4
    }
    Some(cur)
}

/* ---------- indice resumido ---------- */

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MPath {
    #[serde(rename = "p")]
    pub path: String,
    #[serde(rename = "t", default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct MEntry {
    #[serde(rename = "n")]
    pub title: String,
    /// Nombres de la carpeta de instalacion.
    #[serde(rename = "i", default, skip_serializing_if = "Vec::is_empty")]
    pub install: Vec<String>,
    /// Ejecutables relativos a la carpeta de instalacion (`bin/juego.exe`), en minusculas.
    #[serde(rename = "l", default, skip_serializing_if = "Vec::is_empty")]
    pub launch: Vec<String>,
    #[serde(rename = "s", default, skip_serializing_if = "Vec::is_empty")]
    pub steam: Vec<u32>,
    #[serde(rename = "f", default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<MPath>,
    #[serde(rename = "r", default, skip_serializing_if = "Vec::is_empty")]
    pub registry: Vec<MPath>,
}

/// Resume el `manifest.yaml`: solo juegos con rutas de Windows (archivos o registro).
pub fn build_index(yaml: &str) -> Result<Vec<MEntry>> {
    let raw: BTreeMap<String, Option<RawGame>> = serde_yaml::from_str(yaml).context("el manifiesto de Ludusavi no se entiende")?;
    let mut out = Vec::new();
    for (title, g_opt) in &raw {
        let Some(g) = g_opt.as_ref() else { continue };
        let Some(resolved) = resolve_alias(&raw, title, g) else { continue };
        let take = |m: &BTreeMap<String, Option<RawPath>>| -> Vec<MPath> {
            m.iter()
                .filter(|(p, _)| !is_relative_dot_path(p))
                .filter_map(|(p, v)| {
                    let v = v.as_ref();
                    let ok = v.map(|v| for_windows(&v.when)).unwrap_or(true);
                    ok.then(|| MPath { path: p.clone(), tags: v.map(|v| v.tags.clone()).unwrap_or_default() })
                })
                .filter(|m| !m.path.contains("<xdg") && !m.path.contains("/Library/") && !m.path.contains("<home>/."))
                .collect()
        };
        let files = if !g.files.is_empty() { take(&g.files) } else { take(&resolved.files) };
        let reg_src = if !g.registry.is_empty() { &g.registry } else { &resolved.registry };
        let registry: Vec<MPath> = take(reg_src)
            .into_iter()
            .filter(|r| r.path.to_uppercase().starts_with("HKEY_CURRENT_USER"))
            .collect();
        if files.is_empty() && registry.is_empty() {
            continue;
        }
        let launch_src = if !g.launch.is_empty() { &g.launch } else { &resolved.launch };
        let launch = launch_src
            .iter()
            .filter(|(_, w)| w.as_ref().map(|v| v.is_empty() || v.iter().any(|l| for_windows(&l.when))).unwrap_or(true))
            .filter_map(|(p, _)| p.strip_prefix("<base>/").map(|s| s.to_lowercase()))
            .filter(|p| p.ends_with(".exe"))
            .collect();
        let install_src = if !g.install_dir.is_empty() { &g.install_dir } else { &resolved.install_dir };
        let mut steam: Vec<u32> = g.steam.as_ref().and_then(|s| s.id).into_iter().collect();
        steam.extend(g.id.as_ref().map(|i| i.steam_extra.clone()).unwrap_or_default());
        if steam.is_empty() {
            steam.extend(resolved.steam.as_ref().and_then(|s| s.id));
            steam.extend(resolved.id.as_ref().map(|i| i.steam_extra.clone()).unwrap_or_default());
        }
        out.push(MEntry {
            title: title.clone(),
            install: install_src.keys().cloned().collect(),
            launch,
            steam,
            files,
            registry,
        });
    }
    Ok(out)
}

/// Busca un manifiesto secundario `.ludusavi.yaml` en la carpeta del juego (o ancestros cercanos al ejecutable).
pub fn find_local_override(name: &str, exe: Option<&Path>) -> Option<(MEntry, PathBuf)> {
    let dir = exe.and_then(Path::parent)?;
    for anc in dir.ancestors().take(4) {
        let p = anc.join(".ludusavi.yaml");
        if !p.is_file() {
            continue;
        }
        let Ok(yaml) = fs::read_to_string(&p) else { continue };
        let Ok(entries) = build_index(&yaml) else { continue };
        if entries.is_empty() {
            continue;
        }
        let name_key = norm_key(name);
        let picked = entries
            .iter()
            .find(|e| norm_key(&e.title) == name_key)
            .cloned()
            .or_else(|| (entries.len() == 1).then(|| entries[0].clone()))?;
        return Some((picked, anc.to_path_buf()));
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct IndexMeta {
    pub etag: Option<String>,
    pub fetched_ms: i64,
    pub games: usize,
}

pub fn save_index(cache_dir: &Path, entries: &[MEntry], meta: &IndexMeta) -> Result<()> {
    fs::create_dir_all(cache_dir)?;
    let tmp = cache_dir.join(format!("{INDEX_FILE}.part"));
    fs::write(&tmp, serde_json::to_vec(entries)?)?;
    fs::rename(&tmp, cache_dir.join(INDEX_FILE))?;
    save_meta(cache_dir, meta)
}

pub fn save_meta(cache_dir: &Path, meta: &IndexMeta) -> Result<()> {
    fs::create_dir_all(cache_dir)?;
    fs::write(cache_dir.join(META_FILE), serde_json::to_vec_pretty(meta)?)?;
    Ok(())
}

pub fn load_meta(cache_dir: &Path) -> Option<IndexMeta> {
    serde_json::from_slice(&fs::read(cache_dir.join(META_FILE)).ok()?).ok()
}

pub fn load_index(cache_dir: &Path) -> Option<Manifest> {
    let bytes = fs::read(cache_dir.join(INDEX_FILE)).ok()?;
    let entries: Vec<MEntry> = serde_json::from_slice(&bytes).ok()?;
    Some(Manifest::new(entries))
}

/* ---------- detección de Steam AppID ---------- */

/// Nombres frecuentes de ficheros `.ini` de emuladores de Steam que declaran `AppId=...`.
const STEAM_EMU_INIS: &[&str] = &[
    "steam_emu.ini",
    "tenoke.ini",
    "rune.ini",
    "codex.ini",
    "flt.ini",
    "ali213.ini",
    "smartsteamemu.ini",
    "cream_api.ini",
    "steam_api.ini",
    "steam_api64.ini",
    "valve.ini",
];

fn parse_appid_txt(p: &Path) -> Option<u32> {
    let txt = fs::read_to_string(p).ok()?;
    let line = txt.trim_start_matches('\u{feff}').lines().map(str::trim).find(|l| !l.is_empty())?;
    line.parse::<u32>().ok().filter(|&id| id > 0)
}

fn parse_appid_ini(p: &Path, allow_bare_id: bool) -> Option<u32> {
    let txt = fs::read_to_string(p).ok()?;
    for raw in txt.trim_start_matches('\u{feff}').lines() {
        let line = raw.split(['#', ';']).next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        let key = k.trim().to_ascii_lowercase();
        if key == "appid" || (allow_bare_id && key == "id") {
            let val = v.trim().trim_matches('"').trim_matches('\'').trim();
            if let Some(id) = val.parse::<u32>().ok().filter(|&id| id > 0) {
                return Some(id);
            }
        }
    }
    None
}

fn acf_kv<'a>(line: &'a str) -> Option<(&'a str, &'a str)> {
    let mut parts = line.split('"');
    let _ = parts.next()?;
    let k = parts.next()?;
    let _ = parts.next()?;
    let v = parts.next()?;
    Some((k, v))
}

fn appid_from_steamapps(install_dir: &Path) -> Option<u32> {
    let folder = install_dir.file_name()?.to_string_lossy();
    let common = install_dir.parent()?;
    if !common.file_name()?.to_string_lossy().eq_ignore_ascii_case("common") {
        return None;
    }
    let steamapps = common.parent()?;
    if !steamapps.file_name()?.to_string_lossy().eq_ignore_ascii_case("steamapps") {
        return None;
    }
    let rd = fs::read_dir(steamapps).ok()?;
    for e in rd.flatten() {
        let fname = e.file_name().to_string_lossy().to_ascii_lowercase();
        if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
            continue;
        }
        let Ok(txt) = fs::read_to_string(e.path()) else { continue };
        let mut matched_dir = false;
        let mut appid: Option<u32> = None;
        for line in txt.lines() {
            let Some((k, v)) = acf_kv(line) else { continue };
            if k.eq_ignore_ascii_case("installdir") && v.eq_ignore_ascii_case(&folder) {
                matched_dir = true;
            } else if k.eq_ignore_ascii_case("appid") {
                appid = v.trim().parse::<u32>().ok().filter(|&id| id > 0);
            }
        }
        if matched_dir {
            if let Some(id) = appid {
                return Some(id);
            }
            if let Some(id) = fname
                .strip_prefix("appmanifest_")
                .and_then(|s| s.strip_suffix(".acf"))
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|&id| id > 0)
            {
                return Some(id);
            }
        }
    }
    None
}

fn parse_onlinefix_ini(p: &Path) -> Option<u32> {
    let txt = fs::read_to_string(p).ok()?;
    let mut real_id: Option<u32> = None;
    let mut fallback_id: Option<u32> = None;
    for raw in txt.trim_start_matches('\u{feff}').lines() {
        let line = raw.split(['#', ';']).next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().trim_matches('"').trim_matches('\'').trim();
        let Some(id) = val.parse::<u32>().ok().filter(|&id| id > 0) else { continue };
        if key == "realappid" {
            real_id = Some(id);
        } else if key == "appid" && id != 480 {
            fallback_id = Some(id);
        }
    }
    real_id.or(fallback_id)
}

/// Configuracion de partidas de `gbe_fork` (`steam_settings/configs.user.ini` seccion `[user::saves]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GbeForkSaves {
    pub local_save_path: Option<PathBuf>,
    pub saves_folder_name: Option<String>,
}

/// Lee `steam_settings/configs.user.ini` buscando `[user::saves]` (`local_save_path` y `saves_folder_name`).
pub fn detect_gbe_fork_saves(exe: &Path) -> Option<GbeForkSaves> {
    let dir = exe.parent()?;
    for a in dir.ancestors().take(6).filter(|a| a.file_name().is_some()) {
        let p = a.join("steam_settings").join("configs.user.ini");
        if !p.is_file() {
            continue;
        }
        let Ok(txt) = fs::read_to_string(&p) else { continue };
        let mut in_saves = false;
        let mut local_save_path: Option<PathBuf> = None;
        let mut saves_folder_name: Option<String> = None;
        for raw in txt.trim_start_matches('\u{feff}').lines() {
            let line = raw.split(['#', ';']).next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                in_saves = line[1..line.len() - 1].trim().eq_ignore_ascii_case("user::saves");
                continue;
            }
            if !in_saves {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().trim_matches('"').trim_matches('\'').trim();
            if val.is_empty() {
                continue;
            }
            if key == "local_save_path" {
                let pb = PathBuf::from(val);
                local_save_path = Some(if pb.is_absolute() { pb } else { a.join(pb) });
            } else if key == "saves_folder_name" {
                saves_folder_name = Some(val.to_string());
            }
        }
        if local_save_path.is_some() || saves_folder_name.is_some() {
            return Some(GbeForkSaves { local_save_path, saves_folder_name });
        }
    }
    None
}

/// Descubre el AppID de Steam a partir del ejecutable:
/// 1) `OnlineFix.ini` / `OnlineFix64.ini` (`RealAppId` sobre `FakeAppId=480`),
/// 2) `steam_appid.txt`, `steam_settings/steam_appid.txt`, `steam_settings/configs.app.ini`,
/// 3) archivos `.ini` habituales de emuladores de Steam (`steam_emu.ini`, `tenoke.ini`, `rune.ini`, etc.),
/// 4) `steamapps/appmanifest_*.acf` verificando `installdir`.
pub fn detect_steam_appid(exe: &Path) -> Option<u32> {
    let dir = exe.parent()?;
    let ancestors: Vec<&Path> = dir.ancestors().take(6).filter(|a| a.file_name().is_some()).collect();
    for a in &ancestors {
        for of in ["OnlineFix.ini", "OnlineFix64.ini"] {
            let p = a.join(of);
            if p.is_file() {
                if let Some(id) = parse_onlinefix_ini(&p) {
                    return Some(id);
                }
            }
        }
        if let Some(id) = parse_appid_txt(&a.join("steam_appid.txt")) {
            return Some(id);
        }
        if let Some(id) = parse_appid_txt(&a.join("steam_settings").join("steam_appid.txt")) {
            return Some(id);
        }
        let cfg_app = a.join("steam_settings").join("configs.app.ini");
        if cfg_app.is_file() {
            if let Some(id) = parse_appid_ini(&cfg_app, false) {
                return Some(id);
            }
        }
        for ini in STEAM_EMU_INIS {
            let p = a.join(ini);
            if p.is_file() {
                if let Some(id) = parse_appid_ini(&p, *ini == "tenoke.ini") {
                    return Some(id);
                }
            }
        }
    }
    for a in &ancestors {
        if let Some(id) = appid_from_steamapps(a) {
            return Some(id);
        }
    }
    None
}

/* ---------- busqueda ---------- */

/// Juego reconocido: entrada, carpeta de instalacion (`<base>`) y como se encontro.
#[derive(Debug, Clone, PartialEq)]
pub struct Match<'a> {
    pub entry: &'a MEntry,
    pub base: PathBuf,
    pub how: &'static str,
    pub steam_id: Option<u32>,
}

pub struct Manifest {
    entries: Vec<MEntry>,
    by_install: HashMap<String, Vec<usize>>,
    by_exe: HashMap<String, Vec<usize>>,
    by_title: HashMap<String, Vec<usize>>,
    by_steam: HashMap<u32, usize>,
}

fn file_of(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

impl Manifest {
    pub fn new(entries: Vec<MEntry>) -> Manifest {
        let (mut by_install, mut by_exe, mut by_title, mut by_steam) = (HashMap::new(), HashMap::<String, Vec<usize>>::new(), HashMap::new(), HashMap::new());
        for (i, e) in entries.iter().enumerate() {
            for d in &e.install {
                by_install.entry(d.to_lowercase()).or_insert_with(Vec::new).push(i);
            }
            for l in &e.launch {
                let v = by_exe.entry(file_of(l).to_string()).or_default();
                if !v.contains(&i) {
                    v.push(i);
                }
            }
            by_title.entry(norm_key(&e.title)).or_insert_with(Vec::new).push(i);
            for s in &e.steam {
                by_steam.entry(*s).or_insert(i);
            }
        }
        Manifest { entries, by_install, by_exe, by_title, by_steam }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn entries(&self) -> &[MEntry] {
        &self.entries
    }

    /// Reconoce un juego por su ejecutable (si lo tiene) y su nombre.
    pub fn find(&self, name: &str, exe: Option<&Path>) -> Option<Match<'_>> {
        let exe_dir = exe.and_then(|e| e.parent());
        let ancestors: Vec<&Path> = exe_dir.map(|d| d.ancestors().take(5).filter(|a| a.file_name().is_some()).collect()).unwrap_or_default();
        let base_for = |e: &MEntry| -> PathBuf {
            ancestors
                .iter()
                .find(|a| e.install.iter().any(|i| a.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(i)).unwrap_or(false)))
                .map(|a| a.to_path_buf())
                .or_else(|| exe.and_then(|x| self.base_by_launch(e, x)))
                .or_else(|| exe_dir.map(Path::to_path_buf))
                .unwrap_or_default()
        };
        let name_key = norm_key(name);
        // 1. Id de Steam (steam_appid.txt, steam_settings, archivos .ini de steam-emu o appmanifest_*.acf).
        if let Some(id) = exe.and_then(detect_steam_appid) {
            if let Some(&i) = self.by_steam.get(&id) {
                let e = &self.entries[i];
                return Some(Match { entry: e, base: base_for(e), how: "id de Steam", steam_id: Some(id) });
            }
        }
        // 2. Carpeta de instalacion (la mas cercana al ejecutable primero).
        for a in &ancestors {
            let Some(dir) = a.file_name().map(|n| n.to_string_lossy().to_lowercase()) else { continue };
            let Some(cands) = self.by_install.get(&dir) else { continue };
            let pick = if cands.len() == 1 {
                Some(cands[0])
            } else {
                cands
                    .iter()
                    .copied()
                    .find(|&i| exe.map(|x| self.base_by_launch(&self.entries[i], x).is_some()).unwrap_or(false))
                    .or_else(|| cands.iter().copied().find(|&i| norm_key(&self.entries[i].title) == name_key))
            };
            if let Some(i) = pick {
                let e = &self.entries[i];
                return Some(Match { entry: e, base: a.to_path_buf(), how: "carpeta del juego", steam_id: e.steam.first().copied() });
            }
        }
        // 3. Ejecutable (ruta relativa a la instalacion), si el nombre no es generico.
        if let Some(x) = exe {
            let file = x.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
            if let Some(cands) = self.by_exe.get(&file) {
                let hits: Vec<(usize, PathBuf)> = cands.iter().filter_map(|&i| self.base_by_launch(&self.entries[i], x).map(|b| (i, b))).collect();
                let chosen = hits
                    .iter()
                    .find(|(i, _)| norm_key(&self.entries[*i].title) == name_key)
                    .or_else(|| (hits.len() == 1 && !GENERIC_EXES.contains(&file.as_str())).then(|| &hits[0]));
                if let Some((i, b)) = chosen {
                    let e = &self.entries[*i];
                    return Some(Match { entry: e, base: b.clone(), how: "ejecutable", steam_id: e.steam.first().copied() });
                }
            }
        }
        // 4. Nombre del juego.
        if !name_key.is_empty() {
            if let Some(&i) = self.by_title.get(&name_key).and_then(|v| v.first()) {
                let e = &self.entries[i];
                return Some(Match { entry: e, base: base_for(e), how: "nombre", steam_id: e.steam.first().copied() });
            }
        }
        None
    }

    /// Si `exe` acaba con uno de los ejecutables de la entrada, la carpeta de instalacion que queda.
    fn base_by_launch(&self, e: &MEntry, exe: &Path) -> Option<PathBuf> {
        let full = exe.to_string_lossy().replace('\\', "/").to_lowercase();
        e.launch.iter().find_map(|l| {
            let tail = format!("/{l}");
            // Se sube un nivel por cada componente del ejecutable relativo (sin cortar la cadena: las
            // minusculas pueden cambiar su longitud).
            full.ends_with(&tail).then(|| exe.ancestors().nth(l.split('/').count())).flatten().map(Path::to_path_buf)
        })
    }
}

/* ---------- rutas ---------- */

/// Una ruta del manifiesto con sus marcadores resueltos (puede tener comodines).
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub pattern: String,
    pub kind: LocKind,
    pub tags: Vec<String>,
}

/// Extrae la raiz de la biblioteca Steam si `base` esta bajo `.../steamapps/common/...`.
fn steam_library_root(base: &Path) -> Option<PathBuf> {
    let norm = base.to_string_lossy().replace('\\', "/");
    let low = norm.to_ascii_lowercase();
    let idx = low.find("/steamapps/common/")?;
    let prefix = &norm[..idx];
    if prefix.is_empty() {
        return None;
    }
    Some(PathBuf::from(if prefix.ends_with(':') { format!("{prefix}/") } else { prefix.to_string() }))
}

/// Sustituye los marcadores (`<base>`, `<winAppData>`...). `None` si queda alguno sin resolver.
pub fn fill(p: &str, m: &Match, env: &SaveEnv) -> Option<String> {
    let s = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let game = m.base.file_name().map(|n| n.to_string_lossy().into_owned()).or_else(|| m.entry.install.first().cloned()).unwrap_or_default();
    let p_norm = p.replace('\\', "/");
    let root = if p_norm.starts_with("<root>/userdata") || p_norm.contains("<root>/userdata") {
        env.steam.as_deref().map(s)
    } else if let Some(lib_root) = steam_library_root(&m.base) {
        Some(s(&lib_root))
    } else {
        m.base.parent().map(s)
    };
    let pairs: [(&str, Option<String>); 14] = [
        ("<base>", (!m.base.as_os_str().is_empty()).then(|| s(&m.base))),
        ("<root>", root),
        ("<game>", Some(game)),
        ("<home>", Some(s(&env.home))),
        ("<winAppData>", Some(s(&env.appdata))),
        ("<winLocalAppDataLow>", Some(s(&env.local_low))),
        ("<winLocalAppData>", Some(s(&env.local_appdata))),
        ("<winDocuments>", Some(s(&env.documents))),
        ("<winPublic>", Some(s(&env.public))),
        ("<winProgramData>", Some(s(&env.program_data))),
        ("<winDir>", Some(s(&env.win_dir))),
        ("<osUserName>", Some(env.user_name.clone())),
        ("<storeUserId>", Some("*".into())),
        ("<storeGameId>", Some(m.steam_id.map(|i| i.to_string()).unwrap_or_else(|| "*".into()))),
    ];
    let mut out = p.to_string();
    for (k, v) in pairs {
        if out.contains(k) {
            out = out.replace(k, &v?);
        }
    }
    (!out.contains('<')).then_some(out)
}

/// Todas las rutas de la entrada reconocida, resueltas para este equipo.
pub fn resolve(m: &Match, env: &SaveEnv) -> Vec<Resolved> {
    let mut out: Vec<Resolved> = m
        .entry
        .files
        .iter()
        .filter_map(|f| fill(&f.path, m, env).map(|p| Resolved { pattern: p, kind: LocKind::Path, tags: f.tags.clone() }))
        .collect();
    out.extend(m.entry.registry.iter().filter(|r| !super::glob::has_magic(&r.path) && !r.path.contains('<')).map(|r| Resolved {
        pattern: r.path.replace('/', "\\"),
        kind: LocKind::Registry,
        tags: r.tags.clone(),
    }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const YAML: &str = r#"
---
"Juego Uno":
  files:
    "<winLocalAppData>/Uno/Saved/SaveGames/*.sav":
      tags: [save]
      when:
        - os: windows
    "<home>/.local/share/uno":
      when:
        - os: linux
  installDir:
    Juego Uno: {}
  launch:
    "<base>/Binaries/Uno.exe":
      - when:
          - os: windows
  steam:
    id: 111
"Solo Linux":
  files:
    "<xdgData>/x": {}
"Registro":
  registry:
    HKEY_CURRENT_USER/Software/Empresa/Registro:
      tags: [save]
  launch:
    "<base>/registro.exe": []
"Sin rutas":
  steam:
    id: 5
"Alias": ~
"#;

    fn env() -> SaveEnv {
        SaveEnv {
            home: PathBuf::from("C:/Users/yo"),
            appdata: PathBuf::from("C:/Users/yo/AppData/Roaming"),
            local_appdata: PathBuf::from("C:/Users/yo/AppData/Local"),
            local_low: PathBuf::from("C:/Users/yo/AppData/LocalLow"),
            documents: PathBuf::from("D:/Docs"),
            saved_games: PathBuf::from("C:/Users/yo/Saved Games"),
            public: PathBuf::from("C:/Users/Public"),
            public_documents: PathBuf::from("C:/Users/Public/Documents"),
            program_data: PathBuf::from("C:/ProgramData"),
            win_dir: PathBuf::from("C:/Windows"),
            user_name: "yo".into(),
            steam: Some(PathBuf::from("C:/Steam")),
        }
    }

    #[test]
    fn index_keeps_only_windows_paths() {
        let idx = build_index(YAML).unwrap();
        assert_eq!(idx.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), vec!["Juego Uno", "Registro"]);
        let uno = &idx[0];
        assert_eq!(uno.files.len(), 1);
        assert_eq!((uno.launch.clone(), uno.steam.clone(), uno.install.clone()), (vec!["binaries/uno.exe".to_string()], vec![111], vec!["Juego Uno".to_string()]));
        assert_eq!(idx[1].registry[0].tags, vec!["save"]);
        // El indice se guarda y se vuelve a leer igual.
        let d = tempfile::tempdir().unwrap();
        save_index(d.path(), &idx, &IndexMeta { etag: Some("e".into()), fetched_ms: 1, games: 2 }).unwrap();
        assert_eq!(load_index(d.path()).unwrap().len(), 2);
        assert_eq!(load_meta(d.path()).unwrap().etag.as_deref(), Some("e"));
    }

    #[test]
    fn finds_by_folder_exe_steam_and_name() {
        let m = Manifest::new(build_index(YAML).unwrap());
        let d = tempfile::tempdir().unwrap();
        // Carpeta de instalacion: el ejecutable esta dos niveles por debajo.
        let base = d.path().join("Juego Uno");
        let exe = base.join("Binaries").join("Uno.exe");
        let hit = m.find("Otro nombre", Some(&exe)).unwrap();
        assert_eq!((hit.entry.title.as_str(), hit.how, hit.base.clone()), ("Juego Uno", "carpeta del juego", base.clone()));
        // Por ejecutable aunque la carpeta se llame distinto.
        let other = d.path().join("uno-v2");
        let hit = m.find("x", Some(&other.join("Binaries/Uno.exe"))).unwrap();
        assert_eq!((hit.how, hit.base.clone()), ("ejecutable", other.clone()));
        // Por id de Steam.
        let s = d.path().join("cualquiera");
        fs::create_dir_all(&s).unwrap();
        fs::write(s.join("steam_appid.txt"), "111\n").unwrap();
        assert_eq!(m.find("x", Some(&s.join("a.exe"))).unwrap().how, "id de Steam");
        // Por nombre, sin ejecutable.
        assert_eq!(m.find("registro", None).unwrap().entry.title, "Registro");
        assert!(m.find("Nada que ver", Some(&d.path().join("z/z.exe"))).is_none());
    }

    /// Con el manifiesto real: `LUDUSAVI_YAML=ruta cargo test -p visor-core --release real_manifest -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_manifest() {
        let p = std::env::var("LUDUSAVI_YAML").expect("LUDUSAVI_YAML");
        let t = std::time::Instant::now();
        let idx = build_index(&fs::read_to_string(p).unwrap()).unwrap();
        let json = serde_json::to_vec(&idx).unwrap().len();
        println!("{} juegos en {:?}, indice de {} KB", idx.len(), t.elapsed(), json / 1024);
        let t = std::time::Instant::now();
        let m = Manifest::new(idx);
        println!("indice en memoria en {:?}", t.elapsed());
        for (name, exe) in [("Hades II", r"D:\Juegos\Hades II\Ship\Hades2.exe"), ("Celeste", r"D:\Juegos\Celeste\Celeste.exe"), ("Doki Doki Literature Club Plus", r"D:\x\DDLC Plus\Doki Doki Literature Club Plus.exe"), ("Hollow Knight", r"E:\HK\hollow_knight.exe")] {
            let hit = m.find(name, Some(Path::new(exe)));
            println!("{name}: {:?}", hit.map(|h| (h.entry.title.clone(), h.how, h.base, h.entry.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>())));
        }
    }

    #[test]
    fn fills_placeholders() {
        let m = Manifest::new(build_index(YAML).unwrap());
        let hit = m.find("Juego Uno", None).unwrap();
        let r = resolve(&hit, &env());
        assert_eq!(r[0].pattern, "C:/Users/yo/AppData/Local/Uno/Saved/SaveGames/*.sav");
        let hit = Match { base: PathBuf::from("E:/Juegos/Juego Uno"), ..hit };
        assert_eq!(fill("<base>/save", &hit, &env()).unwrap(), "E:/Juegos/Juego Uno/save");
        assert_eq!(fill("<root>/userdata/<storeUserId>/<storeGameId>/remote", &hit, &env()).unwrap(), "C:/Steam/userdata/*/111/remote");
        assert_eq!(fill("<home>/AppData/LocalLow/A", &hit, &env()).unwrap(), "C:/Users/yo/AppData/LocalLow/A");
        assert!(fill("<xdgConfig>/a", &hit, &env()).is_none());
        let reg = m.find("Registro", None).unwrap();
        assert_eq!(resolve(&reg, &env())[0], Resolved { pattern: r"HKEY_CURRENT_USER\Software\Empresa\Registro".into(), kind: LocKind::Registry, tags: vec!["save".into()] });
    }

    #[test]
    fn detects_steam_appid_from_ini_settings_and_acf() {
        let d = tempfile::tempdir().unwrap();
        // 1) steam_settings/steam_appid.txt (Goldberg / GSE)
        let g1 = d.path().join("g1");
        fs::create_dir_all(g1.join("steam_settings")).unwrap();
        fs::write(g1.join("steam_settings/steam_appid.txt"), "\u{feff}480\r\n").unwrap();
        assert_eq!(detect_steam_appid(&g1.join("game.exe")), Some(480));

        // 2) tenoke.ini / steam_emu.ini
        let g2 = d.path().join("g2");
        fs::create_dir_all(g2.join("Binaries/Win64")).unwrap();
        fs::write(g2.join("tenoke.ini"), "[TENOKE]\nid = 246800 # comentario\n").unwrap();
        assert_eq!(detect_steam_appid(&g2.join("Binaries/Win64/ship.exe")), Some(246800));

        let g3 = d.path().join("g3");
        fs::create_dir_all(&g3).unwrap();
        fs::write(g3.join("steam_emu.ini"), "[Settings]\nAppId=111\n").unwrap();
        assert_eq!(detect_steam_appid(&g3.join("a.exe")), Some(111));

        // 3) steamapps/appmanifest_*.acf
        let steamapps = d.path().join("SteamLibrary/steamapps");
        let game_dir = steamapps.join("common/Mi Juego Nuevo");
        fs::create_dir_all(&game_dir).unwrap();
        fs::write(
            steamapps.join("appmanifest_111.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"111\"\n\t\"installdir\"\t\t\"Mi Juego Nuevo\"\n}\n",
        )
        .unwrap();
        assert_eq!(detect_steam_appid(&game_dir.join("Bin/play.exe")), Some(111));

        // Manifest::find reconoce el juego por ACF aunque el nombre y carpeta no coincidan con Ludusavi.
        let m = Manifest::new(build_index(YAML).unwrap());
        let hit = m.find("Nombre distinto", Some(&game_dir.join("Bin/play.exe"))).unwrap();
        assert_eq!((hit.entry.title.as_str(), hit.how, hit.steam_id), ("Juego Uno", "id de Steam", Some(111)));
    }

    #[test]
    fn resolves_aliases_and_breaks_cycles() {
        let yaml = r#"
---
"Base Game":
  files:
    "<winAppData>/Base/save.dat":
      tags: [save]
      when:
        - os: windows
"Alias Directo":
  alias: "Base Game"
"Alias Cadena":
  alias: "Alias Directo"
"Ciclo A":
  alias: "Ciclo B"
"Ciclo B":
  alias: "Ciclo A"
"Relativas Y Linux":
  files:
    "./save": {}
    "../escape": {}
    "<home>/solo-mac":
      when:
        - os: mac
    "<winAppData>/Valido":
      when:
        - os: windows
"#;
        let idx = build_index(yaml).unwrap();
        let titles: Vec<&str> = idx.iter().map(|e| e.title.as_str()).collect();
        assert!(titles.contains(&"Base Game"));
        assert!(titles.contains(&"Alias Directo"));
        assert!(titles.contains(&"Alias Cadena"));
        assert!(!titles.contains(&"Ciclo A"));
        assert!(!titles.contains(&"Ciclo B"));
        let rel = idx.iter().find(|e| e.title == "Relativas Y Linux").unwrap();
        assert_eq!(rel.files.len(), 1);
        assert_eq!(rel.files[0].path, "<winAppData>/Valido");
    }

    #[test]
    fn root_userdata_uses_steam_even_on_external_library() {
        let m = Manifest::new(build_index(YAML).unwrap());
        let base_hit = m.find("Juego Uno", None).unwrap();
        let hit = Match {
            base: PathBuf::from(r"D:\SteamLibrary\steamapps\common\Juego Uno"),
            ..base_hit
        };
        let e = env();
        assert_eq!(
            fill("<root>/userdata/<storeUserId>/<storeGameId>/remote", &hit, &e).unwrap(),
            "C:/Steam/userdata/*/111/remote"
        );
        assert_eq!(
            fill("<root>/steamapps/common/<game>/save", &hit, &e).unwrap(),
            "D:/SteamLibrary/steamapps/common/Juego Uno/save"
        );
    }

    #[test]
    fn detect_steam_appid_onlinefix_gbe_fork_and_acf_installdir() {
        let d = tempfile::tempdir().unwrap();
        // OnlineFix.ini: elige RealAppId sobre FakeAppId=480.
        let g1 = d.path().join("of/Game/Content/Binaries/Win64");
        fs::create_dir_all(&g1).unwrap();
        fs::write(
            d.path().join("of/OnlineFix.ini"),
            "[Main]\nFakeAppId=480\nRealAppId=123456\n",
        )
        .unwrap();
        assert_eq!(detect_steam_appid(&g1.join("game.exe")), Some(123456));

        // gbe_fork: configs.app.ini + configs.user.ini con local_save_path.
        let g2 = d.path().join("gbe");
        fs::create_dir_all(g2.join("steam_settings")).unwrap();
        fs::write(g2.join("steam_settings/configs.app.ini"), "[app::general]\nappid=777888\n").unwrap();
        fs::write(
            g2.join("steam_settings/configs.user.ini"),
            "[user::saves]\nlocal_save_path=./local_saves\n",
        )
        .unwrap();
        assert_eq!(detect_steam_appid(&g2.join("play.exe")), Some(777888));
        let gbe = detect_gbe_fork_saves(&g2.join("play.exe")).unwrap();
        assert_eq!(gbe.local_save_path, Some(g2.join("./local_saves")));

        // ACF: no debe dar falso positivo con otro juego en la misma biblioteca.
        let sa = d.path().join("Lib/steamapps");
        let dir_a = sa.join("common/JuegoA");
        let dir_b = sa.join("common/JuegoB");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();
        fs::write(sa.join("appmanifest_100.acf"), "\"AppState\"\n{\n\t\"appid\"\t\"100\"\n\t\"installdir\"\t\"JuegoA\"\n}\n").unwrap();
        assert_eq!(detect_steam_appid(&dir_a.join("a.exe")), Some(100));
        assert_eq!(detect_steam_appid(&dir_b.join("b.exe")), None);
    }
}
