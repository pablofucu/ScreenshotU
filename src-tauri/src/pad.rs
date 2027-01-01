//! Lectura del mando con XInput desde un hilo propio (la webview no recibe mando sin foco). Dispara la
//! combinacion de captura, la que cambia la salida de audio, la del menu sobre el juego y, mientras Ajustes la esta
//! aprendiendo, informa de lo que se pulsa. Con el menu abierto, tambien lo navega (`menu_nav`).
//! XInput no es exclusivo: el juego sigue recibiendo el mando igual; aqui solo se lee (y se vibra un instante).
use tauri::AppHandle;

/// Estado del mando XInput para la ventana principal (evita depender de `navigator.getGamepads()` en WebView2,
/// que puede dejar de detectar el mando al despertar o al traer la ventana delante desde segundo plano).
#[derive(Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MainPad {
    pub connected: bool,
    pub focused: bool,
    pub buttons: u32,
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
}

#[cfg(windows)]
fn norm_axis(v: i32) -> f32 {
    let f = (v as f32 / 32767.0).clamp(-1.0, 1.0);
    if f.abs() < 0.08 {
        0.0
    } else {
        (f * 100.0).round() / 100.0
    }
}

/// Estado del aprendizaje de combinacion que se manda a la interfaz.
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnPad {
    /// Combinacion pulsada hasta ahora (`back+rb`, `off` si nada).
    pub combo: String,
    /// Hay algun mando XInput conectado.
    pub connected: bool,
    /// La combinacion esta completa (se soltaron todos los botones).
    pub done: bool,
}

#[cfg(windows)]
mod xinput {
    use windows::core::w;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::Input::XboxController::{XInputGetState, XInputSetState, XINPUT_STATE, XINPUT_VIBRATION};

    /// Pone los motores del mando `i` (0-65535). No bloquea ni toma el mando: el juego puede seguir usandolo.
    pub fn vibrate(i: u32, left: u16, right: u16) {
        let v = XINPUT_VIBRATION { wLeftMotorSpeed: left, wRightMotorSpeed: right };
        unsafe {
            let _ = XInputSetState(i, &v);
        }
    }

    /// `XInputGetStateEx` (ordinal 100 de xinput1_4/1_3) rellena tambien el boton Xbox. Escribe un poco mas
    /// que `XINPUT_STATE`, de ahi el relleno.
    #[repr(C)]
    #[derive(Default)]
    struct StateEx {
        st: XINPUT_STATE,
        _pad: [u32; 4],
    }
    type GetStateEx = unsafe extern "system" fn(u32, *mut StateEx) -> u32;

    pub struct Reader {
        ex: Option<GetStateEx>,
    }

    impl Reader {
        pub fn new() -> Self {
            let ex = unsafe {
                [w!("xinput1_4.dll"), w!("xinput1_3.dll")].into_iter().find_map(|dll| {
                    let lib = LoadLibraryW(dll).ok()?;
                    // Ordinal 100: se pasa como puntero con el numero (MAKEINTRESOURCEA).
                    let f = GetProcAddress(lib, windows::core::PCSTR(100usize as *const u8))?;
                    Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, GetStateEx>(f))
                })
            };
            Reader { ex }
        }

        /// Botones, gatillos y ejes de los dos sticks (para saber si alguien esta tocando el mando).
        pub fn read_all(&self, i: u32) -> Option<[i32; 7]> {
            unsafe {
                let mut st = StateEx::default();
                let ok = match self.ex {
                    Some(f) => f(i, &mut st) == 0,
                    None => XInputGetState(i, &mut st.st) == 0,
                };
                if !ok {
                    return None;
                }
                let g = st.st.Gamepad;
                Some([
                    g.wButtons.0 as i32, g.bLeftTrigger as i32, g.bRightTrigger as i32,
                    g.sThumbLX as i32, g.sThumbLY as i32, g.sThumbRX as i32, g.sThumbRY as i32,
                ])
            }
        }

        /// (wButtons, gatillo izq., gatillo der.) o `None` si no hay mando en ese puerto.
        pub fn read(&self, i: u32) -> Option<(u16, u8, u8)> {
            unsafe {
                if let Some(f) = self.ex {
                    let mut st = StateEx::default();
                    if f(i, &mut st) == 0 {
                        let g = st.st.Gamepad;
                        return Some((g.wButtons.0, g.bLeftTrigger, g.bRightTrigger));
                    }
                    return None;
                }
                let mut st = XINPUT_STATE::default();
                if XInputGetState(i, &mut st) == 0 {
                    let g = st.Gamepad;
                    return Some((g.wButtons.0, g.bLeftTrigger, g.bRightTrigger));
                }
                None
            }
        }
    }
}

/// Informacion en vivo de un DualSense / DualSense Edge detectado por lectura HID compartida.
#[derive(Clone, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DualSenseLive {
    pub connected: bool,
    pub model: String,
    /// `"USB" | "BT" | "None"`
    pub connection: String,
}

/// Bit sintetico en `pressing` / `pads` para identificar el mando DualSense leido por puente HID (sin XInput).
pub const BRIDGE_PAD_BIT: u8 = 1 << 4;

