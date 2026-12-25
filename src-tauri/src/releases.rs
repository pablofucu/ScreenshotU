//! Comandos Tauri y conectores de red para el calendario de lanzamientos:
//! - VNDB API v2 (sin clave): novelas visuales y japonesas, portadas y capturas.
//! - Steam Store API (sin clave): juegos de PC proximos, portadas verticales 2:3, capturas y trailers.
//! - IGDB API v4 (clave opcional de Twitch): eventos/conferencias (Nintendo Direct, TGA, SGF...),
//!   juegos de Switch/consolas, portadas t_cover_big_2x, capturas y trailers de YouTube.
use chrono::{Datelike, Local};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use visor_core::releases::{
    self, parse_steam_date, parse_vndb_released, safe_cover_stem, should_auto_refresh,
    unix_ts_to_ymd, NewReleaseInput, ReleaseCandidate, ReleaseEvent, ReleaseItem,
    RemoteRefreshData, UpdateReleaseInput,
};

use crate::state::AppState;

const MAX_COVER_BYTES: u64 = 15 * 1024 * 1024;
const VNDB_API: &str = "https://api.vndb.org/kana/vn";
const STEAM_API: &str = "https://store.steampowered.com/api";
const IGDB_API: &str = "https://api.igdb.com/v4";
const TWITCH_OAUTH: &str = "https://id.twitch.tv/oauth2/token";

static IGDB_TOKEN: Mutex<Option<(String, String, Instant)>> = Mutex::new(None);

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(18))
        .user_agent(concat!("visor-capturas/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn current_year() -> i32 {
    Local::now().year()
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    let mut in_bb = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            '[' => in_bb = true,
            ']' if in_bb => in_bb = false,
            _ if !in_tag && !in_bb => out.push(ch),
            _ => {}
        }
    }
    let clean = out
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    let collapsed: String = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > 260 {
        format!("{}…", collapsed.chars().take(259).collect::<String>().trim_end())
    } else {
        collapsed
    }
}

fn releases_cache_dir(state: &AppState) -> PathBuf {
    state.cache_dir.join("releases")
}

fn cover_ext(url: &str, content_type: &str) -> &'static str {
    let ct = content_type.to_ascii_lowercase();
    let u = url.to_ascii_lowercase();
    if ct.contains("png") || u.contains(".png") {
        "png"
    } else if ct.contains("webp") || u.contains(".webp") {
        "webp"
    } else {
        "jpg"
    }
}

/// Descarga una portada vertical a cache local y devuelve su ruta. Si falla, devuelve None sin romper el alta.
fn download_cover(app: &AppHandle, cache_dir: &Path, source: &str, ext_id: &str, url: &str) -> Option<String> {
    let url = url.trim();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    std::fs::create_dir_all(cache_dir).ok()?;
    let resp = agent().get(url).call().ok()?;
    let ct = resp.header("content-type").unwrap_or("").to_string();
    let ext = cover_ext(url, &ct);
    let stem = safe_cover_stem(source, ext_id);
    let dest = cache_dir.join(format!("{stem}.{ext}"));
    let tmp = cache_dir.join(format!("{stem}.{ext}.part"));
    let mut bytes = Vec::new();
    resp.into_reader().take(MAX_COVER_BYTES).read_to_end(&mut bytes).ok()?;
    if bytes.is_empty() {
        return None;
    }
    std::fs::write(&tmp, &bytes).ok()?;
    let _ = std::fs::rename(&tmp, &dest);
    let _ = app.asset_protocol_scope().allow_directory(cache_dir, true);
    Some(dest.to_string_lossy().into_owned())
}

/// Igual que `download_cover`, pero si es una portada vertical de Steam que aún no existe (404),
/// prueba `library_600x900.jpg` y después `header.jpg`.
fn download_cover_with_fallback(app: &AppHandle, cache_dir: &Path, source: &str, ext_id: &str, url: &str) -> Option<String> {
    if let Some(p) = download_cover(app, cache_dir, source, ext_id, url) {
        return Some(p);
    }
    if source == "steam" && url.contains("library_600x900_2x.jpg") {
        let std_vert = url.replace("library_600x900_2x.jpg", "library_600x900.jpg");
        if let Some(p) = download_cover(app, cache_dir, source, ext_id, &std_vert) {
            return Some(p);
        }
        let header = url.replace("library_600x900_2x.jpg", "header.jpg");
        return download_cover(app, cache_dir, source, ext_id, &header);
    }
    None
}

