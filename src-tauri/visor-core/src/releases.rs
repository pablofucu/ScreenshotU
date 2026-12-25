//! Calendario de lanzamientos: esquema SQLite, modelo, parseo de fechas parciales
//! (VNDB, Steam, IGDB) y logica de cuenta atras / refresco diario.
//! La interfaz nunca mezcla estos lanzamientos con las categorias de la biblioteca.
use anyhow::Result;
use chrono::{Datelike, NaiveDate, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Intervalo minimo entre comprobaciones automaticas de fechas (24 horas).
pub const AUTO_REFRESH_MS: i64 = 24 * 60 * 60 * 1000;

/// Migracion 29: tabla `tracked_releases` para el calendario de lanzamientos seguidos.
pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS tracked_releases (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    title            TEXT NOT NULL,
    cat              TEXT NOT NULL DEFAULT 'pc',
    year             INTEGER NOT NULL,
    month            INTEGER,
    day              INTEGER,
    manual_date      INTEGER NOT NULL DEFAULT 0,
    prev_year        INTEGER,
    prev_month       INTEGER,
    prev_day         INTEGER,
    shifted_at_ms    INTEGER,
    source           TEXT NOT NULL DEFAULT 'manual',
    ext_id           TEXT NOT NULL DEFAULT '',
    cover_url        TEXT,
    cover_local      TEXT,
    screenshots_json TEXT NOT NULL DEFAULT '[]',
    trailer_url      TEXT,
    trailer_title    TEXT,
    summary          TEXT NOT NULL DEFAULT '',
    note             TEXT NOT NULL DEFAULT '',
    last_checked_ms  INTEGER,
    added_ms         INTEGER NOT NULL DEFAULT 0,
    UNIQUE(source, ext_id)
);
CREATE INDEX IF NOT EXISTS idx_tracked_releases_date ON tracked_releases(year, month, day);
"#;

/// Migracion 30: columnas de lista de deseados (`in_wishlist`, `wish_pos`) y tabla
/// `title_ext_ids` para asociar Steam AppID / VNDB ID / IGDB ID a cualquier juego de la biblioteca.
pub const WISHLIST_SCHEMA: &str = r#"
ALTER TABLE tracked_releases ADD COLUMN in_wishlist INTEGER NOT NULL DEFAULT 1;
ALTER TABLE tracked_releases ADD COLUMN wish_pos INTEGER;
CREATE TABLE IF NOT EXISTS title_ext_ids (
    title_id     TEXT PRIMARY KEY,
    steam_app_id TEXT,
    vndb_id      TEXT,
    igdb_id      TEXT,
    updated_ms   INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_title_ext_steam ON title_ext_ids(steam_app_id);
CREATE INDEX IF NOT EXISTS idx_title_ext_vndb ON title_ext_ids(vndb_id);
CREATE INDEX IF NOT EXISTS idx_title_ext_igdb ON title_ext_ids(igdb_id);
"#;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TitleExtIds {
    pub title_id: String,
    pub steam_app_id: Option<String>,
    pub vndb_id: Option<String>,
    pub igdb_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseItem {
    pub id: i64,
    pub title: String,
    /// Categoria del visor: "switch" | "pc" | "vn" | "jvn".
    pub cat: String,
    pub year: i32,
    pub month: Option<u8>,
    pub day: Option<u8>,
    /// 1/true si el usuario fijó la fecha a mano (las actualizaciones de la BD no la pisan).
    pub manual_date: bool,
    pub prev_year: Option<i32>,
    pub prev_month: Option<u8>,
    pub prev_day: Option<u8>,
    pub shifted_at_ms: Option<i64>,
    /// "vndb" | "steam" | "igdb" | "manual".
    pub source: String,
    pub ext_id: String,
    pub cover_url: Option<String>,
    pub cover_local: Option<String>,
    pub screenshots: Vec<String>,
    pub trailer_url: Option<String>,
    pub trailer_title: Option<String>,
    pub summary: String,
    pub note: String,
    pub last_checked_ms: Option<i64>,
    pub added_ms: i64,
    /// True mientras el titulo esta activo en la pantalla de Deseados (pasa a false al entrar en biblioteca/Pendiente).
    pub in_wishlist: bool,
    /// Posicion de prioridad personalizada dentro de su plataforma (menor = antes).
    pub wish_pos: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseCandidate {
    pub title: String,
    pub cat: String,
    pub year: i32,
    pub month: Option<u8>,
    pub day: Option<u8>,
    pub source: String,
    pub ext_id: String,
    pub cover_url: Option<String>,
    #[serde(default)]
    pub screenshots: Vec<String>,
    pub trailer_url: Option<String>,
    pub trailer_title: Option<String>,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseEvent {
    pub id: String,
    pub name: String,
    pub date_label: String,
    /// "igdb" | "vndb" | "steam".
    pub source: String,
    pub start_time: Option<i64>,
    pub color: String,
    pub games: Vec<ReleaseCandidate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewReleaseInput {
    pub title: String,
    pub cat: String,
    pub year: i32,
    pub month: Option<u8>,
    pub day: Option<u8>,
    #[serde(default)]
    pub manual_date: bool,
    pub source: String,
    pub ext_id: String,
    pub cover_url: Option<String>,
    pub cover_local: Option<String>,
    #[serde(default)]
    pub screenshots: Vec<String>,
    pub trailer_url: Option<String>,
    pub trailer_title: Option<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReleaseInput {
    pub id: i64,
    pub title: Option<String>,
    pub cat: Option<String>,
    pub year: Option<i32>,
    /// `Some(None)` limpia el mes; `None` no lo toca.
    pub month: Option<Option<u8>>,
    /// `Some(None)` limpia el dia; `None` no lo toca.
    pub day: Option<Option<u8>>,
    pub manual_date: Option<bool>,
    pub note: Option<String>,
    #[serde(default)]
    pub in_wishlist: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRefreshData {
    pub year: i32,
    pub month: Option<u8>,
    pub day: Option<u8>,
    pub cover_url: Option<String>,
    pub screenshots: Vec<String>,
    pub trailer_url: Option<String>,
    pub trailer_title: Option<String>,
    pub summary: String,
}

/* ---------- saneado de categorias y fechas ---------- */

pub fn sanitize_cat(cat: &str) -> &'static str {
    match cat.trim().to_ascii_lowercase().as_str() {
        "switch" => "switch",
        "vn" => "vn",
        "jvn" => "jvn",
        _ => "pc",
    }
}

pub fn sanitize_source(src: &str) -> &'static str {
    match src.trim().to_ascii_lowercase().as_str() {
        "vndb" => "vndb",
        "steam" => "steam",
        "igdb" => "igdb",
        _ => "manual",
    }
}

pub fn sanitize_date(year: i32, month: Option<u8>, day: Option<u8>) -> (i32, Option<u8>, Option<u8>) {
    let y = year.clamp(1980, 2100);
    let m = month.filter(|m| (1..=12).contains(m));
    let d = match (m, day) {
        (Some(mv), Some(dv)) if dv >= 1 && dv <= days_in_month(y, mv) => Some(dv),
        _ => None,
    };
    (y, m, d)
}

pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Parsea el campo `released` de VNDB API v2: "YYYY-MM-DD", "YYYY-MM", "YYYY" o "TBA".
pub fn parse_vndb_released(raw: &str, fallback_year: i32) -> (i32, Option<u8>, Option<u8>) {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("tba") {
        return (fallback_year, None, None);
    }
    let parts: Vec<&str> = s.split('-').collect();
    let year = parts.first().and_then(|p| p.parse::<i32>().ok()).unwrap_or(fallback_year);
    let month = parts.get(1).and_then(|p| p.parse::<u8>().ok());
    let day = parts.get(2).and_then(|p| p.parse::<u8>().ok());
    sanitize_date(year, month, day)
}

fn month_from_name(token: &str) -> Option<u8> {
    let clean = token.trim().trim_end_matches([',', '.']).to_ascii_lowercase();
    match clean.as_str() {
        "jan" | "january" | "ene" | "enero" => Some(1),
        "feb" | "february" | "febrero" => Some(2),
        "mar" | "march" | "marzo" => Some(3),
        "apr" | "april" | "abr" | "abril" => Some(4),
        "may" | "mayo" => Some(5),
        "jun" | "june" | "junio" => Some(6),
        "jul" | "july" | "julio" => Some(7),
        "aug" | "august" | "ago" | "agosto" => Some(8),
        "sep" | "sept" | "september" | "septiembre" | "setiembre" => Some(9),
        "oct" | "october" | "octubre" => Some(10),
        "nov" | "november" | "noviembre" => Some(11),
        "dec" | "december" | "dic" | "diciembre" => Some(12),
        _ => None,
    }
}

/// Parsea fechas de Steam Store en ingles o español:
/// "14 Jan, 2027", "14 ENE 2027", "Jan 2027", "Q2 2027", "2027", "Coming soon", "Próximamente".
pub fn parse_steam_date(raw: &str, fallback_year: i32) -> (i32, Option<u8>, Option<u8>) {
    let s = raw.trim();
    if s.is_empty() {
        return (fallback_year, None, None);
    }
    let lower = s.to_ascii_lowercase();
    if lower.contains("coming soon") || lower.contains("proximamente") || lower.contains("próximamente") || lower.contains("to be announced") || lower == "tba" {
        return (fallback_year, None, None);
    }
    // Año de 4 cifras
    let mut year = fallback_year;
    for tok in s.split(|c: char| !c.is_ascii_alphanumeric()) {
        if tok.len() == 4 && tok.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(y) = tok.parse::<i32>() {
                if (1980..=2100).contains(&y) {
                    year = y;
                    break;
                }
            }
        }
    }
    // Trimestre tipo "Q1 2027" -> solo año (o si no hay mes, se deja TBA en ese año)
    if lower.contains("q1") || lower.contains("q2") || lower.contains("q3") || lower.contains("q4") {
        return (year, None, None);
    }
    let mut month: Option<u8> = None;
    let mut day: Option<u8> = None;
    for tok in s.split(|c: char| c.is_whitespace() || c == ',' || c == '-' || c == '/') {
        let t = tok.trim().trim_end_matches('.');
        if t.is_empty() || t.eq_ignore_ascii_case("de") {
            continue;
        }
        if month.is_none() {
            if let Some(m) = month_from_name(t) {
                month = Some(m);
                continue;
            }
        }
        if day.is_none() && t.len() <= 2 && t.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(d) = t.parse::<u8>() {
                if (1..=31).contains(&d) {
                    day = Some(d);
                }
            }
        }
    }
    sanitize_date(year, month, day)
}

/// Convierte timestamp Unix (segundos) de IGDB a (year, Some(month), Some(day)).
pub fn unix_ts_to_ymd(ts: i64) -> Option<(i32, Option<u8>, Option<u8>)> {
    let dt = Utc.timestamp_opt(ts, 0).single()?;
    Some((dt.year(), Some(dt.month() as u8), Some(dt.day() as u8)))
}

/// Dias restantes hasta la fecha del lanzamiento desde `today` (negativo si ya salio, None si TBA).
pub fn days_until(year: i32, month: Option<u8>, day: Option<u8>, today: (i32, u8, u8)) -> Option<i64> {
    let m = month?;
    let d = day.unwrap_or(15).min(days_in_month(year, m));
    let target = NaiveDate::from_ymd_opt(year, m as u32, d as u32)?;
    let now = NaiveDate::from_ymd_opt(today.0, today.1 as u32, today.2 as u32)?;
    Some((target - now).num_days())
}

/// True si conviene refrescar automaticamente (nunca comprobado o han pasado >= 24 h).
pub fn should_auto_refresh(last_checked_ms: Option<i64>, now_ms: i64) -> bool {
    match last_checked_ms {
        None => true,
        Some(prev) => now_ms.saturating_sub(prev) >= AUTO_REFRESH_MS,
    }
}

/// Nombre seguro para guardar portadas descargadas en disco.
pub fn safe_cover_stem(source: &str, ext_id: &str) -> String {
    let clean_src = sanitize_source(source);
    let clean_id: String = ext_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let h = ext_id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |acc, b| (acc ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{clean_src}_{}_{:08x}", clean_id.trim_matches('_'), h as u32)
}

/// Normaliza un titulo para comparar coincidencias con la biblioteca sin depender de puntuacion ni mayusculas.
pub fn normalize_title_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/* ---------- SQLite CRUD ---------- */

fn row_to_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<ReleaseItem> {
    let shots_raw: String = r.get(15)?;
    let screenshots: Vec<String> = serde_json::from_str(&shots_raw).unwrap_or_default();
    Ok(ReleaseItem {
        id: r.get(0)?,
        title: r.get(1)?,
        cat: r.get(2)?,
        year: r.get(3)?,
        month: r.get::<_, Option<i64>>(4)?.map(|v| v as u8),
        day: r.get::<_, Option<i64>>(5)?.map(|v| v as u8),
        manual_date: r.get::<_, i64>(6)? != 0,
        prev_year: r.get(7)?,
        prev_month: r.get::<_, Option<i64>>(8)?.map(|v| v as u8),
        prev_day: r.get::<_, Option<i64>>(9)?.map(|v| v as u8),
        shifted_at_ms: r.get(10)?,
        source: r.get(11)?,
        ext_id: r.get(12)?,
        cover_url: r.get(13)?,
        cover_local: r.get(14)?,
        screenshots,
        trailer_url: r.get(16)?,
        trailer_title: r.get(17)?,
        summary: r.get(18)?,
        note: r.get(19)?,
        last_checked_ms: r.get(20)?,
        added_ms: r.get(21)?,
        in_wishlist: r.get::<_, i64>(22)? != 0,
        wish_pos: r.get(23)?,
    })
}

const SELECT_COLS: &str = "id, title, cat, year, month, day, manual_date, prev_year, prev_month, prev_day, shifted_at_ms, source, ext_id, cover_url, cover_local, screenshots_json, trailer_url, trailer_title, summary, note, last_checked_ms, added_ms, in_wishlist, wish_pos";

pub fn list(conn: &Connection) -> Result<Vec<ReleaseItem>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLS} FROM tracked_releases
         ORDER BY year ASC, COALESCE(month, 13) ASC, COALESCE(day, 32) ASC, title COLLATE NOCASE ASC"
    ))?;
    let rows = stmt.query_map([], row_to_item)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn get_by_id(conn: &Connection, id: i64) -> Result<Option<ReleaseItem>> {
    Ok(conn
        .query_row(&format!("SELECT {SELECT_COLS} FROM tracked_releases WHERE id = ?1"), [id], row_to_item)
        .optional()?)
}

pub fn upsert(conn: &Connection, input: &NewReleaseInput, now_ms: i64) -> Result<ReleaseItem> {
    let cat = sanitize_cat(&input.cat);
    let source = sanitize_source(&input.source);
    let ext_id = if input.ext_id.trim().is_empty() {
        format!("manual-{now_ms}")
    } else {
        input.ext_id.trim().to_string()
    };
    let (year, month, day) = sanitize_date(input.year, input.month, input.day);
    let shots_json = serde_json::to_string(&input.screenshots)?;
    let next_pos: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(wish_pos), 0) + 1 FROM tracked_releases WHERE cat = ?1 AND in_wishlist = 1",
            [cat],
            |r| r.get(0),
        )
        .unwrap_or(1);
    conn.execute(
        "INSERT INTO tracked_releases (
            title, cat, year, month, day, manual_date, source, ext_id,
            cover_url, cover_local, screenshots_json, trailer_url, trailer_title,
            summary, note, last_checked_ms, added_ms, in_wishlist, wish_pos
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16, 1, ?17)
        ON CONFLICT(source, ext_id) DO UPDATE SET
            title = excluded.title,
            cat = excluded.cat,
            year = excluded.year,
            month = excluded.month,
            day = excluded.day,
            manual_date = excluded.manual_date,
            cover_url = COALESCE(excluded.cover_url, tracked_releases.cover_url),
            cover_local = COALESCE(excluded.cover_local, tracked_releases.cover_local),
            screenshots_json = CASE WHEN excluded.screenshots_json != '[]' THEN excluded.screenshots_json ELSE tracked_releases.screenshots_json END,
            trailer_url = COALESCE(excluded.trailer_url, tracked_releases.trailer_url),
            trailer_title = COALESCE(excluded.trailer_title, tracked_releases.trailer_title),
            summary = CASE WHEN excluded.summary != '' THEN excluded.summary ELSE tracked_releases.summary END,
            last_checked_ms = excluded.last_checked_ms,
            in_wishlist = 1,
            wish_pos = COALESCE(tracked_releases.wish_pos, excluded.wish_pos)",
        params![
            input.title.trim(),
            cat,
            year,
            month.map(i64::from),
            day.map(i64::from),
            if input.manual_date { 1i64 } else { 0i64 },
            source,
            ext_id,
            input.cover_url,
            input.cover_local,
            shots_json,
            input.trailer_url,
            input.trailer_title,
            input.summary.trim(),
            input.note.trim(),
            now_ms,
            next_pos,
        ],
    )?;
    let item = conn.query_row(
        &format!("SELECT {SELECT_COLS} FROM tracked_releases WHERE source = ?1 AND ext_id = ?2"),
        params![source, ext_id],
        row_to_item,
    )?;
    Ok(item)
}

