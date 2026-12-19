//! Modo cliente PC: este equipo se empareja con un «PC principal» (el host, con la biblioteca) y la interfaz habla
//! con él por su API. Lo guardado vive en `<config_dir>/client.json`, fuera de `Config`: `save_config` va al host y
//! no debe pisarlo ni llevarlo allí. Estos comandos son solo locales (nunca en `remote_call::dispatch`).
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use visor_core::config::write_atomic;
use visor_core::remote_client as rc;

const FILE: &str = "client.json";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClientCfg {
    pub host_id: String,
    pub host_name: String,
    /// `ip:puerto` del host en orden de preferencia (la de casa primero; despues la de Tailscale u otra red).
    /// Se usa la primera que conteste (ver `probe`).
    pub host_addrs: Vec<String>,
    /// MAC del host para encenderlo (Wake-on-LAN).
    pub host_mac: String,
    pub device_id: String,
    pub device_name: String,
    pub token: String,
    /// Ruta de Moonlight elegida a mano (vacia = buscarlo donde se instala).
    pub moonlight_path: String,
    /// Carpeta por defecto donde se copian los juegos descargados del PC principal.
    pub copy_dir: String,
    /// Carpeta de configuracion (no se guarda): para renovar las direcciones desde `probe`.
    #[serde(skip)]
    dir: PathBuf,
}

impl ClientCfg {
    /// Lo guardado en `client.json` aunque el token ya no valga (para conservar la ruta de Moonlight y las direcciones).
    fn raw(config_dir: &Path) -> Option<ClientCfg> {
        let s = std::fs::read_to_string(config_dir.join(FILE)).ok()?;
        let mut c: ClientCfg = serde_json::from_str(&s).ok()?;
        c.dir = config_dir.to_path_buf();
        Some(c)
    }

    /// La configuracion de cliente, si este equipo esta emparejado con un host.
    pub fn load(config_dir: &Path) -> Option<ClientCfg> {
        Self::raw(config_dir).filter(|c| !c.token.is_empty() && !c.host_addrs.is_empty())
    }

    fn save(&self, config_dir: &Path) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(&config_dir.join(FILE), &json).map_err(|e| format!("{e:#}"))
    }

    /// La direccion que contesto la ultima vez (sin red: lo que diga la cache), o la primera.
    fn addr(&self) -> &str {
        let active = ACTIVE.lock().unwrap().as_ref().filter(|a| a.host_id == self.host_id).map(|a| a.addr.clone());
        active
            .and_then(|a| self.host_addrs.iter().find(|x| **x == a))
            .or(self.host_addrs.first())
            .map(String::as_str)
            .unwrap_or("")
    }
}

/// Direccion del host que contesto (fase 5: varias direcciones, casa y Tailscale).
struct Active {
    host_id: String,
    addr: String,
    at: std::time::Instant,
}
static ACTIVE: std::sync::Mutex<Option<Active>> = std::sync::Mutex::new(None);
/// Cuanto vale la direccion elegida antes de volver a probarlas.
const ACTIVE_TTL: Duration = Duration::from_secs(90);

/// Normaliza, quita repetidas y se queda con 6 como mucho; `used` (la que ha contestado) se anade al final si falta.
fn merge_addrs(list: &[String], used: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in list.iter().map(String::as_str).chain(std::iter::once(used)) {
        let a = rc::normalize_addr(a);
        if !a.is_empty() && !out.contains(&a) {
            out.push(a);
        }
    }
    out.truncate(6);
    out
}

/// Prueba las direcciones del host en paralelo (Happy Eyeballs) con `hello` y se queda con la mejor que sea ese host
/// (LAN tiene prioridad si responde en <= 150 ms). Renueva las direcciones guardadas con las que anuncia el PC.
fn probe(cfg: &ClientCfg, force: bool) -> Option<String> {
    if !force {
        let g = ACTIVE.lock().unwrap();
        if let Some(a) = g.as_ref().filter(|a| a.host_id == cfg.host_id && a.at.elapsed() < ACTIVE_TTL) {
            if cfg.host_addrs.contains(&a.addr) {
                return Some(a.addr.clone());
            }
        }
    }
    let (a, h) = rc::probe_addrs(&cfg.host_addrs, &cfg.host_id)?;
    let fresh = merge_addrs(&h.addrs, &a);
    if fresh != cfg.host_addrs && !cfg.dir.as_os_str().is_empty() {
        if let Some(mut saved) = ClientCfg::raw(&cfg.dir).filter(|c| c.host_id == cfg.host_id) {
            saved.host_addrs = fresh;
            let _ = saved.save(&cfg.dir);
        }
    }
    *ACTIVE.lock().unwrap() = Some(Active { host_id: cfg.host_id.clone(), addr: a.clone(), at: std::time::Instant::now() });
    Some(a)
}

static HANDLE: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

/// Este equipo ya no esta emparejado (el PC principal rechazo el token): se borra el token guardado y se avisa a la
/// interfaz con `client-unpaired { hostName, hostId }`.
fn mark_unpaired(dir: &Path) {
    let Some(mut c) = ClientCfg::raw(dir) else { return };
    if c.token.is_empty() {
        return;
    }
    c.token.clear();
    let _ = c.save(dir);
    *ACTIVE.lock().unwrap() = None;
    if let Some(app) = HANDLE.get() {
        let _ = app.emit("client-unpaired", serde_json::json!({ "hostName": c.host_name, "hostId": c.host_id }));
    }
}

/// Pasa un error del PC principal al frontend: un 401 borra el token y avisa; un 426 empieza por "Actualiza el visor".
fn host_err(dir: &Path, e: String) -> String {
    if e.contains("no está emparejado") {
        mark_unpaired(dir);
    } else if e.contains("versión más nueva") {
        return format!("Actualiza el visor: {e}");
    }
    e
}

