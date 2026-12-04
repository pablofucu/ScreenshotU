//! Coral (API de la app Nintendo Switch Online): entrar con la cuenta del album y pedir `Media/List`.
//! Todo cuerpo va cifrado por nxapi. El token de Coral se guarda en el Administrador de credenciales
//! y se reutiliza hasta que caduca (las condiciones de nxapi obligan a no pedir otro antes).

use std::io::Read;

use serde::{Deserialize, Serialize};
use visor_core::nintendo::album::{parse_media_list, MediaItem, CORAL_URL, NINTENDO_ME_URL};

use super::auth::{self, AuthError};
use super::nxapi::{agent, now_ms, retry_after_ms, AlbumError, Nxapi};
use super::secrets::{self, Secret};

/// Token de Coral guardado.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoralToken {
    pub token: String,
    pub expires_ms: i64,
}

impl CoralToken {
    /// Vigente con dos minutos de margen.
    pub fn is_fresh(&self, now_ms: i64) -> bool {
        now_ms + 120_000 < self.expires_ms
    }
}

fn load() -> Option<CoralToken> {
    secrets::get(Secret::AlbumCoral).ok().flatten().and_then(|s| serde_json::from_str(&s).ok())
}

fn store(t: &CoralToken) {
    if let Ok(s) = serde_json::to_string(t) {
        let _ = secrets::set(Secret::AlbumCoral, &s);
    }
}

pub fn forget() {
    let _ = secrets::delete(Secret::AlbumCoral);
}

fn auth_err(e: AuthError) -> AlbumError {
    match e {
        AuthError::NotConnected => AlbumError::NotConnected,
        AuthError::Revoked(m) => AlbumError::Revoked(m),
        AuthError::Transient(m) => AlbumError::Transient(m),
    }
}

#[derive(Deserialize)]
struct Me {
    id: String,
    #[serde(default)]
    language: Option<String>,
}

/// Lee el cuerpo de una respuesta de Coral (cifrado) con tope.
fn bytes_of(resp: ureq::Response) -> Result<Vec<u8>, AlbumError> {
    let mut buf = Vec::new();
    resp.into_reader().take(32 * 1024 * 1024).read_to_end(&mut buf).map_err(|e| AlbumError::Transient(e.to_string()))?;
    Ok(buf)
}

/// Comprueba el `status` de una respuesta de Coral ya descifrada (0 = bien).
fn coral_status(json: &str) -> Result<serde_json::Value, AlbumError> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| AlbumError::Transient(format!("respuesta de Coral inesperada: {e}")))?;
    match v["status"].as_i64().unwrap_or(0) {
        0 => Ok(v),
        // 9403/9404/9406/9407: token invalido o caducado.
        s @ (9403 | 9404 | 9406 | 9407) => Err(AlbumError::Revoked(format!("Coral {s} {}", v["errorMessage"].as_str().unwrap_or("")))),
        s => Err(AlbumError::Transient(format!("Coral {s} {}", v["errorMessage"].as_str().unwrap_or("")))),
    }
}

/// `POST` cifrado a Coral y respuesta descifrada.
fn call(nx: &mut Nxapi, path: &str, token: Option<&str>, data: &str) -> Result<serde_json::Value, AlbumError> {
    let url = format!("{CORAL_URL}{path}");
    let version = nx.nso_version()?;
    let body = nx.encrypt(&url, token, data)?;
    let mut req = agent(30)
        .post(&url)
        .set("Content-Type", "application/octet-stream")
        .set("X-Platform", "Android")
        .set("X-ProductVersion", &version)
        .set("User-Agent", &format!("com.nintendo.znca/{version}(Android/12)"));
    if let Some(t) = token {
        req = req.set("Authorization", &format!("Bearer {t}"));
    }
    match req.send_bytes(&body) {
        Ok(resp) => {
            let enc = bytes_of(resp)?;
            coral_status(&nx.decrypt(&enc)?)
        }
        Err(ureq::Error::Status(429, resp)) => {
            Err(AlbumError::Wait { until_ms: now_ms() + retry_after_ms(resp.header("retry-after")), msg: "Coral: demasiadas peticiones".into() })
        }
        Err(ureq::Error::Status(code @ (401 | 403), _)) => Err(AlbumError::Revoked(format!("Coral HTTP {code}"))),
        Err(ureq::Error::Status(code, _)) => Err(AlbumError::Transient(format!("Coral HTTP {code}"))),
        Err(ureq::Error::Transport(t)) => Err(AlbumError::Transient(format!("Coral: {t}"))),
    }
}

