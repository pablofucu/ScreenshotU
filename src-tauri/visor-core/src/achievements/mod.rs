//! Sistema de logros para juegos (Steam oficial, GSE/Goldberg, RUNE, CODEX, SkidRow y TENOKE):
//! - Deteccion profunda de AppID y carpetas de emuladores.
//! - Lectores retrocompatibles de esquemas y progreso (JSON, INI/DAT, Binary VDF de Steam).
//! - Descarga automatica de esquemas y rarezas desde la API publica de Steam e inyeccion en juegos GSE.
//! - Persistencia en SQLite (tablas `achievements`, `achievement_unlocks`, `title_achievements_pref`,
//!   `game_steam_app`, `ach_schema_fetch`, `steam_app_names`).
//! - Resumen para tarjetas en la ficha (variantes 1, 2, 3, 4, 7 y 8).

pub mod detect;
pub mod parsers;
pub mod steam_api;

pub use detect::{
    classify_game, find_app_id, find_app_id_with_steam, find_gse_injection_target,
    find_gse_injection_targets, find_runtime_files, find_runtime_sources, find_schema_file,
    find_steam_schema_bin, find_tenoke_ini, has_steam_integration, has_valid_achievements_json,
    is_goldberg_dll, parse_appmanifest_meta, scan_local_steam_index, steam_library_dirs,
    LocalSteamIndex, RuntimeKind, RuntimeSource,
};
pub use parsers::{
    decode_text_bytes, parse_ini_runtime, parse_runtime_json, parse_schema_json, parse_stats_json,
    parse_steam_schema_bin, parse_steam_user_stats_bin, parse_tenoke_schema, SteamBitDef,
};
pub use steam_api::{
    clean_title_for_steam_match, ensure_cached_icons, fetch_steam_app_name,
    fetch_steam_game_achievements, search_steam_app_id, steam_title_match_key,
    write_gse_schema_if_missing,
};

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
/// Cada cuantos segundos se reintenta un esquema que devolvio 0 logros (7 dias) o con logros (30 dias).
pub const SCHEMA_EMPTY_RETRY_SECS: i64 = 7 * 24 * 3600;
pub const SCHEMA_REFRESH_SECS: i64 = 30 * 24 * 3600;

/// Migracion 23: enlace persistente juego -> Steam AppID, cache de nombres Steam y control de consultas de esquema.
pub const LINK_AND_CACHE_SCHEMA: &str = r#"
CREATE TABLE game_steam_app (
    game_id    TEXT PRIMARY KEY,
    app_id     TEXT NOT NULL,
    source     TEXT NOT NULL DEFAULT 'auto',
    updated_at INTEGER NOT NULL
);
CREATE INDEX idx_game_steam_app_appid ON game_steam_app(app_id);

