//! Sistema de logros para juegos fuera de Steam:
//! - Lector de esquemas (`steam_settings/achievements.json`) y runtime (`GSE Saves/<appid>/achievements.json`).
//! - Deteccion y clasificacion en grupos 1 a 4 segun presencia de `steam_api(64).dll` y configuraciones.
//! - Persistencia en SQLite (tablas `achievements`, `achievement_unlocks`, `title_achievements_pref`).
//! - Resumen para tarjetas en la ficha (variantes 1, 2, 4, 7 y 8).

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Esquema de la tabla de logros y sus estados de desbloqueo.
pub const SCHEMA: &str = r#"
CREATE TABLE achievements (
    app_id       TEXT NOT NULL,
    api_name     TEXT NOT NULL,
    display_name TEXT NOT NULL,
    description  TEXT NOT NULL DEFAULT '',
    hidden       INTEGER NOT NULL DEFAULT 0,
    icon         TEXT,
    icon_gray    TEXT,
    source       TEXT NOT NULL DEFAULT 'gse',
    PRIMARY KEY (app_id, api_name)
);

CREATE TABLE achievement_unlocks (
    app_id      TEXT NOT NULL,
    api_name    TEXT NOT NULL,
    unlocked_at INTEGER NOT NULL,
    source      TEXT NOT NULL DEFAULT 'gse',
    evidence    TEXT,
    notified    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (app_id, api_name)
);

CREATE INDEX idx_achievement_unlocks_app_id ON achievement_unlocks(app_id);
CREATE INDEX idx_achievement_unlocks_notified ON achievement_unlocks(notified);

CREATE TABLE title_achievements_pref (
    title_id TEXT PRIMARY KEY,
    variant  INTEGER NOT NULL DEFAULT 1
);
"#;

/// Rareza global de los logros (API publica de Steam). `ach_rarity_fetch` guarda cuando se consulto cada juego,
/// de modo que un juego sin resultados tampoco se reconsulta a cada rato.
pub const RARITY_SCHEMA: &str = r#"
CREATE TABLE ach_rarity (
    app_id     INTEGER NOT NULL,
    api_name   TEXT NOT NULL,
    pct        REAL NOT NULL,
    fetched_at INTEGER NOT NULL,
    PRIMARY KEY (app_id, api_name)
);

CREATE TABLE ach_rarity_fetch (
    app_id     INTEGER PRIMARY KEY,
    fetched_at INTEGER NOT NULL
);
"#;

/// Cada cuantos segundos como maximo se vuelve a consultar la rareza de un juego (7 dias).
pub const RARITY_REFRESH_SECS: i64 = 7 * 24 * 3600;

pub const VALID_VARIANTS: &[u8] = &[1, 2, 3, 4, 7, 8];

/// Normaliza la variante de tarjeta elegida a una de las permitidas (1, 2, 3, 4, 7 u 8).
pub fn normalize_variant(v: u8) -> u8 {
    if VALID_VARIANTS.contains(&v) {
        v
    } else {
        1
    }
}

/// Representacion de un logro.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    pub app_id: String,
    pub api_name: String,
    pub display_name: String,
    pub description: String,
    pub hidden: bool,
    pub icon: Option<String>,
    pub icon_gray: Option<String>,
    pub earned: bool,
    pub unlocked_at: Option<i64>,
    pub source: String,
    pub stat_current: Option<u64>,
    pub stat_max: Option<u64>,
    /// 0 Comun (>=50 %) o sin datos, 1 Poco comun (<50), 2 Raro (<25), 3 Ultra raro (<12), 4 Legendario (<5).
    pub rarity_tier: u8,
    pub rarity_pct: Option<f32>,
}

/// Resumen agregado de los logros de un juego para la interfaz y las tarjetas.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AchievementSummary {
    pub app_id: String,
    pub total: usize,
    pub unlocked: usize,
    pub pct: u32,
    pub last_unlocked: Option<Achievement>,
    pub recent: Vec<Achievement>,
    pub week_unlocked: [u32; 7],
    pub rarity_counts: (u32, u32, u32), // (comun, raro, ultra_raro)
    pub next_target: Option<Achievement>,
    pub variant: u8,
}

/// Clasificacion de compatibilidad Steamworks de un juego.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameDetection {
    pub group: u8, // 1..4
    pub dll_state: String,
    pub calls_steam: bool,
    pub has_settings: bool,
    pub app_id: Option<String>,
}

/* ------------------------------------------------------------------ */
/* Parsers de schema y runtime                                        */
/* ------------------------------------------------------------------ */

