//! Cliente de nxapi-znca-api (codigo f y cifrado de Coral) con el cliente propio de nxapi-auth.
//!
//! Condiciones que se cumplen aqui (docs/referencia/nintendo-api.md): el token de nxapi-auth solo vive
//! en memoria y se reutiliza toda su vida; `User-Agent` con nombre, version y contacto;
//! `X-znca-Client-Version` fijo; nunca se reintenta solo, y un 429 con `Retry-After` para todo hasta
//! esa hora (la hora se guarda fuera, en `meta`, para que reiniciar no se la salte).

use std::io::Read;
use std::time::{Duration, Instant};

use serde::Deserialize;
use visor_core::nintendo::album::{
    b64_decode, b64_encode, client_assertion, nxapi_user_agent, NXAPI_CLIENT_ID, NXAPI_SCOPE, NXAPI_TOKEN_URL, ZNCA_API_URL, ZNCA_CLIENT_VERSION,
};

use super::secrets::{self, Secret};

/// Fallos del album. La interfaz distingue lo que necesita a la persona de lo que se arregla solo.
#[derive(Debug)]
pub enum AlbumError {
    /// No hay cuenta del album conectada.
    NotConnected,
    /// Falta el shared secret de nxapi-auth o lo ha rechazado.
    NoSecret(String),
    /// Nintendo cerro la sesion: hay que volver a conectar.
    Revoked(String),
    /// Un servicio pidio esperar (429 con `Retry-After`): nada hasta `until_ms`.
    Wait { until_ms: i64, msg: String },
    /// Red, servidor caido, respuesta rara... se prueba en la siguiente vuelta.
    Transient(String),
}

impl std::fmt::Display for AlbumError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AlbumError::NotConnected => write!(f, "No hay ninguna cuenta del álbum conectada"),
            AlbumError::NoSecret(m) => write!(f, "Falta la clave de nxapi o no es válida ({m})"),
            AlbumError::Revoked(m) => write!(f, "Nintendo ha cerrado la sesión del álbum, hay que volver a conectarla ({m})"),
            AlbumError::Wait { msg, .. } => write!(f, "El servicio ha pedido esperar: {msg}"),
            AlbumError::Transient(m) => write!(f, "No se pudo traer el álbum: {m}"),
        }
    }
}

impl std::error::Error for AlbumError {}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Milisegundos a esperar segun `Retry-After` (segundos); sin cabecera o ilegible, 15 minutos.
pub fn retry_after_ms(header: Option<&str>) -> i64 {
    header.and_then(|h| h.trim().parse::<i64>().ok()).map(|s| s.max(1) * 1000).unwrap_or(15 * 60 * 1000)
}

pub fn agent(timeout_s: u64) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(timeout_s)).build()
}

/// Cuerpo de una respuesta con error, recortado.
fn body_of(resp: ureq::Response) -> String {
    resp.into_string().unwrap_or_default().chars().take(300).collect()
}