static BRIDGE_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_bridge_enabled(on: bool) {
    BRIDGE_ENABLED.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn bridge_enabled() -> bool {
    BRIDGE_ENABLED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Lectura HID compartida del DualSense / DualSense Edge (`FILE_SHARE_READ | FILE_SHARE_WRITE`):
/// no bloquea al juego ni a DS4Windows/Nexus. En modo Inmersivo (con XInput activo) solo aporta `XI_MUTE`
/// (que XInput no tiene); en Modo nativo directo o salida PlayStation (sin XInput), alimenta la navegacion
/// de Visor, `QuickMenu`, el aprendizaje de combos y el conteo de actividad sin doble pulsacion.
#[cfg(windows)]
mod dualsense {
    use super::{bridge_enabled, DualSenseLive};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::time::Duration;
    use visor_core::capture::{
        dualsense_mute, parse_dualsense_report, DualSenseConn, DualSenseReport, DUALSENSE_PIDS, DUALSENSE_VID,
    };
    use windows::core::PCWSTR;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::{HidD_GetAttributes, HidD_GetHidGuid, HIDD_ATTRIBUTES};
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE};
    use windows::Win32::Storage::FileSystem::{CreateFileW, ReadFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};

    /// Activo si el puente esta habilitado o si alguna combinacion usa Mute (o se esta aprendiendo una).
    pub static WANT: AtomicBool = AtomicBool::new(true);
    /// Un bit por mando abierto con el boton Mute pulsado.
    static DOWN: AtomicU32 = AtomicU32::new(0);
    /// Rutas ya abiertas (un hilo cada una).
    static OPEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    #[derive(Clone)]
    struct DsSlot {
        slot: u32,
        pid: u16,
        report: Option<DualSenseReport>,
    }

    static SLOTS: std::sync::Mutex<Vec<DsSlot>> = std::sync::Mutex::new(Vec::new());

    pub fn pressed() -> bool {
        DOWN.load(Ordering::Relaxed) != 0
    }

    /// Estado agregado de los DualSense abiertos por HID compartido (solo si el puente esta habilitado).
    pub fn snapshot() -> Option<DualSenseReport> {
        if !bridge_enabled() {
            return None;
        }
        let guard = SLOTS.lock().ok()?;
        let mut out: Option<DualSenseReport> = None;
        let mut best_l = 0i64;
        let mut best_r = 0i64;
        for s in guard.iter() {
            let Some(r) = s.report else { continue };
            match &mut out {
                None => {
                    best_l = (r.lx as i64) * (r.lx as i64) + (r.ly as i64) * (r.ly as i64);
                    best_r = (r.rx as i64) * (r.rx as i64) + (r.ry as i64) * (r.ry as i64);
                    out = Some(r);
                }
                Some(acc) => {
                    acc.buttons |= r.buttons;
                    acc.lt = acc.lt.max(r.lt);
                    acc.rt = acc.rt.max(r.rt);
                    let ml = (r.lx as i64) * (r.lx as i64) + (r.ly as i64) * (r.ly as i64);
                    if ml > best_l {
                        best_l = ml;
                        acc.lx = r.lx;
                        acc.ly = r.ly;
                    }
                    let mr = (r.rx as i64) * (r.rx as i64) + (r.ry as i64) * (r.ry as i64);
                    if mr > best_r {
                        best_r = mr;
                        acc.rx = r.rx;
                        acc.ry = r.ry;
                    }
                    if r.conn == DualSenseConn::Usb {
                        acc.conn = DualSenseConn::Usb;
                    }
                }
            }
        }
        out
    }

    /// Resumen ligero de conexion del DualSense fisico (USB / BT / None).
    pub fn live() -> DualSenseLive {
        let Ok(guard) = SLOTS.lock() else {
            return DualSenseLive { connected: false, model: String::new(), connection: "None".into() };
        };
        if let Some(first) = guard.first() {
            let model = if first.pid == 0x0DF2 { "DualSense Edge" } else { "DualSense" }.to_string();
            let connection = match first.report.map(|r| r.conn) {
                Some(DualSenseConn::Usb) => "USB",
                Some(DualSenseConn::Bluetooth) => "BT",
                None => "USB",
            }
            .to_string();
            DualSenseLive { connected: true, model, connection }
        } else {
            DualSenseLive { connected: false, model: String::new(), connection: "None".into() }
        }
    }

    fn paths() -> Vec<String> {
        unsafe {
            let guid = HidD_GetHidGuid();
            let mut len = 0u32;
            if CM_Get_Device_Interface_List_SizeW(&mut len, &guid, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS || len < 2 {
                return Vec::new();
            }
            let mut buf = vec![0u16; len as usize];
            if CM_Get_Device_Interface_ListW(&guid, PCWSTR::null(), &mut buf, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
                return Vec::new();
            }
            buf.split(|c| *c == 0).filter(|p| !p.is_empty()).map(String::from_utf16_lossy).collect()
        }
    }

    fn open(path: &str) -> Option<(HANDLE, u16)> {
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let h = CreateFileW(PCWSTR(wide.as_ptr()), GENERIC_READ.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None).ok()?;
            let mut a = HIDD_ATTRIBUTES { Size: std::mem::size_of::<HIDD_ATTRIBUTES>() as u32, ..Default::default() };
            if HidD_GetAttributes(h, &mut a) && a.VendorID == DUALSENSE_VID && DUALSENSE_PIDS.contains(&a.ProductID) {
                return Some((h, a.ProductID));
            }
            let _ = CloseHandle(h);
            None
        }
    }

    /// Lee un mando hasta que se desconecta o deja de hacer falta.
    fn read_loop(path: String, h: HANDLE, slot: u32, pid: u16) {
        let bit = 1u32 << (slot % 32);
        if let Ok(mut sl) = SLOTS.lock() {
            sl.push(DsSlot { slot, pid, report: None });
        }
        let mut buf = [0u8; 600];
        loop {
            let mut got = 0u32;
            let ok = unsafe { ReadFile(h, Some(&mut buf), Some(&mut got), None) }.is_ok();
            if !ok || !WANT.load(Ordering::Relaxed) {
                break;
            }
            let slice = &buf[..got as usize];
            if let Some(rep) = parse_dualsense_report(slice) {
                if let Ok(mut sl) = SLOTS.lock() {
                    if let Some(entry) = sl.iter_mut().find(|e| e.slot == slot) {
                        entry.report = Some(rep);
                    }
                }
            }
            match dualsense_mute(slice) {
                Some(true) => DOWN.fetch_or(bit, Ordering::Relaxed),
                Some(false) => DOWN.fetch_and(!bit, Ordering::Relaxed),
                None => 0,
            };
        }
        DOWN.fetch_and(!bit, Ordering::Relaxed);
        if let Ok(mut sl) = SLOTS.lock() {
            sl.retain(|e| e.slot != slot);
        }
        unsafe {
            let _ = CloseHandle(h);
        }
        OPEN.lock().unwrap().retain(|p| p != &path);
    }

    /// Busca mandos nuevos cada 3 s mientras haga falta.
    pub fn spawn() {
        std::thread::spawn(|| {
            let mut slot = 0u32;
            loop {
                if WANT.load(Ordering::Relaxed) {
                    for p in paths() {
                        if OPEN.lock().unwrap().contains(&p) {
                            continue;
                        }
                        if let Some((h, pid)) = open(&p) {
                            OPEN.lock().unwrap().push(p.clone());
                            let hv = h.0 as usize;
                            slot += 1;
                            let s = slot;
                            std::thread::spawn(move || {
                                crate::quiet::keep_responsive();
                                read_loop(p, HANDLE(hv as *mut _), s, pid)
                            });
                        }
                    }
                }
                std::thread::sleep(Duration::from_secs(3));
            }
        });
    }
}

#[cfg(windows)]
pub fn dualsense_live() -> DualSenseLive {
    dualsense::live()
}

#[cfg(not(windows))]
pub fn dualsense_live() -> DualSenseLive {
    DualSenseLive { connected: false, model: String::new(), connection: "None".into() }
}

/// Lo que paso en los mandos XInput desde la consulta anterior.
#[derive(Clone, Copy, Default)]
pub struct PadPoll {
    /// Hay algo pulsado o movido (botones, gatillos o sticks fuera de la zona muerta) o algo cambio.
    pub active: bool,
    /// Pulsaciones nuevas: botones que pasan de sueltos a pulsados y gatillos que cruzan el umbral.
    pub presses: u32,
}

/// Lee los mandos XInput para el vigilante de la partida: tiempo interactivo (XInput no reinicia el contador de
/// inactividad de Windows) y pulsaciones. Solo lee: el juego sigue recibiendo el mando igual.
#[cfg(windows)]
pub struct Activity {
    reader: xinput::Reader,
    prev: [Option<[i32; 7]>; 4],
    prev_ds: Option<[i32; 7]>,
    connected: [bool; 4],
    last_rescan: Option<std::time::Instant>,
}

#[cfg(windows)]
impl Activity {
    pub fn new() -> Self {
        Activity { reader: xinput::Reader::new(), prev: [None; 4], prev_ds: None, connected: [false; 4], last_rescan: None }
    }

    /// Los puertos sin mando solo se reintentan cada 5 s (preguntar por ellos es lento).
    pub fn poll(&mut self) -> PadPoll {
        const DEAD: i32 = 9000;
        const TRIGGER: i32 = 30;
        let rescan = self.last_rescan.map(|t| t.elapsed().as_secs() >= 5).unwrap_or(true);
        if rescan {
            self.last_rescan = Some(std::time::Instant::now());
        }
        let mut out = PadPoll::default();
        for i in 0..4 {
            if !self.connected[i] && !rescan {
                continue;
            }
            match self.reader.read_all(i as u32) {
                Some(s) => {
                    self.connected[i] = true;
                    let held = s[0] != 0 || s[1] > TRIGGER || s[2] > TRIGGER || s[3..].iter().any(|v| v.abs() > DEAD);
                    out.active |= held;
                    if let Some(p) = self.prev[i] {
                        out.active |= p[..3] != s[..3];
                        out.presses += ((s[0] & !p[0]) as u32).count_ones();
                        out.presses += (p[1] <= TRIGGER && s[1] > TRIGGER) as u32 + (p[2] <= TRIGGER && s[2] > TRIGGER) as u32;
                    }
                    self.prev[i] = Some(s);
                }
                None => {
                    self.connected[i] = false;
                    self.prev[i] = None;
                }
            }
        }
        // Convivencia sin doble conteo: solo lee el puente DualSense si no hay ningun mando XInput activo.
        if !self.connected.iter().any(|c| *c) {
            if let Some(ds) = dualsense::snapshot() {
                let s = [ds.buttons as i32, ds.lt as i32, ds.rt as i32, ds.lx, ds.ly, ds.rx, ds.ry];
                let held = s[0] != 0 || s[1] > TRIGGER || s[2] > TRIGGER || s[3..].iter().any(|v| v.abs() > DEAD);
                out.active |= held;
                if let Some(p) = self.prev_ds {
                    out.active |= p[..3] != s[..3];
                    out.presses += ((s[0] & !p[0]) as u32).count_ones();
                    out.presses += (p[1] <= TRIGGER && s[1] > TRIGGER) as u32 + (p[2] <= TRIGGER && s[2] > TRIGGER) as u32;
                }
                self.prev_ds = Some(s);
            } else {
                self.prev_ds = None;
            }
        } else {
            self.prev_ds = None;
        }
        out
    }
}

#[cfg(not(windows))]
pub struct Activity;

#[cfg(not(windows))]
impl Activity {
    pub fn new() -> Self {
        Activity
    }
    pub fn poll(&mut self) -> PadPoll {
        PadPoll::default()
    }
}

/// Paso de un patrón háptico (motor izquierdo pesado 0..255, derecho ligero 0..255, duración y pausa previa en ms).
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HapticStep {
    pub heavy: u8,
    pub light: u8,
    pub dur_ms: u32,
    #[serde(default)]
    pub delay_ms: u32,
}

#[cfg(windows)]
mod haptics {
    use super::{connected_mask, xinput, HapticStep};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{mpsc, OnceLock};
    use std::time::{Duration, Instant};

    static GEN: AtomicU64 = AtomicU64::new(0);
    static TX: OnceLock<mpsc::Sender<(u64, Vec<HapticStep>)>> = OnceLock::new();

    fn worker_tx() -> &'static mpsc::Sender<(u64, Vec<HapticStep>)> {
        TX.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<(u64, Vec<HapticStep>)>();
            let _ = std::thread::Builder::new().name("pad-haptics".into()).spawn(move || {
                let mut cached_mask: u8 = 0;
                let mut mask_at = Instant::now() - Duration::from_secs(10);
                while let Ok(mut item) = rx.recv() {
                    // Coalesce: si llegaron varios pulsos mientras dormía o enviaba, quedarnos solo con el último.
                    while let Ok(next) = rx.try_recv() {
                        item = next;
                    }
                    let (gen, steps) = item;
                    if GEN.load(Ordering::SeqCst) != gen || steps.is_empty() {
                        continue;
                    }
                    // Refresca la máscara XInput cada 1.5 s (o de inmediato si estaba vacía).
                    if cached_mask == 0 || mask_at.elapsed() >= Duration::from_millis(1500) {
                        cached_mask = connected_mask();
                        mask_at = Instant::now();
                    }
                    let xmask = cached_mask;
                    let sleep_abortable = |ms: u32| -> bool {
                        let deadline = Instant::now() + Duration::from_millis(ms as u64);
                        while Instant::now() < deadline {
                            if GEN.load(Ordering::SeqCst) != gen {
                                return true;
                            }
                            let rem = deadline.saturating_duration_since(Instant::now());
                            std::thread::sleep(rem.min(Duration::from_millis(6)));
                        }
                        GEN.load(Ordering::SeqCst) != gen
                    };

                    if xmask != 0 {
                        let set_all = |h: u8, l: u8| {
                            let lv = (h as u16) * 257;
                            let rv = (l as u16) * 257;
                            for i in 0..4u32 {
                                if xmask & (1 << i) != 0 {
                                    xinput::vibrate(i, lv, rv);
                                }
                            }
                        };
                        for step in &steps {
                            if step.delay_ms > 0 && sleep_abortable(step.delay_ms) {
                                break;
                            }
                            let dur = step.dur_ms.clamp(12, 1200);
                            set_all(step.heavy, step.light);
                            let aborted = sleep_abortable(dur);
                            set_all(0, 0);
                            if aborted {
                                break;
                            }
                        }
                        set_all(0, 0);
                    } else {
                        // Sin XInput (p. ej. DualSense en modo nativo vía Nexus): vibración directa por sidecar.
                        for step in &steps {
                            if step.delay_ms > 0 && sleep_abortable(step.delay_ms) {
                                break;
                            }
                            let dur = step.dur_ms.clamp(15, 1200);
                            let _ = crate::nexus::rumble_first_dualsense(step.heavy, step.light, dur);
                            if sleep_abortable(dur) {
                                let _ = crate::nexus::rumble_first_dualsense(0, 0, 0);
                                break;
                            }
                        }
                    }
                }
            });
            tx
        })
    }

    pub fn play(steps: Vec<HapticStep>) {
        if steps.is_empty() {
            return;
        }
        let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = worker_tx().send((gen, steps));
    }
}

