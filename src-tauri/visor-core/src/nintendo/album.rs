//! Album de la app Nintendo Switch Online (rama ÁDN): logica pura y la tabla de lo ya traido.
//!
//! La red (nxapi-auth, nxapi-znca-api, Coral y la descarga) vive en la app; aqui solo se firma la
//! client assertion de nxapi-auth, se lee la respuesta de `Media/List`, se decide que bajar, a que
//! carpeta de la categoria Switch va cada captura y con que nombre. Ver `docs/referencia/nintendo-api.md`.

use std::collections::HashSet;

use anyhow::{Context, Result};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::{DateTime, Local};
use rusqlite::{params, Connection};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::link::{propose, Candidate};
use super::normalize_title_id;
use super::store::SwitchTitle;
use crate::games::{norm_key, sanitize_folder_name};

/* ------------------------------------------------------------------ */
/* Servicios                                                            */
/* ------------------------------------------------------------------ */

/// Cliente de nxapi-auth de la app («screenshotU», tipo Personal).
pub const NXAPI_CLIENT_ID: &str = "uETrUVduAuvkfDpwYj1X5g";
/// Emisor de nxapi-auth: es el `aud` de la client assertion.
pub const NXAPI_AUTH_ISSUER: &str = "https://nxapi-auth.fancy.org.uk";
pub const NXAPI_TOKEN_URL: &str = "https://nxapi-auth.fancy.org.uk/api/oauth/token";
pub const NXAPI_SCOPE: &str = "ca:gf ca:er ca:dr";
pub const ZNCA_API_URL: &str = "https://nxapi-znca-api.fancy.org.uk/api/znca";
/// Fijo, como piden las condiciones de nxapi (no se calcula): la `ZNCA_API_COMPATIBILITY_VERSION` de nxapi
/// (`src/api/coral.ts`). Cambia con cada version de Coral; si `/f` responde `incompatible_client`, se copia
/// la de nxapi. Esta es la de nxapi 1.6.x (Coral 3.5.0).
pub const ZNCA_CLIENT_VERSION: &str = "d8fAZDPzwimzQ7c6";
pub const CORAL_URL: &str = "https://api-lp1.znc.srv.nintendo.net";
pub const NINTENDO_ME_URL: &str = "https://api.accounts.nintendo.com/2.0.0/users/me";

/// `User-Agent` hacia nxapi: nombre, version y contacto (obligatorio por sus condiciones).
pub fn nxapi_user_agent(version: &str) -> String {
    format!("VisorCapturas/{version} (+https://github.com/pablofucu/ScreenshotU)")
}

/// Cada cuanto se despierta el hilo para ver si toca (no pide nada si no toca).
pub const CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(60 * 60);
/// Una vuelta automatica al dia: el album guarda 30 dias, asi que basta y se pide lo minimo a nxapi.
pub const SYNC_EVERY_MS: i64 = 24 * 60 * 60 * 1000;

/// Toca traer el album solo: nunca se ha intentado o hace un dia del ultimo intento.
pub fn is_due(last_try_ms: Option<i64>, now_ms: i64) -> bool {
    last_try_ms.is_none_or(|t| now_ms - t >= SYNC_EVERY_MS)
}
/// Tope de lo que se acepta bajar por captura (NSO-Album-Sync usa el mismo).
pub const MAX_DOWNLOAD_BYTES: u64 = 256 * 1024 * 1024;

/* ------------------------------------------------------------------ */
/* Client assertion de nxapi-auth                                       */
/* ------------------------------------------------------------------ */

/// Base64 estandar (con relleno), el que usan `/encrypt-request` y `/decrypt-response`.
pub fn b64_encode(data: &[u8]) -> String {
    STANDARD.encode(data)
}

pub fn b64_decode(text: &str) -> Result<Vec<u8>> {
    STANDARD.decode(text.trim()).context("base64 invalido")
}

/// HMAC-SHA256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(msg);
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// JWT HS256 firmado con el shared secret del cliente, como lo hace nxapi
/// (`typ: client_assertion`, `iss` = client_id, `aud` = emisor de nxapi-auth, 5 minutos).
pub fn client_assertion(client_id: &str, shared_secret: &str, now_s: i64) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let payload = serde_json::json!({
        "typ": "client_assertion",
        "iss": client_id,
        "aud": NXAPI_AUTH_ISSUER,
        "exp": now_s + 300,
        "iat": now_s,
    });
    let payload = URL_SAFE_NO_PAD.encode(payload.to_string());
    let signing = format!("{header}.{payload}");
    let sig = URL_SAFE_NO_PAD.encode(hmac_sha256(shared_secret.trim().as_bytes(), signing.as_bytes()));
    format!("{signing}.{sig}")
}

