//! Indicador «● REC 0:03» sobre la pantalla del juego: ventana Tauri pequena, transparente, siempre encima, sin foco y
//! que no captura clics (`rec.html`), en la esquina superior derecha del monitor del juego. Se crea la primera vez que
//! hace falta y despues solo se muestra, se oculta y se actualiza (`window.__rec(estado, segundos)`).
//! No se ve sobre juegos en pantalla completa exclusiva; en ventana o sin bordes si.
//! Mientras se ve, un hilo lo vuelve a poner encima cada 250 ms: al hacer clic en el juego (sobre todo si va sin bordes a
//! pantalla completa o se pone el mismo «siempre encima») Windows lo sube por encima del indicador y este desaparecia.
use crate::state::AppState;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "recindicator";
const W: f64 = 190.0;
/// Ancho del cartel con un texto (nombre de la salida de audio).
const W_TEXT: f64 = 330.0;
/// Ancho del aviso de meta de lectura cumplida.
const W_GOAL: f64 = 404.0;
const H: f64 = 44.0;
/// Alto del aviso de meta cumplida (título y subtítulo, y el contador de días).
const H_GOAL: f64 = 70.0;
const MARGIN: i32 = 18;

static APP: std::sync::Mutex<Option<AppHandle>> = std::sync::Mutex::new(None);
/// El indicador esta visible (el hilo que lo mantiene encima sigue mientras sea `true`).
static VISIBLE: AtomicBool = AtomicBool::new(false);
static KEEPER: AtomicBool = AtomicBool::new(false);
/// Numero del ultimo cartel de texto: el que lo oculta solo lo hace si no salio otro mientras tanto.
static FLASH_GEN: AtomicU64 = AtomicU64::new(0);
/// Ancho (logico) con el que se coloca ahora la ventana.
static WIDTH: AtomicU64 = AtomicU64::new(0);
/// Alto (logico) con el que se coloca ahora la ventana.
static HEIGHT: AtomicU64 = AtomicU64::new(44);

/// Guarda el `AppHandle` para poder mostrar el indicador desde cualquier hilo.
pub fn init(app: &AppHandle) {
    *APP.lock().unwrap() = Some(app.clone());
}

/// Muestra el indicador con un estado: "recording" (REC y segundos), "done" (✓ y segundos) o "error".
pub fn show(state: &'static str, secs: u64) {
    show_with(state, secs, "");
}

/// Cartel breve con un texto («🔊 Auriculares») sobre el juego. No toca el indicador si se esta grabando.
pub fn flash(text: &str) {
    flash_as("audio", text, 2200);
}

/// Aviso «meta de lectura cumplida» sobre el juego: `key` es el anillo (`vn` azul, `jvn` rosa), `days` la racha,
/// `title` el titular y `sub` un subtítulo opcional. La pagina recibe todo junto en el texto (`clave|dias|titular|sub`).
pub fn goal(key: &str, days: u32, title: &str, sub: &str) {
    let text = if sub.is_empty() { format!("{key}|{days}|{title}") } else { format!("{key}|{days}|{title}|{sub}") };
    flash_as("goal", &text, 4500);
}

fn flash_as(state: &'static str, text: &str, ms: u64) {
    if crate::audio::is_recording() {
        return;
    }
    let Some(app) = APP.lock().unwrap().clone() else { return };
    let gen = FLASH_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    show_with(state, 0, text);
    let _ = std::thread::Builder::new().name("flash-hide".into()).spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        if FLASH_GEN.load(Ordering::SeqCst) == gen && !crate::audio::is_recording() {
            hide(&app);
        }
    });
}

fn show_with(state: &'static str, secs: u64, text: &str) {
    let Some(app) = APP.lock().unwrap().clone() else { return };
    let app2 = app.clone();
    let text = text.to_string();
    let w = match state {
        "audio" => W_TEXT,
        "goal" => W_GOAL,
        _ => W,
    };
    WIDTH.store(w as u64, Ordering::SeqCst);
    HEIGHT.store(if state == "goal" { H_GOAL } else { H } as u64, Ordering::SeqCst);
    if state != "audio" && state != "goal" {
        // Un cartel de texto pendiente no debe ocultar el indicador que sale ahora.
        FLASH_GEN.fetch_add(1, Ordering::SeqCst);
    }
    let _ = app.run_on_main_thread(move || {
        let app = app2;
        let win = match app.get_webview_window(LABEL) {
            Some(w) => w,
            None => match build(&app, state, secs, &text) {
                Some(w) => w,
                None => return,
            },
        };
        place(&app, &win);
        show_quiet(&win);
        let t = serde_json::to_string(&text).unwrap_or_else(|_| "\"\"".into());
        let _ = win.eval(format!("window.__rec&&window.__rec('{state}',{secs},{t})"));
    });
    VISIBLE.store(true, Ordering::SeqCst);
    keep_on_top(app);
}