/// Parsea el fichero `achievements.json` de definiciones (schema).
/// Soporta arrays simples u objetos `{ "achievements": [...] }`.
pub fn parse_schema_json(
    app_id: &str,
    json_str: &str,
    base_dir: Option<&Path>,
) -> Result<Vec<Achievement>> {
    let root: serde_json::Value =
        serde_json::from_str(json_str).context("formato JSON invalido en schema")?;

    let items = if let Some(arr) = root.as_array() {
        arr
    } else if let Some(arr) = root.get("achievements").and_then(|v| v.as_array()) {
        arr
    } else {
        return Ok(Vec::new());
    };

    let mut list = Vec::new();

    for item in items {
        let api_name = item
            .get("name")
            .or_else(|| item.get("api_name"))
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();

        if api_name.is_empty() {
            continue;
        }

        let display_name = item
            .get("displayName")
            .or_else(|| item.get("display_name"))
            .or_else(|| item.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or(api_name)
            .to_string();

        let description = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let hidden = match item.get("hidden") {
            Some(v) if v.is_boolean() => v.as_bool().unwrap_or(false),
            Some(v) if v.is_number() => v.as_i64().unwrap_or(0) == 1,
            Some(v) if v.is_string() => {
                let s = v.as_str().unwrap_or("0");
                s == "1" || s.eq_ignore_ascii_case("true")
            }
            _ => false,
        };

        let resolve_img = |key: &str| -> Option<String> {
            let path_str = item.get(key).and_then(|v| v.as_str())?.trim();
            if path_str.is_empty() {
                return None;
            }
            if path_str.starts_with("http://") || path_str.starts_with("https://") || path_str.starts_with("data:") {
                return Some(path_str.to_string());
            }
            if path_str.starts_with(r"\\") || path_str.starts_with("//") {
                return None;
            }
            let rel = crate::backup::safe_rel(path_str)?;
            if let Some(base) = base_dir {
                Some(base.join(rel).to_string_lossy().to_string())
            } else {
                Some(rel.to_string_lossy().to_string())
            }
        };

        let icon = resolve_img("icon");
        let icon_gray = resolve_img("icongray").or_else(|| resolve_img("icon_gray"));

        list.push(Achievement {
            app_id: app_id.to_string(),
            api_name: api_name.to_string(),
            display_name,
            description,
            hidden,
            icon,
            icon_gray,
            earned: false,
            unlocked_at: None,
            source: "gse".to_string(),
            stat_current: None,
            stat_max: None,
            rarity_tier: 0,
            rarity_pct: None,
        });
    }

    Ok(list)
}

/// Parsea el runtime `achievements.json` (progreso).
/// Devuelve un mapa de `api_name` -> (earned, Option<unlocked_at_sec>).
pub fn parse_runtime_json(json_str: &str) -> Result<HashMap<String, (bool, Option<i64>)>> {
    let root: serde_json::Value =
        serde_json::from_str(json_str).context("formato JSON invalido en runtime")?;
    let mut map = HashMap::new();

    let obj = match root.as_object() {
        Some(o) => o,
        None => return Ok(map),
    };

    for (k, v) in obj {
        if let Some(b) = v.as_bool() {
            if b {
                map.insert(k.clone(), (true, None));
            }
            continue;
        }

        if let Some(item_obj) = v.as_object() {
            let earned = item_obj
                .get("earned")
                .or_else(|| item_obj.get("achieved"))
                .and_then(|val| {
                    if let Some(b) = val.as_bool() {
                        Some(b)
                    } else if let Some(n) = val.as_i64() {
                        Some(n > 0)
                    } else {
                        None
                    }
                })
                .unwrap_or(false);

            let time = item_obj
                .get("earned_time")
                .or_else(|| item_obj.get("unlock_time"))
                .or_else(|| item_obj.get("time"))
                .and_then(|val| val.as_i64());

            if earned {
                map.insert(k.clone(), (true, time));
            }
        }
    }

    Ok(map)
}

/// Parsea `stats.json` para extraer valores de contadores.
pub fn parse_stats_json(json_str: &str) -> HashMap<String, u64> {
    let mut map = HashMap::new();
    let Ok(root) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return map;
    };

    if let Some(obj) = root.as_object() {
        for (k, v) in obj {
            if let Some(n) = v.as_u64() {
                map.insert(k.clone(), n);
            } else if let Some(item_obj) = v.as_object() {
                if let Some(n) = item_obj.get("value").and_then(|x| x.as_u64()) {
                    map.insert(k.clone(), n);
                }
            }
        }
    }
    map
}

/* ------------------------------------------------------------------ */
/* Localizacion de ficheros en disco                                  */
/* ------------------------------------------------------------------ */

/// Localiza el AppID de un juego buscando `steam_appid.txt` o en subcarpetas.
pub fn find_app_id(game_dir: &Path, exe_path: Option<&Path>) -> Option<String> {
    // 1. Junto al ejecutable
    if let Some(exe) = exe_path {
        if let Some(parent) = exe.parent() {
            let f = parent.join("steam_appid.txt");
            if let Ok(txt) = fs::read_to_string(f) {
                if let Some(id) = parse_appid_txt(&txt) {
                    return Some(id);
                }
            }
        }
    }

    // 2. En la raiz del juego
    let f = game_dir.join("steam_appid.txt");
    if let Ok(txt) = fs::read_to_string(f) {
        if let Some(id) = parse_appid_txt(&txt) {
            return Some(id);
        }
    }

    // 3. En steam_settings/steam_appid.txt
    let f = game_dir.join("steam_settings").join("steam_appid.txt");
    if let Ok(txt) = fs::read_to_string(f) {
        if let Some(id) = parse_appid_txt(&txt) {
            return Some(id);
        }
    }

    None
}

fn parse_appid_txt(s: &str) -> Option<String> {
    for line in s.lines() {
        let t = line.trim();
        if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
            return Some(t.to_string());
        }
    }
    None
}

/// Busca el fichero de definiciones de schema (`steam_settings/achievements.json`).
pub fn find_schema_file(game_dir: &Path) -> Option<PathBuf> {
    let direct = game_dir.join("steam_settings").join("achievements.json");
    if direct.is_file() {
        return Some(direct);
    }

    // En Unreal Engine o subcarpetas de binaries
    let entries = walkdir::WalkDir::new(game_dir)
        .max_depth(4)
        .into_iter()
        .filter_map(|e| e.ok());

    for entry in entries {
        if entry.file_type().is_dir() && entry.file_name() == "steam_settings" {
            let ach = entry.path().join("achievements.json");
            if ach.is_file() {
                return Some(ach);
            }
        }
    }

    None
}

/// Busca ficheros de progreso (runtime) conocidos para un AppID.
pub fn find_runtime_files(app_id: &str, game_dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();

    // 1. local_save_path en steam_settings/configs.user.ini
    let ini_path = game_dir.join("steam_settings").join("configs.user.ini");
    if let Ok(content) = fs::read_to_string(&ini_path) {
        for line in content.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("local_save_path=") {
                let custom_rel = rest.trim();
                let target = game_dir.join(custom_rel).join(app_id).join("achievements.json");
                if target.is_file() {
                    out.push(target);
                }
            }
        }
    }

    // 2. Carpetas locales dentro del juego
    let local_gse = game_dir.join("saves").join(app_id).join("achievements.json");
    if local_gse.is_file() {
        out.push(local_gse);
    }
    let local_gse2 = game_dir.join("GSE Saves").join(app_id).join("achievements.json");
    if local_gse2.is_file() {
        out.push(local_gse2);
    }

    // 3. %APPDATA%\GSE Saves\<appid>\achievements.json
    if let Ok(appdata) = std::env::var("APPDATA") {
        let appdata_path = PathBuf::from(appdata);
        let gse1 = appdata_path.join("GSE Saves").join(app_id).join("achievements.json");
        if gse1.is_file() {
            out.push(gse1);
        }
        let gse2 = appdata_path.join("Goldberg SteamEmu Saves").join(app_id).join("achievements.json");
        if gse2.is_file() {
            out.push(gse2);
        }
    }

    out
}