fn ensure_scope(app: &AppHandle, cache_dir: &Path) {
    let _ = std::fs::create_dir_all(cache_dir);
    let _ = app.asset_protocol_scope().allow_directory(cache_dir, true);
}

/* ---------- VNDB API v2 (sin clave) ---------- */

fn vndb_cat(v: &Value) -> &'static str {
    let olang = v.get("olang").and_then(Value::as_str).unwrap_or("");
    let langs: Vec<&str> = v
        .get("languages")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if olang == "ja" && !langs.contains(&"en") && !langs.contains(&"es") {
        "jvn"
    } else {
        "vn"
    }
}

fn vndb_to_candidate(v: &Value) -> Option<ReleaseCandidate> {
    let id = v.get("id").and_then(Value::as_str)?;
    let title = v.get("title").and_then(Value::as_str)?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let released = v.get("released").and_then(Value::as_str).unwrap_or("TBA");
    let (year, month, day) = parse_vndb_released(released, current_year());
    let cover_url = v
        .get("image")
        .and_then(|im| im.get("url"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let screenshots = v
        .get("screenshots")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|s| s.get("sexual").and_then(Value::as_f64).unwrap_or(0.0) < 1.0)
                .filter_map(|s| s.get("url").and_then(Value::as_str).map(str::to_string))
                .take(4)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let summary = v
        .get("description")
        .and_then(Value::as_str)
        .map(strip_tags)
        .unwrap_or_default();
    Some(ReleaseCandidate {
        title,
        cat: vndb_cat(v).into(),
        year,
        month,
        day,
        source: "vndb".into(),
        ext_id: id.into(),
        cover_url,
        screenshots,
        trailer_url: None,
        trailer_title: None,
        summary,
    })
}

fn vndb_query(body: Value) -> Result<Vec<ReleaseCandidate>, String> {
    let resp = agent()
        .post(VNDB_API)
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("VNDB: {e}"))?;
    let json: Value = resp.into_json().map_err(|e| format!("VNDB JSON: {e}"))?;
    let out = json
        .get("results")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(vndb_to_candidate).collect())
        .unwrap_or_default();
    Ok(out)
}

fn vndb_search(query: &str) -> Result<Vec<ReleaseCandidate>, String> {
    vndb_query(json!({
        "filters": ["search", "=", query],
        "fields": "id,title,released,olang,languages,description,image{url},screenshots{url,sexual}",
        "results": 12
    }))
}

fn vndb_upcoming() -> Result<Vec<ReleaseCandidate>, String> {
    vndb_query(json!({
        "filters": ["released", ">", "today"],
        "sort": "votecount",
        "reverse": true,
        "fields": "id,title,released,olang,languages,description,image{url},screenshots{url,sexual}",
        "results": 12
    }))
}

fn vndb_refresh(ext_id: &str) -> Result<Option<RemoteRefreshData>, String> {
    let mut hits = vndb_query(json!({
        "filters": ["id", "=", ext_id],
        "fields": "id,title,released,olang,languages,description,image{url},screenshots{url,sexual}",
        "results": 1
    }))?;
    Ok(hits.pop().map(|c| RemoteRefreshData {
        year: c.year,
        month: c.month,
        day: c.day,
        cover_url: c.cover_url,
        screenshots: c.screenshots,
        trailer_url: c.trailer_url,
        trailer_title: c.trailer_title,
        summary: c.summary,
    }))
}

/* ---------- Steam Store API (sin clave) ---------- */

fn steam_vertical_cover(app_id: u64) -> String {
    format!("https://cdn.akamai.steamstatic.com/steam/apps/{app_id}/library_600x900_2x.jpg")
}

