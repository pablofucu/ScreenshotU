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
    let sf = state.config_dir.join(SAVE_SYNC_FILE);
    if sf.exists() {
        let _ = std::fs::remove_file(&sf);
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub magpie_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub magpie_summary: Option<String>,
}

/// Ajustes propios de cada PC cliente (motor/ruta de Magpie, capturas escaladas, modo de lector JP, IA y atajos locales).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LocalSettings {
    pub magpie_backend: Option<String>,
    pub magpie_exe: Option<String>,
    pub capture_magpie: Option<String>,
    pub reader_mode: Option<String>,
    pub ai_provider: Option<String>,
    pub gemini_key: Option<String>,
    pub gemini_model: Option<String>,
    pub gemini_auto_fallback: Option<bool>,
    pub gemini_models: Option<Vec<String>>,
    pub deepseek_key: Option<String>,
    pub deepseek_model: Option<String>,
    pub capture_hotkey: Option<String>,
    pub capture_combo: Option<String>,
    pub capture_mouse: Option<String>,
    pub overlay_hotkey: Option<String>,
    pub overlay_combo: Option<String>,
    pub overlay_mouse: Option<String>,
    pub record_hotkey: Option<String>,
    pub audio_hotkey: Option<String>,
    pub audio_combo: Option<String>,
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
    refresh_local_games_cache(&state);
    Ok(id)
}

/// Recarga en memoria `state.games` con los juegos instalados en este PC cliente (para reconocer ejecutables al capturar).
pub fn refresh_local_games_cache(state: &AppState) {
    if let Ok(manual) = state.db.with(visor_core::db::data::manual_load) {
        let found = visor_core::games::all_games(&manual);
        *state.games.lock().unwrap() = found;
    }
}

/// Juegos instalados en este equipo (con sus preferencias locales de Magpie).
#[tauri::command]
pub fn client_local_games(state: State<'_, AppState>) -> Result<Vec<LocalGame>, String> {
    let list = state.db.with(visor_core::db::data::manual_load).map_err(|e| e.to_string())?;
    let prefs = state.prefs.lock().unwrap();
    Ok(list
        .into_iter()
        .filter(|g| g.kind == "exe" || g.kind == "emulator")
        .map(|g| {
            let mp = prefs.get(&g.id).and_then(|p| p.magpie.as_ref());
            LocalGame {
                magpie_mode: mp.map(|m| m.mode.clone()),
                magpie_summary: mp.and_then(|m| m.summary.clone()),
                id: g.id,
                name: g.name,
                platform: g.platform,
                kind: g.kind,
                exe: g.exe,
                rom: g.rom,
            }
        })
        .collect())
}

/// Lee los ajustes propios de este PC cliente (Magpie, lector japonés, IA y atajos locales).
#[tauri::command]
fn snapshot_local_settings(c: &visor_core::config::Config) -> LocalSettings {
    LocalSettings {
        magpie_backend: Some(c.magpie_backend.clone()),
        magpie_exe: Some(c.magpie_exe.clone()),
        capture_magpie: Some(c.capture_magpie.clone()),
        reader_mode: Some(c.reader_mode.clone()),
        ai_provider: Some(c.ai_provider.clone()),
        gemini_key: Some(c.gemini_key.clone()),
        gemini_model: Some(c.gemini_model.clone()),
        gemini_auto_fallback: Some(c.gemini_auto_fallback),
        gemini_models: Some(c.gemini_models.clone()),
        deepseek_key: Some(c.deepseek_key.clone()),
        deepseek_model: Some(c.deepseek_model.clone()),
        capture_hotkey: Some(c.capture_hotkey.clone()),
        capture_combo: Some(c.capture_combo.clone()),
        capture_mouse: Some(c.capture_mouse.clone()),
        overlay_hotkey: Some(c.overlay_hotkey.clone()),
        overlay_combo: Some(c.overlay_combo.clone()),
        overlay_mouse: Some(c.overlay_mouse.clone()),
        record_hotkey: Some(c.record_hotkey.clone()),
        audio_hotkey: Some(c.audio_hotkey.clone()),
        audio_combo: Some(c.audio_combo.clone()),
    }
}

fn apply_local_settings_patch(next: &mut visor_core::config::Config, patch: LocalSettings) -> Result<(), String> {
    if let Some(b) = patch.magpie_backend {
        if ![visor_core::magpie::BACKEND_SIDECAR, visor_core::magpie::BACKEND_EXTERNAL].contains(&b.as_str()) {
            return Err(format!("Motor de Magpie no válido: {b}"));
        }
        next.magpie_backend = b;
    }
    if let Some(exe) = patch.magpie_exe {
        next.magpie_exe = exe;
    }
    if let Some(cm) = patch.capture_magpie {
        if cm != "scaled" && cm != "source" {
            return Err(format!("Modo de captura con Magpie no válido: {cm}"));
        }
        next.capture_magpie = cm;
    }
    if let Some(rm) = patch.reader_mode {
        next.reader_mode = visor_core::jp::overlay::normalize_reader_mode(&rm).to_string();
    }
    if let Some(p) = patch.ai_provider {
        next.ai_provider = visor_core::jp::prompt::normalize_provider(&p).to_string();
    }
    if let Some(k) = patch.gemini_key {
        next.gemini_key = k.trim().to_string();
    }
    if let Some(m) = patch.gemini_model {
        let m = m.trim();
        next.gemini_model = if m.is_empty() {
            visor_core::jp::prompt::DEFAULT_GEMINI_MODEL.to_string()
        } else {
            m.to_string()
        };
    }
    if let Some(af) = patch.gemini_auto_fallback {
        next.gemini_auto_fallback = af;
    }
    if let Some(models) = patch.gemini_models {
        next.gemini_models = models
            .into_iter()
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .collect();
    }
    if let Some(k) = patch.deepseek_key {
        next.deepseek_key = k.trim().to_string();
    }
    if let Some(m) = patch.deepseek_model {
        let m = m.trim();
        next.deepseek_model = if m.is_empty() {
            "deepseek-chat".to_string()
        } else {
            m.to_string()
        };
    }
    if let Some(v) = patch.capture_hotkey {
        next.capture_hotkey = v;
    }
    if let Some(v) = patch.record_hotkey {
        next.record_hotkey = v;
    }
    if let Some(v) = patch.audio_hotkey {
        next.audio_hotkey = v;
    }
    if let Some(v) = patch.overlay_hotkey {
        next.overlay_hotkey = v;
    }
    if let Some(v) = patch.capture_combo {
        next.capture_combo = v;
    }
    if let Some(v) = patch.overlay_combo {
        next.overlay_combo = v;
    }
    if let Some(v) = patch.audio_combo {
        next.audio_combo = v;
    }
    if let Some(v) = patch.capture_mouse {
        next.capture_mouse = v;
    }
    if let Some(v) = patch.overlay_mouse {
        next.overlay_mouse = v;
    }
    Ok(())
}

#[tauri::command]
pub fn client_local_settings(state: State<'_, AppState>) -> LocalSettings {
    let c = state.config.lock().unwrap();
    snapshot_local_settings(&c)
}