/// Ejecuta un patrón háptico en el mando activo (coaleando pulsos rápidos de interfaz).
pub fn haptic_pattern(steps: Vec<HapticStep>) {
    #[cfg(windows)]
    haptics::play(steps);
    #[cfg(not(windows))]
    let _ = steps;
}

/// Ejecuta un patrón háptico respetando el ajuste `ui_haptics` ("off" | "soft" | "normal").
pub fn haptic_for_app(app: &AppHandle, steps: Vec<HapticStep>) {
    use tauri::Manager;
    let mode = app
        .try_state::<crate::state::AppState>()
        .and_then(|st| st.config.lock().ok().map(|c| c.ui_haptics.clone()))
        .unwrap_or_else(|| "normal".to_string());
    let scale: f32 = match mode.as_str() {
        "off" => return,
        "soft" => 0.55,
        _ => 1.0,
    };
    let scaled = steps
        .into_iter()
        .map(|s| HapticStep {
            heavy: ((s.heavy as f32) * scale).round().clamp(0.0, 255.0) as u8,
            light: ((s.light as f32) * scale).round().clamp(0.0, 255.0) as u8,
            dur_ms: s.dur_ms,
            delay_ms: s.delay_ms,
        })
        .collect();
    haptic_pattern(scaled);
}