CREATE TABLE ach_schema_fetch (
    app_id     TEXT PRIMARY KEY,
    fetched_at INTEGER NOT NULL,
    count      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE steam_app_names (
    app_id     TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);
"#;

/// Migracion 25: limpia logros fantasma `.name`/`.desc` de `tenoke.ini`, reinicia consultas vacias de esquema
/// para reintentar con fallback a ingles/busqueda y limpia nombres en clave no enlazados en `steam_app_names`.
pub const CLEANUP_MIGRATION_SQL: &str = r#"
DELETE FROM achievements
WHERE source = 'tenoke'
  AND (
      lower(api_name) LIKE '%.name'
   OR lower(api_name) LIKE '%.desc'
   OR lower(api_name) LIKE '%.display_name'
   OR lower(api_name) LIKE '%.description'
  );

DELETE FROM achievement_unlocks
WHERE source = 'tenoke'
  AND (
      lower(api_name) LIKE '%.name'
   OR lower(api_name) LIKE '%.desc'
   OR lower(api_name) LIKE '%.display_name'
   OR lower(api_name) LIKE '%.description'
  );

DELETE FROM ach_schema_fetch WHERE count = 0;

DELETE FROM steam_app_names
WHERE app_id NOT IN (SELECT DISTINCT app_id FROM game_steam_app);
"#;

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
                display_name = CASE
                    WHEN trim(excluded.display_name) != '' AND excluded.display_name != excluded.api_name THEN excluded.display_name
                    WHEN trim(achievements.display_name) != '' THEN achievements.display_name
                    ELSE excluded.display_name
                END,
                description = CASE
                    WHEN trim(excluded.description) != '' THEN excluded.description
                    ELSE achievements.description
                END,
                hidden = excluded.hidden,
                icon = COALESCE(NULLIF(excluded.icon, ''), achievements.icon),
                icon_gray = COALESCE(NULLIF(excluded.icon_gray, ''), achievements.icon_gray),
                source = CASE
                    WHEN trim(excluded.display_name) != '' AND excluded.display_name != excluded.api_name THEN excluded.source
                    WHEN trim(achievements.display_name) = '' OR achievements.display_name = achievements.api_name THEN excluded.source
                    ELSE achievements.source
                END",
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
    let existing: Option<i64> = c
        .query_row(
            "SELECT unlocked_at FROM achievement_unlocks WHERE app_id = ?1 AND api_name = ?2",
            params![app_id, api_name],
            |r| r.get(0),
        )
        .optional()?;
    match existing {
        None => {
            c.execute(
                "INSERT INTO achievement_unlocks(app_id, api_name, unlocked_at, source, evidence, notified)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                params![app_id, api_name, unlocked_at, source, evidence],
            )?;
            Ok(true)
        }
        Some(prev) => {
            let better = (prev <= 0 && unlocked_at > 0) || (unlocked_at > 0 && unlocked_at < prev);
            if better {
                c.execute(
                    "UPDATE achievement_unlocks SET unlocked_at = ?3, source = ?4, evidence = COALESCE(?5, evidence)
                     WHERE app_id = ?1 AND api_name = ?2",
                    params![app_id, api_name, unlocked_at, source, evidence],
                )?;
            }
            Ok(false)
        }
    }
}