/// Guarda solo los ajustes propios de este PC cliente sin enviárselos al PC principal.
#[tauri::command]
pub fn client_save_local_settings(app: AppHandle, state: State<'_, AppState>, patch: LocalSettings) -> Result<LocalSettings, String> {
    let (old_hotkey, old_audio, old_overlay, mut next) = {
        let c = state.config.lock().unwrap_or_else(|e| e.into_inner());
        (
            c.capture_hotkey.clone(),
            c.audio_hotkey.clone(),
            c.overlay_hotkey.clone(),
            c.clone(),
        )
    };
    apply_local_settings_patch(&mut next, patch)?;

    let mut hotkey_err = None;
    if old_hotkey != next.capture_hotkey
        || old_audio != next.audio_hotkey
        || old_overlay != next.overlay_hotkey
    {
        let clash = if crate::hotkey_clash(&next.capture_hotkey, &next.audio_hotkey) {
            Some("El atajo de audio no puede repetir el de captura.")
        } else if [&next.capture_hotkey, &next.audio_hotkey]
            .iter()
            .any(|k| crate::hotkey_clash(k, &next.overlay_hotkey))
        {
            Some("El atajo del menú no puede repetir el de captura ni el de audio.")
        } else {
            None
        };
        let r = match clash {
            Some(msg) => Err(msg.to_string()),
            None => crate::apply_hotkeys(&app, &next.capture_hotkey, &next.audio_hotkey, &next.overlay_hotkey),
        };
        if let Err(e) = r {
            let _ = crate::apply_hotkeys(&app, &old_hotkey, &old_audio, &old_overlay);
            next.capture_hotkey = old_hotkey;
            next.audio_hotkey = old_audio;
            next.overlay_hotkey = old_overlay;
            hotkey_err = Some(e);
        }
    }

    let out = {
        let mut c = state.config.lock().unwrap_or_else(|e| e.into_inner());
        let menu = visor_core::capture::combo_mask(&next.overlay_combo);
        if visor_core::capture::combos_overlap(menu, visor_core::capture::combo_mask(&next.capture_combo))
            || visor_core::capture::combos_overlap(menu, visor_core::capture::combo_mask(&next.audio_combo))
        {
            next.overlay_combo = c.overlay_combo.clone();
            next.capture_combo = c.capture_combo.clone();
            next.audio_combo = c.audio_combo.clone();
            hotkey_err = Some("La combinación del menú no puede compartir botones con la de captura ni con la de audio.".to_string());
        }
        if !next.overlay_mouse.is_empty() && next.overlay_mouse == next.capture_mouse {
            next.overlay_mouse = c.overlay_mouse.clone();
            next.capture_mouse = c.capture_mouse.clone();
            hotkey_err = Some("El botón del ratón del menú no puede ser el mismo que el de captura.".to_string());
        }
        next.save(&state.local_config_file()).map_err(|e| e.to_string())?;
        state.combo_mask.store(visor_core::capture::combo_mask(&next.capture_combo), std::sync::atomic::Ordering::Relaxed);
        state.audio_mask.store(visor_core::capture::combo_mask(&next.audio_combo), std::sync::atomic::Ordering::Relaxed);
        state.overlay_mask.store(visor_core::capture::combo_mask(&next.overlay_combo), std::sync::atomic::Ordering::Relaxed);
        state.mouse_button.store(visor_core::capture::mouse_button_index(&next.capture_mouse), std::sync::atomic::Ordering::Relaxed);
        state.overlay_mouse.store(visor_core::capture::mouse_button_index(&next.overlay_mouse), std::sync::atomic::Ordering::Relaxed);
        *c = next;
        snapshot_local_settings(&c)
    };
    match hotkey_err {
        Some(e) => Err(e),
        None => Ok(out),
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SavesSyncProgress {
    id: String,
    phase: &'static str,
    message: String,
}

/// Comprobación rápida pre-lanzamiento (timeout 2.5 s): si el host tiene una copia más nueva y este PC no tiene
/// cambios locales, la descarga y restaura antes de abrir el juego. Si hay conflicto, devuelve `Ok(Some(res))`
/// con `status == "conflict"` para que el frontend muestre el diálogo de resolución.
pub fn prelaunch_sync_check(app: &AppHandle, id: &str) -> Result<Option<SaveSyncResult>, String> {
    use visor_core::saves::archive::{self, SyncAction, SyncState3Way, SyncTrigger};

    let st = app.state::<AppState>();
    if !st.config.lock().unwrap().saves_prelaunch_sync {
        return Ok(None);
    }
    if st.active.lock().unwrap().is_some() {
        return Ok(None);
    }
    let Some(cfg) = ClientCfg::load(&st.config_dir) else { return Ok(None) };
    let Ok(game) = local_game_by_id(&st, id) else { return Ok(None) };
    let ver = version(app);

    let _ = app.emit(
        "saves-sync-progress",
        SavesSyncProgress {
            id: id.to_string(),
            phase: "checking",
            message: format!("Comprobando partidas en {}…", cfg.host_name),
        },
    );

    let key = visor_core::catalog::sha256_bytes(id.as_bytes());
    let sync_tmp_dir = st.cache_dir.join("save-sync");
    let tmp_zip = sync_tmp_dir.join(format!("prelaunch-{}.zip", &key[..16]));
    let _guard = TempFileGuard(tmp_zip.clone());

    let addr = cfg.addr().to_string();
    let meta = match rc::fetch_save_latest_meta_fast(&addr, &cfg.token, &ver, id, &tmp_zip) {
        Ok(Some(m)) => m,
        Ok(None) | Err(_) => {
            // Host apagado, inalcanzable o sin copia: no bloquear el lanzamiento.
            let _ = app.emit(
                "saves-sync-progress",
                SavesSyncProgress { id: id.to_string(), phase: "done", message: String::new() },
            );
            return Ok(None);
        }
    };

    let (local_exists, local_newest_ms, enabled_locs) = local_save_stats(&st, &game);
    let local_content_fp = if local_exists && !enabled_locs.is_empty() {
        archive::current_content_fingerprint(&enabled_locs, &sync_tmp_dir).ok().flatten()
    } else {
        None
    };
    let entry = save_sync_entry(&st.config_dir, &cfg.host_id, id);
    let eff_host_fp = if !meta.content_fingerprint.is_empty() {
        Some(meta.content_fingerprint.as_str())
    } else if !meta.fingerprint.is_empty() {
        Some(meta.fingerprint.as_str())
    } else {
        None
    };

    let action = archive::decide_sync_3way(SyncState3Way {
        trigger: SyncTrigger::PreLaunch,
        local_exists,
        host_exists: true,
        local_dirty: entry.dirty,
        base_fp: entry.base_content_fp.as_deref(),
        local_fp: local_content_fp.as_deref(),
        host_fp: eff_host_fp,
        local_newest_ms,
        host_newest_ms: meta.created_ms,
        host_created_ms: meta.created_ms,
        last_host_created_ms: entry.host_created_ms,
    });

    match action {
        SyncAction::Pull => {
            let _ = app.emit(
                "saves-sync-progress",
                SavesSyncProgress {
                    id: id.to_string(),
                    phase: "pulling",
                    message: format!("Descargando partida más reciente de {}…", cfg.host_name),
                },
            );
            let res = sync_game_saves_inner(app, &cfg, &ver, id, SyncTrigger::PreLaunch, None)?;
            let _ = app.emit(
                "saves-sync-progress",
                SavesSyncProgress { id: id.to_string(), phase: "done", message: res.message.clone() },
            );
            Ok(Some(res))
        }
        SyncAction::ConflictDiverged | SyncAction::ConflictHostNewer | SyncAction::ConflictLocalNewer => {
            let res = sync_game_saves_inner(app, &cfg, &ver, id, SyncTrigger::PreLaunch, None)?;
            let _ = app.emit(
                "saves-sync-progress",
                SavesSyncProgress { id: id.to_string(), phase: "conflict", message: res.message.clone() },
            );
            Ok(Some(res))
        }
        _ => {
            let _ = app.emit(
                "saves-sync-progress",
                SavesSyncProgress { id: id.to_string(), phase: "done", message: String::new() },
            );
            Ok(None)
        }
    }
}

/// Lanza aqui un juego instalado en este equipo (con pre-launch sync rapido si esta activado).
#[tauri::command]
pub async fn client_launch(app: AppHandle, state: State<'_, AppState>, id: String, skip_sync: Option<bool>) -> Result<(), String> {
    if !skip_sync.unwrap_or(false) && state.config.lock().unwrap().saves_prelaunch_sync {
        let app_bg = app.clone();
        let id_bg = id.clone();
        if let Ok(Some(res)) = blocking(move || prelaunch_sync_check(&app_bg, &id_bg)).await {
            if res.status == "conflict" {
                let payload = serde_json::to_string(&res).unwrap_or_else(|_| res.message.clone());
                return Err(format!("SAVE_CONFLICT:{payload}"));
            }
        }
    }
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
    refresh_local_games_cache(&state);
    if let Ok(cfg) = current(&state) {
        let ver = version(&app);
        let args = serde_json::json!({ "gameId": id });
        let _ = blocking(move || host_call(&cfg, &ver, "unregister_install", args)).await;
    }
    Ok(())
}

/// Sube al host las partidas, lecturas, capturas y partidas guardadas locales que falten. Devuelve cuantas se subieron.
/// Cada paso va aislado: un fallo al subir sesiones o lecturas nunca impide que suban las capturas pendientes.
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
    let mut n = 0usize;
    let mut first_err: Option<String> = None;
    if !pend.is_empty() {
        match host_call(&cfg, &ver, "sessions_upload", serde_json::json!({ "sessions": pend })) {
            Ok(res) => match serde_json::from_value::<Vec<String>>(res) {
                Ok(uids) => {
                    if let Err(e) = st.db.with(|c| visor_core::installs::mark_synced(c, &uids, now)) {
                        first_err.get_or_insert_with(|| e.to_string());
                    } else {
                        n += uids.len();
                    }
                }
                Err(e) => {
                    first_err.get_or_insert_with(|| e.to_string());
                }
            },
            Err(e) => {
                eprintln!("cliente: fallo sessions_upload: {e}");
                first_err.get_or_insert(e);
            }
        }
    }
    match sync_reading(&st, &cfg, &ver, &mine, now) {
        Ok(k) => n += k,
        Err(e) => {
            eprintln!("cliente: fallo sync_reading: {e}");
            first_err.get_or_insert(e);
        }
    }
    match sync_anki_cards_inner(&st, &cfg, &ver, now, false) {
        Ok((k, _)) => n += k,
        Err(e) => {
            eprintln!("cliente: fallo sync_anki_cards: {e}");
            first_err.get_or_insert(e);
        }
    }
    match sync_pending_shots(app, &st, &cfg, &ver) {
        Ok(k) => n += k,
        Err(e) => {
            eprintln!("cliente: fallo sync_pending_shots: {e}");
            first_err.get_or_insert(e);
        }
    }
    n += sync_pending_saves(&app, &cfg, &ver);
    if n > 0 {
        Ok(n)
    } else if let Some(e) = first_err {
        Err(e)
    } else {
        Ok(0)
    }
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

/// Sube las tarjetas `anki_cards` pendientes (y sus capturas/audios MP3) desde este PC cliente al PC principal.
/// Si `allow_launch` es `true`, pide además al PC principal que las vuelque a Anki + AnkiWeb (abriendo Anki
/// minimizado en el host si hace falta). Si es `false`, solo vuelca si Anki ya está abierto en el host.
fn sync_anki_cards_inner(
    st: &AppState,
    cfg: &ClientCfg,
    ver: &str,
    now: i64,
    allow_launch: bool,
) -> Result<(usize, Option<String>), String> {
    use visor_core::jp::cards;
    use visor_core::readsync;
    let pending = st.db.with(|c| cards::cards_unsynced_to_host(c, 200)).map_err(|e| e.to_string())?;
    let mut uploaded_count = 0usize;
    if !pending.is_empty() {
        #[derive(Deserialize)]
        struct Up {
            saved: Vec<String>,
            missing: Vec<String>,
        }
        let res = host_call(cfg, ver, "anki_cards_upload", serde_json::json!({ "cards": pending }))?;
        let up: Up = serde_json::from_value(res).map_err(|e| e.to_string())?;
        let dir = st.paths.glossary.join("media");
        let mut failed: Vec<String> = Vec::new();
        for m in &up.missing {
            let Some(f) = readsync::media_path(&dir, m) else { continue };
            let Ok(bytes) = std::fs::read(&f) else { continue };
            let args = serde_json::json!({ "name": m, "data": readsync::encode_media(&bytes) });
            if let Err(e) = rc::call_long(cfg.addr(), &cfg.token, ver, "phrase_media_upload", args) {
                eprintln!("cliente: no se pudo subir media de tarjeta {m}: {e:#}");
                failed.push(m.clone());
            }
        }
        let ok_ids: Vec<String> = up
            .saved
            .into_iter()
            .filter(|id| {
                pending
                    .iter()
                    .find(|c| c.id == *id)
                    .is_none_or(|c| cards::card_media_of(c).iter().all(|m| !failed.contains(m)))
            })
            .collect();
        uploaded_count = ok_ids.len();
        if !ok_ids.is_empty() {
            st.db
                .with(|c| cards::cards_mark_host_synced(c, &ok_ids, now))
                .map_err(|e| e.to_string())?;
        }
    }
    let mut host_msg = None;
    if uploaded_count > 0 || allow_launch {
        match rc::call_long(
            cfg.addr(),
            &cfg.token,
            ver,
            "anki_cards_flush",
            serde_json::json!({ "allowLaunch": allow_launch }),
        ) {
            Ok(v) => {
                host_msg = v.get("message").and_then(|m| m.as_str()).map(String::from);
            }
            Err(e) if allow_launch => {
                return Err(format!("Subidas a {}, pero falló el volcado a Anki: {e:#}", cfg.host_name));
            }
            Err(_) => {}
        }
    }
    Ok((uploaded_count, host_msg))
}

/// Llamado desde `anki.rs` en un PC cliente: sube las tarjetas locales al PC principal y solicita volcado a AnkiWeb.
pub fn sync_anki_cards_now(app: &AppHandle, allow_launch: bool) -> Result<(usize, String), String> {
    let st = app.state::<AppState>();
    let cfg = current(&st)?;
    let _ = probe(&cfg, false);
    let ver = version(app);
    let now = crate::saves::local_now_ms();
    let (n, host_msg) = sync_anki_cards_inner(&st, &cfg, &ver, now, allow_launch)?;
    let msg = match host_msg {
        Some(m) if n > 0 => format!("{n} tarjeta(s) subidas a {} · {m}", cfg.host_name),
        Some(m) => format!("{}: {m}", cfg.host_name),
        None if n > 0 => format!("{n} tarjeta(s) enviadas a {} para sincronizar con AnkiWeb.", cfg.host_name),
        None => format!("Cola sincronizada con {}.", cfg.host_name),
    };
    Ok((n, msg))
}

/// Nombre del PC principal al que está emparejado este cliente (o `None` en el PC principal).
pub fn host_name(app: &AppHandle) -> Option<String> {
    ClientCfg::load(&app.state::<AppState>().config_dir).map(|c| c.host_name)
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
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = with_host_failover(&cfg, |a| rc::capture(a, &cfg.token, &ver)) {
            eprintln!("cliente (captura remota): {e}");
            let _ = app.emit("capture-error", format!("No se pudo capturar en {}: {e}", cfg.host_name));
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
/// Al arrancar (o al recuperar conexión) sincroniza automáticamente las partidas de los juegos instalados aquí.
pub fn spawn_sync(app: AppHandle) {
    let _ = HANDLE.set(app.clone());
    spawn_overlay_hotkey(app.clone());
    let _ = std::thread::Builder::new().name("client-sync".into()).spawn(move || {
        std::thread::sleep(Duration::from_secs(10));
        let mut manifest_tick = 0u64;
        let mut was_online = false;
        loop {
            let st = app.state::<AppState>();
            let cfg_opt = ClientCfg::load(&st.config_dir);
            if let Some(cfg) = cfg_opt {
                let ver = version(&app);
                let online_now = probe(&cfg, !was_online).is_some();
                if online_now {
                    if !was_online || manifest_tick % 60 == 0 {
                        if let Err(e) = sync_manifest_from_host(&st, &cfg, &ver) {
                            eprintln!("cliente: no se pudo sincronizar el índice de Ludusavi: {e}");
                        }
                    }
                    if !was_online {
                        sync_all_saves_with_trigger(&app, &cfg, &ver, visor_core::saves::archive::SyncTrigger::OnConnect);
                    }
                }
                was_online = online_now;
            } else {
                was_online = false;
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
        game_id: Some(id.clone()),
        platform: list.platform,
        name: list.name,
        kind: "exe".into(),
        exe: exe.to_string_lossy().into_owned(),
        args: list.args,
        workdir,
        size_bytes: list.total as i64,
        ..Default::default()
    };
    let id_ret = id.clone();
    let app_sync = app.clone();
    client_add_game(app, state, game)
        .await
        .map_err(|e| format!("Los archivos ya están descargados en {}, pero no se pudo registrar el juego ({e}). Vuelve a pulsar «Descargar» para registrarlo sin bajar todo otra vez.", dir.display()))?;
    // Al terminar de descargar un juego, se copia su última partida desde el PC principal automáticamente.
    let id_sync = id_ret.clone();
    let _ = blocking(move || {
        let st = app_sync.state::<AppState>();
        if let Some(cfg) = ClientCfg::load(&st.config_dir) {
            let ver = version(&app_sync);
            let _ = sync_game_saves_inner(&app_sync, &cfg, &ver, &id_sync, visor_core::saves::archive::SyncTrigger::OnDownload, None);
        }
        Ok(())
    })
    .await;
    Ok(id_ret)
}

/// Para la copia en curso (lo ya bajado se aprovecha al volver a copiar).
#[tauri::command]
pub fn client_copy_cancel() {
    COPY_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

/* ------------------------------------------------------------------ */
/* Sincronización unificada de partidas entre PCs                      */
/* ------------------------------------------------------------------ */

const SAVE_SYNC_FILE: &str = "client-save-sync.json";
static SAVE_SYNC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SaveSyncEntry {
    /// Última vez (ms epoch) que local y host quedaron sincronizados.
    pub last_synced_ms: i64,
    /// `true` si hay progreso local pendiente de sincronizar con el PC principal.
    pub dirty: bool,
    /// Momento (ms epoch) desde el que está pendiente (para mostrar el tiempo sin sincronizar).
    pub dirty_since_ms: i64,
    /// Último intento (ms epoch), haya salido bien o no.
    pub last_attempt_ms: i64,
    /// `"pulled"` | `"pushed"` | `"up_to_date"` | `"pending"` | `"conflict"` | `"error"` | `"none"` | `""`.
    pub status: String,
    /// `"local_newer"` | `"host_newer"` | `"diverged"` | `""`.
    pub conflict_side: String,
    /// Motivo de conflicto: `"diverged"` | `"host_newer"` | `"local_newer"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict_reason: Option<String>,
    /// Motivo breve del último error o estado.
    pub last_error: String,
    /// Última fecha conocida de copia en el PC principal (`X-Visor-Save-Created`).
    pub host_created_ms: i64,
    /// Huella SHA-256 de la última copia sincronizada (legacy).
    pub last_fingerprint: String,
    /// Huella de contenido común de la última sincronización exitosa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_content_fp: Option<String>,
    /// Última huella de contenido vista en el host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_content_fp: Option<String>,
    /// Última huella de contenido local calculada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_content_fp: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SyncResolution {
    /// Usar copia de este PC y subir (`force=true` al host).
    Push,
    /// Usar copia del Host y restaurar aquí.
    Pull,
    /// Guardar respaldo manual fijado del estado local ("Conflicto PC cliente") antes de aplicar Pull.
    KeepBoth,
    /// Equivalente explícito a KeepBoth + Pull.
    KeepBothPull,
    /// Guardar respaldo manual fijado del estado del host ("Conflicto PC principal") antes de aplicar Push.
    KeepBothPush,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SaveSyncStore {
    pub host_id: String,
    pub last_global_sync_ms: i64,
    pub games: std::collections::BTreeMap<String, SaveSyncEntry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSyncResult {
    /// `pulled` | `pushed` | `up_to_date` | `none` | `pending` | `conflict`
    pub status: String,
    /// `local_newer` | `host_newer` | `diverged` | `""`
    pub conflict_side: String,
    /// `diverged` | `host_newer` | `local_newer` | `""`
    pub conflict_reason: String,
    pub files: usize,
    pub registry: usize,
    pub newest_host_ms: i64,
    pub newest_local_ms: i64,
    pub game_running: bool,
    pub host_name: String,
    pub message: String,
    pub synced_ms: i64,
    pub dirty_since_ms: i64,
}

struct TempFileGuard(PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn save_sync_load_unlocked(dir: &Path, host_id: &str) -> SaveSyncStore {
    let parsed: SaveSyncStore = std::fs::read_to_string(dir.join(SAVE_SYNC_FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if !host_id.is_empty() && !parsed.host_id.is_empty() && parsed.host_id != host_id {
        return SaveSyncStore { host_id: host_id.to_string(), ..Default::default() };
    }
    SaveSyncStore {
        host_id: if host_id.is_empty() { parsed.host_id } else { host_id.to_string() },
        last_global_sync_ms: parsed.last_global_sync_ms,
        games: parsed.games,
    }
}

fn save_sync_update(app: &AppHandle, host_id: &str, f: impl FnOnce(&mut SaveSyncStore)) -> SaveSyncStore {
    let dir = app.state::<AppState>().config_dir.clone();
    let store = {
        let _g = SAVE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = save_sync_load_unlocked(&dir, host_id);
        f(&mut s);
        if let Ok(json) = serde_json::to_vec_pretty(&s) {
            let _ = write_atomic(&dir.join(SAVE_SYNC_FILE), &json);
        }
        s
    };
    let _ = app.emit("client-save-sync", &store);
    store
}

fn save_sync_entry(dir: &Path, host_id: &str, id: &str) -> SaveSyncEntry {
    let _g = SAVE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    save_sync_load_unlocked(dir, host_id).games.remove(id).unwrap_or_default()
}

const CLIENT_MANIFEST_META_FILE: &str = "client-ludusavi-meta.json";
const CLIENT_MANIFEST_REFRESH_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ClientManifestMeta {
    etag: Option<String>,
    fetched_ms: i64,
}

fn ensure_client_manifest(app: &AppHandle, cfg: &ClientCfg, ver: &str) {
    let st = app.state::<AppState>();
    let now = crate::saves::local_now_ms();
    let meta_path = st.cache_dir.join(CLIENT_MANIFEST_META_FILE);
    let client_meta: Option<ClientManifestMeta> = std::fs::read_to_string(&meta_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok());
    let has = crate::saves::has_manifest(&st);
    let stale = match client_meta {
        None => true,
        Some(m) => now.saturating_sub(m.fetched_ms) >= CLIENT_MANIFEST_REFRESH_MS,
    };
    if !has || stale {
        if sync_manifest_from_host(&st, cfg, ver).is_ok() {
            let etag = visor_core::saves::manifest::load_meta(&st.cache_dir).and_then(|m| m.etag);
            let _ = std::fs::create_dir_all(&st.cache_dir);
            if let Ok(json) = serde_json::to_vec_pretty(&ClientManifestMeta { etag, fetched_ms: now }) {
                let _ = write_atomic(&meta_path, &json);
            }
        }
    }
}

/// Marca el juego como `dirty` de forma síncrona antes de lanzar el proceso en un PC cliente,
/// para no perder el estado pendiente si Windows se cierra abruptamente o hay un corte de luz.
pub fn mark_dirty_on_launch(app: &AppHandle, game_id: &str) {
    let st = app.state::<AppState>();
    let Some(cfg) = ClientCfg::load(&st.config_dir) else { return };
    let now = crate::saves::local_now_ms();
    save_sync_update(app, &cfg.host_id, |s| {
        let e = s.games.entry(game_id.to_string()).or_default();
        e.dirty = true;
        if e.dirty_since_ms <= 0 {
            e.dirty_since_ms = now;
        }
    });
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

fn record_sync_pending(app: &AppHandle, host_id: &str, id: &str, status: &str, reason: &str, mark_dirty: bool, fallback_since_ms: i64) {
    let now = crate::saves::local_now_ms();
    save_sync_update(app, host_id, |s| {
        let e = s.games.entry(id.to_string()).or_default();
        if mark_dirty {
            e.dirty = true;
            if e.dirty_since_ms <= 0 {
                e.dirty_since_ms = if fallback_since_ms > 0 { fallback_since_ms } else { now };
            }
        }
        e.last_attempt_ms = now;
        e.status = status.to_string();
        e.conflict_side.clear();
        e.last_error = reason.to_string();
    });
}

fn local_save_stats(state: &AppState, game: &visor_core::games::Game) -> (bool, i64, Vec<(String, visor_core::saves::LocKind)>) {
    let det = crate::saves::local_detect(state, game);
    let active: Vec<_> = det.locs.iter().filter(|l| l.enabled && l.exists).collect();
    let local_exists = !active.is_empty() && active.iter().any(|l| l.files > 0 || l.kind == visor_core::saves::LocKind::Registry);
    let local_newest_ms = active.iter().map(|l| l.modified_ms).max().unwrap_or(0);
    let enabled = det
        .locs
        .iter()
        .filter(|l| l.enabled && l.exists)
        .map(|l| (l.path.clone(), l.kind))
        .collect();
    (local_exists, local_newest_ms, enabled)
}

fn create_local_zip(
    saves_root: &Path,
    cache_dir: &Path,
    game: &visor_core::games::Game,
    locs: &[(String, visor_core::saves::LocKind)],
) -> Result<visor_core::saves::archive::SaveCopy, String> {
    let dir = visor_core::saves::archive::game_dir(saves_root, &game.id, &game.name);
    if let Ok(Some(cur_cfp)) = visor_core::saves::archive::current_content_fingerprint(locs, cache_dir) {
        if let Some(existing) = visor_core::saves::archive::find_copy_by_content_fp(&dir, &cur_cfp) {
            return Ok(existing);
        }
    }
    let stp = crate::saves::local_stamp();
    let env = crate::saves::sys_env();
    let gdir = crate::saves::game_dir_of(game);
    let req = visor_core::saves::archive::CopyReq {
        dir: &dir,
        game_id: &game.id,
        game_name: &game.name,
        locs,
        kind: visor_core::saves::archive::CopyKind::Auto,
        now_ms: crate::saves::local_now_ms(),
        stamp: &stp,
        skip_if_same: true,
    };
    let opts = visor_core::saves::archive::CopyOptions {
        exclusions: &[],
        zstd: true,
        env: Some(&env),
        game_dir: gdir.as_deref(),
    };
    match visor_core::saves::archive::create_with_options(&req, &opts).map_err(|e| format!("{e:#}"))? {
        Some(c) => {
            visor_core::saves::archive::prune(&dir, visor_core::saves::archive::KEEP_AUTO);
            Ok(c)
        }
        None => visor_core::saves::archive::active_copy(&dir, None)
            .ok_or_else(|| "Las ubicaciones locales están vacías: no hay partida que sincronizar".to_string()),
    }
}

fn sync_game_saves_inner(
    app: &AppHandle,
    cfg: &ClientCfg,
    ver: &str,
    id: &str,
    trigger: visor_core::saves::archive::SyncTrigger,
    resolution: Option<SyncResolution>,
) -> Result<SaveSyncResult, String> {
    use visor_core::saves::archive::{self, SyncAction, SyncState3Way, SyncTrigger};

    let st = app.state::<AppState>();
    let host_name = cfg.host_name.clone();
    let host_id = cfg.host_id.clone();
    let now = crate::saves::local_now_ms();
    if st.active.lock().unwrap().as_ref().is_some_and(|a| a.id == id) {
        return Err("Cierra el juego en este equipo antes de sincronizar sus partidas".into());
    }
    let game = local_game_by_id(&st, id)?;
    ensure_client_manifest(app, cfg, ver);
    let (local_exists, local_newest_base, enabled_locs) = local_save_stats(&st, &game);
    let here = crate::saves::local_here_locs(&st, &game);
    let entry = save_sync_entry(&st.config_dir, &host_id, id);
    let saves_root = crate::saves::saves_root(&st);
    let cache_dir = st.cache_dir.clone();

    let key = visor_core::catalog::sha256_bytes(id.as_bytes());
    let sync_tmp_dir = cache_dir.join("save-sync");
    let tmp_zip = sync_tmp_dir.join(format!("sync-{}.zip", &key[..16]));
    let _guard = TempFileGuard(tmp_zip.clone());

    // Huella de contenido local actual (inmune a mtime/DOS).
    let local_content_fp = if local_exists && !enabled_locs.is_empty() {
        archive::current_content_fingerprint(&enabled_locs, &sync_tmp_dir).ok().flatten()
    } else {
        None
    };

    // 1. Consultar metadatos ligeros del host (si el host es antiguo, ya deja el .zip en `tmp_zip`).
    let meta = match with_host_failover_val(cfg, |addr| rc::fetch_save_latest_meta(addr, &cfg.token, ver, id, &tmp_zip)) {
        Ok(m) => m,
        Err(e) => {
            let mark_dirty = entry.dirty || matches!(trigger, SyncTrigger::AfterSession);
            record_sync_pending(app, &host_id, id, "pending", &e, mark_dirty, local_newest_base.max(now));
            return Err(e);
        }
    };

    let (host_exists, host_created_ms, host_fp_meta, host_cfp_meta, mut has_host_zip) = match meta {
        Some(m) => (true, m.created_ms, m.fingerprint, m.content_fingerprint, m.downloaded),
        None => (false, 0, String::new(), String::new(), false),
    };

    // Camino rápido en conexión automática cuando no hay cambios locales pendientes ni cambios en el host.
    if matches!(trigger, SyncTrigger::OnConnect)
        && resolution.is_none()
        && !entry.dirty
        && host_exists
        && local_exists
        && entry.status != "conflict"
        && entry.status != "pending"
    {
        let same_content = !host_cfp_meta.is_empty() && local_content_fp.as_deref() == Some(host_cfp_meta.as_str());
        let same_fp = !host_fp_meta.is_empty() && !entry.last_fingerprint.is_empty() && host_fp_meta == entry.last_fingerprint;
        let same_created = host_created_ms > 0 && host_created_ms == entry.host_created_ms && local_newest_base <= host_created_ms + 2000;
        if same_content || same_fp || same_created {
            save_sync_update(app, &host_id, |s| {
                s.last_global_sync_ms = now;
                let e = s.games.entry(id.to_string()).or_default();
                e.last_synced_ms = now;
                e.last_attempt_ms = now;
                e.dirty = false;
                e.dirty_since_ms = 0;
                e.status = "up_to_date".into();
                e.conflict_side.clear();
                e.conflict_reason = None;
                e.last_error.clear();
                e.host_created_ms = host_created_ms;
                if !host_fp_meta.is_empty() {
                    e.last_fingerprint = host_fp_meta.clone();
                }
                if !host_cfp_meta.is_empty() {
                    e.base_content_fp = Some(host_cfp_meta.clone());
                    e.host_content_fp = Some(host_cfp_meta.clone());
                }
                if let Some(ref lcfp) = local_content_fp {
                    e.local_content_fp = Some(lcfp.clone());
                }
            });
            return Ok(SaveSyncResult {
                status: "up_to_date".into(),
                conflict_side: String::new(),
                conflict_reason: String::new(),
                files: 0,
                registry: 0,
                newest_host_ms: host_created_ms,
                newest_local_ms: local_newest_base,
                game_running: false,
                host_name,
                message: "Partida al día".into(),
                synced_ms: now,
                dirty_since_ms: 0,
            });
        }
    }

    // 2. Si existe copia en el host y la necesitamos (comparar, bajar o conservar copia del host en KeepBothPush), descargarla.
    let mut host_newest_ms = host_created_ms;
    let mut local_newest_ms = local_newest_base;
    let mut host_fp = host_fp_meta;
    let mut host_cfp = host_cfp_meta;
    let mut plan_opt: Option<archive::ImportPlan> = None;

    let skip_download = resolution == Some(SyncResolution::Push)
        || (matches!(trigger, SyncTrigger::AfterSession) && entry.last_fingerprint.is_empty() && !host_exists);
    if host_exists && !has_host_zip && !skip_download {
        match with_host_failover_val(cfg, |addr| rc::download_save_latest_fps(addr, &cfg.token, ver, id, &tmp_zip)) {
            Ok((_c_ms, _files, fp, cfp)) => {
                has_host_zip = true;
                if !fp.is_empty() {
                    host_fp = fp;
                }
                if !cfp.is_empty() {
                    host_cfp = cfp;
                }
            }
            Err(e) => {
                let mark_dirty = entry.dirty || matches!(trigger, SyncTrigger::AfterSession);
                record_sync_pending(app, &host_id, id, "pending", &e, mark_dirty, local_newest_base.max(now));
                return Err(e);
            }
        }
    }

    if has_host_zip {
        let env = crate::saves::sys_env();
        let gdir = crate::saves::game_dir_of(&game);
        match archive::plan_import_with_env(&tmp_zip, &here, Some(&env), gdir.as_deref()) {
            Ok(p) => {
                host_newest_ms = p.newest_copy_ms;
                local_newest_ms = local_newest_ms.max(p.newest_local_ms);
                if host_fp.is_empty() || host_cfp.is_empty() {
                    if let Some((fp, cfp)) = archive::manifest_fingerprints(&tmp_zip) {
                        if host_fp.is_empty() {
                            host_fp = fp;
                        }
                        if host_cfp.is_empty() {
                            host_cfp = cfp.unwrap_or_default();
                        }
                    }
                }
                plan_opt = Some(p);
            }
            Err(e) => {
                let msg = format!("{e:#}");
                record_sync_pending(app, &host_id, id, "error", &msg, entry.dirty, local_newest_base.max(now));
                return Err(msg);
            }
        }
    }

    // 3. Decidir acción con máquina 3-way (o usar la resolución explícita del usuario).
    let (action, forced) = match resolution {
        Some(SyncResolution::Pull | SyncResolution::KeepBoth | SyncResolution::KeepBothPull) => (SyncAction::Pull, true),
        Some(SyncResolution::Push | SyncResolution::KeepBothPush) => (SyncAction::Push, true),
        None => {
            let eff_host_fp = if !host_cfp.is_empty() {
                Some(host_cfp.as_str())
            } else if !host_fp.is_empty() {
                Some(host_fp.as_str())
            } else {
                None
            };
            let eff_base_fp = entry.base_content_fp.as_deref();
            let eff_local_fp = local_content_fp.as_deref();
            (
                archive::decide_sync_3way(SyncState3Way {
                    trigger,
                    local_exists,
                    host_exists,
                    local_dirty: entry.dirty,
                    base_fp: eff_base_fp,
                    local_fp: eff_local_fp,
                    host_fp: eff_host_fp,
                    local_newest_ms,
                    host_newest_ms,
                    host_created_ms,
                    last_host_created_ms: entry.host_created_ms,
                }),
                false,
            )
        }
    };

    // En KeepBoth / KeepBothPull: guardar respaldo manual fijado del estado local antes de aplicar Pull.
    if matches!(resolution, Some(SyncResolution::KeepBoth | SyncResolution::KeepBothPull)) && !enabled_locs.is_empty() {
        let dir = archive::game_dir(&saves_root, &game.id, &game.name);
        let stp = crate::saves::local_stamp();
        let req = archive::CopyReq {
            dir: &dir,
            game_id: &game.id,
            game_name: &game.name,
            locs: &enabled_locs,
            kind: archive::CopyKind::Manual,
            now_ms: now,
            stamp: &stp,
            skip_if_same: false,
        };
        if let Ok(Some(c)) = archive::create(&req) {
            let _ = archive::set_meta(&dir, Path::new(&c.file), Some("Conflicto PC cliente"), Some(true));
        }
    }

    // En KeepBothPush: guardar copia del host como respaldo manual fijado antes de subir la copia local.
    if resolution == Some(SyncResolution::KeepBothPush) && has_host_zip && tmp_zip.is_file() {
        let dir = archive::game_dir(&saves_root, &game.id, &game.name);
        if std::fs::create_dir_all(&dir).is_ok() {
            let stp = crate::saves::local_stamp();
            let mut name = format!("{stp}-manual.zip");
            let mut n = 2;
            while dir.join(&name).exists() {
                name = format!("{stp}-manual-{n}.zip");
                n += 1;
            }
            let dest = dir.join(&name);
            if std::fs::copy(&tmp_zip, &dest).is_ok() {
                let _ = archive::set_meta(&dir, &dest, Some("Conflicto PC principal"), Some(true));
            }
        }
    }

    match action {
        SyncAction::Noop => {
            save_sync_update(app, &host_id, |s| {
                let e = s.games.entry(id.to_string()).or_default();
                e.last_attempt_ms = now;
                if e.status.is_empty() {
                    e.status = "none".into();
                }
                e.last_error.clear();
                e.conflict_side.clear();
                e.conflict_reason = None;
            });
            Ok(SaveSyncResult {
                status: "none".into(),
                conflict_side: String::new(),
                conflict_reason: String::new(),
                files: 0,
                registry: 0,
                newest_host_ms: 0,
                newest_local_ms: 0,
                game_running: false,
                host_name: host_name.clone(),
                message: format!("No hay partidas guardadas todavía en {host_name} ni en este equipo"),
                synced_ms: entry.last_synced_ms,
                dirty_since_ms: 0,
            })
        }
        SyncAction::MarkSynced => {
            let synced_cfp = (!host_cfp.is_empty()).then(|| host_cfp.clone()).or_else(|| local_content_fp.clone());
            save_sync_update(app, &host_id, |s| {
                s.last_global_sync_ms = now;
                let e = s.games.entry(id.to_string()).or_default();
                e.last_synced_ms = now;
                e.last_attempt_ms = now;
                e.dirty = false;
                e.dirty_since_ms = 0;
                e.status = "up_to_date".into();
                e.conflict_side.clear();
                e.conflict_reason = None;
                e.last_error.clear();
                if host_created_ms > 0 {
                    e.host_created_ms = host_created_ms;
                }
                if !host_fp.is_empty() {
                    e.last_fingerprint = host_fp.clone();
                }
                if let Some(ref cfp) = synced_cfp {
                    e.base_content_fp = Some(cfp.clone());
                    e.host_content_fp = Some(cfp.clone());
                    e.local_content_fp = Some(cfp.clone());
                }
            });
            Ok(SaveSyncResult {
                status: "up_to_date".into(),
                conflict_side: String::new(),
                conflict_reason: String::new(),
                files: plan_opt.as_ref().map(|p| p.files).unwrap_or(0),
                registry: 0,
                newest_host_ms: host_newest_ms,
                newest_local_ms: local_newest_ms,
                game_running: false,
                host_name,
                message: "La partida ya está sincronizada".into(),
                synced_ms: now,
                dirty_since_ms: 0,
            })
        }
        SyncAction::Pull => {
            let Some(plan) = plan_opt else {
                return Err("No hay copia disponible en el PC principal para sincronizar".into());
            };
            let can_map = plan.locs.iter().any(|l| l.mapped);
            if !can_map {
                let msg = "No se detectó dónde guarda este juego en este equipo. Añade la carpeta local en Partidas › Dónde guarda.".to_string();
                record_sync_pending(app, &host_id, id, "error", &msg, entry.dirty, local_newest_ms.max(now));
                return Err(msg);
            }
            let dir = archive::game_dir(&saves_root, &game.id, &game.name);
            let env = crate::saves::sys_env();
            let gdir = crate::saves::game_dir_of(&game);
            let rep = archive::restore_import_with_env(&tmp_zip, &dir, &here, now, &crate::saves::local_stamp(), true, Some(&env), gdir.as_deref())
                .map_err(|e| format!("{e:#}"))?;
            let synced_cfp = (!host_cfp.is_empty()).then(|| host_cfp.clone()).or_else(|| {
                let (_, _, locs_after) = local_save_stats(&st, &game);
                archive::current_content_fingerprint(&locs_after, &sync_tmp_dir).ok().flatten()
            });
            save_sync_update(app, &host_id, |s| {
                s.last_global_sync_ms = now;
                let e = s.games.entry(id.to_string()).or_default();
                e.last_synced_ms = now;
                e.last_attempt_ms = now;
                e.dirty = false;
                e.dirty_since_ms = 0;
                e.status = "pulled".into();
                e.conflict_side.clear();
                e.conflict_reason = None;
                e.last_error.clear();
                if host_created_ms > 0 {
                    e.host_created_ms = host_created_ms;
                }
                if !host_fp.is_empty() {
                    e.last_fingerprint = host_fp.clone();
                }
                if let Some(ref cfp) = synced_cfp {
                    e.base_content_fp = Some(cfp.clone());
                    e.host_content_fp = Some(cfp.clone());
                    e.local_content_fp = Some(cfp.clone());
                }
            });
            let msg = if rep.registry > 0 && rep.files > 0 {
                format!("Partida sincronizada desde {host_name} ({} archivos y {} claves)", rep.files, rep.registry)
            } else if rep.registry > 0 {
                format!("Partida sincronizada desde {host_name} ({} claves)", rep.registry)
            } else {
                format!("Partida sincronizada desde {host_name} ({} archivos)", rep.files)
            };
            Ok(SaveSyncResult {
                status: "pulled".into(),
                conflict_side: String::new(),
                conflict_reason: String::new(),
                files: rep.files,
                registry: rep.registry,
                newest_host_ms: host_newest_ms,
                newest_local_ms: local_newest_ms,
                game_running: false,
                host_name,
                message: msg,
                synced_ms: now,
                dirty_since_ms: 0,
            })
        }
        SyncAction::Push => {
            if enabled_locs.is_empty() {
                let msg = "No hay partidas guardadas de este juego en este equipo".to_string();
                record_sync_pending(app, &host_id, id, "error", &msg, false, 0);
                return Err(msg);
            }
            let copy = create_local_zip(&saves_root, &sync_tmp_dir, &game, &enabled_locs)?;
            let copy_path = PathBuf::from(&copy.file);
            let (local_fp, local_cfp_zip) = archive::manifest_fingerprints(&copy_path).unwrap_or_default();
            let final_cfp = local_cfp_zip.or(local_content_fp);
            let res = match with_host_failover_val(cfg, |addr| rc::upload_save_file(addr, &cfg.token, ver, id, &copy_path, true, forced)) {
                Ok(v) => v,
                Err(e) => {
                    record_sync_pending(app, &host_id, id, "pending", &e, true, local_newest_ms.max(now));
                    return Err(e);
                }
            };
            let host_newer = res["hostNewer"].as_bool().unwrap_or(false);
            let restored = res["restored"].as_bool().unwrap_or(false);
            let game_running = res["gameRunning"].as_bool().unwrap_or(false);
            let files = res["files"].as_u64().unwrap_or(copy.files as u64) as usize;
            let registry = res["registry"].as_u64().unwrap_or(0) as usize;
            let res_host_ms = res["newestHostMs"].as_i64().unwrap_or(host_newest_ms);
            let res_local_ms = res["newestClientMs"].as_i64().unwrap_or(local_newest_ms.max(copy.created_ms));
            if host_newer {
                let since = if entry.dirty_since_ms > 0 { entry.dirty_since_ms } else { res_local_ms.max(now) };
                let msg = format!("La partida de {host_name} es más reciente");
                save_sync_update(app, &host_id, |s| {
                    let e = s.games.entry(id.to_string()).or_default();
                    e.dirty = true;
                    e.dirty_since_ms = since;
                    e.last_attempt_ms = now;
                    e.status = "conflict".into();
                    e.conflict_side = "host_newer".into();
                    e.conflict_reason = Some("host_newer".into());
                    e.last_error = msg.clone();
                    if !host_cfp.is_empty() {
                        e.host_content_fp = Some(host_cfp.clone());
                    }
                    if let Some(ref cfp) = final_cfp {
                        e.local_content_fp = Some(cfp.clone());
                    }
                });
                return Ok(SaveSyncResult {
                    status: "conflict".into(),
                    conflict_side: "host_newer".into(),
                    conflict_reason: "host_newer".into(),
                    files,
                    registry,
                    newest_host_ms: res_host_ms,
                    newest_local_ms: res_local_ms,
                    game_running: false,
                    host_name,
                    message: msg,
                    synced_ms: entry.last_synced_ms,
                    dirty_since_ms: since,
                });
            }
            if game_running {
                let since = if entry.dirty_since_ms > 0 { entry.dirty_since_ms } else { now };
                let msg = format!("El juego está abierto en {host_name}: se aplicará al cerrarlo");
                save_sync_update(app, &host_id, |s| {
                    let e = s.games.entry(id.to_string()).or_default();
                    e.dirty = true;
                    e.dirty_since_ms = since;
                    e.last_attempt_ms = now;
                    e.status = "pending".into();
                    e.conflict_side.clear();
                    e.conflict_reason = None;
                    e.last_error = msg.clone();
                });
                return Ok(SaveSyncResult {
                    status: "pending".into(),
                    conflict_side: String::new(),
                    conflict_reason: String::new(),
                    files,
                    registry,
                    newest_host_ms: res_host_ms,
                    newest_local_ms: res_local_ms,
                    game_running: true,
                    host_name,
                    message: msg,
                    synced_ms: entry.last_synced_ms,
                    dirty_since_ms: since,
                });
            }
            save_sync_update(app, &host_id, |s| {
                s.last_global_sync_ms = now;
                let e = s.games.entry(id.to_string()).or_default();
                e.last_synced_ms = now;
                e.last_attempt_ms = now;
                e.dirty = false;
                e.dirty_since_ms = 0;
                e.status = "pushed".into();
                e.conflict_side.clear();
                e.conflict_reason = None;
                e.last_error.clear();
                e.host_created_ms = now;
                if !local_fp.is_empty() {
                    e.last_fingerprint = local_fp.clone();
                }
                if let Some(ref cfp) = final_cfp {
                    e.base_content_fp = Some(cfp.clone());
                    e.host_content_fp = Some(cfp.clone());
                    e.local_content_fp = Some(cfp.clone());
                }
            });
            let msg = res["message"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| {
                    if restored && registry > 0 {
                        format!("Partida sincronizada con {host_name} ({files} archivos y {registry} claves)")
                    } else if restored {
                        format!("Partida sincronizada con {host_name} ({files} archivos)")
                    } else {
                        format!("Copia guardada en {host_name}")
                    }
                });
            Ok(SaveSyncResult {
                status: "pushed".into(),
                conflict_side: String::new(),
                conflict_reason: String::new(),
                files,
                registry,
                newest_host_ms: res_host_ms,
                newest_local_ms: res_local_ms,
                game_running: false,
                host_name,
                message: msg,
                synced_ms: now,
                dirty_since_ms: 0,
            })
        }
        SyncAction::ConflictLocalNewer => {
            let since = if entry.dirty_since_ms > 0 { entry.dirty_since_ms } else { local_newest_ms.max(now) };
            let msg = format!("La partida de este equipo es más reciente que la de {host_name}");
            save_sync_update(app, &host_id, |s| {
                let e = s.games.entry(id.to_string()).or_default();
                e.dirty = true;
                e.dirty_since_ms = since;
                e.last_attempt_ms = now;
                e.status = "conflict".into();
                e.conflict_side = "local_newer".into();
                e.conflict_reason = Some("local_newer".into());
                e.last_error = msg.clone();
                if !host_cfp.is_empty() {
                    e.host_content_fp = Some(host_cfp.clone());
                }
                if let Some(ref cfp) = local_content_fp {
                    e.local_content_fp = Some(cfp.clone());
                }
            });
            Ok(SaveSyncResult {
                status: "conflict".into(),
                conflict_side: "local_newer".into(),
                conflict_reason: "local_newer".into(),
                files: plan_opt.as_ref().map(|p| p.files).unwrap_or(0),
                registry: 0,
                newest_host_ms: host_newest_ms,
                newest_local_ms: local_newest_ms,
                game_running: false,
                host_name,
                message: msg,
                synced_ms: entry.last_synced_ms,
                dirty_since_ms: since,
            })
        }
        SyncAction::ConflictHostNewer => {
            let since = if entry.dirty_since_ms > 0 { entry.dirty_since_ms } else { local_newest_ms.max(now) };
            let msg = format!("La partida de {host_name} también cambió y es más reciente");
            save_sync_update(app, &host_id, |s| {
                let e = s.games.entry(id.to_string()).or_default();
                e.dirty = true;
                e.dirty_since_ms = since;
                e.last_attempt_ms = now;
                e.status = "conflict".into();
                e.conflict_side = "host_newer".into();
                e.conflict_reason = Some("host_newer".into());
                e.last_error = msg.clone();
                if !host_cfp.is_empty() {
                    e.host_content_fp = Some(host_cfp.clone());
                }
                if let Some(ref cfp) = local_content_fp {
                    e.local_content_fp = Some(cfp.clone());
                }
            });
            Ok(SaveSyncResult {
                status: "conflict".into(),
                conflict_side: "host_newer".into(),
                conflict_reason: "host_newer".into(),
                files: plan_opt.as_ref().map(|p| p.files).unwrap_or(0),
                registry: 0,
                newest_host_ms: host_newest_ms,
                newest_local_ms: local_newest_ms,
                game_running: false,
                host_name,
                message: msg,
                synced_ms: entry.last_synced_ms,
                dirty_since_ms: since,
            })
        }
        SyncAction::ConflictDiverged => {
            let since = if entry.dirty_since_ms > 0 { entry.dirty_since_ms } else { local_newest_ms.max(now) };
            let msg = format!("Las partidas de este equipo y de {host_name} cambiaron por separado");
            save_sync_update(app, &host_id, |s| {
                let e = s.games.entry(id.to_string()).or_default();
                e.dirty = true;
                e.dirty_since_ms = since;
                e.last_attempt_ms = now;
                e.status = "conflict".into();
                e.conflict_side = "diverged".into();
                e.conflict_reason = Some("diverged".into());
                e.last_error = msg.clone();
                if !host_cfp.is_empty() {
                    e.host_content_fp = Some(host_cfp.clone());
                }
                if let Some(ref cfp) = local_content_fp {
                    e.local_content_fp = Some(cfp.clone());
                }
            });
            Ok(SaveSyncResult {
                status: "conflict".into(),
                conflict_side: "diverged".into(),
                conflict_reason: "diverged".into(),
                files: plan_opt.as_ref().map(|p| p.files).unwrap_or(0),
                registry: 0,
                newest_host_ms: host_newest_ms,
                newest_local_ms: local_newest_ms,
                game_running: false,
                host_name,
                message: msg,
                synced_ms: entry.last_synced_ms,
                dirty_since_ms: since,
            })
        }
    }
}

fn sync_pending_saves(app: &AppHandle, cfg: &ClientCfg, ver: &str) -> usize {
    let st = app.state::<AppState>();
    let ids: Vec<String> = {
        let _g = SAVE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        save_sync_load_unlocked(&st.config_dir, &cfg.host_id)
            .games
            .into_iter()
            .filter(|(_, e)| e.dirty && e.status != "conflict")
            .map(|(id, _)| id)
            .collect()
    };
    let mut done = 0usize;
    for id in ids {
        if let Ok(r) = sync_game_saves_inner(app, cfg, ver, &id, visor_core::saves::archive::SyncTrigger::OnConnect, None) {
            if matches!(r.status.as_str(), "pulled" | "pushed" | "up_to_date") {
                done += 1;
            }
        }
    }
    done
}

fn sync_all_saves_with_trigger(app: &AppHandle, cfg: &ClientCfg, ver: &str, trigger: visor_core::saves::archive::SyncTrigger) -> Vec<SaveSyncResult> {
    let st = app.state::<AppState>();
    let games: Vec<_> = match st.db.with(visor_core::db::data::manual_load) {
        Ok(list) => list.into_iter().filter(|g| g.kind == "exe" || g.kind == "emulator").collect(),
        Err(_) => return Vec::new(),
    };
    if games.is_empty() {
        return Vec::new();
    }
    // 1 peticion HTTP en lote para toda la biblioteca: solo sincronizamos los juegos que realmente difieran.
    let ids: Vec<String> = games.iter().map(|g| g.id.clone()).collect();
    let summary_opt = with_host_failover_val(cfg, |addr| rc::fetch_saves_summary(addr, &cfg.token, ver, &ids)).ok();
    let mut results = Vec::new();
    for g in games {
        if let Some(ref summary) = summary_opt {
            if let Some(item) = summary.get(&g.id) {
                let entry = save_sync_entry(&st.config_dir, &cfg.host_id, &g.id);
                let unchanged_remote = item.exists
                    && !entry.dirty
                    && entry.status != "conflict"
                    && entry.status != "pending"
                    && ((!item.content_fingerprint.is_empty()
                        && entry.base_content_fp.as_deref() == Some(item.content_fingerprint.as_str()))
                        || (!item.fingerprint.is_empty() && entry.last_fingerprint == item.fingerprint));
                if unchanged_remote {
                    continue;
                }
            }
        }
        if let Ok(r) = sync_game_saves_inner(app, cfg, ver, &g.id, trigger, None) {
            results.push(r);
        }
    }
    results
}

/// Se ejecuta en segundo plano al cerrar un juego en una librería secundaria (PC cliente):
/// intenta sincronizar la partida de inmediato y, si no puede, deja constancia para mostrar el tiempo sin sincronizar.
pub fn after_local_session(app: &AppHandle, game: &visor_core::games::Game) {
    let st = app.state::<AppState>();
    let Some(cfg) = ClientCfg::load(&st.config_dir) else { return };
    let ver = version(app);
    let app = app.clone();
    let game = game.clone();
    let job = crate::saves::begin_save_job();
    std::thread::spawn(move || {
        let _job = job;
        let st = app.state::<AppState>();
        let (has_local, newest_ms, locs) = local_save_stats(&st, &game);
        if has_local || !locs.is_empty() {
            // Si no hubo cambios reales respecto a base_content_fp, limpiar dirty sin molestar.
            let prev = save_sync_entry(&st.config_dir, &cfg.host_id, &game.id);
            let sync_tmp = st.cache_dir.join("save-sync");
            let current_fp = visor_core::saves::archive::current_content_fingerprint(&locs, &sync_tmp).ok().flatten();
            if let (Some(base), Some(cur)) = (prev.base_content_fp.as_deref(), current_fp.as_deref()) {
                if base == cur {
                    save_sync_update(&app, &cfg.host_id, |s| {
                        let e = s.games.entry(game.id.clone()).or_default();
                        e.dirty = false;
                        e.dirty_since_ms = 0;
                        if e.status == "pending" || e.status.is_empty() {
                            e.status = "up_to_date".into();
                        }
                        e.last_error.clear();
                    });
                    let _ = sync_once(&app);
                    return;
                }
            }
            let now = crate::saves::local_now_ms();
            save_sync_update(&app, &cfg.host_id, |s| {
                let e = s.games.entry(game.id.clone()).or_default();
                e.dirty = true;
                if e.dirty_since_ms <= 0 {
                    e.dirty_since_ms = if newest_ms > 0 { newest_ms.min(now) } else { now };
                }
                e.status = "pending".into();
                e.last_error = format!("Sincronizando con {}…", cfg.host_name);
            });
            let _ = sync_game_saves_inner(&app, &cfg, &ver, &game.id, visor_core::saves::archive::SyncTrigger::AfterSession, None);
        } else {
            // El juego se abrió y cerró sin partidas locales: limpiar el dirty preventivo de lanzamiento.
            save_sync_update(&app, &cfg.host_id, |s| {
                if let Some(e) = s.games.get_mut(&game.id) {
                    if e.status != "conflict" && e.status != "pending" {
                        e.dirty = false;
                        e.dirty_since_ms = 0;
                    }
                }
            });
        }
        let _ = sync_once(&app);
    });
}

/// Sincroniza de forma unificada la partida de un juego con el PC principal.
/// Acepta `resolution` explícita (`push` / `pull` / `keep_both` / `keep_both_pull` / `keep_both_push`)
/// o el parámetro legacy `force: true`.
#[tauri::command]
pub async fn client_sync_save(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    force: Option<bool>,
    resolution: Option<SyncResolution>,
) -> Result<SaveSyncResult, String> {
    let cfg = current(&state)?;
    let ver = version(&app);
    let eff_res = resolution.or_else(|| {
        if force.unwrap_or(false) {
            let e = save_sync_entry(&state.config_dir, &cfg.host_id, &id);
            match e.conflict_side.as_str() {
                "local_newer" => Some(SyncResolution::Push),
                "host_newer" => Some(SyncResolution::Pull),
                _ => None,
            }
        } else {
            None
        }
    });
    let app_bg = app.clone();
    blocking(move || sync_game_saves_inner(&app_bg, &cfg, &ver, &id, visor_core::saves::archive::SyncTrigger::Manual, eff_res)).await
}

/// Sincroniza las partidas de todos los juegos instalados en este equipo (al conectar o reconectar).
#[tauri::command]
pub async fn client_sync_all_saves(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<SaveSyncResult>, String> {
    let cfg = current(&state)?;
    let ver = version(&app);
    let app_bg = app.clone();
    blocking(move || Ok(sync_all_saves_with_trigger(&app_bg, &cfg, &ver, visor_core::saves::archive::SyncTrigger::OnConnect))).await
}

/// Estado local persistido de la sincronización de partidas (para mostrar tiempo sin sincronizar en la interfaz).
#[tauri::command]
pub fn client_save_sync_status(state: State<'_, AppState>) -> SaveSyncStore {
    let host_id = ClientCfg::load(&state.config_dir).map(|c| c.host_id).unwrap_or_default();
    let _g = SAVE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    save_sync_load_unlocked(&state.config_dir, &host_id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSavesSummary {
    pub has_files: bool,
    pub locs: usize,
    pub files: usize,
    pub modified_ms: i64,
    pub content_fingerprint: Option<String>,
}

/// Resumen rápido de las partidas locales de un juego instalado en este equipo cliente.
#[tauri::command]
pub fn client_local_saves_info(state: State<'_, AppState>, id: String) -> Result<LocalSavesSummary, String> {
    let game = local_game_by_id(&state, &id)?;
    let det = crate::saves::local_detect(&state, &game);
    let active: Vec<_> = det.locs.into_iter().filter(|l| l.enabled && l.exists).collect();
    let files: usize = active.iter().map(|l| l.files).sum();
    let modified_ms = active.iter().map(|l| l.modified_ms).max().unwrap_or(0);
    let locs: Vec<(String, visor_core::saves::LocKind)> = active.iter().map(|l| (l.path.clone(), l.kind)).collect();
    let content_fingerprint = if !locs.is_empty() {
        visor_core::saves::archive::current_content_fingerprint(&locs, &state.cache_dir).ok().flatten()
    } else {
        None
    };
    Ok(LocalSavesSummary {
        has_files: !active.is_empty() && active.iter().any(|l| l.files > 0 || l.kind == visor_core::saves::LocKind::Registry),
        locs: active.len(),
        files,
        modified_ms,
        content_fingerprint,
    })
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

/// Identificador centinela para capturas locales sin juego reconocido: el host las clasifica en «Sin clasificar».
pub const UNCLASSIFIED_GAME_ID: &str = "__unclassified__";

/// Serializa escrituras/limpiezas en disco dentro de `pending-shots` (evita carreras entre `queue_local_shot` y `sync_pending_shots`).
static PENDING_SHOTS_FS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Evita dos pasadas de subida de capturas en paralelo.
static PENDING_SHOTS_SYNC_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Se activa cuando llega una captura nueva mientras hay una subida en curso (obliga a otra pasada inmediata).
static PENDING_SHOTS_DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PENDING_PART_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingShot {
    pub game_id: String,
    pub path: String,
    pub name: String,
    pub mtime: i64,
    pub date: i64,
    pub width: u32,
    pub height: u32,
    pub size: u64,
}

pub fn pending_shots_root(st: &AppState) -> PathBuf {
    st.config_dir.join("pending-shots")
}

fn is_pending_image_ext(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp")
}

fn is_pending_image_or_part(path: &Path) -> bool {
    if is_pending_image_ext(path) {
        return true;
    }
    path.file_name()
        .map(|n| n.to_string_lossy().ends_with(".part"))
        .unwrap_or(false)
}

/// Guarda en disco una captura pendiente de forma atómica (`.part` -> `.png`) y asegurando `game_id.txt`.
fn write_pending_shot_file(root: &Path, game_id: &str, folder: &str, at: chrono::NaiveDateTime, width: u32, height: u32, rgba: Vec<u8>) -> Result<PathBuf, String> {
    let key = visor_core::catalog::sha256_bytes(game_id.as_bytes());
    let dir = root.join(&key[..16]);
    let seq = PENDING_PART_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp_path = {
        let _fs = PENDING_SHOTS_FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la cola local de capturas: {e}"))?;
        let id_file = dir.join("game_id.txt");
        if !id_file.exists() {
            let _ = std::fs::write(&id_file, game_id.as_bytes());
        }
        dir.join(format!(".shot-{}-{seq}.part", std::process::id()))
    };
    if let Err(e) = visor_core::capture::save_rgba_png(&tmp_path, width, height, rgba) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("No se pudo guardar la captura local: {e}"));
    }
    let final_path = {
        let _fs = PENDING_SHOTS_FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la cola local de capturas: {e}"))?;
        let id_file = dir.join("game_id.txt");
        if !id_file.exists() {
            let _ = std::fs::write(&id_file, game_id.as_bytes());
        }
        let target = visor_core::capture::unique_path(&dir, &visor_core::capture::capture_filename(folder, at));
        if let Err(e) = std::fs::rename(&tmp_path, &target) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("No se pudo finalizar la captura local: {e}"));
        }
        target
    };
    Ok(final_path)
}

/// Borra `game_id.txt` y `dir` SOLO si, bajo `PENDING_SHOTS_FS_LOCK`, no queda ninguna imagen ni `.part` dentro.
fn cleanup_pending_dir_if_empty(dir: &Path) -> bool {
    let _fs = PENDING_SHOTS_FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    let still_has_files = rd.flatten().any(|e| is_pending_image_or_part(&e.path()));
    if still_has_files {
        return false;
    }
    let _ = std::fs::remove_file(dir.join("game_id.txt"));
    let _ = std::fs::remove_dir(dir);
    true
}

/// Recoge las capturas listas en `pending-shots` bajo `PENDING_SHOTS_FS_LOCK`.
/// Si una carpeta perdió `game_id.txt` (versión anterior), asigna `UNCLASSIFIED_GAME_ID` para no dejarla huérfana.
fn snapshot_pending_shots(root: &Path) -> Vec<(PathBuf, String, PathBuf, String)> {
    let _fs = PENDING_SHOTS_FS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(rd) = std::fs::read_dir(root) else { return Vec::new() };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let game_id = std::fs::read_to_string(dir.join("game_id.txt"))
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| UNCLASSIFIED_GAME_ID.to_string());
        let Ok(files) = std::fs::read_dir(&dir) else { continue };
        for fe in files.flatten() {
            let fp = fe.path();
            if !is_pending_image_ext(&fp) {
                continue;
            }
            let Some(fname) = fp.file_name().map(|f| f.to_string_lossy().into_owned()) else { continue };
            out.push((dir.clone(), game_id.clone(), fp, fname));
        }
    }
    out
}

/// Lista las capturas pendientes en `root` con sus metadatos (para pintarlas en la galería offline del cliente).
fn list_pending_shots_in(root: &Path) -> Vec<PendingShot> {
    let items = snapshot_pending_shots(root);
    let mut out: Vec<PendingShot> = items
        .into_iter()
        .filter_map(|(_, game_id, fp, fname)| {
            let md = std::fs::metadata(&fp).ok()?;
            let mtime = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let date = visor_core::dates::parse_date_from_filename(&fname).unwrap_or(mtime);
            let (width, height) = visor_core::capture::image_dimensions(&fp);
            Some(PendingShot {
                game_id,
                path: fp.to_string_lossy().into_owned(),
                name: fname,
                mtime,
                date,
                width,
                height,
                size: md.len(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.mtime.cmp(&a.mtime)).then_with(|| b.name.cmp(&a.name)));
    out
}

/// Capturas locales hechas en este PC cliente aún pendientes de subir al PC principal (visibles offline en la galería).
#[tauri::command]
pub fn client_pending_shots(app: AppHandle, state: State<'_, AppState>) -> Vec<PendingShot> {
    if ClientCfg::load(&state.config_dir).is_none() {
        return Vec::new();
    }
    let root = pending_shots_root(&state);
    if root.is_dir() {
        let _ = app.asset_protocol_scope().allow_directory(&root, true);
    }
    list_pending_shots_in(&root)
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
    let root = pending_shots_root(&st);
    let path = write_pending_shot_file(&root, game_id, folder, at, width, height, rgba)?;
    let _ = app.asset_protocol_scope().allow_directory(&root, true);
    PENDING_SHOTS_DIRTY.store(true, std::sync::atomic::Ordering::SeqCst);
    let app_sync = app.clone();
    std::thread::spawn(move || {
        let _ = sync_once(&app_sync);
    });
    Ok(path)
}

/// Sube al host las capturas pendientes hechas jugando en local (deduplicadas por SHA-256).
/// Serializada con `PENDING_SHOTS_SYNC_LOCK` para evitar subidas duplicadas o borrados en carrera.
fn sync_pending_shots(app: &AppHandle, st: &AppState, cfg: &ClientCfg, ver: &str) -> Result<usize, String> {
    let Ok(_guard) = PENDING_SHOTS_SYNC_LOCK.try_lock() else {
        PENDING_SHOTS_DIRTY.store(true, std::sync::atomic::Ordering::SeqCst);
        return Ok(0);
    };
    let root = pending_shots_root(st);
    let mut total_uploaded = 0usize;
    loop {
        PENDING_SHOTS_DIRTY.store(false, std::sync::atomic::Ordering::SeqCst);
        let items = snapshot_pending_shots(&root);
        if items.is_empty() {
            break;
        }
        let mut touched_dirs = std::collections::BTreeSet::<PathBuf>::new();
        let mut had_error = false;
        for (dir, game_id, fp, fname) in items {
            touched_dirs.insert(dir);
            let Ok(bytes) = std::fs::read(&fp) else { continue };
            let sha = visor_core::catalog::sha256_bytes(&bytes);
            match with_host_failover_val(cfg, |addr| rc::upload_shot(addr, &cfg.token, ver, &game_id, &fname, &sha, &bytes)) {
                Ok(_) => {
                    let _ = std::fs::remove_file(&fp);
                    total_uploaded += 1;
                }
                Err(e) => {
                    eprintln!("cliente: no se pudo subir captura {fname}: {e}");
                    had_error = true;
                }
            }
        }
        for dir in touched_dirs {
            cleanup_pending_dir_if_empty(&dir);
        }
        if had_error || !PENDING_SHOTS_DIRTY.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
    }
    if total_uploaded > 0 {
        let _ = app.emit("pending-shots-synced", total_uploaded);
    }
    Ok(total_uploaded)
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

    #[test]
    fn pending_shots_escritura_limpieza_segura_y_rescate_huerfanas() {
        let tmp = std::env::temp_dir().join(format!("visor-pending-shots-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let at1 = chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap().and_hms_opt(4, 10, 0).unwrap();
        let at2 = chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap().and_hms_opt(4, 10, 5).unwrap();
        let rgba = vec![255u8; 4 * 4 * 4];

        // 1. Escribe dos capturas del mismo juego y verifica listado con dimensiones y fecha.
        let p1 = write_pending_shot_file(&tmp, "manual:ef", "Ef", at1, 4, 4, rgba.clone()).unwrap();
        let p2 = write_pending_shot_file(&tmp, "manual:ef", "Ef", at2, 4, 4, rgba.clone()).unwrap();
        let dir = p1.parent().unwrap().to_path_buf();
        assert!(dir.join("game_id.txt").is_file());

        let listed = list_pending_shots_in(&tmp);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].game_id, "manual:ef");
        assert_eq!((listed[0].width, listed[0].height), (4, 4));
        assert!(listed[0].date >= listed[1].date);

        // 2. Si se borra p1 pero queda p2, cleanup_pending_dir_if_empty NO borra game_id.txt ni dir.
        std::fs::remove_file(&p1).unwrap();
        assert!(!cleanup_pending_dir_if_empty(&dir));
        assert!(dir.join("game_id.txt").is_file());
        assert!(p2.is_file());

        // 3. Si faltara game_id.txt (huerfana de version anterior), snapshot la rescata como UNCLASSIFIED_GAME_ID.
        std::fs::remove_file(dir.join("game_id.txt")).unwrap();
        let rescued = snapshot_pending_shots(&tmp);
        assert_eq!(rescued.len(), 1);
        assert_eq!(rescued[0].1, UNCLASSIFIED_GAME_ID);

        // 4. Al borrar p2, cleanup_pending_dir_if_empty limpia la carpeta vacia.
        std::fs::remove_file(&p2).unwrap();
        assert!(cleanup_pending_dir_if_empty(&dir));
        assert!(!dir.exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ajustes_ia_locales_en_cliente() {
        let mut cfg = visor_core::config::Config::default();
        apply_local_settings_patch(
            &mut cfg,
            LocalSettings {
                ai_provider: Some("GEMINI".into()),
                gemini_key: Some("  AIzaTest123  ".into()),
                gemini_model: Some("   ".into()),
                gemini_auto_fallback: Some(false),
                gemini_models: Some(vec!["  gemini-2.5-flash ".into(), "".into(), "gemini-3.8-flash".into()]),
                deepseek_key: Some(" sk-ds ".into()),
                deepseek_model: Some("".into()),
                ..LocalSettings::default()
            },
        )
        .unwrap();
        let snap = snapshot_local_settings(&cfg);
        assert_eq!(snap.ai_provider.as_deref(), Some("gemini"));
        assert_eq!(snap.gemini_key.as_deref(), Some("AIzaTest123"));
        assert_eq!(snap.gemini_model.as_deref(), Some(visor_core::jp::prompt::DEFAULT_GEMINI_MODEL));
        assert_eq!(snap.gemini_auto_fallback, Some(false));
        assert_eq!(
            snap.gemini_models.as_deref(),
            Some(&["gemini-2.5-flash".to_string(), "gemini-3.8-flash".to_string()][..])
        );
        assert_eq!(snap.deepseek_key.as_deref(), Some("sk-ds"));
        assert_eq!(snap.deepseek_model.as_deref(), Some("deepseek-chat"));

        // Cambiar de proveedor (gemini -> deepseek -> gemini) nunca debe borrar la clave del otro proveedor.
        apply_local_settings_patch(
            &mut cfg,
            LocalSettings {
                ai_provider: Some("deepseek".into()),
                ..LocalSettings::default()
            },
        )
        .unwrap();
        let snap2 = snapshot_local_settings(&cfg);
        assert_eq!(snap2.ai_provider.as_deref(), Some("deepseek"));
        assert_eq!(snap2.gemini_key.as_deref(), Some("AIzaTest123"));
        assert_eq!(snap2.deepseek_key.as_deref(), Some("sk-ds"));
        assert_eq!(
            snap2.gemini_models.as_deref(),
            Some(&["gemini-2.5-flash".to_string(), "gemini-3.8-flash".to_string()][..])
        );

        apply_local_settings_patch(
            &mut cfg,
            LocalSettings {
                ai_provider: Some("gemini".into()),
                ..LocalSettings::default()
            },
        )
        .unwrap();
        let snap3 = snapshot_local_settings(&cfg);
        assert_eq!(snap3.ai_provider.as_deref(), Some("gemini"));
        assert_eq!(snap3.gemini_key.as_deref(), Some("AIzaTest123"));
        assert_eq!(snap3.deepseek_key.as_deref(), Some("sk-ds"));
    }
}