/// Doble toque tipo obturador de cámara (usado al guardar una captura).
pub fn haptic_shutter() {
    haptic_pattern(vec![
        HapticStep { heavy: 35, light: 135, dur_ms: 24, delay_ms: 0 },
        HapticStep { heavy: 85, light: 155, dur_ms: 34, delay_ms: 45 },
    ]);
}

/// Pulso háptico al iniciar o detener la grabación de audio de una frase.
#[allow(dead_code)]
pub fn haptic_rec(started: bool) {
    if started {
        haptic_pattern(vec![HapticStep { heavy: 30, light: 120, dur_ms: 32, delay_ms: 0 }]);
    } else {
        haptic_pattern(vec![
            HapticStep { heavy: 40, light: 80, dur_ms: 24, delay_ms: 0 },
            HapticStep { heavy: 25, light: 60, dur_ms: 28, delay_ms: 45 },
        ]);
    }
}

/// Patrón háptico al desbloquear un logro (normal o raro/platino).
pub fn haptic_achievement(app: &AppHandle, rare: bool) {
    let steps = if rare {
        vec![
            HapticStep { heavy: 40, light: 110, dur_ms: 38, delay_ms: 0 },
            HapticStep { heavy: 75, light: 150, dur_ms: 48, delay_ms: 55 },
            HapticStep { heavy: 120, light: 195, dur_ms: 85, delay_ms: 65 },
        ]
    } else {
        vec![
            HapticStep { heavy: 35, light: 105, dur_ms: 36, delay_ms: 0 },
            HapticStep { heavy: 70, light: 155, dur_ms: 58, delay_ms: 55 },
        ]
    };
    haptic_for_app(app, steps);
}

/// Toque fino al guardar una frase nueva en el glosario.
pub fn haptic_phrase_saved(app: &AppHandle) {
    haptic_for_app(app, vec![HapticStep { heavy: 18, light: 110, dur_ms: 28, delay_ms: 0 }]);
}

/// Pulso al abrir o cerrar el menú rápido sobre el juego.
pub fn haptic_quickmenu(app: &AppHandle, open: bool) {
    let step = if open {
        HapticStep { heavy: 48, light: 110, dur_ms: 34, delay_ms: 0 }
    } else {
        HapticStep { heavy: 28, light: 65, dur_ms: 24, delay_ms: 0 }
    };
    haptic_for_app(app, vec![step]);
}

/// Dos pulsos lentos de aviso cuando la batería del mando cae por debajo del umbral.
pub fn haptic_battery_low(app: &AppHandle) {
    haptic_for_app(
        app,
        vec![
            HapticStep { heavy: 95, light: 25, dur_ms: 75, delay_ms: 0 },
            HapticStep { heavy: 95, light: 25, dur_ms: 75, delay_ms: 140 },
        ],
    );
}

#[tauri::command]
pub fn pad_haptic(steps: Vec<HapticStep>) {
    #[cfg(windows)]
    if !crate::platform::own_window_focused() {
        return;
    }
    haptic_pattern(steps);
}

/// Vibracion corta de confirmacion en los mandos de `pads` (bit `i` = puerto `i`). Solo el motor fino y ~0,1 s;
/// despues los deja parados (si el juego estaba vibrando, lo vuelve a pedir en su siguiente efecto).
#[cfg(windows)]
pub fn rumble(pads: u8) {
    rumble_n(pads, 1);
}

/// Como [`rumble`], pero `n` pulsos seguidos (para distinguir sin mirar, p. ej. la salida de audio elegida).
#[cfg(windows)]
pub fn rumble_n(pads: u8, n: u8) {
    if pads == 0 || n == 0 {
        return;
    }
    let _ = std::thread::Builder::new().name("pad-rumble".into()).spawn(move || {
        let xmask = pads & 0x0F;
        if xmask != 0 {
            let each = |l: u16, r: u16| (0..4u32).filter(|i| xmask & (1 << i) != 0).for_each(|i| xinput::vibrate(i, l, r));
            for k in 0..n {
                if k > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(110));
                }
                each(0, 40000);
                std::thread::sleep(std::time::Duration::from_millis(110));
                each(0, 0);
            }
        } else if (pads & BRIDGE_PAD_BIT) != 0 {
            for k in 0..n {
                if k > 0 {
                    std::thread::sleep(std::time::Duration::from_millis(130));
                }
                let _ = crate::nexus::rumble_first_dualsense(0, 150, 110);
            }
        }
    });
}

