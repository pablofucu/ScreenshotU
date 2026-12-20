//! Lado cliente de la API de `remote` (un PC que se conecta a otro visor, el «PC principal»): descubrirlo en la red,
//! emparejarse, llamar a `/call` y despertarlo con Wake-on-LAN. Sin estado: lo guardado vive en la app.
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::remote::{local_ipv4s, API_REV, DEFAULT_PORT, DISCOVERY_PORT, DISCOVERY_QUERY};

const TIMEOUT: Duration = Duration::from_secs(4);

/// Un visor que ha contestado al descubrimiento.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub id: String,
    pub name: String,
    /// `ip:puerto` de su API.
    pub addr: String,
}

/// Respuesta de `GET /api/v1/hello`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hello {
    pub app: String,
    pub api: u32,
    pub api_rev: u32,
    pub api_min: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub features: Vec<String>,
    /// Direcciones con las que llegar al PC (`ip:puerto`).
    pub addrs: Vec<String>,
}

impl Default for Hello {
    fn default() -> Self {
        Hello { app: String::new(), api: 0, api_rev: 1, api_min: 1, id: String::new(), name: String::new(), version: String::new(), features: vec![], addrs: vec![] }
    }
}

/// Credenciales que da el PC principal al aprobar (`pair/wait`) o con un billete (`pair/ticket`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Paired {
    pub device_id: String,
    pub token: String,
    pub host_id: String,
    pub host_name: String,
    /// Direcciones del PC principal (`ip:puerto`), de casa primero y Tailscale despues.
    #[serde(default)]
    pub addrs: Vec<String>,
}

/// Lo que devuelve `POST /pair/request`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PairRequested {
    /// Secreto de la solicitud, para esperar o cancelar.
    pub request_id: String,
    /// Numero de 4 cifras que el PC muestra igual.
    pub digits: String,
    /// Milisegundos que le quedan a la solicitud.
    #[serde(default)]
    pub expires_ms: u64,
}

/// Estado de una solicitud segun `pair/wait`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PairStatus {
    Pending,
    Approved(Paired),
    Rejected,
    Expired,
}

/// `192.168.1.10`, `http://pc:47811/` ... -> `192.168.1.10:47811`.
pub fn normalize_addr(s: &str) -> String {
    let mut a = s.trim();
    for p in ["http://", "https://"] {
        if let Some(r) = a.strip_prefix(p) {
            a = r;
        }
    }
    let a = a.split('/').next().unwrap_or("").trim();
    if a.is_empty() {
        return String::new();
    }
    // `[::1]:47811`, `host:47811` o sin puerto.
    let has_port = if a.starts_with('[') { a.contains("]:") } else { a.matches(':').count() == 1 };
    if has_port {
        a.to_string()
    } else {
        format!("{a}:{DEFAULT_PORT}")
    }
}

/// Parte de la direccion sin el puerto (para Moonlight).
pub fn addr_host(addr: &str) -> String {
    let a = normalize_addr(addr);
    match a.rfind(':') {
        Some(i) => a[..i].trim_start_matches('[').trim_end_matches(']').to_string(),
        None => a,
    }
}

/// Busca visores en la red local (difusion UDP) durante `wait`.
pub fn discover(wait: Duration) -> Result<Vec<Found>> {
    discover_to(&broadcast_targets(&local_ipv4s()), wait)
}

/// Destinos de la difusion: la general (`255.255.255.255`) y la de cada red privada de este PC (`a.b.c.255`).
/// Windows manda la general por una sola interfaz (la de la ruta por defecto), asi que con Tailscale o adaptadores
/// virtuales puede no llegar a la red de casa; la de cada subred sale por su propio adaptador. Se asume /24, que es
/// lo habitual en redes domesticas; una mascara distinta solo hace que esa difusion no llegue, sin dar error.
pub fn broadcast_targets(ips: &[String]) -> Vec<SocketAddr> {
    let mut out = vec![SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT))];
    for ip in ips {
        let Ok(v4) = ip.parse::<Ipv4Addr>() else { continue };
        if !v4.is_private() {
            continue;
        }
        let [a, b, c, _] = v4.octets();
        let bc = SocketAddr::from((Ipv4Addr::new(a, b, c, 255), DISCOVERY_PORT));
        if !out.contains(&bc) {
            out.push(bc);
        }
    }
    out
}

/// Como `discover`, preguntando a esas direcciones (en las pruebas, al respondedor en loopback).
pub fn discover_to(targets: &[SocketAddr], wait: Duration) -> Result<Vec<Found>> {
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).context("abriendo el puerto UDP para buscar")?;
    sock.set_broadcast(true).ok();
    for t in targets {
        // Una red sin difusion no es un error: simplemente no aparece nadie.
        let _ = sock.send_to(DISCOVERY_QUERY, t);
    }
    let end = Instant::now() + wait;
    let mut out: Vec<Found> = vec![];
    let mut buf = [0u8; 1024];
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        sock.set_read_timeout(Some(left.min(Duration::from_millis(200)))).ok();
        let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&buf[..n]) else { continue };
        if v["app"] != "visor-capturas" {
            continue;
        }
        let port = v["port"].as_u64().unwrap_or(DEFAULT_PORT as u64);
        let f = Found {
            id: v["id"].as_str().unwrap_or("").into(),
            name: v["name"].as_str().unwrap_or("").into(),
            addr: SocketAddr::new(from.ip(), port as u16).to_string(),
        };
        if !out.iter().any(|o| o.addr == f.addr) {
            out.push(f);
        }
    }
    Ok(out)
}