pub fn update(conn: &Connection, upd: &UpdateReleaseInput) -> Result<Option<ReleaseItem>> {
    let Some(cur) = get_by_id(conn, upd.id)? else {
        return Ok(None);
    };
    let title = upd.title.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.title);
    let cat = upd.cat.as_deref().map(sanitize_cat).unwrap_or(&cur.cat);
    let raw_year = upd.year.unwrap_or(cur.year);
    let raw_month = match upd.month {
        Some(v) => v,
        None => cur.month,
    };
    let raw_day = match upd.day {
        Some(v) => v,
        None => cur.day,
    };
    let (year, month, day) = sanitize_date(raw_year, raw_month, raw_day);
    let date_changed = (year, month, day) != (cur.year, cur.month, cur.day);
    let manual_date = upd.manual_date.unwrap_or(cur.manual_date || date_changed);
    let note = upd.note.as_deref().map(str::trim).unwrap_or(&cur.note);
    let in_wishlist = upd.in_wishlist.unwrap_or(cur.in_wishlist);
    // Si el usuario cambia la fecha a mano, limpiamos el aviso de retraso remoto.
    let (prev_y, prev_m, prev_d, shifted_at) = if date_changed {
        (None, None, None, None)
    } else {
        (cur.prev_year, cur.prev_month, cur.prev_day, cur.shifted_at_ms)
    };
    conn.execute(
        "UPDATE tracked_releases
         SET title = ?1, cat = ?2, year = ?3, month = ?4, day = ?5, manual_date = ?6,
             prev_year = ?7, prev_month = ?8, prev_day = ?9, shifted_at_ms = ?10, note = ?11,
             in_wishlist = ?12
         WHERE id = ?13",
        params![
            title,
            cat,
            year,
            month.map(i64::from),
            day.map(i64::from),
            if manual_date { 1i64 } else { 0i64 },
            prev_y,
            prev_m.map(i64::from),
            prev_d.map(i64::from),
            shifted_at,
            note,
            if in_wishlist { 1i64 } else { 0i64 },
            upd.id,
        ],
    )?;
    get_by_id(conn, upd.id)
}