/// Entra en Coral con la cuenta del album y guarda el token.
fn login(nx: &mut Nxapi) -> Result<CoralToken, AlbumError> {
    let access = auth::album_access().map_err(auth_err)?;
    let id_token = access.id_token.clone().ok_or_else(|| AlbumError::Transient("Nintendo no devolvió id_token".into()))?;
    let me: Me = agent(20)
        .get(NINTENDO_ME_URL)
        .set("Authorization", &format!("Bearer {}", access.access_token))
        .set("User-Agent", "NASDKAPI; Android")
        .set("Accept", "application/json")
        .call()
        .map_err(|e| AlbumError::Transient(format!("perfil de Nintendo: {e}")))?
        .into_json()
        .map_err(|e| AlbumError::Transient(format!("perfil de Nintendo inesperado: {e}")))?;
    let f = nx.f_login(&id_token, &me.id)?;
    let data = serde_json::json!({ "parameter": {
        "naIdToken": id_token,
        "language": me.language.unwrap_or_else(|| "es-ES".into()),
        "f": f.f,
        "requestId": f.request_id,
        "timestamp": f.timestamp,
    }})
    .to_string();
    let v = call(nx, "/v4/Account/Login", None, &data)?;
    let cred = &v["result"]["webApiServerCredential"];
    let token = cred["accessToken"].as_str().filter(|t| !t.is_empty()).ok_or_else(|| AlbumError::Transient("Coral no devolvió token".into()))?;
    let life_s = cred["expiresIn"].as_i64().unwrap_or(7200).max(60);
    let t = CoralToken { token: token.to_string(), expires_ms: now_ms() + life_s * 1000 };
    store(&t);
    Ok(t)
}

/// Lista del album. Reutiliza el token de Coral; si Coral lo rechaza lo olvida (la siguiente vuelta entra de nuevo).
pub fn media_list(nx: &mut Nxapi) -> Result<Vec<MediaItem>, AlbumError> {
    let token = match load().filter(|t| t.is_fresh(now_ms())) {
        Some(t) => t,
        None => login(nx)?,
    };
    match call(nx, "/v4/Media/List", Some(&token.token), r#"{"parameter":{}}"#) {
        Ok(v) => parse_media_list(&v.to_string()).map_err(|e| AlbumError::Transient(e.to_string())),
        Err(AlbumError::Revoked(m)) => {
            // Solo caduca el token de Coral: la cuenta sigue conectada.
            forget();
            Err(AlbumError::Transient(m))
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coral_token_freshness_has_margin() {
        let t = CoralToken { token: "x".into(), expires_ms: 1_000_000 };
        assert!(t.is_fresh(1_000_000 - 200_000));
        assert!(!t.is_fresh(1_000_000 - 60_000));
    }

    #[test]
    fn coral_status_is_checked() {
        assert!(coral_status(r#"{"status":0,"result":{}}"#).is_ok());
        assert!(matches!(coral_status(r#"{"status":9404,"errorMessage":"Token expired."}"#), Err(AlbumError::Revoked(_))));
        assert!(matches!(coral_status(r#"{"status":9999}"#), Err(AlbumError::Transient(_))));
        assert!(coral_status("nope").is_err());
    }
}