fn agent() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| ureq::AgentBuilder::new().timeout_connect(TIMEOUT).timeout(Duration::from_secs(12)).build())
}

fn agent_long() -> &'static ureq::Agent {
    static AGENT: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    AGENT.get_or_init(|| ureq::AgentBuilder::new().timeout_connect(TIMEOUT).timeout(Duration::from_secs(120)).build())
}

fn url(addr: &str, path: &str) -> String {
    format!("http://{}{path}", normalize_addr(addr))
}

/// Pasa un error de `ureq` a un mensaje para el usuario.
fn http_err(addr: &str, e: ureq::Error) -> anyhow::Error {
    match e {
        ureq::Error::Status(code, r) => {
            let msg = r.into_json::<serde_json::Value>().ok().and_then(|v| v["error"].as_str().map(String::from)).unwrap_or_default();
            match code {
                401 => anyhow!("{}", if msg.is_empty() { "Este dispositivo no está emparejado con el PC principal".into() } else { msg }),
                426 => anyhow!("El PC principal tiene una versión más nueva: actualiza el visor de este equipo"),
                429 => anyhow!("{}", if msg.is_empty() { "Demasiados intentos. Espera un minuto.".into() } else { msg }),
                _ if !msg.is_empty() => anyhow!("{msg}"),
                _ => anyhow!("El PC principal respondió {code}"),
            }
        }
        ureq::Error::Transport(_) => anyhow::Error::new(Unreachable(addr.to_string())),
    }
}

/// No se pudo hablar con el host en esa direccion (apagado, otra red...), no un error que haya devuelto el host.
#[derive(Debug)]
pub struct Unreachable(pub String);

impl std::fmt::Display for Unreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "No se pudo conectar con {}. ¿Está encendido y con el visor abierto?", self.0)
    }
}

impl std::error::Error for Unreachable {}

/// Cabeceras que identifican a este cliente.
fn with_headers(r: ureq::Request, version: &str) -> ureq::Request {
    r.set("X-Visor-Api", &API_REV.to_string()).set("X-Visor-Version", version)
}

pub fn hello(addr: &str) -> Result<Hello> {
    hello_with_timeout(addr, TIMEOUT)
}

pub fn hello_with_timeout(addr: &str, timeout: Duration) -> Result<Hello> {
    let a = ureq::AgentBuilder::new().timeout_connect(timeout).timeout(timeout).build();
    let r = a.get(&url(addr, "/api/v1/hello")).call().map_err(|e| http_err(addr, e))?;
    let h: Hello = r.into_json().context("respuesta de hello")?;
    if h.app != "visor-capturas" {
        bail!("En {addr} no hay un visor de capturas");
    }
    Ok(h)
}