pub fn set_in_wishlist(conn: &Connection, id: i64, in_wishlist: bool) -> Result<Option<ReleaseItem>> {
    conn.execute(
        "UPDATE tracked_releases SET in_wishlist = ?1 WHERE id = ?2",
        params![if in_wishlist { 1i64 } else { 0i64 }, id],
    )?;
    get_by_id(conn, id)
}

/// Guarda el orden personalizado de Deseados (`wish_pos = 1..N`) dentro de una plataforma.
pub fn set_wishlist_order(conn: &Connection, cat: &str, ids: &[i64]) -> Result<()> {
    let clean_cat = sanitize_cat(cat);
    for (idx, id) in ids.iter().enumerate() {
        conn.execute(
            "UPDATE tracked_releases SET wish_pos = ?1 WHERE id = ?2 AND cat = ?3",
            params![(idx as i64) + 1, id, clean_cat],
        )?;
    }
    Ok(())
}

/// Asocia identificadores externos (Steam AppID, VNDB ID, IGDB ID) a un titulo de la biblioteca.
pub fn set_title_ext_ids(
    conn: &Connection,
    title_id: &str,
    steam_app_id: Option<&str>,
    vndb_id: Option<&str>,
    igdb_id: Option<&str>,
    now_ms: i64,
) -> Result<()> {
    let tid = title_id.trim();
    if tid.is_empty() {
        return Ok(());
    }
    let clean = |v: Option<&str>| v.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let s = clean(steam_app_id);
    let v = clean(vndb_id);
    let g = clean(igdb_id);
    if s.is_none() && v.is_none() && g.is_none() {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO title_ext_ids (title_id, steam_app_id, vndb_id, igdb_id, updated_ms)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(title_id) DO UPDATE SET
             steam_app_id = COALESCE(excluded.steam_app_id, title_ext_ids.steam_app_id),
             vndb_id = COALESCE(excluded.vndb_id, title_ext_ids.vndb_id),
             igdb_id = COALESCE(excluded.igdb_id, title_ext_ids.igdb_id),
             updated_ms = excluded.updated_ms",
        params![tid, s, v, g, now_ms],
    )?;
    Ok(())
}