/* ------------------------------------------------------------------ */
/* Media/List                                                           */
/* ------------------------------------------------------------------ */

/// Una captura o video del album.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaItem {
    pub id: String,
    /// Id de titulo normalizado (16 hex en mayusculas, sin bits de DLC), si viene.
    pub nx_id: Option<String>,
    pub app_name: String,
    pub is_video: bool,
    pub content_uri: String,
    pub content_length: u64,
    /// Milisegundos UTC: hora de captura (o de subida si no viene).
    pub captured_ms: i64,
    /// Milisegundos UTC; 0 si no viene.
    pub expires_ms: i64,
}

#[derive(Deserialize)]
struct RawList {
    result: Option<RawResult>,
}

#[derive(Deserialize)]
struct RawResult {
    #[serde(default)]
    media: Vec<RawMedia>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawMedia {
    id: serde_json::Value,
    title_id: Option<String>,
    application_id: Option<String>,
    app_name: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    content_uri: Option<String>,
    content_length: Option<u64>,
    captured_at: Option<i64>,
    uploaded_at: Option<i64>,
    expires_at: Option<i64>,
}

/// Epoch en segundos o milisegundos -> milisegundos.
fn to_ms(v: i64) -> i64 {
    if v.abs() < 100_000_000_000 {
        v * 1000
    } else {
        v
    }
}

/// Lee la respuesta (ya descifrada) de `/v4/Media/List`. Las entradas sin id o sin URL se descartan.
pub fn parse_media_list(json: &str) -> Result<Vec<MediaItem>> {
    let raw: RawList = serde_json::from_str(json).context("respuesta de Media/List inesperada")?;
    let media = raw.result.map(|r| r.media).unwrap_or_default();
    Ok(media
        .into_iter()
        .filter_map(|m| {
            let id = match &m.id {
                serde_json::Value::String(s) if !s.is_empty() => s.clone(),
                serde_json::Value::Number(n) => n.to_string(),
                _ => return None,
            };
            let content_uri = m.content_uri.filter(|u| !u.is_empty())?;
            let captured = m.captured_at.filter(|v| *v > 0).or(m.uploaded_at.filter(|v| *v > 0))?;
            Some(MediaItem {
                id,
                nx_id: m.title_id.or(m.application_id).as_deref().and_then(normalize_title_id),
                app_name: m.app_name.unwrap_or_default().trim().to_string(),
                is_video: m.kind.is_some_and(|k| k.eq_ignore_ascii_case("video")),
                content_uri,
                content_length: m.content_length.unwrap_or(0),
                captured_ms: to_ms(captured),
                expires_ms: m.expires_at.map(to_ms).unwrap_or(0),
            })
        })
        .collect())
}

/// Lo que hay que bajar de una lista.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Imagenes nuevas, de la mas antigua a la mas nueva.
    pub fetch: Vec<MediaItem>,
    /// Videos nuevos que no se bajan (la biblioteca no los muestra).
    pub videos: usize,
}

/// Imagenes no traidas antes, con URL https, tamano razonable y sin caducar.
pub fn select_new(items: &[MediaItem], seen: &HashSet<String>, now_ms: i64) -> Selection {
    let mut sel = Selection::default();
    for m in items {
        if seen.contains(&m.id) {
            continue;
        }
        if m.expires_ms > 0 && m.expires_ms <= now_ms {
            continue;
        }
        if m.is_video {
            sel.videos += 1;
            continue;
        }
        if !m.content_uri.starts_with("https://") || m.content_length > MAX_DOWNLOAD_BYTES {
            continue;
        }
        sel.fetch.push(m.clone());
    }
    sel.fetch.sort_by(|a, b| a.captured_ms.cmp(&b.captured_ms).then_with(|| a.id.cmp(&b.id)));
    sel
}

/* ------------------------------------------------------------------ */
/* Carpeta y nombre                                                     */
/* ------------------------------------------------------------------ */