/// Sondeo paralelo (estilo Happy Eyeballs) sobre varias direcciones del mismo host:
/// lanza `hello` en paralelo a todas las direcciones (LAN y Tailscale) y devuelve la primera que coincida con
/// `expected_host_id`. Si contesta primero Tailscale, espera hasta 150 ms por si la LAN responde justo detras.
pub fn probe_addrs(addrs: &[String], expected_host_id: &str) -> Option<(String, Hello)> {
    if addrs.is_empty() {
        return None;
    }
    if addrs.len() == 1 {
        let a = &addrs[0];
        let h = hello_with_timeout(a, Duration::from_millis(2500)).ok()?;
        return (expected_host_id.is_empty() || h.id == expected_host_id).then(|| (a.clone(), h));
    }
    let (tx, rx) = std::sync::mpsc::channel::<(usize, String, Hello)>();
    let expect = expected_host_id.to_string();
    let total = addrs.len();
    for (idx, addr) in addrs.iter().enumerate() {
        let (tx, addr, expect) = (tx.clone(), addr.clone(), expect.clone());
        std::thread::spawn(move || {
            if let Ok(h) = hello_with_timeout(&addr, Duration::from_millis(2500)) {
                if expect.is_empty() || h.id == expect {
                    let _ = tx.send((idx, addr, h));
                }
            }
        });
    }
    drop(tx);
    let first = rx.recv_timeout(Duration::from_millis(2800)).ok()?;
    let is_lan_win = first.0 == 0 && !crate::remote::is_tailscale_addr(&first.1);
    if is_lan_win {
        return Some((first.1, first.2));
    }
    let mut best = first;
    // Esperar brevemente (150 ms) por si una direccion de mayor prioridad (p. ej. LAN) responde casi a la vez.
    let grace = Instant::now() + Duration::from_millis(150);
    for _ in 1..total {
        let left = grace.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match rx.recv_timeout(left) {
            Ok((idx, addr, h)) => {
                if idx < best.0 {
                    best = (idx, addr, h);
                    if idx == 0 && !crate::remote::is_tailscale_addr(&best.1) {
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }
    Some((best.1, best.2))
}

/// `hello` y comprueba que el visor admite el emparejamiento nuevo y que este cliente no es demasiado viejo.
fn hello_pair2(addr: &str) -> Result<Hello> {
    let h = hello(addr)?;
    if !h.features.iter().any(|f| f == "pair2") {
        bail!("El visor de {} es antiguo y no admite este emparejamiento: actualízalo", if h.name.is_empty() { addr } else { &h.name });
    }
    if h.api_min > API_REV {
        bail!("El PC principal tiene una versión más nueva: actualiza el visor de este equipo");
    }
    Ok(h)
}

/// Pide entrar en el PC principal (`POST /pair/request`). El usuario lo aprueba en el PC.
pub fn pair_request(addr: &str, name: &str, kind: &str, version: &str) -> Result<(Hello, PairRequested)> {
    let h = hello_pair2(addr)?;
    let body = serde_json::json!({ "name": name, "kind": kind, "appVersion": version, "api": API_REV });
    let r = with_headers(agent().post(&url(addr, "/api/v1/pair/request")), version).send_json(body).map_err(|e| http_err(addr, e))?;
    Ok((h, r.into_json().context("respuesta de la solicitud")?))
}

/// Espera (long-poll de hasta ~25 s) a que el PC resuelva la solicitud. Llamar de nuevo mientras sea `Pending`.
pub fn pair_wait(addr: &str, request_id: &str, version: &str) -> Result<PairStatus> {
    let a = ureq::AgentBuilder::new().timeout_connect(TIMEOUT).timeout(Duration::from_secs(40)).build();
    let path = format!("/api/v1/pair/wait?id={}", urlenc(request_id));
    let r = with_headers(a.get(&url(addr, &path)), version).call().map_err(|e| http_err(addr, e))?;
    let v: serde_json::Value = r.into_json().context("respuesta de la espera")?;
    Ok(match v["status"].as_str().unwrap_or("") {
        "approved" => PairStatus::Approved(serde_json::from_value(v).context("respuesta de la aprobación")?),
        "rejected" => PairStatus::Rejected,
        "pending" => PairStatus::Pending,
        _ => PairStatus::Expired,
    })
}

/// Retira la solicitud pendiente (`POST /pair/cancel`).
pub fn pair_cancel(addr: &str, request_id: &str, version: &str) -> Result<()> {
    let path = format!("/api/v1/pair/cancel?id={}", urlenc(request_id));
    with_headers(agent().post(&url(addr, &path)), version).send_string("").map_err(|e| http_err(addr, e))?;
    Ok(())
}

/// Se empareja con un billete de un solo uso (`POST /pair/ticket`): da el token directamente.
pub fn pair_with_ticket(addr: &str, ticket: &str, name: &str, kind: &str, version: &str) -> Result<(Hello, Paired)> {
    let h = hello_pair2(addr)?;
    let body = serde_json::json!({ "ticket": ticket, "name": name, "kind": kind, "appVersion": version, "api": API_REV });
    let r = with_headers(agent().post(&url(addr, "/api/v1/pair/ticket")), version).send_json(body).map_err(|e| http_err(addr, e))?;
    Ok((h, r.into_json().context("respuesta del emparejamiento")?))
}

/// Empareja el streaming (`POST /stream/pair`). Con `pin` el PC lo mete en Apollo (`{"ok":true}`); sin `pin` pide un
/// OTP a Apollo y devuelve `{"pin","passphrase","port"}`.
pub fn stream_pair(addr: &str, token: &str, version: &str, pin: Option<&str>) -> Result<serde_json::Value> {
    let a = ureq::AgentBuilder::new().timeout_connect(TIMEOUT).timeout(Duration::from_secs(75)).build();
    let body = match pin {
        Some(p) => serde_json::json!({ "pin": p }),
        None => serde_json::json!({}),
    };
    let r = with_headers(a.post(&url(addr, "/api/v1/stream/pair")), version)
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(body)
        .map_err(|e| http_err(addr, e))?;
    Ok(r.into_json().context("respuesta del emparejamiento del streaming")?)
}

/// Codifica un valor para la query (los `requestId` son hexadecimales, pero no se da nada por supuesto).
fn urlenc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// `POST /call` con el token del dispositivo.
pub fn call(addr: &str, token: &str, version: &str, cmd: &str, args: serde_json::Value) -> Result<serde_json::Value> {
    let r = with_headers(agent().post(&url(addr, "/api/v1/call")), version)
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(serde_json::json!({ "cmd": cmd, "args": args }))
        .map_err(|e| http_err(addr, e))?;
    Ok(r.into_json().context("respuesta del PC principal")?)
}

/// `POST /api/v1/overlay` con el token del dispositivo: abre o cierra el overlay del PC principal.
pub fn overlay(addr: &str, token: &str, version: &str) -> Result<()> {
    with_headers(agent().post(&url(addr, "/api/v1/overlay")), version)
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(serde_json::json!({}))
        .map_err(|e| http_err(addr, e))?;
    Ok(())
}

/// `POST /api/v1/capture` con el token del dispositivo: hace una captura del juego en el PC principal.
pub fn capture(addr: &str, token: &str, version: &str) -> Result<()> {
    with_headers(agent().post(&url(addr, "/api/v1/capture")), version)
        .set("Authorization", &format!("Bearer {token}"))
        .send_string("")
        .map_err(|e| http_err(addr, e))?;
    Ok(())
}

/// `GET /api/v1/session` con el token del dispositivo: estado actual de la sesión en el PC principal.
pub fn session(addr: &str, token: &str, version: &str) -> Result<serde_json::Value> {
    let r = with_headers(agent().get(&url(addr, "/api/v1/session")), version)
        .set("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| http_err(addr, e))?;
    Ok(r.into_json().context("estado de sesión del PC principal")?)
}

/// Como `call`, con mas tiempo (subidas grandes, p. ej. el audio de una frase).
pub fn call_long(addr: &str, token: &str, version: &str, cmd: &str, args: serde_json::Value) -> Result<serde_json::Value> {
    let r = with_headers(agent_long().post(&url(addr, "/api/v1/call")), version)
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(serde_json::json!({ "cmd": cmd, "args": args }))
        .map_err(|e| http_err(addr, e))?;
    Ok(r.into_json().context("respuesta del PC principal")?)
}

/// Deja de estar emparejado (el token deja de valer en el host).
pub fn unpair(addr: &str, token: &str, version: &str) -> Result<()> {
    with_headers(agent().post(&url(addr, "/api/v1/unpair")), version)
        .set("Authorization", &format!("Bearer {token}"))
        .send_string("")
        .map_err(|e| http_err(addr, e))?;
    Ok(())
}

/// Metadatos de la ultima copia de partidas en el host (`GET /api/v1/saves/latest?id=&meta=1`).
#[derive(Debug, Clone, Default)]
pub struct SaveLatestMeta {
    pub created_ms: i64,
    pub files: usize,
    pub fingerprint: String,
    pub content_fingerprint: String,
    /// Si el host era antiguo y devolvio el `.zip` en vez de metadatos JSON, ya quedo descargado en `dest`.
    pub downloaded: bool,
}

/// Consulta el resumen en lote de partidas archivadas en el host (`POST /api/v1/saves/summary`).
pub fn fetch_saves_summary(
    addr: &str,
    token: &str,
    version: &str,
    ids: &[String],
) -> Result<std::collections::BTreeMap<String, crate::remote::SaveSummaryItem>> {
    let body = serde_json::json!({ "ids": ids });
    let r = with_headers(agent_long().post(&url(addr, "/api/v1/saves/summary")), version)
        .set("Authorization", &format!("Bearer {token}"))
        .send_json(body)
        .map_err(|e| http_err(addr, e))?;
    Ok(r.into_json().context("resumen de partidas del PC principal")?)
}

/// Consulta la ultima copia del host con timeout corto (2.5 s) para comprobacion pre-lanzamiento.
pub fn fetch_save_latest_meta_fast(addr: &str, token: &str, version: &str, id: &str, dest_if_legacy: &std::path::Path) -> Result<Option<SaveLatestMeta>> {
    let agent_fast = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_millis(2500))
        .timeout_read(Duration::from_millis(2500))
        .build();
    let path = format!("/api/v1/saves/latest?id={}&meta=1", urlenc(id));
    let r = match with_headers(agent_fast.get(&url(addr, &path)), version)
        .set("Authorization", &format!("Bearer {token}"))
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) => return Ok(None),
        Err(e) => return Err(http_err(addr, e)),
    };
    let created_ms = r.header("X-Visor-Save-Created").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let files = r.header("X-Visor-Save-Files").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let fingerprint = r.header("X-Visor-Save-Fingerprint").unwrap_or("").to_string();
    let content_fingerprint = r.header("X-Visor-Save-Content-Fingerprint").unwrap_or("").to_string();
    let ctype = r.header("Content-Type").unwrap_or("").to_ascii_lowercase();
    if ctype.contains("application/json") {
        let v: serde_json::Value = r.into_json().context("metadatos de partidas del PC principal")?;
        return Ok(Some(SaveLatestMeta {
            created_ms: v["createdMs"].as_i64().unwrap_or(created_ms),
            files: v["files"].as_u64().unwrap_or(files as u64) as usize,
            fingerprint: v["fingerprint"].as_str().unwrap_or(&fingerprint).to_string(),
            content_fingerprint: v["contentFingerprint"].as_str().unwrap_or(&content_fingerprint).to_string(),
            downloaded: false,
        }));
    }
    save_zip_response(r, dest_if_legacy)?;
    Ok(Some(SaveLatestMeta { created_ms, files, fingerprint, content_fingerprint, downloaded: true }))
}

/// Consulta la ultima copia del host de forma ligera (sin bajar el `.zip` si el host soporta `?meta=1`).
/// Devuelve `Ok(None)` si el host no tiene ninguna partida de ese juego (404).
pub fn fetch_save_latest_meta(addr: &str, token: &str, version: &str, id: &str, dest_if_legacy: &std::path::Path) -> Result<Option<SaveLatestMeta>> {
    let path = format!("/api/v1/saves/latest?id={}&meta=1", urlenc(id));
    let r = match with_headers(agent_long().get(&url(addr, &path)), version)
        .set("Authorization", &format!("Bearer {token}"))
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) => return Ok(None),
        Err(e) => return Err(http_err(addr, e)),
    };
    let created_ms = r.header("X-Visor-Save-Created").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let files = r.header("X-Visor-Save-Files").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let fingerprint = r.header("X-Visor-Save-Fingerprint").unwrap_or("").to_string();
    let content_fingerprint = r.header("X-Visor-Save-Content-Fingerprint").unwrap_or("").to_string();
    let ctype = r.header("Content-Type").unwrap_or("").to_ascii_lowercase();
    if ctype.contains("application/json") {
        let v: serde_json::Value = r.into_json().context("metadatos de partidas del PC principal")?;
        return Ok(Some(SaveLatestMeta {
            created_ms: v["createdMs"].as_i64().unwrap_or(created_ms),
            files: v["files"].as_u64().unwrap_or(files as u64) as usize,
            fingerprint: v["fingerprint"].as_str().unwrap_or(&fingerprint).to_string(),
            content_fingerprint: v["contentFingerprint"].as_str().unwrap_or(&content_fingerprint).to_string(),
            downloaded: false,
        }));
    }
    // Host antiguo: devolvio directamente el .zip, asi que lo guardamos para aprovechar la transferencia.
    save_zip_response(r, dest_if_legacy)?;
    Ok(Some(SaveLatestMeta { created_ms, files, fingerprint, content_fingerprint, downloaded: true }))
}