/// Clasifica un juego en uno de los cuatro grupos segun su integracion de Steamworks.
pub fn classify_game(game_dir: &Path, exe_path: Option<&Path>) -> GameClassification {
    let mut dll_state = "missing".to_string();
    let mut has_dll = false;
    let mut is_valve = false;
    let mut is_emu = false;

    // Buscar DLLs de Steamworks
    let entries = walkdir::WalkDir::new(game_dir)
        .max_depth(4)
        .into_iter()
        .filter_map(|e| e.ok());

    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name == "steam_api64.dll" || name == "steam_api.dll" {
            has_dll = true;
            if let Ok(meta) = entry.metadata() {
                let size = meta.len();
                if size >= 4 * 1024 * 1024 {
                    is_emu = true;
                    dll_state = "emulator".to_string();
                } else if size <= 900 * 1024 {
                    is_valve = true;
                    dll_state = "valve".to_string();
                } else {
                    dll_state = "unknown".to_string();
                }
            }
            break;
        }
    }

    let has_settings = game_dir.join("steam_settings").is_dir()
        || walkdir::WalkDir::new(game_dir)
            .max_depth(3)
            .into_iter()
            .filter_map(|e| e.ok())
            .any(|e| e.file_type().is_dir() && e.file_name() == "steam_settings");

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

    GameClassification {
        group,
        dll_state,
        calls_steam: has_dll || has_settings,
        has_settings,
        app_id,
    }
}

pub type GameClassification = GameDetection;

/* ------------------------------------------------------------------ */
/* Calculo de resumen y metricas                                      */
/* ------------------------------------------------------------------ */

/// Genera el resumen agregado para las tarjetas y vistas.
pub fn calculate_summary(
    app_id: &str,
    achievements: &[Achievement],
    variant: u8,
    now: DateTime<Local>,
) -> AchievementSummary {
    let total = achievements.len();
    let mut unlocked = 0;
    let mut recent_earned = Vec::new();
    let mut common = 0;
    let mut rare = 0;
    let mut ultra = 0;
    let mut next_target = None;

    // Calcular distribución por días (últimos 7 días)
    let today = now.date_naive();
    let midnight = |d: NaiveDate| -> i64 {
        let t = d.and_hms_opt(0, 0, 0).unwrap();
        now.timezone()
            .from_local_datetime(&t)
            .earliest()
            .unwrap_or(now)
            .timestamp()
    };

    let mut week_unlocked = [0u32; 7];

    for a in achievements {
        match a.rarity_tier {
            3 | 4 => ultra += 1,
            2 => rare += 1,
            _ => common += 1,
        }

        if a.earned {
            unlocked += 1;
            recent_earned.push(a.clone());

            if let Some(ts) = a.unlocked_at {
                for (i, slot) in week_unlocked.iter_mut().enumerate() {
                    let day = today - Duration::days(6 - i as i64);
                    let (from, to) = (midnight(day), midnight(day + Duration::days(1)));
                    if ts >= from && ts < to {
                        *slot += 1;
                    }
                }
            }
        } else if next_target.is_none() && a.stat_current.is_some() && a.stat_max.is_some() {
            next_target = Some(a.clone());
        }
    }

    // Ordenar desbloqueados recientes por fecha descendente
    recent_earned.sort_by_key(|x| std::cmp::Reverse(x.unlocked_at.unwrap_or(0)));

    let last_unlocked = recent_earned.first().cloned();
    let recent = recent_earned.into_iter().take(5).collect();

    let pct = if total > 0 {
        ((unlocked as f64 / total as f64) * 100.0).round() as u32
    } else {
        0
    };

    AchievementSummary {
        app_id: app_id.to_string(),
        total,
        unlocked,
        pct,
        last_unlocked,
        recent,
        week_unlocked,
        rarity_counts: (common, rare, ultra),
        next_target,
        variant: normalize_variant(variant),
    }
}

/* ------------------------------------------------------------------ */
/* Persistencia en SQLite                                             */
/* ------------------------------------------------------------------ */

pub fn achievements_save(
    c: &Connection,
    app_id: &str,
    list: &[Achievement],
) -> Result<()> {
    c.execute_batch("SAVEPOINT ach_save")?;
    let res = (|| -> Result<()> {
        let mut st = c.prepare(
            "INSERT INTO achievements(app_id, api_name, display_name, description, hidden, icon, icon_gray, source)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(app_id, api_name) DO UPDATE SET
                display_name = excluded.display_name,
                description = excluded.description,
                hidden = excluded.hidden,
                icon = excluded.icon,
                icon_gray = excluded.icon_gray,
                source = excluded.source",
        )?;

        for a in list {
            st.execute(params![
                app_id,
                a.api_name,
                a.display_name,
                a.description,
                if a.hidden { 1 } else { 0 },
                a.icon,
                a.icon_gray,
                a.source,
            ])?;
        }
        Ok(())
    })();

    if res.is_ok() {
        c.execute_batch("RELEASE ach_save")?;
    } else {
        let _ = c.execute_batch("ROLLBACK TO ach_save; RELEASE ach_save");
    }
    res
}