fn steam_appdetails(app_id: u64) -> Result<Option<ReleaseCandidate>, String> {
    let url = format!("{STEAM_API}/appdetails?appids={app_id}&l=spanish&cc=ES");
    let resp = agent().get(&url).call().map_err(|e| format!("Steam: {e}"))?;
    let json: Value = resp.into_json().map_err(|e| format!("Steam JSON: {e}"))?;
    let entry = json.get(app_id.to_string());
    let Some(data) = entry.filter(|e| e.get("success").and_then(Value::as_bool).unwrap_or(false)).and_then(|e| e.get("data")) else {
        return Ok(None);
    };
    let title = data.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
    if title.is_empty() {
        return Ok(None);
    }
    let rel_str = data
        .get("release_date")
        .and_then(|r| r.get("date"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let (year, month, day) = parse_steam_date(rel_str, current_year());
    let screenshots = data
        .get("screenshots")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s.get("path_thumbnail").or_else(|| s.get("path_full")).and_then(Value::as_str).map(str::to_string))
                .take(4)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let movie = data.get("movies").and_then(Value::as_array).and_then(|a| a.first());
    let trailer_url = movie
        .and_then(|m| {
            m.get("mp4")
                .and_then(|x| x.get("480").or_else(|| x.get("max")))
                .or_else(|| m.get("webm").and_then(|x| x.get("480").or_else(|| x.get("max"))))
                .and_then(Value::as_str)
        })
        .map(str::to_string);
    let trailer_title = movie.and_then(|m| m.get("name").and_then(Value::as_str)).map(str::to_string);
    let summary = data
        .get("short_description")
        .and_then(Value::as_str)
        .map(strip_tags)
        .unwrap_or_default();

    Ok(Some(ReleaseCandidate {
        title,
        cat: "pc".into(),
        year,
        month,
        day,
        source: "steam".into(),
        ext_id: app_id.to_string(),
        cover_url: Some(steam_vertical_cover(app_id)),
        screenshots,
        trailer_url,
        trailer_title,
        summary,
    }))
}

fn steam_search(query: &str) -> Result<Vec<ReleaseCandidate>, String> {
    let q = url_encode(query);
    let url = format!("{STEAM_API}/storesearch/?term={q}&l=spanish&cc=ES");
    let resp = agent().get(&url).call().map_err(|e| format!("Steam: {e}"))?;
    let json: Value = resp.into_json().map_err(|e| format!("Steam JSON: {e}"))?;
    let items = json.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for (idx, it) in items.iter().take(10).enumerate() {
        let Some(app_id) = it.get("id").and_then(Value::as_u64) else { continue };
        // Enriquecemos los 6 primeros con appdetails (fecha exacta, capturas y trailer); el resto rapido.
        if idx < 6 {
            if let Ok(Some(det)) = steam_appdetails(app_id) {
                out.push(det);
                continue;
            }
        }
        let title = it.get("name").and_then(Value::as_str).unwrap_or("").trim().to_string();
        if title.is_empty() {
            continue;
        }
        out.push(ReleaseCandidate {
            title,
            cat: "pc".into(),
            year: current_year(),
            month: None,
            day: None,
            source: "steam".into(),
            ext_id: app_id.to_string(),
            cover_url: Some(steam_vertical_cover(app_id)),
            screenshots: Vec::new(),
            trailer_url: None,
            trailer_title: None,
            summary: String::new(),
        });
    }
    Ok(out)
}

fn steam_coming_soon() -> Result<Vec<ReleaseCandidate>, String> {
    let url = format!("{STEAM_API}/featuredcategories/?cc=ES&l=spanish");
    let resp = agent().get(&url).call().map_err(|e| format!("Steam: {e}"))?;
    let json: Value = resp.into_json().map_err(|e| format!("Steam JSON: {e}"))?;
    let items = json
        .get("coming_soon")
        .and_then(|c| c.get("items"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for it in items.iter().take(10) {
        let Some(app_id) = it.get("id").and_then(Value::as_u64) else { continue };
        if let Ok(Some(det)) = steam_appdetails(app_id) {
            out.push(det);
        }
    }
    Ok(out)
}

/* ---------- IGDB API v4 (opcional, clave de Twitch en Ajustes) ---------- */

fn igdb_token(client_id: &str, client_secret: &str) -> Result<String, String> {
    if client_id.trim().is_empty() || client_secret.trim().is_empty() {
        return Err("Faltan las credenciales de Twitch/IGDB en Ajustes".into());
    }
    {
        let guard = IGDB_TOKEN.lock().unwrap();
        if let Some((cid, tok, exp)) = guard.as_ref() {
            if cid == client_id && Instant::now() < *exp {
                return Ok(tok.clone());
            }
        }
    }
    let url = format!(
        "{TWITCH_OAUTH}?client_id={}&client_secret={}&grant_type=client_credentials",
        url_encode(client_id),
        url_encode(client_secret)
    );
    let resp = agent().post(&url).call().map_err(|e| format!("Twitch OAuth: {e}"))?;
    let json: Value = resp.into_json().map_err(|e| format!("Twitch JSON: {e}"))?;
    let token = json
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| "Twitch no devolvio access_token".to_string())?
        .to_string();
    let ttl = json.get("expires_in").and_then(Value::as_u64).unwrap_or(3600).saturating_sub(60);
    *IGDB_TOKEN.lock().unwrap() = Some((client_id.to_string(), token.clone(), Instant::now() + Duration::from_secs(ttl)));
    Ok(token)
}

fn igdb_post(client_id: &str, token: &str, endpoint: &str, body: &str) -> Result<Value, String> {
    let url = format!("{IGDB_API}/{endpoint}");
    let resp = agent()
        .post(&url)
        .set("Client-ID", client_id)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Accept", "application/json")
        .set("Content-Type", "text/plain")
        .send_string(body)
        .map_err(|e| format!("IGDB {endpoint}: {e}"))?;
    resp.into_json().map_err(|e| format!("IGDB JSON: {e}"))
}

fn igdb_game_cat(v: &Value) -> &'static str {
    let has_switch = v
        .get("platforms")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter().any(|p| {
                let name = p.get("name").and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
                name.contains("switch")
            })
        })
        .unwrap_or(false);
    if has_switch { "switch" } else { "pc" }
}