/// Carpeta (dentro de la categoria Switch) a la que va una captura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub folder: String,
    /// Ficha de la biblioteca a la que corresponde, si se ha encontrado.
    pub game_id: Option<String>,
    /// Enlazar el titulo de `switch_titles` a esta carpeta (y ficha): existe, no esta ignorado ni enlazado.
    pub link: bool,
}

/// A que carpeta va una captura, en este orden:
/// 1. el titulo ya enlazado (por su id de Nintendo) a una ficha o carpeta: esa;
/// 2. una ficha o carpeta de Switch con el mismo nombre (el mismo emparejado que «Importar juegos»): esa, y se
///    enlaza el titulo; si solo coincide el nombre base («… Switch 2 Edition») se usa sin enlazar, para que lo
///    confirme la persona al importar;
/// 3. si no hay ninguna, una carpeta nueva con el nombre que da Nintendo (y se enlaza el titulo).
pub fn target_folder(title: Option<&SwitchTitle>, nx_id: Option<&str>, app_name: &str, candidates: &[Candidate]) -> Target {
    if let Some(t) = title {
        if let Some(folder) = t.folder.as_deref().filter(|f| !f.trim().is_empty()) {
            return Target { folder: folder.to_string(), game_id: t.game_id.clone(), link: false };
        }
    }
    let name = if !app_name.trim().is_empty() {
        app_name.trim()
    } else {
        title.map(|t| t.name.as_str()).filter(|n| !n.trim().is_empty()).unwrap_or("Nintendo Switch")
    };
    let linkable = title.is_some_and(|t| !t.ignored && t.game_id.is_none());
    // Se prueba el nombre del album y, si es otro, el del historial.
    let mut names = vec![name.to_string()];
    if let Some(t) = title {
        if norm_key(&t.name) != norm_key(name) && !t.name.trim().is_empty() {
            names.push(t.name.clone());
        }
    }
    for n in &names {
        let probe = SwitchTitle {
            nx_id: nx_id.unwrap_or("").to_string(),
            name: n.clone(),
            image_url: None,
            device_type: None,
            first_played_ms: None,
            last_played_ms: None,
            total_minutes: 0,
            history_ms: None,
            game_id: None,
            folder: None,
            ignored: false,
            seen_ms: 0,
        };
        let p = propose(&[probe], candidates);
        if let Some(l) = p.enlazados.first() {
            return Target { folder: l.folder.clone(), game_id: l.game_id.clone(), link: linkable };
        }
        if let Some(c) = p.dudosos.first().and_then(|d| d.options.first()) {
            return Target { folder: c.folder.clone(), game_id: c.game_id.clone(), link: false };
        }
    }
    Target { folder: sanitize_folder_name(name), game_id: None, link: linkable }
}

/// `Carpeta_AAAA-MM-DD_HH-MM-SS.jpg` en hora local, como el importador.
pub fn file_name(folder: &str, captured_ms: i64) -> String {
    let at = DateTime::from_timestamp_millis(captured_ms)
        .map(|d| d.with_timezone(&Local).naive_local())
        .unwrap_or_else(|| Local::now().naive_local());
    crate::importer::import_filename(folder, at, "jpg")
}

/* ------------------------------------------------------------------ */
/* Tabla de lo traido                                                   */
/* ------------------------------------------------------------------ */

/// Migracion: capturas del album ya traidas (o descartadas), por su id de Nintendo. Si la persona
/// borra o mueve el fichero no se vuelve a bajar.
pub const SCHEMA: &str = r#"
    CREATE TABLE switch_album (
        media_id    TEXT PRIMARY KEY,
        nx_id       TEXT,
        captured_ms INTEGER NOT NULL,
        path        TEXT NOT NULL,
        fetched_ms  INTEGER NOT NULL
    );
"#;

pub fn seen_ids(conn: &Connection) -> Result<HashSet<String>> {
    let mut st = conn.prepare("SELECT media_id FROM switch_album")?;
    let ids = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<HashSet<_>>>()?;
    Ok(ids)
}

/// Apunta una captura traida. `path` es relativo a la raiz de la biblioteca.
pub fn mark_fetched(conn: &Connection, m: &MediaItem, path: &str, now_ms: i64) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO switch_album (media_id, nx_id, captured_ms, path, fetched_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![m.id, m.nx_id, m.captured_ms, path, now_ms],
    )?;
    Ok(())
}

