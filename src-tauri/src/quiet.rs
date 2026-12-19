//! La app en silencio durante la partida (plan `docs/planes/juego-primero.md`, parte A).
//!
//! - `in_game`: una sola puerta que consultan los hilos de fondo para no competir con el juego.
//! - Ventana principal dormida: hoy se queda detras del juego a pantalla completa; con el juego delante unos segundos
//!   se oculta su WebView2 (deja de pintar, de animar y de sondear el mando) y se suspende (`TrySuspend`: Windows
//!   puede reutilizar su memoria). La ventana nativa sigue en su sitio: al volver al visor (foco) o al acabar la
//!   partida se despierta y aparece tal cual estaba.
//! - Prioridad: el proceso pasa a `BELOW_NORMAL` durante la partida (vuelve a la normal con el menu sobre el juego
//!   abierto). Los hilos que atienden el atajo (mando, raton, bucle principal) se suben con `keep_responsive`: si un
//!   gancho de bajo nivel tarda demasiado, Windows lo quita sin avisar y el menu dejaria de abrirse. Por lo mismo no
//!   se recorta la memoria de la propia app.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use tauri::{AppHandle, Manager};

static IN_GAME: AtomicBool = AtomicBool::new(false);
/// La WebView de "main" esta oculta y suspendida por nosotros.
static ASLEEP: AtomicBool = AtomicBool::new(false);
/// Segundos seguidos con el juego delante (los cuenta `tick`).
static FRONT_SECS: AtomicU32 = AtomicU32::new(0);

/// Segundos con el juego delante antes de dormir la ventana principal. Da tiempo a que la interfaz atienda
/// `game-started` (contexto del menu sobre el juego, aviso de meta) antes de suspenderla.
const SLEEP_AFTER: u32 = 4;
/// Cada cuanto se vuelve a pedir la suspension por si algo (un evento) la desperto.
const RESUSPEND_EVERY: u32 = 60;

/// Hay una partida en marcha en este equipo.
pub fn in_game() -> bool {
    IN_GAME.load(Ordering::Relaxed)
}

/// Desde `launcher::start_at`, justo tras marcar la partida.
pub fn game_started() {
    IN_GAME.store(true, Ordering::SeqCst);
    FRONT_SECS.store(0, Ordering::SeqCst);
    set_low(true);
}

/// Desde el vigilante, al dar la partida por terminada y antes de traer el visor delante.
pub fn game_ended(app: &AppHandle) {
    IN_GAME.store(false, Ordering::SeqCst);
    FRONT_SECS.store(0, Ordering::SeqCst);
    wake_main(app);
    set_low(false);
}

/// Una vez por segundo desde el vigilante. `game_front`: el juego esta en primer plano.
pub fn tick(app: &AppHandle, game_front: bool) {
    if !in_game() {
        return;
    }
    if main_in_front(app) {
        FRONT_SECS.store(0, Ordering::SeqCst);
        wake_main(app);
        return;
    }
    let n = if game_front && !crate::quickmenu::is_open() { FRONT_SECS.fetch_add(1, Ordering::SeqCst) + 1 } else {
        FRONT_SECS.store(0, Ordering::SeqCst);
        0
    };
    if n >= SLEEP_AFTER && !ASLEEP.load(Ordering::SeqCst) {
        sleep_main(app);
    } else if n > SLEEP_AFTER && ASLEEP.load(Ordering::SeqCst) && (n - SLEEP_AFTER) % RESUSPEND_EVERY == 0 {
        suspend_main(app);
    }
}

/// La ventana principal ha tomado el foco (alt-tab, «Ir al visor»...): se despierta ya, sin esperar al vigilante.
/// Desde otro hilo: dentro del propio evento de foco, las llamadas a WebView2 serian reentrantes.
pub fn main_focused(app: &AppHandle) {
    FRONT_SECS.store(0, Ordering::SeqCst);
    if ASLEEP.load(Ordering::SeqCst) {
        let app = app.clone();
        std::thread::spawn(move || wake_main(&app));
    }
}

fn main_in_front(app: &AppHandle) -> bool {
    #[cfg(windows)]
    {
        let main = crate::launcher::main_hwnd(app);
        let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
        main != 0 && fg.0 as isize == main
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        false
    }
}

fn sleep_main(app: &AppHandle) {
    if ASLEEP.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::quickmenu::log("silencio: ventana principal dormida");
    with_main(app, |c| {
        #[cfg(windows)]
        unsafe {
            c.SetIsVisible(false)?;
            suspend(c)?;
        }
        Ok(())
    });
}

fn suspend_main(app: &AppHandle) {
    with_main(app, |c| {
        #[cfg(windows)]
        unsafe {
            // Solo si sigue oculta: un despertar a medias no se vuelve a dormir aqui.
            let mut visible = windows::core::BOOL::default();
            c.IsVisible(&mut visible)?;
            if !visible.as_bool() {
                suspend(c)?;
            }
        }
        Ok(())
    });
}