/// Moonlight elegido a mano o, si no, donde lo deja su instalador.
fn moonlight(cfg: &ClientCfg) -> Option<PathBuf> {
    let manual = PathBuf::from(cfg.moonlight_path.trim());
    if !cfg.moonlight_path.trim().is_empty() {
        return manual.is_file().then_some(manual);
    }
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(|v| std::env::var_os(v))
        .flat_map(|d| {
            let d = PathBuf::from(d);
            [d.join("Moonlight Game Streaming").join("Moonlight.exe"), d.join("Programs").join("Moonlight Game Streaming").join("Moonlight.exe")]
        })
        .find(|p| p.is_file())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientInfo {
    /// `host` (sin emparejar: este equipo tiene su biblioteca) o `client`.
    mode: &'static str,
    host_id: String,
    host_name: String,
    host_addr: String,
    /// Todas las direcciones guardadas (la de casa y las de fuera).
    host_addrs: Vec<String>,
    host_mac: String,
    device_id: String,
    device_name: String,
    moonlight_path: String,
    /// Moonlight que se usara (vacio = no se encuentra).
    moonlight_found: String,
    /// Carpeta recordada donde copiar juegos del host.
    copy_dir: String,
    /// Nombre propuesto para este equipo al emparejarlo.
    suggested_name: String,
}

fn info_of(cfg: Option<&ClientCfg>, st: &AppState) -> ClientInfo {
    let def = ClientCfg::default();
    let c = cfg.unwrap_or(&def);
    ClientInfo {
        mode: if cfg.is_some() { "client" } else { "host" },
        host_id: c.host_id.clone(),
        host_name: c.host_name.clone(),
        host_addr: c.addr().to_string(),
        host_addrs: c.host_addrs.clone(),
        host_mac: c.host_mac.clone(),
        device_id: c.device_id.clone(),
        device_name: c.device_name.clone(),
        moonlight_path: c.moonlight_path.clone(),
        moonlight_found: moonlight(c).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
        copy_dir: c.copy_dir.clone(),
        suggested_name: crate::remote::display_name(st),
    }
}

fn version(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

fn current(st: &AppState) -> Result<ClientCfg, String> {
    ClientCfg::load(&st.config_dir).ok_or_else(|| "Este equipo no está conectado a un PC principal".into())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// Modo de este equipo y con qué host está emparejado (sin el token).
#[tauri::command]
pub fn client_info(state: State<'_, AppState>) -> ClientInfo {
    info_of(ClientCfg::load(&state.config_dir).as_ref(), &state)
}

#[derive(Serialize)]
pub struct ClientEndpoint {
    /// `http://ip:puerto`.
    base: String,
    token: String,
    #[serde(rename = "hostId")]
    host_id: String,
}

/// Dirección y token para que la interfaz hable con el host (`None` en modo host). Con varias direcciones, la que conteste.
#[tauri::command]
pub async fn client_endpoint(app: AppHandle, state: State<'_, AppState>, force: Option<bool>) -> Result<Option<ClientEndpoint>, String> {
    let _ = HANDLE.set(app);
    let Some(c) = ClientCfg::load(&state.config_dir) else { return Ok(None) };
    let force = force.unwrap_or(false);
    let (c, active) = blocking(move || {
        let found = probe(&c, force);
        Ok((c, found))
    })
    .await?;
    let chosen = active.as_deref().unwrap_or_else(|| c.addr());
    Ok(Some(ClientEndpoint { base: format!("http://{}", rc::normalize_addr(chosen)), token: c.token.clone(), host_id: c.host_id.clone() }))
}

/// Añade una dirección adicional (p. ej. IP o nombre MagicDNS de Tailscale) al PC principal ya emparejado,
/// comprobando que contesta y corresponde al mismo `host_id`.
#[tauri::command]
pub async fn client_add_addr(state: State<'_, AppState>, addr: String) -> Result<ClientInfo, String> {
    let mut cfg = current(&state)?;
    let addr = clean_addr(&addr)?;
    let expected = cfg.host_id.clone();
    let dir = state.config_dir.clone();
    let updated = blocking(move || {
        let h = rc::hello(&addr).map_err(|e| format!("{e:#}"))?;
        if !expected.is_empty() && h.id != expected {
            return Err(format!("En {addr} responde otro visor ({}), no {}", h.name, cfg.host_name));
        }
        let mut combined = cfg.host_addrs.clone();
        combined.extend(h.addrs);
        cfg.host_addrs = merge_addrs(&combined, &addr);
        cfg.save(&dir)?;
        *ACTIVE.lock().unwrap() = Some(Active { host_id: cfg.host_id.clone(), addr, at: std::time::Instant::now() });
        Ok(cfg)
    })
    .await?;
    Ok(info_of(Some(&updated), &state))
}

/// La interfaz recibió un 401 del PC principal directamente: borra el token y avisa con `client-unpaired`.
#[tauri::command]
pub fn client_mark_unpaired(app: AppHandle, state: State<'_, AppState>) {
    let _ = HANDLE.set(app);
    mark_unpaired(&state.config_dir);
}

/// Visores en la red local (1,5 s esperando respuestas), sin este mismo equipo.
#[tauri::command]
pub async fn client_discover(state: State<'_, AppState>) -> Result<Vec<rc::Found>, String> {
    let me = state.config.lock().unwrap().remote_id.clone();
    let found = blocking(|| rc::discover(Duration::from_millis(1500)).map_err(|e| format!("{e:#}"))).await?;
    Ok(found.into_iter().filter(|f| me.is_empty() || f.id != me).collect())
}

/// Guarda la conexion tras emparejar. Las direcciones son las del PC (de casa primero) mas la usada.
fn save_paired(config_dir: &Path, addr: &str, h: &rc::Hello, p: rc::Paired, name: String, ver: &str) -> Result<ClientCfg, String> {
    let addrs = merge_addrs(if p.addrs.is_empty() { &h.addrs } else { &p.addrs }, addr);
    let mac = rc::call(addr, &p.token, ver, "pc_mac", serde_json::Value::Null).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    let prev = ClientCfg::raw(config_dir);
    let moonlight_path = prev.as_ref().map(|c| c.moonlight_path.clone()).unwrap_or_default();
    let copy_dir = prev.map(|c| c.copy_dir).unwrap_or_default();
    let cfg = ClientCfg {
        host_id: p.host_id,
        host_name: p.host_name,
        host_addrs: addrs,
        host_mac: mac,
        device_id: p.device_id,
        device_name: name,
        token: p.token,
        moonlight_path,
        copy_dir,
        dir: config_dir.to_path_buf(),
    };
    cfg.save(config_dir)?;
    *ACTIVE.lock().unwrap() = None;
    Ok(cfg)
}

/// Error si `addr` es este mismo equipo (o los dos abren la misma biblioteca por red).
fn not_me(me: &str, h: &rc::Hello) -> Result<(), String> {
    if !me.is_empty() && h.id == me {
        return Err("Esa dirección es este mismo equipo (o los dos usan la misma biblioteca por red)".into());
    }
    Ok(())
}

fn clean_addr(addr: &str) -> Result<String, String> {
    let addr = rc::normalize_addr(addr);
    if addr.is_empty() {
        return Err("Escribe la dirección del PC principal".into());
    }
    Ok(addr)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairRequestOut {
    request_id: String,
    digits: String,
    expires_ms: u64,
    host_name: String,
}

/// Pide entrar en el PC de `addr`: este devuelve un número de 4 cifras que se muestra igual en los dos y se aprueba allí.
#[tauri::command]
pub async fn client_pair_request(app: AppHandle, state: State<'_, AppState>, addr: String) -> Result<PairRequestOut, String> {
    let _ = HANDLE.set(app.clone());
    let addr = clean_addr(&addr)?;
    let me = state.config.lock().unwrap().remote_id.clone();
    let name: String = crate::remote::display_name(&state).chars().take(60).collect();
    let ver = version(&app);
    blocking(move || {
        let (h, r) = rc::pair_request(&addr, &name, "pc", &ver).map_err(|e| format!("{e:#}"))?;
        not_me(&me, &h)?;
        Ok(PairRequestOut { request_id: r.request_id, digits: r.digits, expires_ms: r.expires_ms, host_name: h.name })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairWaitOut {
    /// `pending` (volver a llamar), `approved`, `rejected` o `expired`.
    status: &'static str,
    /// Con `approved`: la conexion ya guardada (la interfaz recarga después).
    info: Option<ClientInfo>,
}

/// Espera (hasta ~25 s) la respuesta del PC. Con `approved` guarda token, id, nombre y direcciones del PC.
#[tauri::command]
pub async fn client_pair_wait(app: AppHandle, state: State<'_, AppState>, addr: String, request_id: String) -> Result<PairWaitOut, String> {
    let _ = HANDLE.set(app.clone());
    let addr = clean_addr(&addr)?;
    let config_dir = state.config_dir.clone();
    let name: String = crate::remote::display_name(&state).chars().take(60).collect();
    let ver = version(&app);
    let st = blocking(move || {
        let status = rc::pair_wait(&addr, &request_id, &ver).map_err(|e| format!("{e:#}"))?;
        Ok(match status {
            rc::PairStatus::Pending => ("pending", None),
            rc::PairStatus::Rejected => ("rejected", None),
            rc::PairStatus::Expired => ("expired", None),
            rc::PairStatus::Approved(p) => {
                let h = rc::hello(&addr).unwrap_or_default();
                ("approved", Some(save_paired(&config_dir, &addr, &h, p, name, &ver)?))
            }
        })
    })
    .await?;
    Ok(PairWaitOut { status: st.0, info: st.1.as_ref().map(|c| info_of(Some(c), &state)) })
}

/// Retira la solicitud pendiente.
#[tauri::command]
pub async fn client_pair_cancel(app: AppHandle, addr: String, request_id: String) -> Result<(), String> {
    let addr = clean_addr(&addr)?;
    let ver = version(&app);
    blocking(move || rc::pair_cancel(&addr, &request_id, &ver).map_err(|e| format!("{e:#}"))).await
}

/// Se empareja con un billete de un solo uso (código o enlace del PC principal) y guarda la conexión.
#[tauri::command]
pub async fn client_pair_ticket(app: AppHandle, state: State<'_, AppState>, addr: String, ticket: String) -> Result<ClientInfo, String> {
    let _ = HANDLE.set(app.clone());
    let addr = clean_addr(&addr)?;
    let me = state.config.lock().unwrap().remote_id.clone();
    let name: String = crate::remote::display_name(&state).chars().take(60).collect();
    let config_dir = state.config_dir.clone();
    let ver = version(&app);
    let cfg = blocking(move || {
        let (h, p) = rc::pair_with_ticket(&addr, ticket.trim(), &name, "pc", &ver).map_err(|e| format!("{e:#}"))?;
        not_me(&me, &h)?;
        save_paired(&config_dir, &addr, &h, p, name, &ver)
    })
    .await?;
    Ok(info_of(Some(&cfg), &state))
}

/// Empareja Moonlight con el streaming del PC principal: genera un PIN, abre `Moonlight.exe pair <host> --pin <pin>`
/// (ventana visible; su código de salida es siempre 0) y a la vez se lo pasa al PC principal, cuya respuesta dice si
/// ha ido bien.
#[tauri::command]
pub async fn client_stream_pair(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let _ = HANDLE.set(app.clone());
    let cfg = current(&state)?;
    let exe = moonlight(&cfg).ok_or("No se encuentra Moonlight: instálalo o elige dónde está en Ajustes → Este equipo")?;
    let ver = version(&app);
    let dir = state.config_dir.clone();
    blocking(move || {
        let addr = probe(&cfg, false).unwrap_or_else(|| cfg.addr().to_string());
        let id = visor_core::remote::new_id();
        let n = u32::from_str_radix(&id[..8], 16).unwrap_or(1234);
        let pin = format!("{:04}", n % 10000);
        let mut child = std::process::Command::new(exe)
            .args(["pair", &rc::addr_host(&addr), "--pin", &pin])
            .spawn()
            .map_err(|e| format!("No se pudo abrir Moonlight: {e}"))?;
        match rc::stream_pair(&addr, &cfg.token, &ver, Some(&pin)) {
            Ok(v) if v["ok"].as_bool().unwrap_or(false) => Ok(()),
            Ok(v) => {
                let _ = child.kill();
                Err(v["error"].as_str().map(String::from).unwrap_or_else(|| "El PC principal no pudo emparejar el streaming".into()))
            }
            Err(e) => {
                let _ = child.kill();
                Err(host_err(&dir, format!("{e:#}")))
            }
        }
    })
    .await
}

/// Deja de ser cliente: avisa al host (si contesta) y borra `client.json`. La interfaz recarga después.
#[tauri::command]
pub async fn client_unpair(app: AppHandle, state: State<'_, AppState>) -> Result<ClientInfo, String> {
    let cfg = current(&state)?;
    let ver = version(&app);
    let addr = cfg.addr().to_string();
    let token = cfg.token.clone();
    // Si el host esta apagado se desempareja igual aqui; alli se puede quitar desde «Dispositivos».
    let _ = blocking(move || rc::unpair(&addr, &token, &ver).map_err(|e| format!("{e:#}"))).await;
    let f = state.config_dir.join(FILE);
    if f.exists() {
        std::fs::remove_file(&f).map_err(|e| e.to_string())?;
    }
    Ok(info_of(None, &state))
}

/// Abre Moonlight con la app de Apollo que devolvió `launch_stream` («Juego actual»)
/// y vigila la sesión para cerrar Moonlight y devolver el visor al frente cuando acabe o se corte.
#[tauri::command]
pub async fn client_open_stream(handle: AppHandle, state: State<'_, AppState>, app: String) -> Result<(), String> {
    let cfg = current(&state)?;
    let exe = moonlight(&cfg).ok_or("No se encuentra Moonlight: instálalo o elige dónde está en Ajustes → Conexiones")?;
    // Asegura la direccion activa (LAN vs Tailscale) antes de abrir Moonlight.
    let cfg_probe = cfg.clone();
    let active_addr = blocking(move || Ok(probe(&cfg_probe, false).unwrap_or_else(|| cfg_probe.addr().to_string()))).await?;
    let host = rc::addr_host(&active_addr);
    // Sin app «Juego actual» en Apollo, el escritorio (como la tablet).
    let app = if app.trim().is_empty() { "Desktop".to_string() } else { app };
    // A pantalla completa siempre: en ventana sale la barra de título y Moonlight no captura el ratón hasta un clic.
    let child = std::process::Command::new(exe).args(["stream", &host, &app, "--display-mode", "fullscreen"]).spawn().map_err(|e| format!("No se pudo abrir Moonlight: {e}"))?;
    start_stream_watch(handle, cfg, child);
    Ok(())
}

/// Cierra Moonlight si se abrió desde el visor y lo devuelve al primer plano.
#[tauri::command]
pub fn client_close_stream(app: AppHandle) {
    if !STREAM_ACTIVE.swap(false, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    STREAM_EPOCH.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    close_moonlight_processes();
    restore_visor_window(&app);
}

static STREAM_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static STREAM_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MOONLIGHT_CHILD: std::sync::Mutex<Option<std::process::Child>> = std::sync::Mutex::new(None);

fn restore_visor_window(app: &AppHandle) {
    crate::launcher::allow_foreground();
    crate::tray::show_main(app);
}

fn scan_moonlight_processes(kill: bool) -> bool {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut found = false;
    for p in sys.processes().values() {
        if p.name().to_string_lossy().eq_ignore_ascii_case("Moonlight.exe") {
            found = true;
            if kill {
                p.kill();
            }
        }
    }
    found
}

fn close_moonlight_processes() {
    if let Some(mut c) = MOONLIGHT_CHILD.lock().unwrap().take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    scan_moonlight_processes(true);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WatchAction {
    Continue,
    CloseAndReturn,
}

struct StreamWatchState {
    seen_active: bool,
    saw_pending: bool,
    idle_polls: u32,
    fails: u32,
}

/// Fallos seguidos de red antes de dar el host por caido (~18 s para tolerar microcortes de Wi-Fi/Tailscale).
const MAX_POLL_FAILS: u32 = 18;

impl StreamWatchState {
    fn new() -> Self {
        Self { seen_active: false, saw_pending: false, idle_polls: 0, fails: 0 }
    }

    fn step(&mut self, poll_ok: bool, state: &str) -> WatchAction {
        if !poll_ok {
            self.fails += 1;
            if self.fails >= MAX_POLL_FAILS {
                return WatchAction::CloseAndReturn;
            }
            return WatchAction::Continue;
        }
        self.fails = 0;
        if state == "starting" || state == "playing" {
            self.seen_active = true;
            self.idle_polls = 0;
            return WatchAction::Continue;
        }
        if state == "pending" {
            self.saw_pending = true;
            self.idle_polls = 0;
            return WatchAction::Continue;
        }
        self.idle_polls += 1;
        if self.seen_active || self.saw_pending || self.idle_polls >= 3 {
            return WatchAction::CloseAndReturn;
        }
        WatchAction::Continue
    }
}

fn start_stream_watch(app: AppHandle, cfg: ClientCfg, child: std::process::Child) {
    let epoch = STREAM_EPOCH.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    STREAM_ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    *MOONLIGHT_CHILD.lock().unwrap() = Some(child);
    let ver = version(&app);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        let mut watch = StreamWatchState::new();
        let started = std::time::Instant::now();
        loop {
            if STREAM_EPOCH.load(std::sync::atomic::Ordering::SeqCst) != epoch || !STREAM_ACTIVE.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let child_exited = {
                let mut g = MOONLIGHT_CHILD.lock().unwrap();
                match g.as_mut() {
                    Some(c) => match c.try_wait() {
                        Ok(Some(_)) | Err(_) => {
                            *g = None;
                            true
                        }
                        Ok(None) => false,
                    },
                    None => true,
                }
            };
            if child_exited && started.elapsed() >= Duration::from_secs(2) && !scan_moonlight_processes(false) {
                if STREAM_ACTIVE.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    restore_visor_window(&app);
                }
                break;
            }
            let res = match rc::session(cfg.addr(), &cfg.token, &ver) {
                Err(e) if cfg.host_addrs.len() > 1 && e.chain().any(|c| c.downcast_ref::<rc::Unreachable>().is_some()) => {
                    let before = cfg.addr().to_string();
                    match probe(&cfg, true) {
                        Some(a) if a != before => rc::session(&a, &cfg.token, &ver),
                        _ => Err(e),
                    }
                }
                r => r,
            };
            let act = match res {
                Ok(v) => watch.step(true, v["state"].as_str().unwrap_or("idle")),
                Err(_) => watch.step(false, ""),
            };
            if act == WatchAction::CloseAndReturn {
                if STREAM_ACTIVE.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    close_moonlight_processes();
                    restore_visor_window(&app);
                }
                break;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Enciende el PC principal (Wake-on-LAN, solo en la red local).
#[tauri::command]
pub fn client_wake(state: State<'_, AppState>) -> Result<(), String> {
    let cfg = current(&state)?;
    if cfg.host_mac.is_empty() {
        return Err("No se sabe la MAC del PC principal: empareja de nuevo con él encendido".into());
    }
    rc::wake(&cfg.host_mac).map_err(|e| format!("{e:#}"))
}

/// Ruta de Moonlight (vacía = buscarlo donde lo instala su instalador).
#[tauri::command]
pub fn client_set_moonlight(state: State<'_, AppState>, path: String) -> Result<ClientInfo, String> {
    let mut cfg = current(&state)?;
    cfg.moonlight_path = path.trim().to_string();
    cfg.save(&state.config_dir)?;
    Ok(info_of(Some(&cfg), &state))
}

/* ------------------------------------------------------------------ */
/* Juegos instalados en este equipo (fase 2)                            */
/* ------------------------------------------------------------------ */
//
// El juego se guarda en la base local con el id del titulo del host, asi que la biblioteca (que viene del host)
// y lo instalado aqui casan por `Title.id`. Las partidas que se juegan aqui se suben solas al host.

fn host_call(cfg: &ClientCfg, ver: &str, cmd: &str, args: serde_json::Value) -> Result<serde_json::Value, String> {
    probe(cfg, false);
    match rc::call(cfg.addr(), &cfg.token, ver, cmd, args.clone()) {
        // Sin respuesta: quiza ha cambiado de red (casa <-> Tailscale); se prueba otra direccion una vez.
        Err(e) if cfg.host_addrs.len() > 1 && e.chain().any(|c| c.downcast_ref::<rc::Unreachable>().is_some()) => {
            let before = cfg.addr().to_string();
            match probe(cfg, true) {
                Some(a) if a != before => rc::call(&a, &cfg.token, ver, cmd, args).map_err(|e| host_err(&cfg.dir, format!("{e:#}"))),
                _ => Err(host_err(&cfg.dir, format!("{e:#}"))),
            }
        }
        r => r.map_err(|e| host_err(&cfg.dir, format!("{e:#}"))),
    }
}

fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
}

fn parent_name(p: &str) -> String {
    Path::new(p).parent().and_then(|d| d.file_name()).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LocalAdd {
    /// Titulo del host elegido tras `match_title`; `None` = que el host lo cree en `platform`.
    pub game_id: Option<String>,
    /// Categoria del host (nunca se crean categorias).
    pub platform: String,
    pub name: String,
    /// "exe" | "emulator".
    pub kind: String,
    pub exe: String,
    pub args: String,
    pub rom: String,
    pub workdir: String,
    /// Tamaño de la instalacion (0 = no se sabe).
    pub size_bytes: i64,
}

/// Un juego instalado en este equipo (para casarlo con la biblioteca del host).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalGame {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub kind: String,
    pub exe: String,
    pub rom: String,
}

/// Añade un juego instalado aqui: el host lo apunta (o crea el titulo en esa categoria) y aqui se guarda con su id.
#[tauri::command]
pub async fn client_add_game(app: AppHandle, state: State<'_, AppState>, game: LocalAdd) -> Result<String, String> {
    let cfg = current(&state)?;
    if game.kind != "exe" && game.kind != "emulator" {
        return Err("Tipo de juego desconocido".into());
    }
    if !Path::new(&game.exe).is_file() {
        return Err("El ejecutable no existe".into());
    }
    if game.kind == "emulator" && !Path::new(&game.rom).is_file() {
        return Err("La ROM no existe".into());
    }
    let name = game.name.trim().to_string();
    if name.is_empty() {
        return Err("Falta el nombre".into());
    }
    let ver = version(&app);
    let main = if game.kind == "emulator" { game.rom.clone() } else { game.exe.clone() };
    let args = serde_json::json!({
        "gameId": game.game_id,
        "platform": game.platform,
        "name": name,
        "exeName": file_name(&main),
        "folderName": parent_name(&main),
        "sizeBytes": game.size_bytes.max(0),
    });
    let id = blocking(move || host_call(&cfg, &ver, "register_install", args)).await?;
    let id = id.as_str().filter(|s| !s.is_empty()).ok_or("El PC principal no devolvió el juego")?.to_string();
    let entry = visor_core::games::ManualGame {
        id: id.clone(),
        name,
        kind: game.kind,
        exe: game.exe,
        args: game.args,
        rom: game.rom,
        platform: game.platform,
        workdir: game.workdir.trim().to_string(),
        ..Default::default()
    };
    state
        .db
        .with(|c| {
            visor_core::db::data::manual_remove(c, &id)?;
            visor_core::db::data::manual_add(c, &entry)
        })
        .map_err(|e| e.to_string())?;
    Ok(id)
}

/// Juegos instalados en este equipo.
#[tauri::command]
pub fn client_local_games(state: State<'_, AppState>) -> Result<Vec<LocalGame>, String> {
    let list = state.db.with(visor_core::db::data::manual_load).map_err(|e| e.to_string())?;
    Ok(list
        .into_iter()
        .filter(|g| g.kind == "exe" || g.kind == "emulator")
        .map(|g| LocalGame { id: g.id, name: g.name, platform: g.platform, kind: g.kind, exe: g.exe, rom: g.rom })
        .collect())
}

/// Lanza aqui un juego instalado en este equipo.
#[tauri::command]
pub fn client_launch(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let manual = state.db.with(visor_core::db::data::manual_load).map_err(|e| e.to_string())?;
    let found = visor_core::games::all_games(&manual);
    let game = found.iter().find(|g| g.id == id).cloned().ok_or("Ese juego no está instalado en este equipo")?;
    *state.games.lock().unwrap() = found;
    crate::launcher::start(&app, game)
}

/// Quita un juego de este equipo (no toca sus archivos) y se lo dice al host si responde.
/// Antes sube cualquier partida o lectura local pendiente de ese juego; si quedan datos sin subir y `force` es `false`, avisa antes de quitarlo.
#[tauri::command]
pub async fn client_remove_game(app: AppHandle, state: State<'_, AppState>, id: String, force: Option<bool>) -> Result<(), String> {
    if ClientCfg::load(&state.config_dir).is_some() {
        let app_sync = app.clone();
        let _ = blocking(move || sync_once(&app_sync)).await;
    }
    if !force.unwrap_or(false) {
        let pending = state
            .db
            .with(|c| {
                let s = visor_core::installs::unsynced(c, 2000)?.into_iter().filter(|x| x.game_id == id).count();
                let r = visor_core::readsync::unsynced_reads(c, 2000)?.into_iter().filter(|x| x.game_id == id).count();
                let p = visor_core::readsync::unsynced_phrases(c, 2000)?.into_iter().filter(|x| x.game_id == id).count();
                anyhow::Ok(s + r + p)
            })
            .unwrap_or(0);
        if pending > 0 {
            return Err(format!("Quedan {pending} registros locales sin subir al PC principal. Conéctate para sincronizarlos antes de quitar el juego."));
        }
    }
    state.db.with(|c| visor_core::db::data::manual_remove(c, &id)).map_err(|e| e.to_string())?;
    if let Ok(cfg) = current(&state) {
        let ver = version(&app);
        let args = serde_json::json!({ "gameId": id });
        let _ = blocking(move || host_call(&cfg, &ver, "unregister_install", args)).await;
    }
    Ok(())
}

/// Sube al host las partidas jugadas aqui que falten. Devuelve cuantas se subieron.
fn sync_once(app: &AppHandle) -> Result<usize, String> {
    let st = app.state::<AppState>();
    let Some(cfg) = ClientCfg::load(&st.config_dir) else { return Ok(0) };
    let mine: std::collections::HashSet<String> =
        st.db.with(visor_core::db::data::manual_load).map_err(|e| e.to_string())?.into_iter().map(|g| g.id).collect();
    let pend = st.db.with(|c| visor_core::installs::unsynced(c, 2000)).map_err(|e| e.to_string())?;
    // Solo los juegos apuntados en el host (los demas no los aceptaria y se reenviarian siempre).
    let pend: Vec<_> = pend.into_iter().filter(|s| mine.contains(&s.game_id)).take(200).collect();
    let ver = version(app);
    let now = chrono::Utc::now().timestamp_millis();
    let mut n = 0;
    if !pend.is_empty() {
        let res = host_call(&cfg, &ver, "sessions_upload", serde_json::json!({ "sessions": pend }))?;
        let uids: Vec<String> = serde_json::from_value(res).map_err(|e| e.to_string())?;
        st.db.with(|c| visor_core::installs::mark_synced(c, &uids, now)).map_err(|e| e.to_string())?;
        n += uids.len();
    }
    n += sync_reading(&st, &cfg, &ver, &mine, now)?;
    n += sync_pending_shots(&st, &cfg, &ver)?;
    Ok(n)
}

/// Sube las sesiones de lectura y las frases del glosario de los juegos de este equipo (fase 4), con su media.
fn sync_reading(st: &AppState, cfg: &ClientCfg, ver: &str, mine: &std::collections::HashSet<String>, now: i64) -> Result<usize, String> {
    use visor_core::readsync;
    let mut n = 0;
    let reads = st.db.with(|c| readsync::unsynced_reads(c, 2000)).map_err(|e| e.to_string())?;
    let reads: Vec<_> = reads.into_iter().filter(|r| mine.contains(&r.game_id)).take(300).collect();
    if !reads.is_empty() {
        let res = host_call(cfg, ver, "reads_upload", serde_json::json!({ "reads": reads }))?;
        let uids: Vec<String> = serde_json::from_value(res).map_err(|e| e.to_string())?;
        st.db.with(|c| readsync::mark_reads_synced(c, &uids, now)).map_err(|e| e.to_string())?;
        n += uids.len();
    }
    let phrases = st.db.with(|c| readsync::unsynced_phrases(c, 2000)).map_err(|e| e.to_string())?;
    let phrases: Vec<_> = phrases.into_iter().filter(|p| mine.contains(&p.game_id)).take(100).collect();
    if phrases.is_empty() {
        return Ok(n);
    }
    #[derive(Deserialize)]
    struct Up {
        saved: Vec<(String, String)>,
        missing: Vec<String>,
    }
    let res = host_call(cfg, ver, "phrases_upload", serde_json::json!({ "phrases": phrases }))?;
    let up: Up = serde_json::from_value(res).map_err(|e| e.to_string())?;
    // Primero la media que le falta al host; si una no sube, sus frases quedan pendientes para la proxima vez.
    let dir = st.paths.glossary.join("media");
    let mut failed: Vec<String> = Vec::new();
    for m in &up.missing {
        let Some(f) = readsync::media_path(&dir, m) else { continue };
        let Ok(bytes) = std::fs::read(&f) else { continue }; // aqui tampoco esta: no hay nada que subir
        let args = serde_json::json!({ "name": m, "data": readsync::encode_media(&bytes) });
        if let Err(e) = rc::call_long(cfg.addr(), &cfg.token, ver, "phrase_media_upload", args) {
            eprintln!("cliente: no se pudo subir {m}: {e:#}");
            failed.push(m.clone());
        }
    }
    let ok: Vec<(String, String)> = up
        .saved
        .into_iter()
        .filter(|k| {
            phrases
                .iter()
                .find(|p| p.game_id == k.0 && p.id == k.1)
                .is_none_or(|p| readsync::media_of(p).iter().all(|m| !failed.contains(m)))
        })
        .collect();
    st.db.with(|c| readsync::mark_phrases_synced(c, &ok, now)).map_err(|e| e.to_string())?;
    Ok(n + ok.len())
}

/// Sube ya las partidas pendientes (p. ej. al acabar una).
#[tauri::command]
pub async fn client_sync(app: AppHandle) -> Result<usize, String> {
    blocking(move || sync_once(&app)).await
}

/// `true` si este equipo esta emparejado como cliente de un PC principal.
pub fn is_paired(app: &AppHandle) -> bool {
    ClientCfg::load(&app.state::<AppState>().config_dir).is_some()
}

/// `true` si Moonlight esta en primer plano en este equipo.
pub fn moonlight_in_foreground() -> bool {
    crate::platform::foreground_info()
        .map(|(_, info)| info.exe_name.eq_ignore_ascii_case("moonlight.exe"))
        .unwrap_or(false)
}

/// Ejecuta una accion simple contra el PC principal con reintento automatico sobre otras `host_addrs`.
fn with_host_failover<F>(cfg: &ClientCfg, mut f: F) -> Result<(), String>
where
    F: FnMut(&str) -> anyhow::Result<()>,
{
    probe(cfg, false);
    let addr = cfg.addr().to_string();
    match f(&addr) {
        Ok(()) => Ok(()),
        Err(e) if cfg.host_addrs.len() > 1 && e.chain().any(|c| c.downcast_ref::<rc::Unreachable>().is_some()) => {
            match probe(cfg, true) {
                Some(a) if a != addr => f(&a).map_err(|e| host_err(&cfg.dir, format!("{e:#}"))),
                _ => Err(host_err(&cfg.dir, format!("{e:#}"))),
            }
        }
        Err(e) => Err(host_err(&cfg.dir, format!("{e:#}"))),
    }
}

/// Pide al PC principal abrir o cerrar su overlay sobre el streaming.
pub fn toggle_remote_overlay(app: &AppHandle) {
    let dir = app.state::<AppState>().config_dir.clone();
    let Some(cfg) = ClientCfg::load(&dir) else { return };
    let ver = version(app);
    std::thread::spawn(move || {
        if let Err(e) = with_host_failover(&cfg, |a| rc::overlay(a, &cfg.token, &ver)) {
            eprintln!("cliente (overlay remoto): {e}");
        }
    });
}

/// Pide al PC principal hacer una captura del juego que se esta jugando por streaming.
pub fn trigger_remote_capture(app: &AppHandle) {
    let dir = app.state::<AppState>().config_dir.clone();
    let Some(cfg) = ClientCfg::load(&dir) else { return };
    let ver = version(app);
    std::thread::spawn(move || {
        if let Err(e) = with_host_failover(&cfg, |a| rc::capture(a, &cfg.token, &ver)) {
            eprintln!("cliente (captura remota): {e}");
        }
    });
}

fn spawn_overlay_hotkey(app: AppHandle) {
    let app_vk = app.clone();
    crate::input::spawn_key_sink(
        move || {
            let hk = app_vk.state::<AppState>().config.lock().unwrap().overlay_hotkey.clone();
            crate::input::reserved_fkey_vk(&hk)
        },
        move || {
            if is_paired(&app) && moonlight_in_foreground() {
                toggle_remote_overlay(&app);
            }
        },
    );
}

/// Descarga el indice resumido de Ludusavi del PC principal si cambio (sin depender de internet).
fn sync_manifest_from_host(st: &AppState, cfg: &ClientCfg, ver: &str) -> Result<bool, String> {
    let updated = with_host_failover_val(cfg, |addr| rc::fetch_saves_manifest(addr, &cfg.token, ver, &st.cache_dir))?;
    if updated {
        crate::saves::reload_manifest(st);
    }
    Ok(updated)
}

/// Hilo que sube las partidas locales al host cada minuto (si este equipo es cliente).
pub fn spawn_sync(app: AppHandle) {
    let _ = HANDLE.set(app.clone());
    spawn_overlay_hotkey(app.clone());
    let _ = std::thread::Builder::new().name("client-sync".into()).spawn(move || {
        std::thread::sleep(Duration::from_secs(15));
        let mut manifest_tick = 0u64;
        loop {
            if manifest_tick % 60 == 0 {
                let st = app.state::<AppState>();
                if let Some(cfg) = ClientCfg::load(&st.config_dir) {
                    let ver = version(&app);
                    if let Err(e) = sync_manifest_from_host(&st, &cfg, &ver) {
                        eprintln!("cliente: no se pudo sincronizar el índice de Ludusavi: {e}");
                    }
                }
            }
            manifest_tick = manifest_tick.wrapping_add(1);
            if let Err(e) = sync_once(&app) {
                eprintln!("cliente: no se pudieron subir las partidas: {e}");
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

/* ------------------------------------------------------------------ */
/* Copiar un juego entero del PC principal (fase 3b)                    */
/* ------------------------------------------------------------------ */

static COPY_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static COPYING: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Que copiaria `client_copy_game` (carpeta, ejecutable, tamaño y archivos).
#[tauri::command]
pub async fn client_copy_info(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<visor_core::gamecopy::CopyList, String> {
    let cfg = current(&state)?;
    let ver = version(&app);
    let mut l = blocking(move || {
        probe(&cfg, false);
        visor_core::gamecopy::fetch_list(cfg.addr(), &cfg.token, &ver, &id).map_err(|e| format!("{e:#}"))
    })
    .await?;
    l.files.clear();
    Ok(l)
}

/// Nombre de carpeta valido en Windows.
fn folder_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let n = n.trim().trim_end_matches('.').to_string();
    if n.is_empty() { "Juego".into() } else { n }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyDestInfo {
    pub dir: String,
    pub exists: bool,
    pub free_bytes: Option<u64>,
}

/// Espacio libre en la carpeta de destino elegida (o en la recordada) para copiar un juego.
#[tauri::command]
pub fn client_copy_dest_info(state: State<'_, AppState>, dest: Option<String>) -> CopyDestInfo {
    let dir = dest
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
        .or_else(|| ClientCfg::load(&state.config_dir).map(|c| c.copy_dir).filter(|d| !d.is_empty()))
        .unwrap_or_default();
    if dir.is_empty() {
        return CopyDestInfo { dir, exists: false, free_bytes: None };
    }
    let p = Path::new(&dir);
    let exists = p.is_dir();
    let free_bytes = if exists { crate::library::free_space(p) } else { None };
    CopyDestInfo { dir, exists, free_bytes }
}

/// Copia el juego del host a `dest\<carpeta del juego>` (reanuda si se corto) y lo apunta como instalado aqui.
/// Avisa del progreso con `client-copy-progress` (incluyendo velocidad en B/s y ETA en s). Devuelve el id del juego.
#[tauri::command]
pub async fn client_copy_game(app: AppHandle, state: State<'_, AppState>, id: String, dest: String) -> Result<String, String> {
    use tauri::Emitter;
    let mut cfg = current(&state)?;
    if !Path::new(&dest).is_dir() {
        return Err("La carpeta de destino no existe".into());
    }
    if cfg.copy_dir != dest {
        cfg.copy_dir = dest.clone();
        let _ = cfg.save(&state.config_dir);
    }
    {
        let mut c = COPYING.lock().unwrap();
        if c.is_some() {
            return Err("Ya se está copiando un juego".into());
        }
        *c = Some(id.clone());
    }
    COPY_CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    let ver = version(&app);
    let (app2, id2) = (app.clone(), id.clone());
    let res = blocking(move || {
        let mut addr = probe(&cfg, false).unwrap_or_else(|| cfg.addr().to_string());
        let list = match visor_core::gamecopy::fetch_list(&addr, &cfg.token, &ver, &id2) {
            Ok(l) => l,
            Err(e) if cfg.host_addrs.len() > 1 => match probe(&cfg, true) {
                Some(a) if a != addr => {
                    addr = a;
                    visor_core::gamecopy::fetch_list(&addr, &cfg.token, &ver, &id2).map_err(|e| format!("{e:#}"))?
                }
                _ => return Err(format!("{e:#}")),
            },
            Err(e) => return Err(format!("{e:#}")),
        };
        let dir = Path::new(&dest).join(folder_name(&list.folder));
        // Comprobar espacio libre real antes de empezar (con 128 MiB de margen; descontando lo que ya exista en `dir`).
        if let Some(free) = crate::library::free_space(Path::new(&dest)) {
            let already = visor_core::gamecopy::existing_bytes(&list, &dir);
            let remaining = list.total.saturating_sub(already);
            let need = remaining.saturating_add(128 * 1024 * 1024);
            if free < need {
                let gb_need = (need as f64) / (1024.0 * 1024.0 * 1024.0);
                let gb_free = (free as f64) / (1024.0 * 1024.0 * 1024.0);
                return Err(format!("No hay espacio suficiente en ese disco ({gb_free:.1} GB libres, hacen falta ~{gb_need:.1} GB)"));
            }
        }
        let run_dl = |dl_addr: &str| {
            let started = std::time::Instant::now();
            let mut last = started - Duration::from_secs(1);
            let mut prev_done = 0u64;
            let mut smooth_bps = 0.0f64;
            visor_core::gamecopy::download(dl_addr, &cfg.token, &ver, &list, &dir, &COPY_CANCEL, |p| {
                let elapsed = last.elapsed();
                if elapsed >= Duration::from_millis(250) || p.files_done == p.files {
                    let dt = elapsed.as_secs_f64().max(0.05);
                    let delta = p.done.saturating_sub(prev_done) as f64;
                    let inst_bps = delta / dt;
                    smooth_bps = if smooth_bps <= 1.0 { inst_bps } else { smooth_bps * 0.7 + inst_bps * 0.3 };
                    prev_done = p.done;
                    last = std::time::Instant::now();
                    let rem = p.total.saturating_sub(p.done) as f64;
                    let eta_secs = if smooth_bps > 1024.0 { Some((rem / smooth_bps).ceil() as u64) } else { None };
                    let _ = app2.emit(
                        "client-copy-progress",
                        serde_json::json!({
                            "id": id2,
                            "progress": p,
                            "speedBps": smooth_bps.round() as u64,
                            "etaSecs": eta_secs,
                        }),
                    );
                }
            })
        };
        let r = match run_dl(&addr) {
            Ok(()) => Ok(()),
            Err(e) if !COPY_CANCEL.load(std::sync::atomic::Ordering::Relaxed) && cfg.host_addrs.len() > 1 => match probe(&cfg, true) {
                Some(a) if a != addr => run_dl(&a),
                _ => Err(e),
            },
            Err(e) => Err(e),
        };
        r.map_err(|e| format!("{e:#}"))?;
        Ok((list, dir))
    })
    .await;
    *COPYING.lock().unwrap() = None;
    let (list, dir) = res?;
    let exe = dir.join(visor_core::gamecopy::safe_rel(&list.exe).ok_or("El ejecutable del juego no es válido")?);
    let workdir = if list.workdir.trim().is_empty() {
        String::new()
    } else {
        visor_core::gamecopy::safe_rel(&list.workdir)
            .map(|r| dir.join(r).to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let game = LocalAdd {
        game_id: Some(id),
        platform: list.platform,
        name: list.name,
        kind: "exe".into(),
        exe: exe.to_string_lossy().into_owned(),
        args: list.args,
        workdir,
        size_bytes: list.total as i64,
        ..Default::default()
    };
    client_add_game(app, state, game)
        .await
        .map_err(|e| format!("Los archivos ya están descargados en {}, pero no se pudo registrar el juego ({e}). Vuelve a pulsar «Descargar» para registrarlo sin bajar todo otra vez.", dir.display()))
}

/// Para la copia en curso (lo ya bajado se aprovecha al volver a copiar).
#[tauri::command]
pub fn client_copy_cancel() {
    COPY_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

/* ------------------------------------------------------------------ */
/* Sincronización de partidas en 1 clic (Ola 3 · M2)                    */
/* ------------------------------------------------------------------ */

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSyncResult {
    /// `restored` | `local_newer` | `host_newer` | `saved_only`
    pub status: String,
    pub files: usize,
    pub registry: usize,
    pub newest_host_ms: i64,
    pub newest_local_ms: i64,
    pub game_running: bool,
    pub host_name: String,
    pub message: String,
}

struct TempFileGuard(PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn ensure_client_manifest(app: &AppHandle, cfg: &ClientCfg, ver: &str) {
    let st = app.state::<AppState>();
    if !crate::saves::has_manifest(&st) {
        let _ = sync_manifest_from_host(&st, cfg, ver);
    }
}

fn local_game_by_id(state: &AppState, id: &str) -> Result<visor_core::games::Game, String> {
    let manual = state.db.with(visor_core::db::data::manual_load).map_err(|e| e.to_string())?;
    visor_core::games::all_games(&manual)
        .into_iter()
        .find(|g| g.id == id)
        .ok_or_else(|| "Este juego no está instalado en este equipo".to_string())
}

fn with_host_failover_val<T, F>(cfg: &ClientCfg, mut f: F) -> Result<T, String>
where
    F: FnMut(&str) -> anyhow::Result<T>,
{
    probe(cfg, false);
    let addr = cfg.addr().to_string();
    match f(&addr) {
        Ok(v) => Ok(v),
        Err(e) if cfg.host_addrs.len() > 1 && e.chain().any(|c| c.downcast_ref::<rc::Unreachable>().is_some()) => match probe(cfg, true) {
            Some(a) if a != addr => f(&a).map_err(|e| host_err(&cfg.dir, format!("{e:#}"))),
            _ => Err(host_err(&cfg.dir, format!("{e:#}"))),
        },
        Err(e) => Err(host_err(&cfg.dir, format!("{e:#}"))),
    }
}

/// Descarga la última partida del PC principal y la restaura en este equipo (con copia previa automática).
/// Si la partida local es más reciente y `force` es `false`, devuelve `status: "local_newer"` sin sobrescribir.
#[tauri::command]
pub async fn client_pull_save(app: AppHandle, state: State<'_, AppState>, id: String, force: Option<bool>) -> Result<SaveSyncResult, String> {
    if state.active.lock().unwrap().as_ref().is_some_and(|a| a.id == id) {
        return Err("Cierra el juego en este equipo antes de traer sus partidas".into());
    }
    let cfg = current(&state)?;
    let game = local_game_by_id(&state, &id)?;
    let ver = version(&app);
    let force = force.unwrap_or(false);
    let host_name = cfg.host_name.clone();
    let cache_dir = state.cache_dir.clone();
    let saves_root = crate::saves::saves_root(&state);
    let app_bg = app.clone();
    blocking(move || {
        ensure_client_manifest(&app_bg, &cfg, &ver);
        let here = crate::saves::local_here_locs(&app_bg.state::<AppState>(), &game);
        let key = visor_core::catalog::sha256_bytes(id.as_bytes());
        let tmp_zip = cache_dir.join("save-sync").join(format!("pull-{}.zip", &key[..16]));
        let _guard = TempFileGuard(tmp_zip.clone());
        with_host_failover_val(&cfg, |addr| rc::download_save_latest(addr, &cfg.token, &ver, &id, &tmp_zip))?;
        let plan = visor_core::saves::archive::plan_import(&tmp_zip, &here).map_err(|e| format!("{e:#}"))?;
        let can_map = plan.locs.iter().any(|l| l.mapped);
        if !can_map {
            return Err("No se detectó dónde guarda este juego en este equipo. Añade la carpeta local en Partidas › Dónde guarda.".into());
        }
        if plan.local_newer && !force {
            return Ok(SaveSyncResult {
                status: "local_newer".into(),
                files: plan.files,
                registry: plan.locs.iter().filter(|l| l.kind == visor_core::saves::LocKind::Registry && l.mapped).count(),
                newest_host_ms: plan.newest_copy_ms,
                newest_local_ms: plan.newest_local_ms,
                game_running: false,
                host_name,
                message: "La partida de este equipo es más reciente que la del PC principal".into(),
            });
        }
        let dir = visor_core::saves::archive::game_dir(&saves_root, &game.id, &game.name);
        let rep = visor_core::saves::archive::restore_import(&tmp_zip, &dir, &here, crate::saves::local_now_ms(), &crate::saves::local_stamp())
            .map_err(|e| format!("{e:#}"))?;
        let msg = if rep.registry > 0 && rep.files > 0 {
            format!("Partida traída del PC principal ({} archivos y {} claves del registro)", rep.files, rep.registry)
        } else if rep.registry > 0 {
            format!("Partida traída del PC principal ({} claves del registro)", rep.registry)
        } else {
            format!("Partida traída del PC principal ({} archivos)", rep.files)
        };
        Ok(SaveSyncResult {
            status: "restored".into(),
            files: rep.files,
            registry: rep.registry,
            newest_host_ms: plan.newest_copy_ms,
            newest_local_ms: plan.newest_local_ms,
            game_running: false,
            host_name,
            message: msg,
        })
    })
    .await
}

/// Crea una copia de la partida local de este equipo y la sube al PC principal (restaurándola allí con copia previa).
/// Si la partida del host es más reciente y `force` es `false`, devuelve `status: "host_newer"` sin sobrescribirla.
#[tauri::command]
pub async fn client_push_save(app: AppHandle, state: State<'_, AppState>, id: String, force: Option<bool>) -> Result<SaveSyncResult, String> {
    if state.active.lock().unwrap().as_ref().is_some_and(|a| a.id == id) {
        return Err("Cierra el juego en este equipo antes de subir sus partidas".into());
    }
    let cfg = current(&state)?;
    let game = local_game_by_id(&state, &id)?;
    let ver = version(&app);
    let force = force.unwrap_or(false);
    let host_name = cfg.host_name.clone();
    let saves_root = crate::saves::saves_root(&state);
    let app_bg = app.clone();
    blocking(move || {
        ensure_client_manifest(&app_bg, &cfg, &ver);
        let locs = crate::saves::local_enabled_locs(&app_bg.state::<AppState>(), &game);
        if locs.is_empty() {
            return Err("No hay partidas guardadas de este juego en este equipo".into());
        }
        let dir = visor_core::saves::archive::game_dir(&saves_root, &game.id, &game.name);
        let stp = crate::saves::local_stamp();
        let req = visor_core::saves::archive::CopyReq {
            dir: &dir,
            game_id: &game.id,
            game_name: &game.name,
            locs: &locs,
            kind: visor_core::saves::archive::CopyKind::Manual,
            now_ms: crate::saves::local_now_ms(),
            stamp: &stp,
            skip_if_same: true,
        };
        let copy = match visor_core::saves::archive::create(&req).map_err(|e| format!("{e:#}"))? {
            Some(c) => c,
            None => visor_core::saves::archive::list(&dir)
                .into_iter()
                .next()
                .ok_or_else(|| "Las ubicaciones locales están vacías: no hay partida que subir".to_string())?,
        };
        let copy_path = PathBuf::from(&copy.file);
        let res = with_host_failover_val(&cfg, |addr| rc::upload_save_file(addr, &cfg.token, &ver, &id, &copy_path, true, force))?;
        let host_newer = res["hostNewer"].as_bool().unwrap_or(false);
        let restored = res["restored"].as_bool().unwrap_or(false);
        let game_running = res["gameRunning"].as_bool().unwrap_or(false);
        let files = res["files"].as_u64().unwrap_or(copy.files as u64) as usize;
        let registry = res["registry"].as_u64().unwrap_or(0) as usize;
        let newest_host_ms = res["newestHostMs"].as_i64().unwrap_or(0);
        let newest_local_ms = res["newestClientMs"].as_i64().unwrap_or(copy.created_ms);
        let status = if host_newer {
            "host_newer"
        } else if restored {
            "restored"
        } else {
            "saved_only"
        };
        let message = res["message"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| match status {
                "host_newer" => format!("La partida de {host_name} es más reciente: pulsa otra vez para sobrescribirla allí"),
                "restored" if registry > 0 => format!("Partida subida y aplicada en {host_name} ({files} archivos y {registry} claves del registro)"),
                "restored" => format!("Partida subida y aplicada en {host_name} ({files} archivos)"),
                _ => format!("Copia guardada en {host_name}"),
            });
        Ok(SaveSyncResult {
            status: status.into(),
            files,
            registry,
            newest_host_ms,
            newest_local_ms,
            game_running,
            host_name,
            message,
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSavesSummary {
    pub has_files: bool,
    pub locs: usize,
    pub files: usize,
    pub modified_ms: i64,
}

/// Resumen rápido de las partidas locales de un juego instalado en este equipo cliente.
#[tauri::command]
pub fn client_local_saves_info(state: State<'_, AppState>, id: String) -> Result<LocalSavesSummary, String> {
    let game = local_game_by_id(&state, &id)?;
    let det = crate::saves::local_detect(&state, &game);
    let active: Vec<_> = det.locs.into_iter().filter(|l| l.enabled && l.exists).collect();
    let files: usize = active.iter().map(|l| l.files).sum();
    let modified_ms = active.iter().map(|l| l.modified_ms).max().unwrap_or(0);
    Ok(LocalSavesSummary { has_files: !active.is_empty(), locs: active.len(), files, modified_ms })
}

/// Añade una carpeta o archivo local de partidas para un juego instalado en este equipo cliente.
#[tauri::command]
pub fn client_local_saves_add(state: State<'_, AppState>, id: String, path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err(format!("No existe {path}"));
    }
    state
        .db
        .with(|c| visor_core::saves::row_add_manual(c, &id, &path, visor_core::saves::LocKind::Path))
        .map_err(|e| e.to_string())
}

/// Quita una ruta local manual de partidas en este equipo cliente.
#[tauri::command]
pub fn client_local_saves_remove(state: State<'_, AppState>, id: String, path: String) -> Result<bool, String> {
    state
        .db
        .with(|c| visor_core::saves::row_remove_manual(c, &id, &path))
        .map_err(|e| e.to_string())
}

/* ------------------------------------------------------------------ */
/* Capturas locales del cliente -> subida al PC principal (Ola 3 · M3)  */
/* ------------------------------------------------------------------ */

fn pending_shots_root(st: &AppState) -> PathBuf {
    st.config_dir.join("pending-shots")
}

/// Guarda en cola una captura hecha mientras se juega en local en un PC cliente y lanza la subida al host.
pub fn queue_local_shot(
    app: &AppHandle,
    game_id: &str,
    folder: &str,
    at: chrono::NaiveDateTime,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
) -> Result<PathBuf, String> {
    let st = app.state::<AppState>();
    let key = visor_core::catalog::sha256_bytes(game_id.as_bytes());
    let dir = pending_shots_root(&st).join(&key[..16]);
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la cola local de capturas: {e}"))?;
    let id_file = dir.join("game_id.txt");
    if !id_file.exists() {
        let _ = std::fs::write(&id_file, game_id.as_bytes());
    }
    let path = visor_core::capture::unique_path(&dir, &visor_core::capture::capture_filename(folder, at));
    visor_core::capture::save_rgba_png(&path, width, height, rgba).map_err(|e| format!("No se pudo guardar la captura local: {e}"))?;
    let app_sync = app.clone();
    std::thread::spawn(move || {
        let _ = sync_once(&app_sync);
    });
    Ok(path)
}

/// Sube al host las capturas pendientes hechas jugando en local (deduplicadas por SHA-256).
fn sync_pending_shots(st: &AppState, cfg: &ClientCfg, ver: &str) -> Result<usize, String> {
    let root = pending_shots_root(st);
    let Ok(rd) = std::fs::read_dir(&root) else { return Ok(0) };
    let mut uploaded = 0usize;
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Ok(game_id) = std::fs::read_to_string(dir.join("game_id.txt")) else { continue };
        let game_id = game_id.trim().to_string();
        if game_id.is_empty() {
            continue;
        }
        let mut remaining = 0usize;
        let Ok(files) = std::fs::read_dir(&dir) else { continue };
        for fe in files.flatten() {
            let fp = fe.path();
            let ext = fp.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") {
                continue;
            }
            let Some(fname) = fp.file_name().map(|f| f.to_string_lossy().into_owned()) else { continue };
            let Ok(bytes) = std::fs::read(&fp) else { continue };
            let sha = visor_core::catalog::sha256_bytes(&bytes);
            match with_host_failover_val(cfg, |addr| rc::upload_shot(addr, &cfg.token, ver, &game_id, &fname, &sha, &bytes)) {
                Ok(_) => {
                    let _ = std::fs::remove_file(&fp);
                    uploaded += 1;
                }
                Err(e) => {
                    eprintln!("cliente: no se pudo subir captura {fname}: {e}");
                    remaining += 1;
                }
            }
        }
        if remaining == 0 {
            let _ = std::fs::remove_file(dir.join("game_id.txt"));
            let _ = std::fs::remove_dir(&dir);
        }
    }
    Ok(uploaded)
}

/* ------------------------------------------------------------------ */
/* Espejo local de miniaturas por SHA-256 (Ola 3 · M1)                  */
/* ------------------------------------------------------------------ */

fn remote_thumb_path(cache_dir: &Path, host_id: &str, remote_path: &str) -> PathBuf {
    let key = visor_core::catalog::sha256_bytes(format!("{host_id}\0{remote_path}").as_bytes());
    cache_dir.join("remote-thumbs").join(format!("{key}.jpg"))
}

static THUMB_PRUNE_TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn maybe_prune_remote_thumbs(dir: PathBuf) {
    let n = THUMB_PRUNE_TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if n % 200 != 0 {
        return;
    }
    std::thread::spawn(move || {
        let Ok(rd) = std::fs::read_dir(&dir) else { return };
        let mut items: Vec<(PathBuf, u64, std::time::SystemTime)> = rd
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                if p.extension().is_none_or(|x| !x.eq_ignore_ascii_case("jpg")) {
                    return None;
                }
                let md = e.metadata().ok()?;
                let t = md.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                Some((p, md.len(), t))
            })
            .collect();
        let total: u64 = items.iter().map(|i| i.1).sum();
        const MAX_BYTES: u64 = 512 * 1024 * 1024;
        const MAX_FILES: usize = 6000;
        if total <= MAX_BYTES && items.len() <= MAX_FILES {
            return;
        }
        items.sort_by_key(|i| i.2);
        let mut cur_bytes = total;
        let mut cur_files = items.len();
        for (p, sz, _) in items {
            if cur_bytes <= (MAX_BYTES * 8 / 10) && cur_files <= (MAX_FILES * 8 / 10) {
                break;
            }
            if std::fs::remove_file(&p).is_ok() {
                cur_bytes = cur_bytes.saturating_sub(sz);
                cur_files = cur_files.saturating_sub(1);
            }
        }
    });
}

/// Comprueba en disco si la miniatura remota ya está en el espejo local (0 ms, sin red).
#[tauri::command]
pub fn client_thumb_local(state: State<'_, AppState>, path: String) -> Option<String> {
    let cfg = ClientCfg::load(&state.config_dir)?;
    let f = remote_thumb_path(&state.cache_dir, &cfg.host_id, &path);
    f.is_file().then(|| f.to_string_lossy().into_owned())
}

/// Devuelve la ruta en disco del espejo local de una miniatura remota; si falta, la descarga del host y la guarda.
#[tauri::command]
pub async fn client_thumb_mirror(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<String, String> {
    let cfg = current(&state)?;
    let target = remote_thumb_path(&state.cache_dir, &cfg.host_id, &path);
    if target.is_file() {
        return Ok(target.to_string_lossy().into_owned());
    }
    let ver = version(&app);
    blocking(move || {
        if target.is_file() {
            return Ok(target.to_string_lossy().into_owned());
        }
        let bytes = with_host_failover_val(&cfg, |addr| rc::fetch_thumb(addr, &cfg.token, &ver, &path))?;
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            maybe_prune_remote_thumbs(parent.to_path_buf());
        }
        static THUMB_PART_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = THUMB_PART_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let part = target.with_extension(format!("part-{}-{seq}", std::process::id()));
        std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
        if target.exists() {
            let _ = std::fs::remove_file(&part);
        } else {
            std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
        }
        Ok(target.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vigilancia_moonlight_cierra_al_terminar_o_caer_host() {
        let mut w = StreamWatchState::new();
        assert_eq!(w.step(true, "pending"), WatchAction::Continue);
        assert_eq!(w.step(true, "playing"), WatchAction::Continue);
        assert_eq!(w.step(true, "idle"), WatchAction::CloseAndReturn);

        let mut caido = StreamWatchState::new();
        assert_eq!(caido.step(true, "playing"), WatchAction::Continue);
        for _ in 0..(MAX_POLL_FAILS - 1) {
            assert_eq!(caido.step(false, ""), WatchAction::Continue);
        }
        assert_eq!(caido.step(true, "playing"), WatchAction::Continue);
        for _ in 0..(MAX_POLL_FAILS - 1) {
            assert_eq!(caido.step(false, ""), WatchAction::Continue);
        }
        assert_eq!(caido.step(false, ""), WatchAction::CloseAndReturn);

        let mut ya_libre = StreamWatchState::new();
        assert_eq!(ya_libre.step(true, "idle"), WatchAction::Continue);
        assert_eq!(ya_libre.step(true, "idle"), WatchAction::Continue);
        assert_eq!(ya_libre.step(true, "idle"), WatchAction::CloseAndReturn);
    }
}