/// Convierte un error de ureq. Un 429 se convierte en espera.
fn classify(service: &str, e: ureq::Error) -> AlbumError {
    match e {
        ureq::Error::Status(429, resp) => {
            let until_ms = now_ms() + retry_after_ms(resp.header("retry-after"));
            AlbumError::Wait { until_ms, msg: format!("{service}: demasiadas peticiones") }
        }
        ureq::Error::Status(code, resp) => AlbumError::Transient(format!("{service}: HTTP {code} {}", body_of(resp))),
        ureq::Error::Transport(t) => AlbumError::Transient(format!("{service}: {t}")),
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
}

#[derive(Deserialize)]
struct FResponse {
    #[serde(default)]
    f: String,
    #[serde(default)]
    request_id: String,
    #[serde(default)]
    timestamp: i64,
}

/// Codigo f para `Account/Login`.
#[derive(Debug, Clone)]
pub struct FToken {
    pub f: String,
    pub request_id: String,
    pub timestamp: i64,
}

/// Estado del cliente: tokens en memoria y version de la app oficial que admite nxapi.
#[derive(Default)]
pub struct Nxapi {
    token: Option<(String, Instant)>,
    refresh: Option<String>,
    version: Option<(String, Instant)>,
    /// Codigos f pedidos en la ultima hora (NSO-Album-Sync se limita a 10).
    f_calls: Vec<Instant>,
}

const VERSION_TTL: Duration = Duration::from_secs(6 * 60 * 60);
const F_PER_HOUR: usize = 10;

impl Nxapi {
    pub fn new() -> Self {
        Self::default()
    }

    /// Olvida los tokens (al desconectar o si nxapi-auth los rechaza).
    pub fn clear(&mut self) {
        self.token = None;
        self.refresh = None;
    }

    fn user_agent() -> String {
        nxapi_user_agent(env!("CARGO_PKG_VERSION"))
    }

    /// Token de nxapi-auth vigente; si caduco se renueva con el refresh token y, si no vale, se pide otro.
    fn token(&mut self) -> Result<String, AlbumError> {
        if let Some((t, until)) = &self.token {
            if Instant::now() + Duration::from_secs(30) < *until {
                return Ok(t.clone());
            }
        }
        let secret = secrets::get(Secret::NxapiSecret)
            .map_err(|e| AlbumError::Transient(e.to_string()))?
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| AlbumError::NoSecret("no está guardada".into()))?;
        let mut form: Vec<(&str, String)> = Vec::new();
        if let Some(r) = self.refresh.clone() {
            form.push(("grant_type", "refresh_token".into()));
            form.push(("refresh_token", r));
        } else {
            form.push(("grant_type", "client_credentials".into()));
            form.push(("scope", NXAPI_SCOPE.into()));
        }
        form.push(("client_assertion_type", "urn:ietf:params:oauth:client-assertion-type:jwt-bearer".into()));
        form.push(("client_assertion", client_assertion(NXAPI_CLIENT_ID, &secret, now_ms() / 1000)));
        let pairs: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let res = agent(20)
            .post(NXAPI_TOKEN_URL)
            .set("Accept", "application/json")
            .set("User-Agent", &Self::user_agent())
            .send_form(&pairs);
        let body = match res {
            Ok(r) => r.into_string().map_err(|e| AlbumError::Transient(e.to_string()))?,
            Err(ureq::Error::Status(code, resp)) if matches!(code, 400 | 401) => {
                let body = body_of(resp);
                if self.refresh.take().is_some() && body.contains("invalid_grant") {
                    // Refresh token caducado: la siguiente vuelta pide uno nuevo con client credentials.
                    return Err(AlbumError::Transient("token de nxapi caducado".into()));
                }
                return Err(AlbumError::NoSecret(format!("HTTP {code} {body}")));
            }
            Err(e) => return Err(classify("nxapi-auth", e)),
        };
        let t: TokenResponse =
            serde_json::from_str(&body).map_err(|e| AlbumError::Transient(format!("respuesta de nxapi-auth inesperada: {e}")))?;
        let life = Duration::from_secs(t.expires_in.unwrap_or(300).max(1));
        self.token = Some((t.access_token.clone(), Instant::now() + life));
        if let Some(r) = t.refresh_token {
            self.refresh = Some(r);
        }
        Ok(t.access_token)
    }

    /// Version de la app Nintendo Switch Online que admite nxapi (`/config`), guardada unas horas.
    pub fn nso_version(&mut self) -> Result<String, AlbumError> {
        if let Some((v, at)) = &self.version {
            if at.elapsed() < VERSION_TTL {
                return Ok(v.clone());
            }
        }
        let body = agent(20)
            .get(&format!("{ZNCA_API_URL}/config"))
            .set("Accept", "application/json")
            .set("User-Agent", &Self::user_agent())
            .call()
            .map_err(|e| classify("nxapi /config", e))?
            .into_string()
            .map_err(|e| AlbumError::Transient(e.to_string()))?;
        let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| AlbumError::Transient(format!("/config inesperado: {e}")))?;
        let version = v["nso_version"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| AlbumError::Transient("/config sin nso_version".into()))?;
        self.version = Some((version.to_string(), Instant::now()));
        Ok(version.to_string())
    }

    /// `POST` a nxapi-znca-api con todas sus cabeceras. Un 401 olvida el token.
    fn post(&mut self, path: &str, body: serde_json::Value, accept: &str) -> Result<ureq::Response, AlbumError> {
        let version = self.nso_version()?;
        let token = self.token()?;
        let res = agent(30)
            .post(&format!("{ZNCA_API_URL}{path}"))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Accept", accept)
            .set("User-Agent", &Self::user_agent())
            .set("X-znca-Platform", "Android")
            .set("X-znca-Version", &version)
            .set("X-znca-Client-Version", ZNCA_CLIENT_VERSION)
            .send_json(body);
        match res {
            Ok(r) => Ok(r),
            Err(ureq::Error::Status(401, resp)) => {
                self.token = None;
                Err(AlbumError::Transient(format!("nxapi {path}: HTTP 401 {}", body_of(resp))))
            }
            Err(ureq::Error::Status(406, resp)) => {
                // Version de la app ya no admitida: se vuelve a pedir /config la proxima vez.
                self.version = None;
                Err(AlbumError::Transient(format!("nxapi {path}: version no admitida {}", body_of(resp))))
            }
            Err(e) => Err(classify(&format!("nxapi {path}"), e)),
        }
    }

    /// Codigo f para entrar en Coral (metodo 1) con el `id_token` de Nintendo.
    pub fn f_login(&mut self, id_token: &str, na_id: &str) -> Result<FToken, AlbumError> {
        let hour = Duration::from_secs(3600);
        self.f_calls.retain(|t| t.elapsed() < hour);
        if self.f_calls.len() >= F_PER_HOUR {
            return Err(AlbumError::Wait { until_ms: now_ms() + 15 * 60 * 1000, msg: "límite propio de códigos f por hora".into() });
        }
        self.f_calls.push(Instant::now());
        let body = serde_json::json!({ "hash_method": "1", "token": id_token, "na_id": na_id });
        let text = self.post("/f", body, "application/json")?.into_string().map_err(|e| AlbumError::Transient(e.to_string()))?;
        let r: FResponse = serde_json::from_str(&text).map_err(|e| AlbumError::Transient(format!("/f inesperado: {e}")))?;
        if r.f.is_empty() || r.request_id.is_empty() || r.timestamp == 0 {
            return Err(AlbumError::Transient("/f incompleto".into()));
        }
        Ok(FToken { f: r.f, request_id: r.request_id, timestamp: r.timestamp })
    }

    /// Cifra el cuerpo de una peticion a Coral. `token` es el de Coral (o `None` en `Account/Login`).
    pub fn encrypt(&mut self, url: &str, token: Option<&str>, data: &str) -> Result<Vec<u8>, AlbumError> {
        let body = serde_json::json!({ "url": url, "token": token, "data": data });
        let text = self.post("/encrypt-request", body, "application/json")?.into_string().map_err(|e| AlbumError::Transient(e.to_string()))?;
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| AlbumError::Transient(format!("/encrypt-request inesperado: {e}")))?;
        let b64 = v["data"].as_str().ok_or_else(|| AlbumError::Transient("/encrypt-request sin data".into()))?;
        b64_decode(b64).map_err(|e| AlbumError::Transient(format!("/encrypt-request: {e}")))
    }

    /// Descifra una respuesta de Coral: devuelve el JSON en claro.
    pub fn decrypt(&mut self, data: &[u8]) -> Result<String, AlbumError> {
        let body = serde_json::json!({ "data": b64_encode(data) });
        let resp = self.post("/decrypt-response", body, "text/plain")?;
        let mut out = String::new();
        resp.into_reader().take(32 * 1024 * 1024).read_to_string(&mut out).map_err(|e| AlbumError::Transient(e.to_string()))?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_after_is_read_or_defaults() {
        assert_eq!(retry_after_ms(Some("120")), 120_000);
        assert_eq!(retry_after_ms(Some(" 0 ")), 1_000, "nunca menos de un segundo");
        assert_eq!(retry_after_ms(Some("Wed, 21 Oct 2026 07:28:00 GMT")), 900_000);
        assert_eq!(retry_after_ms(None), 900_000);
    }

    #[test]
    fn errors_read_clearly() {
        assert!(AlbumError::NotConnected.to_string().contains("álbum"));
        assert!(AlbumError::NoSecret("x".into()).to_string().contains("nxapi"));
    }
}