fn wake_main(app: &AppHandle) {
    if !ASLEEP.swap(false, Ordering::SeqCst) {
        return;
    }
    crate::quickmenu::log("silencio: ventana principal despierta");
    with_main(app, |c| {
        #[cfg(windows)]
        unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2_3, COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
            };
            use windows::core::Interface;
            if let Ok(w3) = c.CoreWebView2().and_then(|w| w.cast::<ICoreWebView2_3>()) {
                let _ = w3.Resume();
            }
            c.SetIsVisible(true)?;
            if crate::platform::own_window_focused() {
                let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
        Ok(())
    });
}

#[cfg(windows)]
type Controller = webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
#[cfg(not(windows))]
type Controller = ();

/// Ejecuta `f` con el controlador de la WebView de "main" (en el hilo principal, que es donde vive).
fn with_main(app: &AppHandle, f: impl FnOnce(&Controller) -> FResult + Send + 'static) {
    let Some(w) = app.get_webview_window("main") else { return };
    let r = w.with_webview(move |pw| {
        #[cfg(windows)]
        let c = pw.controller();
        #[cfg(not(windows))]
        let c = {
            let _ = pw;
        };
        if let Err(e) = f(&c) {
            crate::quickmenu::log(&format!("silencio: la webview no respondio: {e}"));
        }
    });
    if let Err(e) = r {
        crate::quickmenu::log(&format!("silencio: sin acceso a la webview: {e}"));
    }
}

#[cfg(windows)]
type FResult = windows::core::Result<()>;
#[cfg(not(windows))]
type FResult = Result<(), String>;

#[cfg(windows)]
unsafe fn suspend(c: &Controller) -> windows::core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::TrySuspendCompletedHandler;
    use windows::core::Interface;
    let w3 = c.CoreWebView2()?.cast::<ICoreWebView2_3>()?;
    let handler = TrySuspendCompletedHandler::create(Box::new(|r, ok| {
        if r.is_err() || !ok {
            crate::quickmenu::log("silencio: WebView2 no se dejo suspender (sigue oculta)");
        }
        Ok(())
    }));
    w3.TrySuspend(&handler)
}

/// Prioridad del proceso y de sus WebView2 hijas: baja (y EcoQoS en WebView2) durante la partida,
/// normal fuera de ella o con el menu sobre el juego abierto.
pub fn set_low(low: bool) {
    #[cfg(windows)]
    {
        unsafe {
            use windows::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS};
            let class = if low { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
            let _ = SetPriorityClass(GetCurrentProcess(), class);
        }
        // Las hijas WebView2 se ajustan en un hilo aparte para no frenar el atajo ni la apertura del menu.
        std::thread::spawn(move || set_children_low(low));
    }
    #[cfg(not(windows))]
    let _ = low;
}

#[cfg(windows)]
fn set_children_low(low: bool) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation, BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, PROCESS_SET_INFORMATION,
    };

    let own = std::process::id();
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());

    // Recoge todo el arbol de hijos propios (msedgewebview2 y sus subprocesos GPU/renderer),
    // excluyendo al sidecar VisorMagpie.exe para no estrangular sus shaders GPU con EcoQoS.
    let exclude_pid = crate::magpie::sidecar_pid();
    let mut tree = vec![own];
    loop {
        let before = tree.len();
        for (pid, p) in sys.processes() {
            let id = pid.as_u32();
            if tree.contains(&id)
                || exclude_pid == Some(id)
                || p.name().to_string_lossy().eq_ignore_ascii_case("VisorMagpie.exe")
            {
                continue;
            }
            if p.parent().map(|pp| tree.contains(&pp.as_u32())).unwrap_or(false) {
                tree.push(id);
            }
        }
        if tree.len() == before {
            break;
        }
    }

    let class = if low { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
    let throttling = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if low { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };

    for pid in tree.into_iter().skip(1) {
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) else { continue };
            let _ = SetPriorityClass(h, class);
            let _ = SetProcessInformation(
                h,
                ProcessPowerThrottling,
                (&raw const throttling).cast(),
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
            let _ = CloseHandle(h);
        }
    }
}

/// Al empezar un hilo que debe responder al instante (atajo del menu, ganchos): por encima de los demas del
/// proceso, para que con la prioridad baja sigan a la par que el juego.
pub fn keep_responsive() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

/// El proceso sigue vivo. `None` si no se puede saber (sin permiso para abrirlo, p. ej. con antitrampas).
pub fn pid_alive(pid: u32) -> Option<bool> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code).is_ok();
        let _ = CloseHandle(h);
        ok.then_some(code == STILL_ACTIVE.0 as u32)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}