fn igdb_to_candidate(v: &Value) -> Option<ReleaseCandidate> {
    let id = v.get("id").and_then(Value::as_u64)?;
    let title = v.get("name").and_then(Value::as_str)?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let (year, month, day) = v
        .get("first_release_date")
        .and_then(Value::as_i64)
        .and_then(unix_ts_to_ymd)
        .unwrap_or((current_year(), None, None));
    let cover_url = v
        .get("cover")
        .and_then(|c| c.get("image_id"))
        .and_then(Value::as_str)
        .map(|img| format!("https://images.igdb.com/igdb/image/upload/t_cover_big_2x/{img}.jpg"));
    let screenshots = v
        .get("screenshots")
        .or_else(|| v.get("artworks"))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|s| s.get("image_id").and_then(Value::as_str))
                .map(|img| format!("https://images.igdb.com/igdb/image/upload/t_screenshot_big/{img}.jpg"))
                .take(4)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let video = v.get("videos").and_then(Value::as_array).and_then(|a| a.first());
    let trailer_url = video
        .and_then(|vid| vid.get("video_id"))
        .and_then(Value::as_str)
        .map(|vid| format!("https://www.youtube.com/watch?v={vid}"));
    let trailer_title = video
        .and_then(|vid| vid.get("name"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let summary = v
        .get("summary")
        .and_then(Value::as_str)
        .map(strip_tags)
        .unwrap_or_default();

    Some(ReleaseCandidate {
        title,
        cat: igdb_game_cat(v).into(),
        year,
        month,
        day,
        source: "igdb".into(),
        ext_id: id.to_string(),
        cover_url,
        screenshots,
        trailer_url,
        trailer_title,
        summary,
    })
}

fn igdb_search(client_id: &str, client_secret: &str, query: &str) -> Result<Vec<ReleaseCandidate>, String> {
    let token = igdb_token(client_id, client_secret)?;
    let q = query.replace('"', " ");
    let body = format!(
        "search \"{q}\"; fields id,name,first_release_date,summary,platforms.name,cover.image_id,screenshots.image_id,artworks.image_id,videos.video_id,videos.name; limit 12;"
    );
    let val = igdb_post(client_id, &token, "games", &body)?;
    Ok(val.as_array().map(|a| a.iter().filter_map(igdb_to_candidate).collect()).unwrap_or_default())
}

fn igdb_refresh(client_id: &str, client_secret: &str, ext_id: &str) -> Result<Option<RemoteRefreshData>, String> {
    let Ok(id_num) = ext_id.parse::<u64>() else { return Ok(None) };
    let token = igdb_token(client_id, client_secret)?;
    let body = format!(
        "fields id,name,first_release_date,summary,platforms.name,cover.image_id,screenshots.image_id,artworks.image_id,videos.video_id,videos.name; where id = {id_num}; limit 1;"
    );
    let val = igdb_post(client_id, &token, "games", &body)?;
    let cand = val.as_array().and_then(|a| a.first()).and_then(igdb_to_candidate);
    Ok(cand.map(|c| RemoteRefreshData {
        year: c.year,
        month: c.month,
        day: c.day,
        cover_url: c.cover_url,
        screenshots: c.screenshots,
        trailer_url: c.trailer_url,
        trailer_title: c.trailer_title,
        summary: c.summary,
    }))
}

fn igdb_events(client_id: &str, client_secret: &str) -> Result<Vec<ReleaseEvent>, String> {
    let token = igdb_token(client_id, client_secret)?;
    let body = "fields id,name,start_time,games.id,games.name,games.first_release_date,games.summary,games.platforms.name,games.cover.image_id,games.screenshots.image_id,games.videos.video_id,games.videos.name; where games != null & (name ~ *\"Nintendo Direct\"* | name ~ *\"Game Awards\"* | name ~ *\"Summer Game Fest\"* | name ~ *\"State of Play\"* | name ~ *\"Tokyo Game Show\"* | name ~ *\"Xbox\"*); sort start_time desc; limit 6;";
    let val = igdb_post(client_id, &token, "events", body)?;
    let palette = ["#E8384F", "#F2B807", "#00A0D8", "#3F63E0", "#9A4BD8", "#3BB54A"];
    let mut events = Vec::new();
    for (idx, ev) in val.as_array().cloned().unwrap_or_default().into_iter().enumerate() {
        let Some(id) = ev.get("id").and_then(Value::as_u64) else { continue };
        let Some(name) = ev.get("name").and_then(Value::as_str) else { continue };
        let start_time = ev.get("start_time").and_then(Value::as_i64);
        let date_label = start_time
            .and_then(unix_ts_to_ymd)
            .map(|(y, m, _)| match m {
                Some(mv) => format!("{}/{}", mv, y),
                None => y.to_string(),
            })
            .unwrap_or_else(|| "Evento".into());
        let games: Vec<ReleaseCandidate> = ev
            .get("games")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().filter_map(igdb_to_candidate).take(16).collect())
            .unwrap_or_default();
        if games.is_empty() {
            continue;
        }
        events.push(ReleaseEvent {
            id: format!("igdb-ev-{id}"),
            name: name.to_string(),
            date_label,
            source: "igdb".into(),
            start_time,
            color: palette[idx % palette.len()].into(),
            games,
        });
    }
    Ok(events)
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/* ---------- respuestas ---------- */

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverResult {
    pub events: Vec<ReleaseEvent>,
    pub igdb_configured: bool,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResult {
    pub items: Vec<ReleaseItem>,
    pub checked: usize,
    pub shifted: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendToPendingResult {
    pub title_id: String,
    pub platform_id: String,
    pub items: Vec<ReleaseItem>,
}

/* ---------- comandos Tauri ---------- */

#[tauri::command]
pub fn releases_list(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<ReleaseItem>, String> {
    ensure_scope(&app, &releases_cache_dir(&state));
    state.db.with(releases::list).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn releases_add(app: AppHandle, state: State<'_, AppState>, mut input: NewReleaseInput) -> Result<ReleaseItem, String> {
    let cache_dir = releases_cache_dir(&state);
    let url = input.cover_url.clone();
    let src = input.source.clone();
    let ext = input.ext_id.clone();
    if let Some(u) = url {
        let app2 = app.clone();
        let dir2 = cache_dir.clone();
        if let Ok(Some(local)) = tauri::async_runtime::spawn_blocking(move || download_cover_with_fallback(&app2, &dir2, &src, &ext, &u)).await {
            input.cover_local = Some(local);
        }
    }
    let ts = now_ms();
    state.db.with(|c| releases::upsert(c, &input, ts)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn releases_update(state: State<'_, AppState>, input: UpdateReleaseInput) -> Result<Option<ReleaseItem>, String> {
    state.db.with(|c| releases::update(c, &input)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn releases_remove(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    state.db.with(|c| releases::remove(c, id)).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn releases_search(state: State<'_, AppState>, query: String, source: String) -> Result<Vec<ReleaseCandidate>, String> {
    let q = query.trim().to_string();
    if q.len() < 2 {
        return Ok(Vec::new());
    }
    let (igdb_id, igdb_secret) = {
        let c = state.config.lock().unwrap();
        (c.igdb_client_id.clone(), c.igdb_client_secret.clone())
    };
    let src = source.to_ascii_lowercase();
    tauri::async_runtime::spawn_blocking(move || {
        let mut results = Vec::new();
        let mut errs = Vec::new();
        if src == "all" || src == "vndb" {
            match vndb_search(&q) {
                Ok(v) => results.extend(v),
                Err(e) => errs.push(e),
            }
        }
        if src == "all" || src == "steam" {
            match steam_search(&q) {
                Ok(v) => results.extend(v),
                Err(e) => errs.push(e),
            }
        }
        if (src == "all" || src == "igdb") && !igdb_id.is_empty() && !igdb_secret.is_empty() {
            match igdb_search(&igdb_id, &igdb_secret, &q) {
                Ok(v) => results.extend(v),
                Err(e) => errs.push(e),
            }
        }
        if results.is_empty() && !errs.is_empty() {
            Err(errs.join(" · "))
        } else {
            Ok(results)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn releases_discover(state: State<'_, AppState>) -> Result<DiscoverResult, String> {
    let (igdb_id, igdb_secret) = {
        let c = state.config.lock().unwrap();
        (c.igdb_client_id.clone(), c.igdb_client_secret.clone())
    };
    let igdb_configured = !igdb_id.is_empty() && !igdb_secret.is_empty();
    tauri::async_runtime::spawn_blocking(move || {
        let mut events = Vec::new();
        let mut errors = Vec::new();
        if igdb_configured {
            match igdb_events(&igdb_id, &igdb_secret) {
                Ok(ev) => events.extend(ev),
                Err(e) => errors.push(e),
            }
        }
        match vndb_upcoming() {
            Ok(games) if !games.is_empty() => events.push(ReleaseEvent {
                id: "vndb-upcoming".into(),
                name: "Próximas en VNDB".into(),
                date_label: "Sin clave · Auto".into(),
                source: "vndb".into(),
                start_time: None,
                color: "#3BB54A".into(),
                games,
            }),
            Ok(_) => {}
            Err(e) => errors.push(e),
        }
        match steam_coming_soon() {
            Ok(games) if !games.is_empty() => events.push(ReleaseEvent {
                id: "steam-soon".into(),
                name: "Próximamente Steam".into(),
                date_label: "Sin clave · Auto".into(),
                source: "steam".into(),
                start_time: None,
                color: "#F27A1A".into(),
                games,
            }),
            Ok(_) => {}
            Err(e) => errors.push(e),
        }
        DiscoverResult { events, igdb_configured, errors }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn releases_refresh(app: AppHandle, state: State<'_, AppState>, force: bool) -> Result<RefreshResult, String> {
    let cache_dir = releases_cache_dir(&state);
    ensure_scope(&app, &cache_dir);
    let (igdb_id, igdb_secret) = {
        let c = state.config.lock().unwrap();
        (c.igdb_client_id.clone(), c.igdb_client_secret.clone())
    };
    let ts = now_ms();
    let existing = state.db.with(releases::list).map_err(|e| e.to_string())?;
    let todo: Vec<ReleaseItem> = existing
        .into_iter()
        .filter(|it| it.source != "manual" && (force || should_auto_refresh(it.last_checked_ms, ts)))
        .collect();
    let db = state.db.clone();
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut checked = 0usize;
        let mut shifted = Vec::new();
        for it in todo {
            let remote = match it.source.as_str() {
                "vndb" => vndb_refresh(&it.ext_id).ok().flatten(),
                "steam" => it
                    .ext_id
                    .parse::<u64>()
                    .ok()
                    .and_then(|aid| steam_appdetails(aid).ok().flatten())
                    .map(|c| RemoteRefreshData {
                        year: c.year,
                        month: c.month,
                        day: c.day,
                        cover_url: c.cover_url,
                        screenshots: c.screenshots,
                        trailer_url: c.trailer_url,
                        trailer_title: c.trailer_title,
                        summary: c.summary,
                    }),
                "igdb" if !igdb_id.is_empty() && !igdb_secret.is_empty() => igdb_refresh(&igdb_id, &igdb_secret, &it.ext_id).ok().flatten(),
                _ => None,
            };
            if let Some(r) = remote {
                checked += 1;
                if let Ok(true) = db.with(|c| releases::apply_remote_refresh(c, it.id, &r, ts)) {
                    shifted.push(it.title.clone());
                }
                let missing_local = it.cover_local.as_deref().map(|p| !Path::new(p).exists()).unwrap_or(true);
                if missing_local {
                    if let Some(u) = r.cover_url.as_deref().or(it.cover_url.as_deref()) {
                        if let Some(local) = download_cover_with_fallback(&app2, &cache_dir, &it.source, &it.ext_id, u) {
                            let _ = db.with(|c| releases::set_cover_local(c, it.id, &local));
                        }
                    }
                }
            }
        }
        let items = db.with(releases::list).map_err(|e| e.to_string())?;
        Ok(RefreshResult { items, checked, shifted })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn releases_open_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("URL no valida".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", trimmed])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        let _ = trimmed;
    }
    Ok(())
}

/// Guarda el orden personalizado de Deseados dentro de una plataforma (`wish_pos = 1..N`).
#[tauri::command]
pub fn releases_reorder_wishlist(state: State<'_, AppState>, cat: String, ids: Vec<i64>) -> Result<Vec<ReleaseItem>, String> {
    state
        .db
        .with(|c| {
            releases::set_wishlist_order(c, &cat, &ids)?;
            releases::list(c)
        })
        .map_err(|e| e.to_string())
}

/// Concilia Deseados con la biblioteca actual usando Steam AppIDs (propios + ach_game_link + title_ext_ids),
/// VNDB IDs, IGDB IDs y nombres normalizados. Quita automaticamente de Deseados lo que ya esta en biblioteca.
#[tauri::command]
pub fn releases_reconcile_library(
    state: State<'_, AppState>,
    mut steam_ids: Vec<String>,
    norm_names: Vec<String>,
) -> Result<Vec<ReleaseItem>, String> {
    state
        .db
        .with(|c| {
            // Tambien recogemos cualquier Steam AppID ya enlazado en `ach_game_link`.
            if let Ok(mut stmt) = c.prepare("SELECT DISTINCT app_id FROM ach_game_link WHERE app_id != ''") {
                if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                    for id in rows.flatten() {
                        steam_ids.push(id);
                    }
                }
            }
            let _ = releases::reconcile_wishlist(c, &steam_ids, &[], &[], &norm_names)?;
            releases::list(c)
        })
        .map_err(|e| e.to_string())
}

/// Pasa un juego de Deseados directamente a la biblioteca en su plataforma con estado «Pendiente»:
/// crea su carpeta si no existe (copiando su portada local), guarda su fecha y sus IDs Steam/VNDB/IGDB,
/// fija `status = "pending"` en `userdata` y lo retira de Deseados (`in_wishlist = 0`).
#[tauri::command]
pub fn releases_send_to_pending(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<SendToPendingResult, String> {
    use visor_core::art::ArtKind;
    use visor_core::db::data as dbd;
    use visor_core::games;
    use visor_core::importer;
    use visor_core::userdata::{self, ReleaseDate};

    let item = state
        .db
        .with(|c| releases::get_by_id(c, id))
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Titulo no encontrado".to_string())?;

    let (root_opt, plat_id, plat_folder) = {
        let cfg = state.config.lock().unwrap();
        let plat = cfg
            .platforms
            .iter()
            .find(|p| p.id == item.cat)
            .or_else(|| cfg.platforms.first())
            .cloned()
            .ok_or_else(|| "No hay plataformas configuradas".to_string())?;
        (cfg.root.clone(), plat.id, plat.folder)
    };

    // Comprobar si ya existe un juego en cache con ese Steam AppID o nombre normalizado.
    let target_norm = releases::normalize_title_key(&item.title);
    let existing_game_id: Option<String> = {
        let gs = state.games.lock().unwrap();
        gs.iter()
            .find(|g| {
                let by_steam = item.source == "steam"
                    && !item.ext_id.is_empty()
                    && g.id == format!("steam:{}", item.ext_id);
                let by_name = !target_norm.is_empty() && releases::normalize_title_key(&g.name) == target_norm;
                by_steam || by_name
            })
            .map(|g| g.id.clone())
    };

    let folder_name = games::sanitize_folder_name(&item.title);
    let title_id = if let Some(gid) = existing_game_id {
        gid
    } else {
        if let Some(root) = root_opt {
            let root_p = Path::new(&root);
            let dir = importer::title_dir(root_p, &plat_folder, &folder_name);
            if importer::is_within_root(root_p, &dir) {
                std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la carpeta del juego: {e}"))?;
                if let Some(cov) = item.cover_local.as_deref().filter(|p| Path::new(p).is_file()) {
                    let _ = importer::copy_art(&dir, ArtKind::Cover, Path::new(cov));
                }
                let _ = app.asset_protocol_scope().allow_directory(&dir, true);
            }
        }
        userdata::title_id(None, &plat_id, &folder_name)
    };

    let now = now_ms();
    // 1. Estado "pending" en userdata (sin pisar si ya estaba jugando o terminado)
    {
        let mut prefs = state.prefs.lock().unwrap();
        let keep = matches!(
            prefs.get(&title_id).and_then(|x| x.status.as_deref()),
            Some("playing" | "finished")
        );
        if !keep {
            let _ = userdata::set_status(&mut prefs, &title_id, "pending", now);
            let cur = prefs.get(&title_id).and_then(|x| {
                x.status
                    .as_deref()
                    .map(|s| (s.to_string(), x.finished_ms, x.rating, x.list_pos, x.snooze_ms))
            });
            state
                .db
                .with(|c| {
                    dbd::status_save(c, &title_id, cur.as_ref().map(|(s, f, ..)| (s.as_str(), *f)), now)?;
                    if let Some((_, _, r, l, sn)) = &cur {
                        dbd::status_extra_save(c, &title_id, *r, *l, *sn)?;
                    }
                    Ok::<(), anyhow::Error>(())
                })
                .map_err(|e| e.to_string())?;
        }
        // 2. Guardar fecha de lanzamiento si la tiene
        if item.year >= 1980 {
            let rd = ReleaseDate {
                year: item.year,
                month: item.month.map(u32::from),
                day: item.day.map(u32::from),
                auto: false,
            };
            if userdata::set_release(&mut prefs, &title_id, Some(rd)).is_ok() {
                let cur_rel = prefs.get(&title_id).and_then(|x| x.release);
                let _ = state.db.with(|c| dbd::release_save(c, &title_id, cur_rel.as_ref()));
            }
        }
    }

    // 3. Guardar enlace externo (Steam / VNDB / IGDB) y quitar de Deseados
    let items = state
        .db
        .with(|c| {
            let steam_id = (item.source == "steam" && !item.ext_id.is_empty()).then_some(item.ext_id.as_str());
            let vndb_id = (item.source == "vndb" && !item.ext_id.is_empty()).then_some(item.ext_id.as_str());
            let igdb_id = (item.source == "igdb" && !item.ext_id.is_empty()).then_some(item.ext_id.as_str());
            let _ = releases::set_title_ext_ids(c, &title_id, steam_id, vndb_id, igdb_id, now);
            let _ = releases::set_in_wishlist(c, id, false)?;
            releases::list(c)
        })
        .map_err(|e| e.to_string())?;

    Ok(SendToPendingResult {
        title_id,
        platform_id: plat_id,
        items,
    })
}