pub fn achievements_load(c: &Connection, app_id: &str) -> Result<Vec<Achievement>> {
    let mut st = c.prepare(
        "SELECT a.app_id, a.api_name, a.display_name, a.description, a.hidden, a.icon, a.icon_gray, a.source,
                u.unlocked_at
         FROM achievements a
         LEFT JOIN achievement_unlocks u ON a.app_id = u.app_id AND a.api_name = u.api_name
         WHERE a.app_id = ?1
         ORDER BY (u.unlocked_at IS NULL), u.unlocked_at DESC, a.rowid ASC",
    )?;

    let rows = st.query_map([app_id], |r| {
        let unlocked_at: Option<i64> = r.get(8)?;
        Ok(Achievement {
            app_id: r.get(0)?,
            api_name: r.get(1)?,
            display_name: r.get(2)?,
            description: r.get(3)?,
            hidden: r.get::<_, i64>(4)? != 0,
            icon: r.get(5)?,
            icon_gray: r.get(6)?,
            earned: unlocked_at.is_some(),
            unlocked_at,
            source: r.get(7)?,
            stat_current: None,
            stat_max: None,
            rarity_tier: 0,
            rarity_pct: None,
        })
    })?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Nivel de rareza de un porcentaje global de desbloqueo (ver [`Achievement::rarity_tier`]).
pub fn rarity_tier_for(pct: f32) -> u8 {
    if pct < 5.0 {
        4
    } else if pct < 12.0 {
        3
    } else if pct < 25.0 {
        2
    } else if pct < 50.0 {
        1
    } else {
        0
    }
}

/// Lee la respuesta de `GetGlobalAchievementPercentagesForApp` (antes `...ForGame`): pares (nombre API, porcentaje).
/// `percent` puede venir como numero o como texto.
pub fn parse_rarity_json(text: &str) -> Result<Vec<(String, f32)>> {
    let v: serde_json::Value = serde_json::from_str(text).context("JSON de rareza invalido")?;
    let arr = v
        .pointer("/achievementpercentages/achievements")
        .and_then(|a| a.as_array())
        .context("respuesta de rareza sin lista de logros")?;
    let mut out = Vec::new();
    for e in arr {
        let Some(name) = e.get("name").and_then(|n| n.as_str()) else { continue };
        let pct = match e.get("percent") {
            Some(serde_json::Value::Number(n)) => n.as_f64(),
            Some(serde_json::Value::String(s)) => s.trim().parse::<f64>().ok(),
            _ => None,
        };
        if let Some(p) = pct.filter(|p| p.is_finite() && (0.0..=100.0).contains(p)) {
            out.push((name.to_string(), p as f32));
        }
    }
    Ok(out)
}

/// Rellena `rarity_pct` y `rarity_tier` desde la cache `ach_rarity`. Sin datos (o sin tabla) no toca nada.
pub fn apply_rarity(c: &Connection, app_id: &str, list: &mut [Achievement]) {
    let Ok(id) = app_id.trim().parse::<i64>() else { return };
    let Ok(mut st) = c.prepare("SELECT api_name, pct FROM ach_rarity WHERE app_id = ?1") else { return };
    let Ok(rows) = st.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))) else { return };
    let map: HashMap<String, f32> = rows.flatten().map(|(n, p)| (n.to_lowercase(), p as f32)).collect();
    if map.is_empty() {
        return;
    }
    for a in list {
        if let Some(&p) = map.get(&a.api_name.to_lowercase()) {
            a.rarity_pct = Some(p);
            a.rarity_tier = rarity_tier_for(p);
        }
    }
}

/// `true` si la rareza de este juego nunca se consulto o se consulto hace mas de [`RARITY_REFRESH_SECS`].
pub fn rarity_is_stale(c: &Connection, app_id: i64, now: i64) -> bool {
    let last: Option<i64> = c
        .query_row("SELECT fetched_at FROM ach_rarity_fetch WHERE app_id = ?1", [app_id], |r| r.get(0))
        .optional()
        .ok()
        .flatten();
    last.is_none_or(|t| now - t >= RARITY_REFRESH_SECS)
}

/// Guarda el resultado de una consulta correcta. Con datos reemplaza los anteriores del juego; sin datos
/// conserva la cache vieja y solo anota la fecha para no reintentar de inmediato.
pub fn rarity_store(c: &Connection, app_id: i64, entries: &[(String, f32)], now: i64) -> Result<()> {
    c.execute_batch("SAVEPOINT ach_rarity_save")?;
    let res = (|| -> Result<()> {
        if !entries.is_empty() {
            c.execute("DELETE FROM ach_rarity WHERE app_id = ?1", [app_id])?;
            let mut st = c.prepare(
                "INSERT OR REPLACE INTO ach_rarity(app_id, api_name, pct, fetched_at) VALUES (?1, ?2, ?3, ?4)",
            )?;
            for (name, pct) in entries {
                st.execute(params![app_id, name, *pct as f64, now])?;
            }
        }
        c.execute(
            "INSERT INTO ach_rarity_fetch(app_id, fetched_at) VALUES (?1, ?2)
             ON CONFLICT(app_id) DO UPDATE SET fetched_at = excluded.fetched_at",
            params![app_id, now],
        )?;
        Ok(())
    })();
    if res.is_ok() {
        c.execute_batch("RELEASE ach_rarity_save")?;
    } else {
        let _ = c.execute_batch("ROLLBACK TO ach_rarity_save; RELEASE ach_rarity_save");
    }
    res
}

/// Logro desbloqueado en un rango de fechas (resumen semanal). `unlocked_at` en segundos.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeUnlock {
    pub app_id: String,
    pub display_name: String,
    pub icon: Option<String>,
    pub unlocked_at: i64,
    pub pct: Option<f32>,
}