/// Codifica un texto para ponerlo en la URL de la pagina del indicador.
fn pct(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Hilo que, mientras el indicador se ve, lo devuelve encima de todo (sin activarlo).
fn keep_on_top(app: AppHandle) {
    if KEEPER.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new().name("rec-top".into()).spawn(move || {
        while VISIBLE.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(250));
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(w) = a.get_webview_window(LABEL) {
                    to_top(&w);
                }
            });
        }
        KEEPER.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        KEEPER.store(false, Ordering::SeqCst);
    }
}

/// El indicador esta en pantalla (la miniatura de captura se coloca debajo).
pub fn is_visible() -> bool {
    VISIBLE.load(Ordering::SeqCst)
}

/// Alto fisico ocupado por el indicador en la esquina (margen incluido), con la escala de `scale`.
pub fn corner_height(scale: f64) -> i32 {
    MARGIN + (HEIGHT.load(Ordering::SeqCst) as f64 * scale) as i32
}

pub fn hide(app: &AppHandle) {
    VISIBLE.store(false, Ordering::SeqCst);
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = app2.get_webview_window(LABEL) {
            hide_quiet(&w);
        }
    });
}

fn build(app: &AppHandle, state: &str, secs: u64, text: &str) -> Option<tauri::WebviewWindow> {
    let url = format!("rec.html?s={state}&t={secs}&x={}", pct(text));
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(url.into()))
        .title("REC")
        .inner_size(WIDTH.load(Ordering::SeqCst).max(W as u64) as f64, HEIGHT.load(Ordering::SeqCst) as f64)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| eprintln!("No se pudo crear el indicador de grabacion: {e}"))
        .ok()?;
    no_activate(&w);
    Some(w)
}

#[cfg(windows)]
fn should_exclude_from_capture() -> bool {
    !crate::stream::is_streaming() && crate::display::virtual_monitor().is_none()
}

#[cfg(windows)]
fn sync_capture_affinity(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
    let affinity = if should_exclude_from_capture() { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    unsafe {
        let _ = SetWindowDisplayAffinity(hwnd, affinity);
    }
}

/// Estilos de Windows para que nunca robe el foco ni salga en Alt+Tab, sea 100% click-through sin usar
/// `w.set_ignore_cursor_events` (que en `tao` oculta ventanas creadas con `visible(false)`), y quede fuera
/// de las capturas locales (salvo en streaming).
#[cfg(windows)]
pub(crate) fn no_activate(w: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };
    if let Ok(h) = w.hwnd() {
        let hwnd = HWND(h.0);
        unsafe {
            let old_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let ex = old_ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
            if ex != old_ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
        }
        sync_capture_affinity(hwnd);
    }
}

#[cfg(not(windows))]
pub(crate) fn no_activate(_w: &tauri::WebviewWindow) {}

/// Estilos para la ventana del menu sobre el juego: oculta en Alt+Tab y excluida de las capturas (salvo en
/// streaming), pero sin `WS_EX_NOACTIVATE` para que pueda tomar el foco y hacer que Magpie ceda el `HWND_TOPMOST`.
#[cfg(windows)]
pub(crate) fn no_activate_clickable(w: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW};
    if let Ok(h) = w.hwnd() {
        let hwnd = HWND(h.0);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_NOACTIVATE.0 as isize));
        }
        sync_capture_affinity(hwnd);
    }
}

#[cfg(not(windows))]
pub(crate) fn no_activate_clickable(_w: &tauri::WebviewWindow) {}

/// Ventana que tiene ahora el primer plano (para devolverselo al cerrar el menu).
#[cfg(windows)]
pub(crate) fn current_foreground() -> Option<isize> {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let h = unsafe { GetForegroundWindow() };
    (!h.is_invalid() && !h.0.is_null()).then_some(h.0 as isize)
}

#[cfg(not(windows))]
pub(crate) fn current_foreground() -> Option<isize> {
    None
}