pub fn list_title_ext_ids(conn: &Connection) -> Result<Vec<TitleExtIds>> {
    let mut stmt = conn.prepare("SELECT title_id, steam_app_id, vndb_id, igdb_id FROM title_ext_ids")?;
    let rows = stmt.query_map([], |r| {
        Ok(TitleExtIds {
            title_id: r.get(0)?,
            steam_app_id: r.get(1)?,
            vndb_id: r.get(2)?,
            igdb_id: r.get(3)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Quita de Deseados (`in_wishlist = 0`) cualquier titulo que ya figure en la biblioteca por
/// Steam AppID, VNDB ID, IGDB ID o nombre normalizado. Devuelve los IDs actualizados.
pub fn reconcile_wishlist(
    conn: &Connection,
    steam_ids: &[String],
    vndb_ids: &[String],
    igdb_ids: &[String],
    norm_names: &[String],
) -> Result<Vec<i64>> {
    use std::collections::HashSet;
    let mut steam_set: HashSet<String> = steam_ids.iter().map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect();
    let mut vndb_set: HashSet<String> = vndb_ids.iter().map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect();
    let mut igdb_set: HashSet<String> = igdb_ids.iter().map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()).collect();
    let name_set: HashSet<String> = norm_names.iter().map(|s| normalize_title_key(s)).filter(|s| s.len() >= 3).collect();

    for ext in list_title_ext_ids(conn)? {
        if let Some(s) = ext.steam_app_id {
            steam_set.insert(s.trim().to_ascii_lowercase());
        }
        if let Some(v) = ext.vndb_id {
            vndb_set.insert(v.trim().to_ascii_lowercase());
        }
        if let Some(g) = ext.igdb_id {
            igdb_set.insert(g.trim().to_ascii_lowercase());
        }
    }

    let items = list(conn)?;
    let mut removed = Vec::new();
    for it in items {
        if !it.in_wishlist {
            continue;
        }
        let ext = it.ext_id.trim().to_ascii_lowercase();
        let matched = match it.source.as_str() {
            "steam" if !ext.is_empty() && steam_set.contains(&ext) => true,
            "vndb" if !ext.is_empty() && vndb_set.contains(&ext) => true,
            "igdb" if !ext.is_empty() && igdb_set.contains(&ext) => true,
            _ => {
                let key = normalize_title_key(&it.title);
                key.len() >= 3 && name_set.contains(&key)
            }
        };
        if matched {
            conn.execute("UPDATE tracked_releases SET in_wishlist = 0 WHERE id = ?1", [it.id])?;
            removed.push(it.id);
        }
    }
    Ok(removed)
}

pub fn remove(conn: &Connection, id: i64) -> Result<bool> {
    let n = conn.execute("DELETE FROM tracked_releases WHERE id = ?1", [id])?;
    Ok(n > 0)
}

pub fn set_cover_local(conn: &Connection, id: i64, local_path: &str) -> Result<()> {
    conn.execute("UPDATE tracked_releases SET cover_local = ?1 WHERE id = ?2", params![local_path, id])?;
    Ok(())
}

/// Actualiza un titulo tras consultar la BD remota.
/// - Si `manual_date == true`, NO se toca la fecha (se conserva la del usuario).
/// - Si la fecha cambia respecto a la guardada, se guarda la anterior en `prev_*` y `shifted_at_ms`.
/// Devuelve `true` si la fecha cambio.
pub fn apply_remote_refresh(conn: &Connection, id: i64, remote: &RemoteRefreshData, now_ms: i64) -> Result<bool> {
    let Some(cur) = get_by_id(conn, id)? else {
        return Ok(false);
    };
    let (ry, rm, rd) = sanitize_date(remote.year, remote.month, remote.day);
    let shots_json = if remote.screenshots.is_empty() {
        serde_json::to_string(&cur.screenshots)?
    } else {
        serde_json::to_string(&remote.screenshots)?
    };
    let cover_url = remote.cover_url.as_deref().or(cur.cover_url.as_deref());
    let trailer_url = remote.trailer_url.as_deref().or(cur.trailer_url.as_deref());
    let trailer_title = remote.trailer_title.as_deref().or(cur.trailer_title.as_deref());
    let summary = if remote.summary.trim().is_empty() {
        cur.summary.as_str()
    } else {
        remote.summary.trim()
    };

    if cur.manual_date {
        conn.execute(
            "UPDATE tracked_releases
             SET cover_url = ?1, screenshots_json = ?2, trailer_url = ?3, trailer_title = ?4,
                 summary = ?5, last_checked_ms = ?6
             WHERE id = ?7",
            params![cover_url, shots_json, trailer_url, trailer_title, summary, now_ms, id],
        )?;
        return Ok(false);
    }

    let shifted = (ry, rm, rd) != (cur.year, cur.month, cur.day);
    let (prev_y, prev_m, prev_d, shifted_at) = if shifted {
        (Some(cur.year), cur.month, cur.day, Some(now_ms))
    } else {
        (cur.prev_year, cur.prev_month, cur.prev_day, cur.shifted_at_ms)
    };
    conn.execute(
        "UPDATE tracked_releases
         SET year = ?1, month = ?2, day = ?3,
             prev_year = ?4, prev_month = ?5, prev_day = ?6, shifted_at_ms = ?7,
             cover_url = ?8, screenshots_json = ?9, trailer_url = ?10, trailer_title = ?11,
             summary = ?12, last_checked_ms = ?13
         WHERE id = ?14",
        params![
            ry,
            rm.map(i64::from),
            rd.map(i64::from),
            prev_y,
            prev_m.map(i64::from),
            prev_d.map(i64::from),
            shifted_at,
            cover_url,
            shots_json,
            trailer_url,
            trailer_title,
            summary,
            now_ms,
            id,
        ],
    )?;
    Ok(shifted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    #[test]
    fn parses_vndb_dates() {
        assert_eq!(parse_vndb_released("2027-01-14", 2027), (2027, Some(1), Some(14)));
        assert_eq!(parse_vndb_released("2027-06", 2027), (2027, Some(6), None));
        assert_eq!(parse_vndb_released("2027", 2026), (2027, None, None));
        assert_eq!(parse_vndb_released("TBA", 2027), (2027, None, None));
        assert_eq!(parse_vndb_released("2027-02-31", 2027), (2027, Some(2), None));
    }

    #[test]
    fn parses_steam_dates_en_and_es() {
        assert_eq!(parse_steam_date("14 Jan, 2027", 2026), (2027, Some(1), Some(14)));
        assert_eq!(parse_steam_date("26 mar 2027", 2026), (2027, Some(3), Some(26)));
        assert_eq!(parse_steam_date("May 2027", 2026), (2027, Some(5), None));
        assert_eq!(parse_steam_date("Q3 2028", 2026), (2028, None, None));
        assert_eq!(parse_steam_date("Próximamente", 2027), (2027, None, None));
    }

    #[test]
    fn countdown_and_refresh_cooldown() {
        assert_eq!(days_until(2027, Some(1), Some(14), (2027, 1, 7)), Some(7));
        assert_eq!(days_until(2027, Some(1), Some(7), (2027, 1, 7)), Some(0));
        assert_eq!(days_until(2027, Some(1), Some(6), (2027, 1, 7)), Some(-1));
        assert_eq!(days_until(2027, None, None, (2027, 1, 7)), None);
        assert!(should_auto_refresh(None, 1000));
        assert!(!should_auto_refresh(Some(1000), 1000 + AUTO_REFRESH_MS - 1));
        assert!(should_auto_refresh(Some(1000), 1000 + AUTO_REFRESH_MS));
    }

    #[test]
    fn crud_manual_override_and_shift_tracking() {
        let db = Db::open_memory().unwrap();
        db.with(|c| {
            let item = upsert(
                c,
                &NewReleaseInput {
                    title: "Sakura no Toki".into(),
                    cat: "vn".into(),
                    year: 2027,
                    month: Some(3),
                    day: Some(12),
                    manual_date: false,
                    source: "vndb".into(),
                    ext_id: "v20431".into(),
                    cover_url: Some("https://example.com/cover.jpg".into()),
                    cover_local: None,
                    screenshots: vec!["https://example.com/s1.jpg".into()],
                    trailer_url: None,
                    trailer_title: None,
                    summary: "Resumen inicial".into(),
                    note: "Edición EN".into(),
                },
                1000,
            )
            .unwrap();
            assert_eq!((item.year, item.month, item.day), (2027, Some(3), Some(12)));

            // Refresco remoto mueve la fecha -> guarda prev_* y shifted_at_ms
            let shifted = apply_remote_refresh(
                c,
                item.id,
                &RemoteRefreshData {
                    year: 2027,
                    month: Some(3),
                    day: Some(26),
                    cover_url: None,
                    screenshots: vec!["https://example.com/s2.jpg".into()],
                    trailer_url: Some("https://youtu.be/abc".into()),
                    trailer_title: Some("PV".into()),
                    summary: "Actualizado".into(),
                },
                2000,
            )
            .unwrap();
            assert!(shifted);
            let after_shift = get_by_id(c, item.id).unwrap().unwrap();
            assert_eq!((after_shift.year, after_shift.month, after_shift.day), (2027, Some(3), Some(26)));
            assert_eq!((after_shift.prev_year, after_shift.prev_month, after_shift.prev_day), (Some(2027), Some(3), Some(12)));
            assert_eq!(after_shift.shifted_at_ms, Some(2000));
            assert_eq!(after_shift.trailer_url.as_deref(), Some("https://youtu.be/abc"));

            // Usuario fija fecha a mano -> el refresco remoto NO la pisa
            let manual = update(
                c,
                &UpdateReleaseInput {
                    id: item.id,
                    title: None,
                    cat: Some("jvn".into()),
                    year: Some(2027),
                    month: Some(Some(4)),
                    day: Some(Some(1)),
                    manual_date: None,
                    note: Some("Mi nota".into()),
                    in_wishlist: None,
                },
            )
            .unwrap()
            .unwrap();
            assert!(manual.manual_date);
            assert_eq!(manual.prev_day, None);
            assert_eq!(manual.cat, "jvn");

            let shifted2 = apply_remote_refresh(
                c,
                item.id,
                &RemoteRefreshData {
                    year: 2027,
                    month: Some(9),
                    day: Some(9),
                    cover_url: None,
                    screenshots: vec![],
                    trailer_url: None,
                    trailer_title: None,
                    summary: String::new(),
                },
                3000,
            )
            .unwrap();
            assert!(!shifted2);
            let kept = get_by_id(c, item.id).unwrap().unwrap();
            assert_eq!((kept.year, kept.month, kept.day), (2027, Some(4), Some(1)));
            assert_eq!(kept.note, "Mi nota");

            assert_eq!(list(c).unwrap().len(), 1);
            assert!(remove(c, item.id).unwrap());
            assert!(list(c).unwrap().is_empty());
        });
    }

    #[test]
    fn wishlist_order_ext_ids_and_reconcile() {
        let db = Db::open_memory().unwrap();
        db.with(|c| {
            let mk = |title: &str, cat: &str, src: &str, ext: &str| NewReleaseInput {
                title: title.into(),
                cat: cat.into(),
                year: 2027,
                month: Some(4),
                day: Some(10),
                manual_date: false,
                source: src.into(),
                ext_id: ext.into(),
                cover_url: None,
                cover_local: None,
                screenshots: vec![],
                trailer_url: None,
                trailer_title: None,
                summary: String::new(),
                note: String::new(),
            };
            let a = upsert(c, &mk("Hades II", "pc", "steam", "1145350"), 100).unwrap();
            let b = upsert(c, &mk("Slay the Spire 2", "pc", "steam", "2868840"), 101).unwrap();
            let v = upsert(c, &mk("Steins;Gate Re:Boot", "jvn", "vndb", "v49821"), 102).unwrap();
            assert!(a.in_wishlist && b.in_wishlist && v.in_wishlist);
            assert_eq!((a.wish_pos, b.wish_pos), (Some(1), Some(2)));

            // Reordenar PC: poner b antes que a
            set_wishlist_order(c, "pc", &[b.id, a.id]).unwrap();
            assert_eq!(get_by_id(c, b.id).unwrap().unwrap().wish_pos, Some(1));
            assert_eq!(get_by_id(c, a.id).unwrap().unwrap().wish_pos, Some(2));

            // Asociar VNDB ID a un titulo de biblioteca con otro nombre distinto
            set_title_ext_ids(c, "jvn/sg_reboot_jp", None, Some("v49821"), None, 500).unwrap();
            let gone = reconcile_wishlist(
                c,
                &["1145350".into()],
                &[],
                &[],
                &["Otro Juego".into()],
            )
            .unwrap();
            assert!(gone.contains(&a.id), "Hades II debe salir por Steam AppID");
            assert!(gone.contains(&v.id), "Steins;Gate debe salir por VNDB ID aunque cambie el nombre");
            assert!(!gone.contains(&b.id), "Slay the Spire 2 sigue en Deseados");
            assert!(!get_by_id(c, a.id).unwrap().unwrap().in_wishlist);
            assert!(!get_by_id(c, v.id).unwrap().unwrap().in_wishlist);
            assert!(get_by_id(c, b.id).unwrap().unwrap().in_wishlist);
        });
    }
}