/// Desbloqueos con `from_s <= unlocked_at < to_s` (segundos), del mas reciente al mas antiguo, con su rareza
/// si esta en la cache. Sin la tabla `ach_rarity` sale igual, sin porcentaje.
pub fn unlocks_between(c: &Connection, from_s: i64, to_s: i64) -> Result<Vec<RangeUnlock>> {
    const BASE: &str = "SELECT u.app_id, COALESCE(a.display_name, u.api_name), a.icon, u.unlocked_at, {PCT}
         FROM achievement_unlocks u
         LEFT JOIN achievements a ON a.app_id = u.app_id AND a.api_name = u.api_name
         {JOIN}
         WHERE u.unlocked_at >= ?1 AND u.unlocked_at < ?2
         ORDER BY u.unlocked_at DESC";
    let with = BASE.replace("{PCT}", "r.pct").replace(
        "{JOIN}",
        "LEFT JOIN ach_rarity r ON u.app_id GLOB '[0-9]*' AND u.app_id NOT GLOB '*[^0-9]*' AND r.app_id = CAST(u.app_id AS INTEGER) AND lower(r.api_name) = lower(u.api_name)",
    );
    let mut st = match c.prepare(&with) {
        Ok(st) => st,
        Err(_) => c.prepare(&BASE.replace("{PCT}", "NULL").replace("{JOIN}", ""))?,
    };
    let rows = st.query_map(params![from_s, to_s], |r| {
        Ok(RangeUnlock {
            app_id: r.get(0)?,
            display_name: r.get(1)?,
            icon: r.get(2)?,
            unlocked_at: r.get(3)?,
            pct: r.get::<_, Option<f64>>(4)?.map(|p| p as f32),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Totales de logros acumulados por `app_id` (desde la BD, sin tocar disco).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAchievementStats {
    pub app_id: String,
    pub total: usize,
    pub unlocked: usize,
    pub rare_unlocked: usize,
    pub last_unlocked_at: Option<i64>,
    /// `[conseguidos, total]` por nivel de rareza en el orden de la interfaz: 0 legendario (< 5 %), 1 ultra raro,
    /// 2 raro, 3 poco comun, 4 comun (50 % o mas) y 5 sin porcentaje. Solo cuenta logros del schema.
    pub levels: [[usize; 2]; 6],
}

/// Nivel de la interfaz (0 = legendario … 4 = comun, 5 = sin dato) de un porcentaje global. Es el inverso de
/// [`rarity_tier_for`], que numera al reves.
pub fn ui_level_for(pct: Option<f32>) -> usize {
    match pct {
        Some(p) => 4 - rarity_tier_for(p) as usize,
        None => 5,
    }
}

/// Logro desbloqueado para la vitrina global (`unlocked_at` en segundos epoch).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalUnlock {
    pub app_id: String,
    pub api_name: String,
    pub display_name: String,
    pub description: String,
    pub icon: Option<String>,
    pub unlocked_at: i64,
    pub pct: Option<f32>,
}

/// Resumen agregado de todos los logros registrados en SQLite.
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalAchievementsRaw {
    pub apps: Vec<AppAchievementStats>,
    pub recent: Vec<GlobalUnlock>,
    pub rarest: Vec<GlobalUnlock>,
}

/// Agrega totales por `app_id`, últimos desbloqueos y desbloqueos más raros leyendo solo la BD.
/// Tolera bases sin la tabla `ach_rarity` (deja `rare_unlocked = 0`, `rarest` vacío y `pct = None`).
pub fn global_overview(
    c: &Connection,
    recent_limit: usize,
    rarest_limit: usize,
) -> Result<GlobalAchievementsRaw> {
    let mut totals: HashMap<String, usize> = HashMap::new();
    {
        let mut st = c.prepare("SELECT app_id, COUNT(*) FROM achievements GROUP BY app_id")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        for r in rows {
            let (app_id, cnt) = r?;
            totals.insert(app_id, cnt.max(0) as usize);
        }
    }

    let mut by_app: HashMap<String, AppAchievementStats> = totals
        .iter()
        .map(|(app_id, &total)| {
            (
                app_id.clone(),
                AppAchievementStats {
                    app_id: app_id.clone(),
                    total,
                    unlocked: 0,
                    rare_unlocked: 0,
                    last_unlocked_at: None,
                    levels: [[0; 2]; 6],
                },
            )
        })
        .collect();

    {
        const UNLOCK_BASE: &str = "SELECT u.app_id, COUNT(*), MAX(u.unlocked_at), {RARE}
             FROM achievement_unlocks u
             {JOIN}
             GROUP BY u.app_id";
        let with = UNLOCK_BASE
            .replace(
                "{RARE}",
                "SUM(CASE WHEN r.pct IS NOT NULL AND r.pct < 12.0 THEN 1 ELSE 0 END)",
            )
            .replace(
                "{JOIN}",
                "LEFT JOIN ach_rarity r ON u.app_id GLOB '[0-9]*' AND u.app_id NOT GLOB '*[^0-9]*' AND r.app_id = CAST(u.app_id AS INTEGER) AND lower(r.api_name) = lower(u.api_name)",
            );
        let mut st = match c.prepare(&with) {
            Ok(st) => st,
            Err(_) => c.prepare(&UNLOCK_BASE.replace("{RARE}", "0").replace("{JOIN}", ""))?,
        };
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, Option<i64>>(3)?,
            ))
        })?;
        for r in rows {
            let (app_id, unl, last, rare) = r?;
            let unlocked = unl.max(0) as usize;
            let rare_unlocked = rare.unwrap_or(0).max(0) as usize;
            let entry = by_app.entry(app_id.clone()).or_insert_with(|| AppAchievementStats {
                app_id,
                total: unlocked,
                unlocked: 0,
                rare_unlocked: 0,
                last_unlocked_at: None,
                levels: [[0; 2]; 6],
            });
            entry.unlocked = unlocked;
            entry.total = entry.total.max(unlocked);
            entry.rare_unlocked = rare_unlocked;
            entry.last_unlocked_at = last;
        }
    }

    // Recuento por nivel de rareza de cada juego (todos los logros del schema, conseguidos o no).
    {
        const LEVEL_BASE: &str = "SELECT a.app_id, {PCT}, u.api_name IS NOT NULL
             FROM achievements a
             LEFT JOIN achievement_unlocks u ON u.app_id = a.app_id AND u.api_name = a.api_name
             {JOIN}";
        let with = LEVEL_BASE.replace("{PCT}", "r.pct").replace(
            "{JOIN}",
            "LEFT JOIN ach_rarity r ON a.app_id GLOB '[0-9]*' AND a.app_id NOT GLOB '*[^0-9]*' AND r.app_id = CAST(a.app_id AS INTEGER) AND lower(r.api_name) = lower(a.api_name)",
        );
        let mut st = match c.prepare(&with) {
            Ok(st) => st,
            Err(_) => c.prepare(&LEVEL_BASE.replace("{PCT}", "NULL").replace("{JOIN}", ""))?,
        };
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<f64>>(1)?, r.get::<_, bool>(2)?))
        })?;
        for r in rows {
            let (app_id, pct, got) = r?;
            if let Some(entry) = by_app.get_mut(&app_id) {
                let lv = &mut entry.levels[ui_level_for(pct.map(|p| p as f32))];
                lv[1] += 1;
                if got {
                    lv[0] += 1;
                }
            }
        }
    }

    const ITEM_BASE: &str = "SELECT u.app_id, u.api_name, COALESCE(a.display_name, u.api_name),
                COALESCE(a.description, ''), a.icon, u.unlocked_at, {PCT}
         FROM achievement_unlocks u
         LEFT JOIN achievements a ON a.app_id = u.app_id AND a.api_name = u.api_name
         {JOIN}
         {WHERE}
         ORDER BY {ORDER}
         LIMIT ?1";

    let map_item = |r: &rusqlite::Row<'_>| -> rusqlite::Result<GlobalUnlock> {
        Ok(GlobalUnlock {
            app_id: r.get(0)?,
            api_name: r.get(1)?,
            display_name: r.get(2)?,
            description: r.get(3)?,
            icon: r.get(4)?,
            unlocked_at: r.get(5)?,
            pct: r.get::<_, Option<f64>>(6)?.map(|p| p as f32),
        })
    };

    let recent = {
        let q = ITEM_BASE
            .replace("{PCT}", "r.pct")
            .replace(
                "{JOIN}",
                "LEFT JOIN ach_rarity r ON u.app_id GLOB '[0-9]*' AND u.app_id NOT GLOB '*[^0-9]*' AND r.app_id = CAST(u.app_id AS INTEGER) AND lower(r.api_name) = lower(u.api_name)",
            )
            .replace("{WHERE}", "")
            .replace("{ORDER}", "u.unlocked_at DESC, u.rowid DESC");
        let mut st = match c.prepare(&q) {
            Ok(st) => st,
            Err(_) => c.prepare(
                &ITEM_BASE
                    .replace("{PCT}", "NULL")
                    .replace("{JOIN}", "")
                    .replace("{WHERE}", "")
                    .replace("{ORDER}", "u.unlocked_at DESC, u.rowid DESC"),
            )?,
        };
        let rows = st.query_map([recent_limit as i64], map_item)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };

    let rarest = {
        let q = ITEM_BASE
            .replace("{PCT}", "r.pct")
            .replace(
                "{JOIN}",
                "INNER JOIN ach_rarity r ON u.app_id GLOB '[0-9]*' AND u.app_id NOT GLOB '*[^0-9]*' AND r.app_id = CAST(u.app_id AS INTEGER) AND lower(r.api_name) = lower(u.api_name)",
            )
            .replace("{WHERE}", "")
            .replace("{ORDER}", "r.pct ASC, u.unlocked_at DESC");
        match c.prepare(&q) {
            Ok(mut st) => {
                let rows = st.query_map([rarest_limit as i64], map_item)?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            }
            Err(_) => Vec::new(),
        }
    };

    let mut apps: Vec<AppAchievementStats> = by_app.into_values().filter(|s| s.total > 0).collect();
    apps.sort_by(|a, b| {
        b.unlocked
            .cmp(&a.unlocked)
            .then_with(|| b.last_unlocked_at.cmp(&a.last_unlocked_at))
            .then_with(|| a.app_id.cmp(&b.app_id))
    });

    Ok(GlobalAchievementsRaw {
        apps,
        recent,
        rarest,
    })
}