/// Coloca, muestra y lleva al primer plano la ventana del menu sobre el juego, sin acoplar el hilo que llama
/// (nunca el principal) al hilo del juego: con el juego suspendido o tardando, `AttachThreadInput` + `SetFocus`
/// podian colgar a quien llamase para siempre, sin pintar nada. Si Windows niega el primer plano no pasa nada:
/// el teclado entra por el gancho de bajo nivel y el mando por `pad::menu_nav`, el menu no necesita el foco.
/// Devuelve si `SetForegroundWindow` lo acepto y el pid que quedo en primer plano (para el registro).
#[cfg(windows)]
pub(crate) fn raise_menu(w: &tauri::WebviewWindow, x: i32, y: i32, width: u32, height: u32) -> (bool, Option<u32>) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP};
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow, SetWindowPos,
        HWND_TOPMOST, SWP_NOOWNERZORDER, SWP_SHOWWINDOW,
    };
    let Ok(h) = w.hwnd() else { return (false, None) };
    let hwnd = HWND(h.0);
    no_activate_clickable(w);
    let framed = strip_frame(hwnd);
    unsafe {
        let mut flags = SWP_NOOWNERZORDER | SWP_SHOWWINDOW;
        if framed {
            flags |= windows::Win32::UI::WindowsAndMessaging::SWP_FRAMECHANGED;
        }
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, width as i32, height as i32, flags);
        // Cuando el atajo viene de XInput (mando), Windows no considera al proceso con entrada reciente y
        // `SetForegroundWindow` falla sin soltar el bloqueo de primer plano con un evento inocuo (`vk = 0`).
        keybd_event(0, 0, KEYEVENTF_KEYUP, 0);
        let fg_ok = SetForegroundWindow(hwnd).as_bool();
        let _ = BringWindowToTop(hwnd);
        let fg = GetForegroundWindow();
        let mut pid = 0u32;
        if !fg.is_invalid() && !fg.0.is_null() {
            let _ = GetWindowThreadProcessId(fg, Some(&mut pid));
        }
        (fg_ok, (pid != 0).then_some(pid))
    }
}

/// Quita la barra de título y el borde si la ventana los ha recuperado (en streaming se ha visto el menú con barra
/// y botón de cerrar). Devuelve `true` si había que quitarlos, para que `SetWindowPos` repinte el marco.
#[cfg(windows)]
fn strip_frame(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_STYLE, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
        WS_THICKFRAME,
    };
    let frame = (WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0) as isize;
    unsafe {
        let st = GetWindowLongPtrW(hwnd, GWL_STYLE);
        if st & frame == 0 {
            return false;
        }
        crate::quickmenu::log(&format!("la ventana tenia marco (estilo {st:#x}): lo quito"));
        SetWindowLongPtrW(hwnd, GWL_STYLE, (st & !frame) | WS_POPUP.0 as isize);
    }
    true
}

#[cfg(not(windows))]
pub(crate) fn raise_menu(w: &tauri::WebviewWindow, _x: i32, _y: i32, _width: u32, _height: u32) -> (bool, Option<u32>) {
    let _ = w.show();
    (true, None)
}

/// En streaming el juego suele dejar el cursor encerrado (`ClipCursor`) y oculto bajo su ventana: al abrir el menu
/// lo suelta y lo lleva al centro del menu, para que Apollo lo dibuje y el raton del cliente lo mueva.
/// Ademas lo fuerza visible: corre en el hilo principal (el de la ventana del menu), asi que `ShowCursor` sube el
/// contador de ese hilo; y un movimiento nulo de raton quita la supresion de Windows cuando lo ultimo fue mando o tactil.
#[cfg(windows)]
pub(crate) fn free_cursor(x: i32, y: i32, width: u32, height: u32) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT};
    use windows::Win32::UI::WindowsAndMessaging::{
        ClipCursor, GetCursorInfo, LoadCursorW, SetCursor, SetCursorPos, ShowCursor, CURSORINFO, CURSOR_SHOWING, IDC_ARROW,
    };
    let info = || unsafe {
        let mut ci = CURSORINFO { cbSize: std::mem::size_of::<CURSORINFO>() as u32, ..Default::default() };
        let ok = GetCursorInfo(&mut ci).is_ok();
        (ok && ci.flags.0 & CURSOR_SHOWING.0 != 0, ci.flags.0)
    };
    unsafe {
        let _ = ClipCursor(None);
        let _ = SetCursorPos(x + width as i32 / 2, y + height as i32 / 2);
        let (before, flags) = info();
        for _ in 0..16 {
            if ShowCursor(true) >= 0 {
                break;
            }
        }
        if let Ok(arrow) = LoadCursorW(None, IDC_ARROW) {
            SetCursor(Some(arrow));
        }
        let mv = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } },
        };
        SendInput(&[mv], std::mem::size_of::<INPUT>() as i32);
        let (after, flags2) = info();
        crate::quickmenu::log(&format!(
            "streaming: cursor soltado en el centro; visible antes={before} (flags {flags:#x}), despues={after} (flags {flags2:#x})"
        ));
    }
}