fn save_zip_response(r: ureq::Response, dest: &std::path::Path) -> Result<()> {
    if let Some(p) = dest.parent() {
        std::fs::create_dir_all(p).context("creando carpeta temporal de partidas")?;
    }
    let part = dest.with_extension("visor-part");
    {
        let mut rd = r.into_reader();
        let mut out = std::fs::File::create(&part).context("creando archivo temporal de partida")?;
        std::io::copy(&mut rd, &mut out).context("descargando copia de partida")?;
    }
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(&part, dest).context("guardando copia descargada")?;
    Ok(())
}

/// Descarga la ultima copia `.zip` de partidas de un juego en el host (`GET /api/v1/saves/latest?id=`).
/// Devuelve `(created_ms, files)` desde las cabeceras de respuesta.
pub fn download_save_latest(addr: &str, token: &str, version: &str, id: &str, dest: &std::path::Path) -> Result<(i64, usize)> {
    let (created_ms, files, _) = download_save_latest_fp(addr, token, version, id, dest)?;
    Ok((created_ms, files))
}

/// Como `download_save_latest`, incluyendo las huellas `X-Visor-Save-Fingerprint` y `X-Visor-Save-Content-Fingerprint`.
pub fn download_save_latest_fps(addr: &str, token: &str, version: &str, id: &str, dest: &std::path::Path) -> Result<(i64, usize, String, String)> {
    let path = format!("/api/v1/saves/latest?id={}", urlenc(id));
    let r = with_headers(agent_long().get(&url(addr, &path)), version)
        .set("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| http_err(addr, e))?;
    let created_ms = r.header("X-Visor-Save-Created").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
    let files = r.header("X-Visor-Save-Files").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let fp = r.header("X-Visor-Save-Fingerprint").unwrap_or("").to_string();
    let cfp = r.header("X-Visor-Save-Content-Fingerprint").unwrap_or("").to_string();
    save_zip_response(r, dest)?;
    Ok((created_ms, files, fp, cfp))
}

/// Como `download_save_latest`, incluyendo la huella `X-Visor-Save-Fingerprint` cuando el host la envia.
pub fn download_save_latest_fp(addr: &str, token: &str, version: &str, id: &str, dest: &std::path::Path) -> Result<(i64, usize, String)> {
    let (created_ms, files, fp, _) = download_save_latest_fps(addr, token, version, id, dest)?;
    Ok((created_ms, files, fp))
}

/// Sube una copia `.zip` de partidas al host (`POST /api/v1/saves/upload`) leyendo en streaming desde disco.
pub fn upload_save_file(addr: &str, token: &str, version: &str, id: &str, file: &std::path::Path, restore: bool, force: bool) -> Result<serde_json::Value> {
    let f = std::fs::File::open(file).context("abriendo la copia local para subir")?;
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let path = format!(
        "/api/v1/saves/upload?id={}&restore={}&force={}",
        urlenc(id),
        if restore { "1" } else { "0" },
        if force { "1" } else { "0" },
    );
    let mut req = with_headers(agent_long().post(&url(addr, &path)), version)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/zip");
    if len > 0 {
        req = req.set("Content-Length", &len.to_string());
    }
    let r = req.send(f).map_err(|e| http_err(addr, e))?;
    Ok(r.into_json().context("respuesta al subir partidas")?)
}

/// Descarga el indice resumido de Ludusavi del host (`GET /api/v1/saves/manifest`) a la cache local del cliente.
/// Devuelve `true` si se actualizo, `false` si ya estaba al dia (304) o si el host no lo tiene (404).
pub fn fetch_saves_manifest(addr: &str, token: &str, version: &str, cache_dir: &std::path::Path) -> Result<bool> {
    use crate::saves::manifest as mf;
    use std::io::Read;
    let old = mf::load_meta(cache_dir).filter(|_| cache_dir.join(mf::INDEX_FILE).is_file());
    let mut req = with_headers(agent_long().get(&url(addr, "/api/v1/saves/manifest")), version)
        .set("Authorization", &format!("Bearer {token}"));
    if let Some(e) = old.as_ref().and_then(|m| m.etag.as_deref()) {
        req = req.set("If-None-Match", e);
    }
    let r = match req.call() {
        Ok(r) => r,
        Err(ureq::Error::Status(404, _)) => return Ok(false),
        Err(e) => return Err(http_err(addr, e)),
    };
    if r.status() == 304 {
        if let Some(mut m) = old {
            m.fetched_ms = chrono::Local::now().timestamp_millis();
            let _ = mf::save_meta(cache_dir, &m);
        }
        return Ok(false);
    }
    let etag = r.header("ETag").map(str::to_string);
    let games = r.header("X-Visor-Manifest-Games").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let mut bytes = Vec::new();
    r.into_reader().take(64 * 1024 * 1024).read_to_end(&mut bytes).context("leyendo indice de Ludusavi del host")?;
    let parsed: Vec<mf::MEntry> = serde_json::from_slice(&bytes).context("indice de Ludusavi del host no valido")?;
    let count = if games > 0 { games } else { parsed.len() };
    let now_ms = chrono::Local::now().timestamp_millis();
    std::fs::create_dir_all(cache_dir).context("creando carpeta de cache")?;
    let tmp = cache_dir.join(format!("{}.part", mf::INDEX_FILE));
    std::fs::write(&tmp, &bytes).context("escribiendo indice de Ludusavi")?;
    std::fs::rename(&tmp, cache_dir.join(mf::INDEX_FILE)).context("guardando indice de Ludusavi")?;
    mf::save_meta(cache_dir, &mf::IndexMeta { etag, fetched_ms: now_ms, games: count }).context("guardando metadatos de Ludusavi")?;
    Ok(true)
}

/// Sube una captura hecha en local en un PC cliente al host (`POST /api/v1/shots/upload`).
pub fn upload_shot(addr: &str, token: &str, version: &str, id: &str, name: &str, sha256: &str, bytes: &[u8]) -> Result<serde_json::Value> {
    let path = format!("/api/v1/shots/upload?id={}&name={}&sha256={}", urlenc(id), urlenc(name), urlenc(sha256));
    let r = with_headers(agent_long().post(&url(addr, &path)), version)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/octet-stream")
        .send_bytes(bytes)
        .map_err(|e| http_err(addr, e))?;
    Ok(r.into_json().context("respuesta al subir captura")?)
}

/// Descarga una miniatura JPEG del host (`GET /api/v1/thumb?p=`) para el espejo local offline.
pub fn fetch_thumb(addr: &str, token: &str, version: &str, remote_path: &str) -> Result<Vec<u8>> {
    use std::io::Read;
    let path = format!("/api/v1/thumb?p={}", urlenc(remote_path));
    let r = with_headers(agent().get(&url(addr, &path)), version)
        .set("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| http_err(addr, e))?;
    let mut buf = Vec::with_capacity(64 * 1024);
    r.into_reader().take(8 * 1024 * 1024).read_to_end(&mut buf).context("leyendo miniatura remota")?;
    Ok(buf)
}

/// Paquete magico de Wake-on-LAN: 6 x `FF` y la MAC 16 veces.
pub fn magic_packet(mac: &str) -> Result<Vec<u8>> {
    let bytes: Vec<u8> = mac
        .split(|c| c == ':' || c == '-')
        .map(|h| u8::from_str_radix(h.trim(), 16))
        .collect::<std::result::Result<_, _>>()
        .map_err(|_| anyhow!("MAC no válida: {mac}"))?;
    if bytes.len() != 6 {
        bail!("MAC no válida: {mac}");
    }
    let mut p = vec![0xFF; 6];
    for _ in 0..16 {
        p.extend_from_slice(&bytes);
    }
    Ok(p)
}

/// Despierta el equipo con esa MAC (difusion a `255.255.255.255` y a cada subred privada en los puertos 9 y 7;
/// con Tailscale o adaptadores virtuales en Windows la difusion general suele salir por la interfaz equivocada).
pub fn wake(mac: &str) -> Result<()> {
    let p = magic_packet(mac)?;
    let sock = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).context("abriendo el puerto UDP")?;
    sock.set_broadcast(true).context("activando la difusion")?;
    let targets = broadcast_targets(&local_ipv4s());
    let mut sent = 0usize;
    for pass in 0..2 {
        if pass > 0 {
            std::thread::sleep(Duration::from_millis(50));
        }
        for t in &targets {
            for port in [9u16, 7u16] {
                if sock.send_to(&p, SocketAddr::new(t.ip(), port)).is_ok() {
                    sent += 1;
                }
            }
        }
    }
    if sent == 0 {
        bail!("No se pudo enviar el paquete de encendido por ninguna red local");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::{Caller, Discovery, Provider, RemoteServer, Snapshot};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    #[test]
    fn broadcast_targets_incluye_cada_subred_privada() {
        let ips = vec!["192.168.0.80".to_string(), "100.124.5.117".to_string(), "192.168.0.80".to_string(), "10.1.2.3".to_string()];
        let t = broadcast_targets(&ips);
        let want: Vec<SocketAddr> = vec![
            SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT)),
            SocketAddr::from((Ipv4Addr::new(192, 168, 0, 255), DISCOVERY_PORT)),
            SocketAddr::from((Ipv4Addr::new(10, 1, 2, 255), DISCOVERY_PORT)),
        ];
        assert_eq!(t, want);
    }

    #[test]
    fn broadcast_targets_sin_ips_solo_la_general() {
        assert_eq!(broadcast_targets(&[]), vec![SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT))]);
    }

    #[test]
    fn broadcast_targets_seguro() {
        // Cadenas que no son IPv4 se ignoran sin fallar.
        assert_eq!(broadcast_targets(&["no-es-ip".to_string()]).len(), 1);
    }

    #[test]
    fn addresses() {
        assert_eq!(normalize_addr(" 192.168.1.10 "), "192.168.1.10:47811");
        assert_eq!(normalize_addr("http://pc-salon:5000/api"), "pc-salon:5000");
        assert_eq!(normalize_addr("[::1]"), "[::1]:47811");
        assert_eq!(normalize_addr(""), "");
        assert_eq!(addr_host("192.168.1.10:47811"), "192.168.1.10");
        assert_eq!(addr_host("[::1]:5"), "::1");
    }

    #[test]
    fn magic() {
        let p = magic_packet("aa:bb:cc:dd:ee:0f").unwrap();
        assert_eq!(p.len(), 102);
        assert_eq!(&p[..6], &[0xFF; 6]);
        assert_eq!(&p[96..], &[0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0x0f]);
        assert!(magic_packet("aa:bb").is_err());
        assert!(magic_packet("zz-bb-cc-dd-ee-ff").is_err());
    }

    #[test]
    fn finds_the_responder() {
        let d = Discovery::start("127.0.0.1:0".parse().unwrap(), "host-1".into(), "SALON".into(), 47900).unwrap();
        let found = discover_to(&[d.local_addr()], Duration::from_millis(600)).unwrap();
        assert_eq!(found, vec![Found { id: "host-1".into(), name: "SALON".into(), addr: "127.0.0.1:47900".into() }]);
    }

    struct Host {
        dir: PathBuf,
        devs: Arc<Mutex<Vec<(String, Caller)>>>,
    }
    impl Provider for Host {
        fn name(&self) -> String {
            "SALON".into()
        }
        fn id(&self) -> String {
            "host-1".into()
        }
        fn snapshot(&self) -> Result<Snapshot> {
            bail!("no hace falta")
        }
        fn thumbs_dir(&self) -> PathBuf {
            self.dir.clone()
        }
        fn previews_dir(&self) -> PathBuf {
            self.dir.clone()
        }
        fn device_by_token(&self, token: &str) -> Option<Caller> {
            self.devs.lock().unwrap().iter().find(|(t, _)| t == token).map(|(_, c)| c.clone())
        }
        fn pair(&self, name: &str, kind: &str, _v: &str, _api: u32) -> Result<(String, String)> {
            let mut d = self.devs.lock().unwrap();
            let n = d.len() + 1;
            d.push((format!("tok{n}"), Caller { device_id: format!("dev{n}"), name: name.into(), kind: kind.into() }));
            Ok((format!("dev{n}"), format!("tok{n}")))
        }
        fn stream_pair(&self, _c: &Caller, pin: Option<&str>) -> Result<serde_json::Value> {
            Ok(match pin {
                Some(p) => serde_json::json!({ "ok": true, "pin": p }),
                None => serde_json::json!({ "pin": "4321", "passphrase": "abc", "port": 47989 }),
            })
        }
        fn unpair(&self, _c: &Caller) -> Result<()> {
            self.devs.lock().unwrap().clear();
            Ok(())
        }
        fn call(&self, caller: &Caller, cmd: &str, _a: serde_json::Value) -> std::result::Result<serde_json::Value, String> {
            match cmd {
                "pc_mac" => Ok(serde_json::json!("aa:bb:cc:dd:ee:ff")),
                "whoami" => Ok(serde_json::json!(caller.name)),
                _ => Err("no".into()),
            }
        }
    }

    fn host() -> (tempfile::TempDir, RemoteServer, String) {
        let d = tempfile::tempdir().unwrap();
        let srv = RemoteServer::start("127.0.0.1:0".parse().unwrap(), Host { dir: d.path().into(), devs: Default::default() }).unwrap();
        let a = srv.local_addr().to_string();
        (d, srv, a)
    }

    /// Espera (poco) a que haya una solicitud pendiente en el servidor.
    fn first_pending(srv: &RemoteServer) -> crate::remote::PairRequest {
        for _ in 0..100 {
            if let Some(r) = srv.pending_requests().into_iter().next() {
                return r;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("no llego la solicitud");
    }

    #[test]
    fn request_approve_call_unpair_against_the_server() {
        let (_d, srv, a) = host();
        let (h, rq) = pair_request(&a, "Portátil", "pc", "1.0").unwrap();
        assert_eq!((h.name.as_str(), h.id.as_str()), ("SALON", "host-1"));
        assert!(!h.addrs.is_empty(), "hello debe llevar addrs");
        assert_eq!(rq.digits.len(), 4);
        let waiter = {
            let (a, id) = (a.clone(), rq.request_id.clone());
            std::thread::spawn(move || pair_wait(&a, &id, "1.0").unwrap())
        };
        let pend = first_pending(&srv);
        assert_eq!((pend.name.as_str(), pend.kind.as_str(), pend.digits.as_str()), ("Portátil", "pc", rq.digits.as_str()));
        srv.approve(&pend.id_public).unwrap();
        let PairStatus::Approved(p) = waiter.join().unwrap() else { panic!("debia estar aprobada") };
        assert_eq!((p.device_id.as_str(), p.token.as_str(), p.host_id.as_str(), p.host_name.as_str()), ("dev1", "tok1", "host-1", "SALON"));
        assert!(!p.addrs.is_empty());
        // se recoge una sola vez
        assert_eq!(pair_wait(&a, &rq.request_id, "1.0").unwrap(), PairStatus::Expired);
        assert_eq!(call(&a, &p.token, "1.0", "whoami", serde_json::json!({})).unwrap(), "Portátil");
        assert_eq!(call(&a, &p.token, "1.0", "pc_mac", serde_json::Value::Null).unwrap(), "aa:bb:cc:dd:ee:ff");
        // streaming: con PIN y sin PIN
        assert_eq!(stream_pair(&a, &p.token, "1.0", Some("1234")).unwrap()["ok"], true);
        let otp = stream_pair(&a, &p.token, "1.0", None).unwrap();
        assert_eq!((otp["pin"].as_str(), otp["passphrase"].as_str(), otp["port"].as_u64()), (Some("4321"), Some("abc"), Some(47989)));
        unpair(&a, &p.token, "1.0").unwrap();
        assert!(call(&a, &p.token, "1.0", "whoami", serde_json::json!({})).is_err());
        let e = hello("127.0.0.1:1").unwrap_err();
        assert!(format!("{e}").contains("No se pudo conectar"), "{e}");
    }

    #[test]
    fn request_rejected_and_cancelled() {
        let (_d, srv, a) = host();
        let (_, rq) = pair_request(&a, "Tablet", "tablet", "1.0").unwrap();
        let pend = first_pending(&srv);
        assert_eq!(pend.kind, "tablet");
        srv.reject(&pend.id_public).unwrap();
        assert_eq!(pair_wait(&a, &rq.request_id, "1.0").unwrap(), PairStatus::Rejected);
        // pendiente: con la espera corta del servidor no se queda colgado y cancelar la borra
        let (_, rq2) = pair_request(&a, "Tablet 2", "tablet", "1.0").unwrap();
        pair_cancel(&a, &rq2.request_id, "1.0").unwrap();
        assert!(srv.pending_requests().is_empty());
        assert_eq!(pair_wait(&a, &rq2.request_id, "1.0").unwrap(), PairStatus::Expired);
    }

    #[test]
    fn ticket_pairs_once_and_wrong_ticket_fails() {
        let (_d, srv, a) = host();
        let t = srv.new_ticket();
        let e = pair_with_ticket(&a, "ZZZZ-ZZZZ", "Portátil", "pc", "1.0").unwrap_err();
        assert!(format!("{e}").contains("billete"), "{e}");
        let (h, p) = pair_with_ticket(&a, &t.code.to_lowercase(), "Portátil", "pc", "1.0").unwrap();
        assert_eq!((h.id.as_str(), p.token.as_str(), p.host_name.as_str()), ("host-1", "tok1", "SALON"));
        assert!(!p.addrs.is_empty());
        assert_eq!(call(&a, &p.token, "1.0", "whoami", serde_json::json!({})).unwrap(), "Portátil");
        assert!(pair_with_ticket(&a, &t.code, "Otro", "pc", "1.0").is_err(), "el billete vale una vez");
    }

    #[test]
    fn parallel_probe_picks_live_addr_and_classifies_tailscale() {
        assert!(crate::remote::is_tailscale_addr("100.124.5.117:47811"));
        assert!(crate::remote::is_tailscale_addr("pc-salon.tail1234.ts.net:47811"));
        assert!(!crate::remote::is_tailscale_addr("192.168.0.80:47811"));
        let (_d, _srv, live) = host();
        let addrs = vec!["127.0.0.1:1".to_string(), live.clone()];
        let t0 = Instant::now();
        let (picked, h) = probe_addrs(&addrs, "host-1").expect("debe encontrar la direccion viva");
        assert_eq!(picked, live);
        assert_eq!(h.id, "host-1");
        assert!(t0.elapsed() < Duration::from_secs(2), "sondeo paralelo demasiado lento: {:?}", t0.elapsed());
        assert!(probe_addrs(&addrs, "otro-host").is_none());
    }
}