pub fn unlock_record(
    c: &Connection,
    app_id: &str,
    api_name: &str,
    unlocked_at: i64,
    source: &str,
    evidence: Option<&str>,
) -> Result<bool> {
    let inserted = c.execute(
        "INSERT INTO achievement_unlocks(app_id, api_name, unlocked_at, source, evidence, notified)
         VALUES (?1, ?2, ?3, ?4, ?5, 0)
         ON CONFLICT(app_id, api_name) DO NOTHING",
        params![app_id, api_name, unlocked_at, source, evidence],
    )?;
    Ok(inserted > 0)
}

pub fn card_pref_get(c: &Connection, title_id: &str) -> Result<u8> {
    let var: Option<u8> = c
        .query_row(
            "SELECT variant FROM title_achievements_pref WHERE title_id = ?1",
            [title_id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(normalize_variant(var.unwrap_or(1)))
}

pub fn card_pref_set(c: &Connection, title_id: &str, variant: u8) -> Result<()> {
    let norm = normalize_variant(variant);
    c.execute(
        "INSERT INTO title_achievements_pref(title_id, variant)
         VALUES (?1, ?2)
         ON CONFLICT(title_id) DO UPDATE SET variant = excluded.variant",
        params![title_id, norm],
    )?;
    Ok(())
}

/* ------------------------------------------------------------------ */
/* Pruebas unitarias                                                  */
/* ------------------------------------------------------------------ */

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_schema_variants() {
        let json = r#"[
            { "name": "ACH_1", "displayName": "Primero", "description": "Gana", "hidden": "0", "icon": "a.png" },
            { "name": "ACH_2", "displayName": "Secreto", "hidden": 1, "icongray": "b.png" }
        ]"#;

        let res = parse_schema_json("480", json, Some(Path::new("/game/steam_settings"))).unwrap();
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].api_name, "ACH_1");
        assert_eq!(res[0].display_name, "Primero");
        assert!(!res[0].hidden);
        assert!(res[1].hidden);
    }

    #[test]
    fn parses_runtime_variants() {
        let json = r#"{
            "ACH_1": { "earned": true, "earned_time": 1710000000 },
            "ACH_2": { "achieved": 1, "unlock_time": 1720000000 },
            "ACH_3": { "earned": false }
        }"#;

        let res = parse_runtime_json(json).unwrap();
        assert_eq!(res.len(), 2);
        assert_eq!(res["ACH_1"], (true, Some(1710000000)));
        assert_eq!(res["ACH_2"], (true, Some(1720000000)));
        assert!(!res.contains_key("ACH_3"));
    }

    #[test]
    fn normalizes_card_variants() {
        assert_eq!(normalize_variant(1), 1);
        assert_eq!(normalize_variant(2), 2);
        assert_eq!(normalize_variant(4), 4);
        assert_eq!(normalize_variant(7), 7);
        assert_eq!(normalize_variant(8), 8);
        assert_eq!(normalize_variant(3), 3);
        assert_eq!(normalize_variant(5), 1);
        assert_eq!(normalize_variant(99), 1);
    }

    #[test]
    fn calculates_summary_metrics() {
        let achs = vec![
            Achievement {
                app_id: "100".into(),
                api_name: "A1".into(),
                display_name: "Uno".into(),
                description: "".into(),
                hidden: false,
                icon: None,
                icon_gray: None,
                earned: true,
                unlocked_at: Some(Local::now().timestamp()),
                source: "gse".into(),
                stat_current: None,
                stat_max: None,
                rarity_tier: 0,
                rarity_pct: None,
            },
            Achievement {
                app_id: "100".into(),
                api_name: "A2".into(),
                display_name: "Dos".into(),
                description: "".into(),
                hidden: false,
                icon: None,
                icon_gray: None,
                earned: false,
                unlocked_at: None,
                source: "gse".into(),
                stat_current: Some(5),
                stat_max: Some(10),
                rarity_tier: 1,
                rarity_pct: None,
            },
        ];

        let sum = calculate_summary("100", &achs, 7, Local::now());
        assert_eq!(sum.total, 2);
        assert_eq!(sum.unlocked, 1);
        assert_eq!(sum.pct, 50);
        assert_eq!(sum.variant, 7);
        assert_eq!(sum.recent.len(), 1);
        assert!(sum.next_target.is_some());
    }

    #[test]
    fn rarity_tiers_parse_and_cache() {
        assert_eq!(
            [4.9, 5.0, 11.9, 12.0, 24.9, 25.0, 49.9, 50.0].map(rarity_tier_for),
            [4, 3, 3, 2, 2, 1, 1, 0]
        );
        let parsed = parse_rarity_json(
            r#"{"achievementpercentages":{"achievements":[{"name":"A","percent":3.5},{"name":"b","percent":"60.25"},{"name":"C","percent":"x"}]}}"#,
        )
        .unwrap();
        assert_eq!(parsed, vec![("A".to_string(), 3.5), ("b".to_string(), 60.25)]);

        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(RARITY_SCHEMA).unwrap();
        assert!(rarity_is_stale(&conn, 10, 1000));
        rarity_store(&conn, 10, &parsed, 1000).unwrap();
        assert!(!rarity_is_stale(&conn, 10, 1000 + RARITY_REFRESH_SECS - 1));
        assert!(rarity_is_stale(&conn, 10, 1000 + RARITY_REFRESH_SECS));
        // Una consulta vacia no borra la cache.
        rarity_store(&conn, 10, &[], 2000).unwrap();
        let mk = |n: &str| Achievement {
            app_id: "10".into(), api_name: n.into(), display_name: n.into(), description: String::new(),
            hidden: false, icon: None, icon_gray: None, earned: false, unlocked_at: None, source: "gse".into(),
            stat_current: None, stat_max: None, rarity_tier: 0, rarity_pct: None,
        };
        let mut list = vec![mk("a"), mk("B"), mk("zzz")];
        apply_rarity(&conn, "10", &mut list);
        assert_eq!((list[0].rarity_tier, list[0].rarity_pct), (4, Some(3.5)));
        assert_eq!((list[1].rarity_tier, list[1].rarity_pct), (0, Some(60.25)));
        assert_eq!((list[2].rarity_tier, list[2].rarity_pct), (0, None));
    }

    #[test]
    fn unlocks_in_range() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        let mk = |n: &str| Achievement {
            app_id: "10".into(), api_name: n.into(), display_name: format!("Logro {n}"), description: String::new(),
            hidden: false, icon: Some(format!("{n}.png")), icon_gray: None, earned: false, unlocked_at: None,
            source: "gse".into(), stat_current: None, stat_max: None, rarity_tier: 0, rarity_pct: None,
        };
        achievements_save(&conn, "10", &[mk("A"), mk("B"), mk("C")]).unwrap();
        unlock_record(&conn, "10", "A", 100, "gse", None).unwrap();
        unlock_record(&conn, "10", "B", 150, "gse", None).unwrap();
        unlock_record(&conn, "10", "C", 200, "gse", None).unwrap(); // fuera: el final no entra
        unlock_record(&conn, "99", "X", 120, "gse", None).unwrap(); // sin esquema: sale con su api_name
        // Sin tabla de rareza.
        let l = unlocks_between(&conn, 100, 200).unwrap();
        assert_eq!(l.iter().map(|u| u.display_name.as_str()).collect::<Vec<_>>(), ["Logro B", "X", "Logro A"]);
        assert_eq!(l[0].icon.as_deref(), Some("B.png"));
        assert!(l.iter().all(|u| u.pct.is_none()));
        // Con rareza (nombre sin distinguir mayusculas, como `apply_rarity`).
        conn.execute_batch(RARITY_SCHEMA).unwrap();
        rarity_store(&conn, 10, &[("a".into(), 2.5)], 1).unwrap();
        let l = unlocks_between(&conn, 0, 1000).unwrap();
        assert_eq!(l.len(), 4);
        assert_eq!(l.iter().find(|u| u.display_name == "Logro A").unwrap().pct, Some(2.5));
        assert_eq!(l.iter().find(|u| u.display_name == "Logro B").unwrap().pct, None);
    }

    #[test]
    fn db_achievements_and_unlocks_crud() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();

        let list = vec![Achievement {
            app_id: "123".into(),
            api_name: "WIN".into(),
            display_name: "Ganador".into(),
            description: "Gana".into(),
            hidden: false,
            icon: Some("w.png".into()),
            icon_gray: None,
            earned: false,
            unlocked_at: None,
            source: "gse".into(),
            stat_current: None,
            stat_max: None,
            rarity_tier: 0,
            rarity_pct: None,
        }];

        achievements_save(&conn, "123", &list).unwrap();
        let loaded = achievements_load(&conn, "123").unwrap();
        assert_eq!(loaded.len(), 1);
        assert!(!loaded[0].earned);

        let is_new = unlock_record(&conn, "123", "WIN", 1700000000, "gse", None).unwrap();
        assert!(is_new);
        let loaded_after = achievements_load(&conn, "123").unwrap();
        assert!(loaded_after[0].earned);
        assert_eq!(loaded_after[0].unlocked_at, Some(1700000000));

        // Preferencia de tarjeta
        assert_eq!(card_pref_get(&conn, "pc/mygame").unwrap(), 1);
        card_pref_set(&conn, "pc/mygame", 8).unwrap();
        assert_eq!(card_pref_get(&conn, "pc/mygame").unwrap(), 8);
    }

    #[test]
    fn global_overview_aggregates_counts_recent_and_rarest() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        let mk = |app_id: &str, api: &str| Achievement {
            app_id: app_id.into(),
            api_name: api.into(),
            display_name: format!("Logro {api}"),
            description: format!("Desc {api}"),
            hidden: false,
            icon: Some(format!("{api}.png")),
            icon_gray: None,
            earned: false,
            unlocked_at: None,
            source: "gse".into(),
            stat_current: None,
            stat_max: None,
            rarity_tier: 0,
            rarity_pct: None,
        };
        // Juego 10: 2 logros, ambos conseguidos (100%).
        achievements_save(&conn, "10", &[mk("10", "A"), mk("10", "B")]).unwrap();
        unlock_record(&conn, "10", "A", 100, "gse", None).unwrap();
        unlock_record(&conn, "10", "B", 300, "gse", None).unwrap();
        // Juego 20: 3 logros, 1 conseguido.
        achievements_save(&conn, "20", &[mk("20", "C"), mk("20", "D"), mk("20", "E")]).unwrap();
        unlock_record(&conn, "20", "C", 200, "gse", None).unwrap();

        // Sin tabla ach_rarity funciona igual (rare_unlocked = 0, rarest vacío).
        let raw_no_rarity = global_overview(&conn, 10, 10).unwrap();
        assert_eq!(raw_no_rarity.apps.len(), 2);
        assert_eq!(raw_no_rarity.apps[0].app_id, "10");
        assert_eq!((raw_no_rarity.apps[0].total, raw_no_rarity.apps[0].unlocked, raw_no_rarity.apps[0].rare_unlocked), (2, 2, 0));
        assert_eq!(raw_no_rarity.apps[1].app_id, "20");
        assert_eq!((raw_no_rarity.apps[1].total, raw_no_rarity.apps[1].unlocked), (3, 1));
        assert_eq!(
            raw_no_rarity.recent.iter().map(|r| r.api_name.as_str()).collect::<Vec<_>>(),
            ["B", "C", "A"]
        );
        assert!(raw_no_rarity.rarest.is_empty());
        assert_eq!(raw_no_rarity.apps[1].levels[5], [1, 3], "sin rareza todo cae en el nivel 5");

        // Con tabla ach_rarity cuenta raros (< 12%) y ordena rarest por pct ascendente.
        conn.execute_batch(RARITY_SCHEMA).unwrap();
        rarity_store(&conn, 10, &[("A".into(), 4.2), ("B".into(), 65.0)], 1).unwrap();
        rarity_store(&conn, 20, &[("C".into(), 9.5), ("D".into(), 1.2)], 1).unwrap(); // D no esta desbloqueado

        let raw = global_overview(&conn, 10, 10).unwrap();
        assert_eq!(raw.apps[0].rare_unlocked, 1); // A = 4.2 < 12
        assert_eq!(raw.apps[1].rare_unlocked, 1); // C = 9.5 < 12 (D no cuenta porque no se ha conseguido)
        assert_eq!(raw.rarest.iter().map(|r| r.api_name.as_str()).collect::<Vec<_>>(), ["A", "C", "B"]);
        assert_eq!(raw.rarest[0].pct, Some(4.2));
        // Juego 10: A legendario (4,2) conseguido, B comun (65) conseguido.
        assert_eq!(raw.apps[0].levels, [[1, 1], [0, 0], [0, 0], [0, 0], [1, 1], [0, 0]]);
        // Juego 20: D legendario sin conseguir, C ultra raro conseguido, E sin dato.
        assert_eq!(raw.apps[1].levels, [[0, 1], [1, 1], [0, 0], [0, 0], [0, 0], [0, 1]]);
    }

    #[test]
    fn parse_schema_rejects_traversal_and_absolute_icons() {
        let json = r#"[
            { "name": "OK_REL", "displayName": "Ok", "icon": "achievement_images/a.jpg", "icongray": "https://cdn.example/b.jpg" },
            { "name": "BAD_TRAV", "displayName": "Bad", "icon": "../../secret.png", "icongray": "C:\\Windows\\win.ini" },
            { "name": "BAD_UNC", "displayName": "Unc", "icon": "\\\\evil\\share\\x.png" }
        ]"#;
        let res = parse_schema_json("480", json, Some(Path::new("/game/steam_settings"))).unwrap();
        assert_eq!(res.len(), 3);
        assert!(res[0].icon.as_deref().unwrap().ends_with("a.jpg"));
        assert_eq!(res[0].icon_gray.as_deref(), Some("https://cdn.example/b.jpg"));
        assert_eq!(res[1].icon, None);
        assert_eq!(res[1].icon_gray, None);
        assert_eq!(res[2].icon, None);
    }

    #[test]
    fn global_overview_ignores_non_numeric_app_id_rarity_join() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch(RARITY_SCHEMA).unwrap();
        let mk = |app: &str, api: &str| Achievement {
            app_id: app.into(),
            api_name: api.into(),
            display_name: api.into(),
            description: String::new(),
            hidden: false,
            icon: None,
            icon_gray: None,
            earned: false,
            unlocked_at: None,
            source: "gse".into(),
            stat_current: None,
            stat_max: None,
            rarity_tier: 0,
            rarity_pct: None,
        };
        // app_id 0 y 480 tienen rarezas en ach_rarity; "manual:1" (CAST->0) y "480_mod" (CAST->480) NO deben heredarlas.
        rarity_store(&conn, 0, &[("A".into(), 1.0)], 1).unwrap();
        rarity_store(&conn, 480, &[("B".into(), 2.0)], 1).unwrap();
        achievements_save(&conn, "manual:1", &[mk("manual:1", "A")]).unwrap();
        unlock_record(&conn, "manual:1", "A", 100, "gse", None).unwrap();
        achievements_save(&conn, "480_mod", &[mk("480_mod", "B")]).unwrap();
        unlock_record(&conn, "480_mod", "B", 200, "gse", None).unwrap();

        let raw = global_overview(&conn, 10, 10).unwrap();
        assert!(raw.rarest.is_empty(), "los app_id no numericos no deben enlazar con ach_rarity");
        assert!(raw.recent.iter().all(|r| r.pct.is_none()));
        assert!(raw.apps.iter().all(|a| a.rare_unlocked == 0));
        let u = unlocks_between(&conn, 0, 500).unwrap();
        assert!(u.iter().all(|r| r.pct.is_none()));
    }
}