pub fn fetched_count(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT count(*) FROM switch_album", [], |r| r.get(0))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn base64_roundtrip() {
        assert_eq!(b64_encode(b"\x00\xffhola"), "AP9ob2xh");
        assert_eq!(b64_decode(" AP9ob2xh ").unwrap(), b"\x00\xffhola");
        assert!(b64_decode("!!").is_err());
    }

    #[test]
    fn hmac_matches_rfc4231() {
        // Caso 2 de RFC 4231.
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // Caso 6: clave mas larga que el bloque.
        assert_eq!(
            hex(&hmac_sha256(&[0xaa; 131], b"Test Using Larger Than Block-Size Key - Hash Key First")),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn client_assertion_is_a_signed_jwt() {
        let jwt = client_assertion("cid", "secreto", 1_000);
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3);
        let payload: serde_json::Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(payload["iss"], "cid");
        assert_eq!(payload["aud"], NXAPI_AUTH_ISSUER);
        assert_eq!(payload["typ"], "client_assertion");
        assert_eq!((payload["iat"].as_i64(), payload["exp"].as_i64()), (Some(1_000), Some(1_300)));
        let sig = hmac_sha256(b"secreto", format!("{}.{}", parts[0], parts[1]).as_bytes());
        assert_eq!(parts[2], URL_SAFE_NO_PAD.encode(sig));
    }

    const LIST: &str = r#"{"status":0,"result":{"media":[
        {"id":"a1","titleId":"0100F2C0115B6801","appName":"Mario Kart World","type":"image","contentUri":"https://cdn.example/a1.jpg","contentLength":350000,"capturedAt":1764700000,"uploadedAt":1764700100,"expiresAt":1767292100},
        {"id":"v1","applicationId":"0100F2C0115B6000","appName":"Mario Kart World","type":"video","contentUri":"https://cdn.example/v1.mp4","contentLength":9000000,"capturedAt":1764600000000},
        {"id":"b2","appName":"","type":"image","contentUri":"https://cdn.example/b2.jpg","uploadedAt":1764500000},
        {"id":"","contentUri":"https://cdn.example/x.jpg","capturedAt":1},
        {"id":"c3","contentUri":"","capturedAt":1}
    ]}}"#;

    #[test]
    fn media_list_is_parsed() {
        let items = parse_media_list(LIST).unwrap();
        assert_eq!(items.len(), 3, "sin id o sin URL se descartan");
        let a = &items[0];
        assert_eq!(a.nx_id.as_deref(), Some("0100F2C0115B6000"), "id normalizado al juego base");
        assert_eq!((a.captured_ms, a.expires_ms, a.is_video), (1_764_700_000_000, 1_767_292_100_000, false));
        assert_eq!(items[1].captured_ms, 1_764_600_000_000, "ya en milisegundos");
        assert!(items[1].is_video);
        assert_eq!((items[2].nx_id.as_deref(), items[2].captured_ms), (None, 1_764_500_000_000), "sin captura usa la subida");
        assert!(parse_media_list(r#"{"status":9404}"#).unwrap().is_empty());
        assert!(parse_media_list("no es json").is_err());
    }

    #[test]
    fn selection_skips_seen_expired_and_videos() {
        let items = parse_media_list(LIST).unwrap();
        let now = 1_765_000_000_000;
        let sel = select_new(&items, &HashSet::new(), now);
        assert_eq!(sel.fetch.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["b2", "a1"], "de la mas antigua a la mas nueva");
        assert_eq!(sel.videos, 1);
        let seen: HashSet<String> = ["b2".to_string()].into();
        assert_eq!(select_new(&items, &seen, now).fetch.len(), 1, "lo ya traido no se repite");
        assert!(select_new(&items, &seen, 1_767_292_100_000).fetch.is_empty(), "lo caducado no se pide");
        let mut http = items[0].clone();
        http.content_uri = "http://cdn.example/a1.jpg".into();
        assert!(select_new(&[http], &HashSet::new(), now).fetch.is_empty(), "solo https");
    }

    fn title(folder: Option<&str>, game_id: Option<&str>, ignored: bool) -> SwitchTitle {
        SwitchTitle {
            nx_id: "0100F2C0115B6000".into(),
            name: "Mario Kart World".into(),
            image_url: None,
            device_type: None,
            first_played_ms: None,
            last_played_ms: None,
            total_minutes: 0,
            history_ms: None,
            game_id: game_id.map(Into::into),
            folder: folder.map(Into::into),
            ignored,
            seen_ms: 0,
        }
    }

    fn cand(game_id: Option<&str>, folder: &str, name: &str) -> Candidate {
        Candidate { game_id: game_id.map(Into::into), folder: folder.into(), name: name.into() }
    }

    #[test]
    fn folder_follows_the_link_first() {
        let linked = title(Some("MK World"), Some("g1"), false);
        let cands = [cand(Some("g2"), "Mario Kart World", "Mario Kart World")];
        let t = target_folder(Some(&linked), Some("0100F2C0115B6000"), "Mario Kart World", &cands);
        assert_eq!(t, Target { folder: "MK World".into(), game_id: Some("g1".into()), link: false }, "el enlace por id gana al nombre");
    }

    #[test]
    fn unlinked_titles_find_the_existing_game_by_name() {
        let free = title(None, None, false);
        // Ficha con otro nombre de carpeta pero el mismo nombre de juego.
        let cands = [cand(Some("g7"), "MKW", "Mario Kart World"), cand(None, "Kirby", "Kirby")];
        assert_eq!(
            target_folder(Some(&free), Some("0100F2C0115B6000"), "Mario Kart World", &cands),
            Target { folder: "MKW".into(), game_id: Some("g7".into()), link: true }
        );
        // Sin titulo en el historial tambien encuentra la carpeta suelta, pero no hay nada que enlazar.
        assert_eq!(target_folder(None, None, "KIRBY", &cands), Target { folder: "Kirby".into(), game_id: None, link: false });
        // Solo el nombre base: se usa la ficha, sin enlazar (lo confirma la persona al importar).
        let base = [cand(Some("g9"), "Zelda BotW", "The Legend of Zelda: Breath of the Wild")];
        let t = target_folder(Some(&free), None, "The Legend of Zelda: Breath of the Wild – Nintendo Switch 2 Edition", &base);
        assert_eq!((t.folder.as_str(), t.link), ("Zelda BotW", false));
        // El nombre del historial sirve si el del album no coincide.
        let mut hist = title(None, None, false);
        hist.name = "Kirby".into();
        assert_eq!(target_folder(Some(&hist), None, "Kirby y la tierra olvidada", &cands).folder, "Kirby");
    }

    #[test]
    fn without_a_match_a_new_folder_is_named_by_nintendo() {
        let free = title(None, None, false);
        assert_eq!(target_folder(Some(&free), None, "Zelda: Echoes", &[]), Target { folder: "Zelda - Echoes".into(), game_id: None, link: true });
        let ignored = title(None, None, true);
        assert!(!target_folder(Some(&ignored), None, "X", &[]).link, "un titulo ignorado no se enlaza");
        assert_eq!(target_folder(None, None, "  ", &[]).folder, "Nintendo Switch");
        assert_eq!(target_folder(Some(&free), None, "", &[]).folder, "Mario Kart World", "sin nombre usa el del historial");
    }

    #[test]
    fn syncs_once_a_day() {
        let day = SYNC_EVERY_MS;
        assert!(is_due(None, 5), "nunca traido: toca");
        assert!(!is_due(Some(1_000), 1_000 + day - 1));
        assert!(is_due(Some(1_000), 1_000 + day));
    }

    #[test]
    fn file_name_uses_local_time() {
        let ms = 1_764_700_000_000;
        let local = DateTime::from_timestamp_millis(ms).unwrap().with_timezone(&Local);
        assert_eq!(file_name("Kirby", ms), format!("Kirby_{}.jpg", local.format("%Y-%m-%d_%H-%M-%S")));
    }

    #[test]
    fn fetched_ids_are_remembered() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        let items = parse_media_list(LIST).unwrap();
        mark_fetched(&conn, &items[0], "Switch/Mario Kart World/x.jpg", 5).unwrap();
        mark_fetched(&conn, &items[0], "otra", 6).unwrap();
        assert_eq!(fetched_count(&conn).unwrap(), 1, "apuntar dos veces no duplica");
        assert!(seen_ids(&conn).unwrap().contains("a1"));
    }
}