#[cfg(not(windows))]
pub(crate) fn free_cursor(_x: i32, _y: i32, _width: u32, _height: u32) {}

/// Devuelve el primer plano a la ventana que lo tenia antes de abrir el menu (si sigue existiendo). Sin acople:
/// al cerrar, el primer plano ya es nuestro y Windows lo permite sin pedir ayuda al hilo ajeno.
#[cfg(windows)]
pub(crate) fn restore_foreground(prev: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP};
    use windows::Win32::UI::WindowsAndMessaging::{IsWindow, SetForegroundWindow};
    let hwnd = HWND(prev as *mut core::ffi::c_void);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        keybd_event(0, 0, KEYEVENTF_KEYUP, 0);
        let _ = SetForegroundWindow(hwnd);
    }
}

#[cfg(not(windows))]
pub(crate) fn restore_foreground(_prev: isize) {}

/// Lo pone el primero de las ventanas «siempre encima», sin activarlo ni moverlo.
/// Si ya es la topmost mas alta no llama a `SetWindowPos`, evitando reordenar DWM cada 250 ms sobre juegos en 4K.
#[cfg(windows)]
pub(crate) fn to_top(w: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GW_HWNDPREV, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, WS_EX_TOPMOST,
    };
    if let Ok(h) = w.hwnd() {
        let hwnd = HWND(h.0);
        unsafe {
            let already_top = match GetWindow(hwnd, GW_HWNDPREV) {
                Ok(prev) if !prev.0.is_null() => (GetWindowLongPtrW(prev, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) == 0,
                _ => true,
            };
            if !already_top {
                let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
            }
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn to_top(_w: &tauri::WebviewWindow) {}

/// Muestra la ventana encima de todo sin activarla. Reaplica `no_activate` antes de mostrar por si `tao`
/// reinicio `GWL_EXSTYLE` al mover/redimensionar la ventana.
#[cfg(windows)]
pub(crate) fn show_quiet(w: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW};
    no_activate(w);
    if let Ok(h) = w.hwnd() {
        let hwnd = HWND(h.0);
        sync_capture_affinity(hwnd);
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
        }
    }
}

/// Re-eleva todos los avisos visibles (`recindicator` racha/audio/REC, `shotpeek` capturas, `achpop` logros,
/// `quickmenu` y HUD nativo) por encima de `reader-overlay` en modo una pantalla.
pub(crate) fn raise_overlays_above_reader(app: &AppHandle) {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
        for label in ["recindicator", "shotpeek", "achpop", "quickmenu"] {
            if let Some(w) = app.get_webview_window(label) {
                let vis = w
                    .hwnd()
                    .ok()
                    .map(|h| unsafe { IsWindowVisible(HWND(h.0)).as_bool() })
                    .unwrap_or(false);
                if vis {
                    to_top(&w);
                }
            }
        }
        crate::hud::raise_if_visible();
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
}

#[cfg(not(windows))]
pub(crate) fn show_quiet(w: &tauri::WebviewWindow) {
    let _ = w.show();
}

#[cfg(windows)]
pub(crate) fn hide_quiet(w: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    if let Ok(h) = w.hwnd() {
        unsafe {
            let _ = ShowWindow(HWND(h.0), SW_HIDE);
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn hide_quiet(w: &tauri::WebviewWindow) {
    let _ = w.hide();
}

/// Esquina superior derecha del monitor donde esta la ventana del juego.
fn place(app: &AppHandle, win: &tauri::WebviewWindow) {
    let pid = active_pid(app);
    let m = crate::reader::monitor::game_monitor(pid);
    // Primero en el monitor, para que el factor de escala sea el suyo; luego en la esquina.
    let _ = win.set_position(tauri::PhysicalPosition::new(m.x + 10, m.y + 10));
    let scale = win.scale_factor().unwrap_or(1.0);
    let w = match WIDTH.load(Ordering::SeqCst) {
        0 => W,
        n => n as f64,
    };
    let h = HEIGHT.load(Ordering::SeqCst) as f64;
    let _ = win.set_size(tauri::LogicalSize::new(w, h));
    let wpx = (w * scale) as i32;
    let _ = win.set_position(tauri::PhysicalPosition::new(m.x + m.w as i32 - wpx - MARGIN, m.y + MARGIN));
}

/// Proceso del juego en marcha (o de la novela con el lector abierto), para saber en que monitor esta.
pub(crate) fn active_pid(app: &AppHandle) -> Option<u32> {
    let st = app.state::<AppState>();
    let p = st.active.lock().unwrap().as_ref().and_then(|a| a.pids.lock().unwrap().first().copied());
    p.or_else(|| crate::texthook::status().proc.map(|p| p.pid))
}