/// Toque muy corto (mantener el atajo del menu sin que el menu se vea).
#[cfg(windows)]
pub fn rumble_tick(pads: u8) {
    if pads == 0 {
        return;
    }
    let _ = std::thread::Builder::new().name("pad-rumble".into()).spawn(move || {
        let each = |r: u16| (0..4u32).filter(|i| pads & (1 << i) != 0).for_each(|i| xinput::vibrate(i, 0, r));
        each(26000);
        std::thread::sleep(std::time::Duration::from_millis(40));
        each(0);
    });
}

/// Vibracion larga con los dos motores: el juego se ha cerrado a la fuerza.
#[cfg(windows)]
pub fn rumble_long(pads: u8, ms: u64) {
    if pads == 0 {
        return;
    }
    let _ = std::thread::Builder::new().name("pad-rumble".into()).spawn(move || {
        let each = |v: u16| (0..4u32).filter(|i| pads & (1 << i) != 0).for_each(|i| xinput::vibrate(i, v, v));
        each(50000);
        std::thread::sleep(std::time::Duration::from_millis(ms));
        each(0);
    });
}

/// Puertos con un mando conectado (bit `i` = puerto `i`). Preguntar por los vacios es lento: no llamarlo en bucle.
#[cfg(windows)]
pub fn connected_mask() -> u8 {
    let r = xinput::Reader::new();
    (0..4u32).filter(|i| r.read(*i).is_some()).fold(0, |m, i| m | (1 << i))
}

/// Navegacion del menu sobre el juego mientras siga abierto en la apertura `gen`: la webview no recibe el mando sin foco,
/// asi que se leen los botones y se le mandan con `qm-pad`. Los que ya estaban pulsados al abrir no cuentan hasta soltarlos.
#[cfg(windows)]
pub fn menu_nav(app: AppHandle, gen: u64) {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    use tauri::{Emitter, Manager};
    use visor_core::capture::{pad_mask, XI_A, XI_B, XI_DOWN, XI_LB, XI_LEFT, XI_LT, XI_RB, XI_RIGHT, XI_RT, XI_UP, XI_X, XI_Y};

    /// (boton, nombre para la pagina, se repite al mantener)
    const MAP: [(u32, &str, bool); 12] = [
        (XI_UP, "up", true), (XI_DOWN, "down", true), (XI_LEFT, "left", true), (XI_RIGHT, "right", true),
        (XI_A, "a", false), (XI_B, "b", false), (XI_X, "x", false), (XI_Y, "y", false),
        (XI_LB, "lb", false), (XI_RB, "rb", false), (XI_LT, "lt", true), (XI_RT, "rt", true),
    ];
    const STICK_ON: i32 = 20000;
    const STICK_OFF: i32 = 11500;
    const SNAPBACK_MS: Duration = Duration::from_millis(135);
    const REPEAT_FIRST: Duration = Duration::from_millis(350);
    const REPEAT_NEXT: Duration = Duration::from_millis(95);

    fn opp_dir(d: u32) -> u32 {
        match d {
            XI_UP => XI_DOWN,
            XI_DOWN => XI_UP,
            XI_LEFT => XI_RIGHT,
            XI_RIGHT => XI_LEFT,
            _ => 0,
        }
    }

    let spawned = std::thread::Builder::new().name("qm-pad".into()).spawn(move || {
        crate::quiet::keep_responsive();
        let reader = xinput::Reader::new();
        let mut connected = [true; 4];
        let mut last_rescan = Instant::now();
        let mut ignore: Option<u32> = None;
        let mut prev = 0u32;
        let mut stick_dir = 0u32;
        let mut last_stick_dir = 0u32;
        let mut stick_rel_at = Instant::now() - SNAPBACK_MS;
        let mut next = [Instant::now(); 12];
        while crate::quickmenu::is_current(gen) {
            std::thread::sleep(Duration::from_millis(16));
            let rescan = last_rescan.elapsed() > Duration::from_secs(2);
            if rescan {
                last_rescan = Instant::now();
            }
            let mut buttons = 0u32;
            let mut xinput_any = false;
            let mut best_l = 0i64;
            let mut slx = 0i32;
            let mut sly = 0i32;
            for (i, c) in connected.iter_mut().enumerate() {
                if !*c && !rescan {
                    continue;
                }
                match reader.read_all(i as u32) {
                    Some(s) => {
                        *c = true;
                        xinput_any = true;
                        buttons |= pad_mask(s[0] as u16, s[1] as u8, s[2] as u8);
                        let ml = (s[3] as i64) * (s[3] as i64) + (s[4] as i64) * (s[4] as i64);
                        if ml > best_l {
                            best_l = ml;
                            slx = s[3];
                            sly = s[4];
                        }
                    }
                    None => *c = false,
                }
            }
            // Puente DualSense cuando XInput esta vacio (Modo nativo directo o salida PlayStation).
            if !xinput_any {
                if let Some(ds) = dualsense::snapshot() {
                    buttons |= ds.buttons;
                    slx = ds.lx;
                    sly = ds.ly;
                }
            }
            // Stick izquierdo con histeresis y bloqueo de rebote (snapback) en la direccion opuesta.
            let now_stick = Instant::now();
            if stick_dir != 0 {
                let kept = match stick_dir {
                    XI_LEFT => slx < -STICK_OFF,
                    XI_RIGHT => slx > STICK_OFF,
                    XI_DOWN => sly < -STICK_OFF,
                    XI_UP => sly > STICK_OFF,
                    _ => false,
                };
                if !kept {
                    last_stick_dir = stick_dir;
                    stick_rel_at = now_stick;
                    stick_dir = 0;
                }
            }
            if stick_dir == 0 {
                let (ax, ay) = (slx.abs(), sly.abs());
                let cand = if ax >= STICK_ON && ax * 4 >= ay * 5 {
                    if slx < 0 { XI_LEFT } else { XI_RIGHT }
                } else if ay >= STICK_ON && ay * 4 >= ax * 5 {
                    if sly < 0 { XI_DOWN } else { XI_UP }
                } else {
                    0
                };
                if cand != 0 && !(cand == opp_dir(last_stick_dir) && now_stick.duration_since(stick_rel_at) < SNAPBACK_MS) {
                    stick_dir = cand;
                }
            }
            buttons |= stick_dir;
            // Bloqueo ortogonal: si llegan vertical y horizontal a la vez (diagonal involuntaria en cruceta),
            // conserva el eje ya pulsado y descarta el perpendicular.
            let has_v = buttons & (XI_UP | XI_DOWN) != 0;
            let has_h = buttons & (XI_LEFT | XI_RIGHT) != 0;
            if has_v && has_h {
                if prev & (XI_LEFT | XI_RIGHT) != 0 && prev & (XI_UP | XI_DOWN) == 0 {
                    buttons &= !(XI_UP | XI_DOWN);
                } else {
                    buttons &= !(XI_LEFT | XI_RIGHT);
                }
            }
            // Los botones del atajo son del atajo: una combinacion no debe navegar a la vez que cierra el menu.
            buttons &= !app.state::<crate::state::AppState>().overlay_mask.load(Ordering::Relaxed);
            let held = *ignore.get_or_insert(buttons) & buttons;
            ignore = Some(held);
            let eff = buttons & !held;
            let now = Instant::now();
            for (i, (bit, name, repeats)) in MAP.iter().enumerate() {
                if eff & bit == 0 {
                    continue;
                }
                let fire = if prev & bit == 0 {
                    next[i] = now + REPEAT_FIRST;
                    true
                } else if *repeats && now >= next[i] {
                    next[i] = now + REPEAT_NEXT;
                    true
                } else {
                    false
                };
                if fire {
                    let _ = app.emit_to("quickmenu", "qm-pad", serde_json::json!({ "btn": name }));
                }
            }
            prev = eff;
        }
    });
    if let Err(e) = spawned {
        eprintln!("no se pudo arrancar la navegacion del menu: {e}");
    }
}