pub fn game_steam_app_get(c: &Connection, game_id: &str) -> Result<Option<String>> {
    let row = c
        .query_row(
            "SELECT app_id FROM game_steam_app WHERE game_id = ?1",
            [game_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    Ok(row)
}

pub fn game_steam_app_get_with_source(c: &Connection, game_id: &str) -> Result<Option<(String, String)>> {
    let row = c
        .query_row(
            "SELECT app_id, source FROM game_steam_app WHERE game_id = ?1",
            [game_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?;
    Ok(row)
}

pub fn game_steam_app_all_with_source(c: &Connection) -> Result<HashMap<String, (String, String)>> {
    let Ok(mut st) = c.prepare("SELECT game_id, app_id, source FROM game_steam_app") else {
        return Ok(HashMap::new());
    };
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
    let mut out = HashMap::new();
    for r in rows {
        let (g, a, s) = r?;
        out.insert(g, (a, s));
    }
    Ok(out)
}

pub fn game_steam_app_set(
    c: &Connection,
    game_id: &str,
    app_id: &str,
    source: &str,
    now_s: i64,
) -> Result<()> {
    c.execute(
        "INSERT INTO game_steam_app(game_id, app_id, source, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(game_id) DO UPDATE SET
            app_id = excluded.app_id,
            source = excluded.source,
            updated_at = excluded.updated_at",
        params![game_id, app_id, source, now_s],
    )?;
    Ok(())
}

pub fn game_steam_app_all(c: &Connection) -> Result<HashMap<String, String>> {
    let Ok(mut st) = c.prepare("SELECT game_id, app_id FROM game_steam_app") else {
        return Ok(HashMap::new());
    };
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = HashMap::new();
    for r in rows {
        let (g, a) = r?;
        out.insert(g, a);
    }
    Ok(out)
}

pub fn schema_fetch_is_stale(c: &Connection, app_id: &str, now_s: i64) -> bool {
    let row: Option<(i64, i64)> = c
        .query_row(
            "SELECT fetched_at, count FROM ach_schema_fetch WHERE app_id = ?1",
            [app_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    match row {
        None => true,
        Some((t, cnt)) => {
            let ttl = if cnt > 0 { SCHEMA_REFRESH_SECS } else { SCHEMA_EMPTY_RETRY_SECS };
            now_s - t >= ttl
        }
    }
}

pub fn schema_fetch_store(c: &Connection, app_id: &str, count: usize, now_s: i64) -> Result<()> {
    c.execute(
        "INSERT INTO ach_schema_fetch(app_id, fetched_at, count) VALUES (?1, ?2, ?3)
         ON CONFLICT(app_id) DO UPDATE SET fetched_at = excluded.fetched_at, count = excluded.count",
        params![app_id, now_s, count as i64],
    )?;
    Ok(())
}

pub fn steam_app_name_get(c: &Connection, app_id: &str) -> Result<Option<String>> {
    let row = c
        .query_row(
            "SELECT name FROM steam_app_names WHERE app_id = ?1",
            [app_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    Ok(row)
}

pub fn steam_app_name_set(c: &Connection, app_id: &str, name: &str, now_s: i64) -> Result<()> {
    c.execute(
        "INSERT INTO steam_app_names(app_id, name, fetched_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(app_id) DO UPDATE SET name = excluded.name, fetched_at = excluded.fetched_at",
        params![app_id, name, now_s],
    )?;
    Ok(())
}

pub fn steam_app_name_all(c: &Connection) -> Result<HashMap<String, String>> {
    let Ok(mut st) = c.prepare("SELECT app_id, name FROM steam_app_names") else {
        return Ok(HashMap::new());
    };
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = HashMap::new();
    for r in rows {
        let (a, n) = r?;
        out.insert(a, n);
    }
    Ok(out)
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
    use std::path::Path;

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

    #[test]
    fn deep_detection_handles_unreal_case_insensitive_and_inis() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        // Estructura Unreal Engine (profundidad 6) con Steam_Settings en mayusculas y steam_appid.txt con NUL
        let sw = root.join("Engine/Binaries/ThirdParty/Steamworks/Steamv164/Win64");
        let ss = sw.join("Steam_Settings");
        std::fs::create_dir_all(&ss).unwrap();
        std::fs::write(sw.join("steam_appid.txt"), b"4150720\n\x00").unwrap();
        std::fs::write(ss.join("configs.app.ini"), "[app::cloud_save::general]\ncreate_default_dir=1\n").unwrap();
        // Herramienta con otro id en tools/ no debe ganar a Steamworks
        std::fs::create_dir_all(root.join("tools/ModUploader")).unwrap();
        std::fs::write(root.join("tools/ModUploader/steam_appid.txt"), "999999").unwrap();

        assert_eq!(find_app_id(root, None).as_deref(), Some("4150720"));
        assert_eq!(find_gse_injection_target(root).as_deref(), Some(ss.as_path()));

        // Escribir schema en Steam_Settings y comprobar deteccion insensible a mayusculas
        let ach = vec![Achievement {
            app_id: "4150720".into(),
            api_name: "TROPHY_01".into(),
            display_name: "Brindis".into(),
            description: "Primero".into(),
            hidden: false,
            icon: None,
            icon_gray: None,
            earned: false,
            unlocked_at: None,
            source: "steam_api".into(),
            stat_current: None,
            stat_max: None,
            rarity_tier: 0,
            rarity_pct: None,
        }];
        assert!(write_gse_schema_if_missing(&ss, "4150720", &ach).unwrap());
        // Segunda escritura no pisa el existente
        assert!(!write_gse_schema_if_missing(&ss, "4150720", &ach).unwrap());
        assert!(find_schema_file(root).is_some());
        assert!(find_gse_injection_target(root).is_none());

        // RUNE / CODEX / TENOKE ini y steam_appid negativo rechazado
        assert_eq!(detect::parse_appid_txt("-1577212907\n"), None);
        assert_eq!(detect::parse_emu_ini_appid("AppId=4019220\n"), Some("4019220".into()));
        assert_eq!(detect::parse_emu_ini_appid("app_id = 3384600 # Layton\n"), Some("3384600".into()));
        assert_eq!(detect::parse_emu_ini_appid("[TENOKE]\nid = 2864560 # Rune Factory\n"), Some("2864560".into()));
    }

    #[test]
    fn deep_detection_handles_steam_appid_inside_unreal_steam_settings_depth_8() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        // Caso real (p. ej. Profesor Layton): `steam_appid.txt` dentro de `steam_settings` a profundidad 8
        let ss = root.join("Engine/Binaries/ThirdParty/Steamworks/Steamv164/Win64/steam_settings");
        std::fs::create_dir_all(&ss).unwrap();
        std::fs::write(ss.join("steam_appid.txt"), "3384600\n").unwrap();
        std::fs::write(
            ss.join("configs.user.ini"),
            "[user::saves]\nlocal_save_path=./path/relative/to/dll\nsaves_folder_name=Custom GSE\n",
        )
        .unwrap();

        let local_ach_dir = ss.parent().unwrap().join("path/relative/to/dll/3384600");
        std::fs::create_dir_all(&local_ach_dir).unwrap();
        let local_ach = local_ach_dir.join("achievements.json");
        std::fs::write(&local_ach, "{}").unwrap();

        assert_eq!(find_app_id(root, None).as_deref(), Some("3384600"));
        assert_eq!(find_gse_injection_target(root).as_deref(), Some(ss.as_path()));
        let env = crate::saves::SaveEnv {
            home: root.to_path_buf(),
            appdata: root.join("appdata"),
            local_appdata: root.join("local"),
            local_low: root.join("locallow"),
            documents: root.join("docs"),
            saved_games: root.join("savedgames"),
            public: root.join("public"),
            public_documents: root.join("public/docs"),
            program_data: root.join("progdata"),
            win_dir: root.join("win"),
            user_name: "user".into(),
            steam: None,
        };
        let custom_save_dir = env.appdata.join("Custom GSE/3384600");
        std::fs::create_dir_all(&custom_save_dir).unwrap();
        let custom_ach = custom_save_dir.join("achievements.json");
        std::fs::write(&custom_ach, "{}").unwrap();

        let sources = find_runtime_sources("3384600", root, &env);
        assert!(sources.iter().any(|s| s.path == local_ach));
        assert!(sources.iter().any(|s| s.path == custom_ach));
    }

    #[test]
    fn parses_rune_codex_skidrow_ali213_and_tenoke() {
        let rune = "\
[BERTY_UNLOCK]
Achieved=1
CurProgress=0
MaxProgress=0
UnlockTime=1796658632

[LOCKED_ONE]
Achieved=0
UnlockTime=0

[SteamAchievements]
00000=BERTY_UNLOCK
Count=1
";
        let m = parse_ini_runtime(rune);
        assert_eq!(m.len(), 1);
        assert_eq!(m["BERTY_UNLOCK"], (true, Some(1796658632)));

        let skid1 = "[AchievementsUnlockTimes]\r\nCertified Mail Mole=1615640787\r\n[Achievements]\r\nCertified Mail Mole=1\r\nPending=0\r\n";
        let m1 = parse_ini_runtime(skid1);
        assert_eq!(m1.len(), 1);
        assert_eq!(m1["Certified Mail Mole"], (true, Some(1615640787)));

        let skid2 = "[Achievements]\r\nnojump=1@nojump@desc@0@100@0@0@1651704847\r\nfail=0@x@y@0@100@0@0@0\r\n";
        let m2 = parse_ini_runtime(skid2);
        assert_eq!(m2.len(), 1);
        assert_eq!(m2["nojump"], (true, Some(1651704847)));

        let ali = "[ACHIEVE_DATA]\r\nEP04_01=0\r\nEP04_02=1,1700000123\r\n";
        let m3 = parse_ini_runtime(ali);
        assert_eq!(m3.len(), 1);
        assert_eq!(m3["EP04_02"], (true, Some(1700000123)));

        let tenoke = "[ACHIEVEMENTS.ACH_000]\nicon = \"abc.jpg\"\nicon_gray = \"def.jpg\"\nhidden = \"1\"\n";
        let ts = parse_tenoke_schema("2864560", tenoke, None);
        assert_eq!(ts.len(), 1);
        assert!(ts[0].hidden);
        assert!(ts[0].icon.as_deref().unwrap().ends_with("/2864560/abc.jpg"));
    }

    #[test]
    fn parses_steam_binary_vdf_schema_and_user_stats() {
        fn push_cstr(buf: &mut Vec<u8>, s: &str) {
            buf.extend_from_slice(s.as_bytes());
            buf.push(0);
        }
        fn push_str(buf: &mut Vec<u8>, k: &str, v: &str) {
            buf.push(0x01);
            push_cstr(buf, k);
            push_cstr(buf, v);
        }
        fn push_i32(buf: &mut Vec<u8>, k: &str, v: i32) {
            buf.push(0x02);
            push_cstr(buf, k);
            buf.extend_from_slice(&v.to_le_bytes());
        }

        // Construir UserGameStatsSchema_550.bin minimo
        let mut sbin = Vec::new();
        sbin.push(0x00); push_cstr(&mut sbin, "550");
        push_str(&mut sbin, "gamename", "Left 4 Dead 2");
        sbin.push(0x00); push_cstr(&mut sbin, "stats");
        sbin.push(0x00); push_cstr(&mut sbin, "0");
        push_str(&mut sbin, "type", "ACHIEVEMENTS");
        sbin.push(0x00); push_cstr(&mut sbin, "bits");
        sbin.push(0x00); push_cstr(&mut sbin, "1");
        push_str(&mut sbin, "name", "ACH_CLOWN");
        sbin.push(0x00); push_cstr(&mut sbin, "display");
        sbin.push(0x00); push_cstr(&mut sbin, "name");
        push_str(&mut sbin, "spanish", "Payaso");
        push_str(&mut sbin, "english", "Clown");
        sbin.push(0x08);
        sbin.push(0x00); push_cstr(&mut sbin, "desc");
        push_str(&mut sbin, "spanish", "Toca la nariz");
        sbin.push(0x08);
        push_str(&mut sbin, "icon", "hash1.jpg");
        sbin.push(0x08); // display
        sbin.push(0x08); // bit 1
        sbin.push(0x08); // bits
        sbin.push(0x08); // stat 0
        sbin.push(0x08); // stats
        sbin.push(0x08); // 550

        let (gname, defs) = parse_steam_schema_bin("550", &sbin).unwrap();
        assert_eq!(gname.as_deref(), Some("Left 4 Dead 2"));
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].achievement.display_name, "Payaso");

        // Construir UserGameStats_1_550.bin con bit 1 activo (mask = 0b10 = 2) y timestamp 1601653044
        let mut ubin = Vec::new();
        ubin.push(0x00); push_cstr(&mut ubin, "cache");
        ubin.push(0x00); push_cstr(&mut ubin, "0");
        push_i32(&mut ubin, "data", 2);
        ubin.push(0x00); push_cstr(&mut ubin, "AchievementTimes");
        push_i32(&mut ubin, "1", 1601653044);
        ubin.push(0x08); // AchievementTimes
        ubin.push(0x08); // stat 0
        ubin.push(0x08); // cache

        let res = parse_steam_user_stats_bin(&ubin, &defs).unwrap();
        assert_eq!(res.get("ACH_CLOWN"), Some(&(true, Some(1601653044))));
    }

    #[test]
    fn parses_steam_get_game_achievements_and_keeps_earliest_unlock() {
        let json = r#"{"response":{"achievements":[{"internal_name":"TROPHY_01","localized_name":"Brindis","localized_desc":"Desc","icon":"aa.jpg","icon_gray":"bb.jpg","hidden":false,"player_percent_unlocked":"94.9"}]}}"#;
        let items = steam_api::parse_get_game_achievements_json(json).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].internal_name, "TROPHY_01");

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        conn.execute_batch(LINK_AND_CACHE_SCHEMA).unwrap();

        // Conservar desbloqueo mas temprano si llegan multiples fuentes (GSE + RUNE)
        assert!(unlock_record(&conn, "4019220", "BERTY", 1796658632, "rune", None).unwrap());
        assert!(!unlock_record(&conn, "4019220", "BERTY", 1791159329, "gse", None).unwrap());
        let ts: i64 = conn
            .query_row(
                "SELECT unlocked_at FROM achievement_unlocks WHERE app_id='4019220' AND api_name='BERTY'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ts, 1791159329);

        // Enlace game <-> app_id
        game_steam_app_set(&conn, "manual:pukey", "4150720", "auto", 100).unwrap();
        assert_eq!(game_steam_app_get(&conn, "manual:pukey").unwrap().as_deref(), Some("4150720"));
    }

    #[test]
    fn parses_tenoke_without_phantom_name_desc_and_localizes() {
        let ini = r#"
[TENOKE]
id = 2864560 # Rune Factory: Guardians of Azuma

[ACHIEVEMENTS.ACH_000]
icon = "aa.jpg"
icon_gray = "bb.jpg"
hidden = "1"

[ACHIEVEMENTS.ACH_000.name]
english = "Earth Dancer"
spanish = "Danzaterra"

[ACHIEVEMENTS.ACH_000.desc]
english = "Earn all Seals."
spanish = "Consigue todos los sellos."

[ACHIEVEMENTS.ACH_001]
icon = "cc.jpg"
hidden = "0"

[ACHIEVEMENTS.ACH_001.name]
english = "Clash of Dragons"
"#;
        let list = parse_tenoke_schema("2864560", ini, None);
        assert_eq!(list.len(), 2, "no debe crear entradas .name/.desc");
        assert_eq!(list[0].api_name, "ACH_000");
        assert_eq!(list[0].display_name, "Danzaterra");
        assert_eq!(list[0].description, "Consigue todos los sellos.");
        assert!(list[0].hidden);
        assert_eq!(list[1].api_name, "ACH_001");
        assert_eq!(list[1].display_name, "Clash of Dragons");
    }

    #[test]
    fn parses_multilingual_schema_json() {
        let json = r#"[
            {
                "name": "ACH_01",
                "hidden": 1,
                "displayName": {
                    "token": "NEW_ACH_1_0",
                    "english": "Wandering in the Dark",
                    "spanish": "Errante en la oscuridad"
                },
                "description": {
                    "english": "Begin a journey.",
                    "spanish": "Comienza un viaje."
                },
                "icon": "achievement_images/a.jpg",
                "icongray": "achievement_images/b.jpg"
            },
            {
                "name": "ACH_02",
                "displayName": { "english": "Only English" },
                "description": { "english": "Desc EN" }
            }
        ]"#;
        let list = parse_schema_json("2552440", json, None).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].display_name, "Errante en la oscuridad");
        assert_eq!(list[0].description, "Comienza un viaje.");
        assert_eq!(list[1].display_name, "Only English");
        assert_eq!(list[1].description, "Desc EN");
    }

    #[test]
    fn detects_classic_goldberg_empty_json_and_onlinefix() {
        let tmp = tempfile::tempdir().unwrap();
        // OnlineFix.ini con RealAppId y FakeAppId
        let of_dir = tmp.path().join("aoe2");
        std::fs::create_dir_all(&of_dir).unwrap();
        std::fs::write(
            of_dir.join("OnlineFix.ini"),
            "[Main]\nRealAppId=221380\nFakeAppId=480\n",
        )
        .unwrap();
        assert_eq!(find_app_id(&of_dir, None).as_deref(), Some("221380"));

        // Goldberg clásico (~1.5 MB) con steam_settings/achievements.json de 0 bytes
        let gb_dir = tmp.path().join("aokana2");
        let ss_dir = gb_dir.join("steam_settings");
        std::fs::create_dir_all(&ss_dir).unwrap();
        let mut fake_dll = vec![0u8; 1_500_000];
        let sig = b"steam_settings/achievements.json";
        fake_dll[1000..1000 + sig.len()].copy_from_slice(sig);
        std::fs::write(gb_dir.join("steam_api.dll"), &fake_dll).unwrap();
        std::fs::write(ss_dir.join("achievements.json"), b"").unwrap();
        std::fs::write(ss_dir.join("steam_appid.txt"), b"2206340").unwrap();

        assert!(is_goldberg_dll(&gb_dir.join("steam_api.dll")));
        assert!(!has_valid_achievements_json(&ss_dir));
        let targets = find_gse_injection_targets(&gb_dir);
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0], ss_dir);
        assert_eq!(classify_game(&gb_dir, None).dll_state, "emulator");
    }

    #[test]
    fn storesearch_matches_clean_titles_and_skips_demos() {
        let body = r#"{
            "items": [
                {"id": 9999, "name": "Trails in the Sky 1st Chapter Demo"},
                {"id": 3375780, "name": "Trails in the Sky 1st Chapter"},
                {"id": 8888, "name": "Trails in the Sky 1st Chapter Soundtrack"}
            ]
        }"#;
        let raw = crate::games::norm_key("Trails in the Sky 1st Chapter (Remake)");
        let clean = steam_title_match_key("Trails in the Sky 1st Chapter (Remake)");
        let hit = steam_api::parse_storesearch_best_match(body, &raw, &clean, false).unwrap();
        assert_eq!(
            hit,
            Some(("3375780".to_string(), "Trails in the Sky 1st Chapter".to_string()))
        );
    }

    #[test]
    fn official_steam_app_id_for_exe_detects_manifest_and_skips_emu() {
        let tmp = tempfile::tempdir().unwrap();
        let steam_root = tmp.path().join("Steam");
        let steamapps = steam_root.join("steamapps");
        let game_root = steamapps.join("common").join("Fate EXTRA Record Demo");
        let nested = game_root.join("Record").join("Binaries").join("Win64");
        let mod_root = steamapps.join("common").join("ModdedGame");
        let mod_nested = mod_root.join("Binaries");
        let external = tmp.path().join("Games").join("LocalGame");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir_all(&mod_nested).unwrap();
        std::fs::create_dir_all(&external).unwrap();

        std::fs::write(
            steamapps.join("appmanifest_4379410.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"4379410\"\n\t\"name\"\t\t\"Fate/EXTRA Record DEMO ver.\"\n\t\"installdir\"\t\t\"Fate EXTRA Record Demo\"\n}\n",
        )
        .unwrap();
        std::fs::write(
            steamapps.join("appmanifest_999999.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"999999\"\n\t\"name\"\t\t\"Modded\"\n\t\"installdir\"\t\t\"ModdedGame\"\n}\n",
        )
        .unwrap();

        let root_exe = game_root.join("Record.exe");
        let nested_exe = nested.join("Record-Win64-Shipping.exe");
        let mod_exe = mod_nested.join("Game.exe");
        let ext_exe = external.join("Game.exe");
        std::fs::write(&root_exe, b"").unwrap();
        std::fs::write(&nested_exe, b"").unwrap();
        std::fs::write(&mod_exe, b"").unwrap();
        std::fs::write(&ext_exe, b"").unwrap();
        std::fs::write(mod_root.join("OnlineFix.ini"), b"[Main]\nRealAppId=480\n").unwrap();

        assert_eq!(detect::find_official_steam_app_id_for_exe(&root_exe, &steam_root).as_deref(), Some("4379410"));
        assert_eq!(detect::find_official_steam_app_id_for_exe(&nested_exe, &steam_root).as_deref(), Some("4379410"));
        assert_eq!(detect::find_official_steam_app_id_for_exe(&mod_exe, &steam_root), None);
        assert_eq!(detect::find_official_steam_app_id_for_exe(&ext_exe, &steam_root), None);
    }
}