#[cfg(not(windows))]
pub fn rumble_tick(_pads: u8) {}

#[cfg(not(windows))]
pub fn rumble_long(_pads: u8, _ms: u64) {}

#[cfg(not(windows))]
pub fn connected_mask() -> u8 {
    0
}

#[cfg(not(windows))]
pub fn menu_nav(_app: AppHandle, _gen: u64) {}

#[cfg(not(windows))]
pub fn rumble(_pads: u8) {}

#[cfg(not(windows))]
pub fn rumble_n(_pads: u8, _n: u8) {}

#[cfg(windows)]
pub fn spawn(app: AppHandle) {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    use tauri::{Emitter, Manager};
    use crate::quickmenu::{self, Src};
    use visor_core::capture::{
        combo_id, pad_mask, ComboDetector, ComboLearner, EdgeDetector, XI_A, XI_B, XI_DOWN, XI_LB, XI_LEFT, XI_LT,
        XI_MUTE, XI_RB, XI_RIGHT, XI_RT, XI_UP, XI_X, XI_Y,
    };

    const MAIN_TRIG_ON: u8 = 128;
    const MAIN_TRIG_OFF: u8 = 55;

    dualsense::spawn();
    std::thread::spawn(move || {
        crate::quiet::keep_responsive();
        let reader = xinput::Reader::new();
        let t0 = Instant::now();
        let mut det = ComboDetector::new(0, 1200);
        let mut audio_det = ComboDetector::new(0, 800);
        let mut menu_det = EdgeDetector::new(0);
        let mut learner = ComboLearner::default();
        let mut was_learning = false;
        let mut last_sent: Option<(u32, bool)> = None;
        let mut connected = [true; 4];
        let mut last_rescan = Instant::now();
        let mut main_was_focused = false;
        let mut main_ignore: Option<u32> = None;
        let mut main_lt = false;
        let mut main_rt = false;
        let mut last_main: Option<MainPad> = None;
        let mut prev_ov_buttons = 0u32;
        let mut tr_up_down_at: Option<Instant> = None;
        let mut tr_up_opened = false;
        let mut tr_up_hold_fired = false;
        let mut x_down_at: Option<Instant> = None;
        let mut x_hold_fired = false;
        let mut down_down_at: Option<Instant> = None;
        let mut down_hold_fired = false;
        const X_HOLD_MS: u64 = 380;
        loop {
            std::thread::sleep(Duration::from_millis(12));
            let st = app.state::<crate::state::AppState>();
            let learning = st.learning_pad.load(Ordering::Relaxed);
            let mask = st.combo_mask.load(Ordering::Relaxed);
            let audio_mask = st.audio_mask.load(Ordering::Relaxed);
            let menu_mask = st.overlay_mask.load(Ordering::Relaxed);
            let reader_ov_visible = crate::reader::overlay::is_visible();
            let mouse_mode = crate::nexus::is_mouse_profile_active();
            let main_focused = !learning && !mouse_mode && crate::platform::own_window_focused() && !quickmenu::is_open();
            dualsense::WANT.store(
                bridge_enabled() || learning || reader_ov_visible || (mask | audio_mask | menu_mask) & XI_MUTE != 0,
                Ordering::Relaxed,
            );
            if learning != was_learning {
                was_learning = learning;
                learner.reset();
                last_sent = None;
            }
            if mask == 0 && audio_mask == 0 && menu_mask == 0 && !learning && !main_focused && !reader_ov_visible {
                // Sin combinacion ni ventana propia delante no hace falta consultar el mando.
                det.mask = 0;
                audio_det.mask = 0;
                menu_det.mask = 0;
                if main_was_focused {
                    main_was_focused = false;
                    main_ignore = None;
                    main_lt = false;
                    main_rt = false;
                    let keep_conn = last_main.as_ref().map(|m| m.connected).unwrap_or(false);
                    let mp = MainPad { connected: keep_conn, focused: false, buttons: 0, lx: 0.0, ly: 0.0, rx: 0.0, ry: 0.0 };
                    let _ = app.emit_to("main", "main-pad", &mp);
                    last_main = Some(mp);
                }
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            // XInputGetState sobre mandos desconectados es lento: solo se reintenta cada 2 s (cada 0,5 s
            // mientras se aprende, para notar enseguida un mando recien encendido).
            let every = if learning { 500 } else { 2000 };
            let rescan = last_rescan.elapsed() > Duration::from_millis(every);
            if rescan {
                last_rescan = Instant::now();
            }
            let mut buttons = 0u32;
            let mut max_lt = 0u8;
            let mut max_rt = 0u8;
            // Mandos que tienen pulsado algo de la combinacion (para vibrar solo el que captura).
            let mut pressing = 0u8;
            let mut lx = 0f32;
            let mut ly = 0f32;
            let mut rx = 0f32;
            let mut ry = 0f32;
            let mut best_l = 0f32;
            let mut best_r = 0f32;
            for (i, c) in connected.iter_mut().enumerate() {
                if !*c && !rescan {
                    continue;
                }
                match reader.read_all(i as u32) {
                    Some(s) => {
                        *c = true;
                        max_lt = max_lt.max(s[1] as u8);
                        max_rt = max_rt.max(s[2] as u8);
                        let m = pad_mask(s[0] as u16, s[1] as u8, s[2] as u8);
                        buttons |= m;
                        if m & (mask | audio_mask | menu_mask) != 0 {
                            pressing |= 1 << i;
                        }
                        if main_focused {
                            let ax_lx = norm_axis(s[3]);
                            let ax_ly = norm_axis(-s[4]);
                            let ml = ax_lx * ax_lx + ax_ly * ax_ly;
                            if ml > best_l {
                                best_l = ml;
                                lx = ax_lx;
                                ly = ax_ly;
                            }
                            let ax_rx = norm_axis(s[5]);
                            let ax_ry = norm_axis(-s[6]);
                            let mr = ax_rx * ax_rx + ax_ry * ax_ry;
                            if mr > best_r {
                                best_r = mr;
                                rx = ax_rx;
                                ry = ax_ry;
                            }
                        }
                    }
                    None => *c = false,
                }
            }
            let xinput_any = connected.iter().any(|c| *c);
            let mut any = xinput_any;
            if !xinput_any {
                if let Some(ds) = dualsense::snapshot() {
                    any = true;
                    max_lt = max_lt.max(ds.lt);
                    max_rt = max_rt.max(ds.rt);
                    buttons |= ds.buttons;
                    if ds.buttons & (mask | audio_mask | menu_mask) != 0 {
                        pressing |= BRIDGE_PAD_BIT;
                    }
                    if main_focused {
                        let ax_lx = norm_axis(ds.lx);
                        let ax_ly = norm_axis(-ds.ly);
                        let ml = ax_lx * ax_lx + ax_ly * ax_ly;
                        if ml > best_l {
                            lx = ax_lx;
                            ly = ax_ly;
                        }
                        let ax_rx = norm_axis(ds.rx);
                        let ax_ry = norm_axis(-ds.ry);
                        let mr = ax_rx * ax_rx + ax_ry * ax_ry;
                        if mr > best_r {
                            rx = ax_rx;
                            ry = ax_ry;
                        }
                    }
                }
            } else if dualsense::pressed() {
                buttons |= XI_MUTE;
            }

            if main_focused {
                // Histeresis de gatillos LT/RT en la UI para evitar rebotes al rozar el umbral.
                if max_lt >= MAIN_TRIG_ON { main_lt = true; }
                else if max_lt < MAIN_TRIG_OFF { main_lt = false; }
                if max_rt >= MAIN_TRIG_ON { main_rt = true; }
                else if max_rt < MAIN_TRIG_OFF { main_rt = false; }
                let mut main_btns = buttons & !(XI_LT | XI_RT);
                if main_lt { main_btns |= XI_LT; }
                if main_rt { main_btns |= XI_RT; }

                if !main_was_focused {
                    main_ignore = Some(main_btns);
                }
                let held = *main_ignore.get_or_insert(main_btns) & main_btns;
                main_ignore = Some(held);
                let eff = main_btns & !held;
                let mp = MainPad { connected: any, focused: true, buttons: eff, lx, ly, rx, ry };
                if last_main.as_ref() != Some(&mp) {
                    let _ = app.emit_to("main", "main-pad", &mp);
                    last_main = Some(mp);
                }
            } else {
                main_ignore = None;
                main_lt = false;
                main_rt = false;
                if main_was_focused {
                    let mp = MainPad { connected: any, focused: false, buttons: 0, lx: 0.0, ly: 0.0, rx: 0.0, ry: 0.0 };
                    let _ = app.emit_to("main", "main-pad", &mp);
                    last_main = Some(mp);
                }
            }
            main_was_focused = main_focused;

            if learning {
                det.mask = 0;
                audio_det.mask = 0;
                menu_det.mask = 0;
                let got = learner.update(buttons);
                let cur = got.unwrap_or(learner.current());
                if got.is_some() {
                    st.learning_pad.store(false, Ordering::Relaxed);
                    let _ = app.emit("learn-pad", LearnPad { combo: combo_id(cur), connected: any, done: true });
                } else if last_sent != Some((cur, any)) {
                    last_sent = Some((cur, any));
                    let _ = app.emit("learn-pad", LearnPad { combo: combo_id(cur), connected: any, done: false });
                }
                continue;
            }

            det.mask = mask;
            audio_det.mask = audio_mask;
            menu_det.mask = menu_mask;
            match menu_det.update(buttons) {
                // Sin partida, el boton trae el visor al monitor del raton o lo minimiza si ya esta delante.
                Some(true) if !(crate::client::is_paired(&app) && crate::client::moonlight_in_foreground()) && quickmenu::idle_trigger(&app) => {}
                // La ventana principal del visor delante no abre el menu, pero si el menu ya esta abierto el mando lo cierra.
                Some(true) if !crate::platform::own_window_focused() || quickmenu::is_open() => {
                    if crate::client::is_paired(&app) && crate::client::moonlight_in_foreground() {
                        crate::client::toggle_remote_overlay(&app);
                    } else {
                        quickmenu::trigger_down(&app, Src::Pad, pressing);
                    }
                }
                Some(false) => quickmenu::trigger_up(&app, Src::Pad),
                _ => {}
            }
            let now = t0.elapsed().as_millis() as u64;
            // Con el visor delante el mando navega por los menus: ni captura ni cambia el audio.
            let fired = det.update(buttons, now);
            let audio_fired = audio_det.update(buttons, now);
            if (fired || audio_fired) && !crate::platform::own_window_focused() && !quickmenu::is_open() {
                // Si las dos combinaciones comparten botones, gana la mas especifica (la que tiene mas botones).
                let audio_wins = audio_fired && (!fired || audio_mask.count_ones() > mask.count_ones());
                if audio_wins {
                    crate::outputs::cycle_with_feedback(&app, pressing);
                } else if !(crate::client::is_paired(&app) && crate::client::moonlight_in_foreground()) {
                    // Con Moonlight en primer plano en un PC cliente, el mando ya llega al host y su combo captura alli.
                    crate::snap::trigger_from_pad(&app, pressing);
                }
            }

            // Puente de mando al overlay de lectura japonesa (`Visor-Lectura-JP`, ODL-8 + gráfico v2).
            if reader_ov_visible && !crate::platform::own_window_focused() && !quickmenu::is_open() {
                let mut ov_btns = buttons;
                // Si se esta pulsando una combinacion de captura/menu/audio, no disparamos atajos del overlay.
                for cm in [mask, audio_mask, menu_mask] {
                    if cm != 0 && (buttons & cm) == cm {
                        ov_btns &= !cm;
                    }
                }
                let newly = ov_btns & !prev_ov_buttons;
                let released = prev_ov_buttons & !ov_btns;
                prev_ov_buttons = ov_btns;

                let tr_open = crate::reader::hotkey::is_translation_open();
                let panel_open = crate::reader::overlay::is_panel_open();

                // Botón X (toque corto = guardar rápido en 1 toque; mantener >= 380 ms = abrir modal de ajuste).
                if tr_open || panel_open {
                    if newly & XI_X != 0 {
                        x_down_at = Some(Instant::now());
                        x_hold_fired = false;
                    } else if ov_btns & XI_X != 0 {
                        if !x_hold_fired {
                            if let Some(t0) = x_down_at {
                                if t0.elapsed() >= Duration::from_millis(X_HOLD_MS) {
                                    x_hold_fired = true;
                                    crate::reader::overlay::emit_pad_action(&app, "saveAdjust");
                                    rumble_tick(connected_mask());
                                }
                            }
                        }
                    } else if released & XI_X != 0 {
                        let was_hold = x_hold_fired;
                        let had_down = x_down_at.is_some();
                        x_down_at = None;
                        x_hold_fired = false;
                        if had_down && !was_hold {
                            crate::reader::overlay::emit_pad_action(&app, "saveQuick");
                            rumble_tick(connected_mask());
                        }
                    }
                } else {
                    x_down_at = None;
                    x_hold_fired = false;
                }

                // Botón ↓ en reposo (sin traductor ni panel abierto):
                // toque corto = guardar frase en 1 toque sin abrir traductor; mantener >= 380 ms = ajustar onda/captura.
                if !tr_open && !panel_open {
                    if newly & XI_DOWN != 0 {
                        down_down_at = Some(Instant::now());
                        down_hold_fired = false;
                    } else if ov_btns & XI_DOWN != 0 {
                        if !down_hold_fired {
                            if let Some(t0) = down_down_at {
                                if t0.elapsed() >= Duration::from_millis(X_HOLD_MS) {
                                    down_hold_fired = true;
                                    crate::reader::overlay::emit_pad_action(&app, "saveSentenceAdjust");
                                    rumble_tick(connected_mask());
                                }
                            }
                        }
                    } else if released & XI_DOWN != 0 {
                        let was_hold = down_hold_fired;
                        let had_down = down_down_at.is_some();
                        down_down_at = None;
                        down_hold_fired = false;
                        if had_down && !was_hold {
                            crate::reader::overlay::emit_pad_action(&app, "saveSentenceQuick");
                            rumble_tick(connected_mask());
                        }
                    }
                } else {
                    down_down_at = None;
                    down_hold_fired = false;
                }

                if tr_open {
                    // Con el gráfico abierto: ↑ rápido cierra, mantener ↑ abre Verbos y al soltar vuelve al Mapa;
                    // ↓ alterna Mapa/Verbos; LB = Mapa; RB = Verbos; X = guardar frase (mantener = ajustar);
                    // Y = modo elegir palabra (←/→ navegar, A/X guardar en Vocabulario); B cierra.
                    if newly & XI_UP != 0 {
                        tr_up_down_at = Some(Instant::now());
                        tr_up_opened = false;
                        tr_up_hold_fired = false;
                    } else if ov_btns & XI_UP != 0 {
                        if !tr_up_opened && !tr_up_hold_fired {
                            if let Some(t0) = tr_up_down_at {
                                if t0.elapsed() >= Duration::from_millis(crate::reader::hotkey::HOLD_MS) {
                                    tr_up_hold_fired = true;
                                    crate::reader::overlay::emit_pad_action(&app, "verbsHoldStart");
                                }
                            }
                        }
                    } else if released & XI_UP != 0 {
                        let was_open = tr_up_opened;
                        let was_hold = tr_up_hold_fired;
                        tr_up_down_at = None;
                        tr_up_opened = false;
                        tr_up_hold_fired = false;
                        if was_open {
                            // Acaba de abrir con esta pulsación: no cerrar al soltar.
                        } else if was_hold {
                            crate::reader::overlay::emit_pad_action(&app, "verbsHoldEnd");
                        } else {
                            crate::reader::overlay::emit_pad_action(&app, "close");
                        }
                    }

                    if newly & XI_B != 0 {
                        crate::reader::overlay::emit_pad_action(&app, "close");
                    } else if newly & XI_Y != 0 {
                        crate::reader::overlay::emit_pad_action(&app, "trWordPickToggle");
                    } else if newly & XI_A != 0 {
                        crate::reader::overlay::emit_pad_action(&app, "trConfirm");
                    } else if newly & XI_LEFT != 0 {
                        crate::reader::overlay::emit_pad_action(&app, "wordPrev");
                    } else if newly & XI_RIGHT != 0 {
                        crate::reader::overlay::emit_pad_action(&app, "wordNext");
                    } else if newly & XI_DOWN != 0 {
                        crate::reader::overlay::emit_pad_action(&app, "verbsToggle");
                    } else if newly & XI_LB != 0 {
                        crate::reader::overlay::emit_pad_action(&app, "screenMap");
                    } else if newly & XI_RB != 0 {
                        crate::reader::overlay::emit_pad_action(&app, "screenVerbs");
                    }
                } else {
                    if released & XI_UP != 0 {
                        tr_up_down_at = None;
                        tr_up_opened = false;
                        tr_up_hold_fired = false;
                    }
                    // Quitamos XI_X (y XI_DOWN en reposo) porque ya los gestionan arriba los detectores toque corto / largo.
                    let mut newly_filtered = newly & !XI_X;
                    if !panel_open {
                        newly_filtered &= !XI_DOWN;
                    }
                    if let Some(act) = visor_core::jp::overlay::map_overlay_pad_action(newly_filtered, panel_open) {
                        if act == "translate" {
                            tr_up_down_at = Some(Instant::now());
                            tr_up_opened = true;
                            tr_up_hold_fired = false;
                            crate::reader::overlay::emit_pad_action(&app, "translate");
                        } else {
                            crate::reader::overlay::emit_pad_action(&app, act);
                            if act == "anki" || act == "known" {
                                rumble_tick(connected_mask());
                            }
                        }
                    }
                }
            } else {
                prev_ov_buttons = buttons;
                tr_up_down_at = None;
                tr_up_opened = false;
                tr_up_hold_fired = false;
                x_down_at = None;
                x_hold_fired = false;
                down_down_at = None;
                down_hold_fired = false;
            }
        }
    });
}

#[cfg(not(windows))]
pub fn spawn(_app: AppHandle) {}
