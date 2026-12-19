//! Icono en la bandeja del sistema: permite que el visor siga en segundo plano (atajos de
//! captura activos) cuando se cierra la ventana, si el usuario lo activa en Ajustes
//! (`Config::keep_in_tray`). Sin esto, cerrar "main" sale siempre del todo (`exit_app`).
use crate::state::AppState;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};

const ID: &str = "visor";
static HIDDEN: AtomicBool = AtomicBool::new(false);
static WAS_FULL: AtomicBool = AtomicBool::new(true);

pub fn is_hidden() -> bool {
    HIDDEN.load(Ordering::SeqCst)
}

/// Crea el icono de la bandeja si no existe. `false` = no se pudo crear (no se debe ocultar el visor).
pub fn ensure(app: &AppHandle) -> bool {
    if app.tray_by_id(ID).is_some() {
        return true;
    }
    let Some(icon) = app.default_window_icon().cloned() else { return false };
    let build = || -> tauri::Result<()> {
        let show = MenuItem::with_id(app, "tray-show", "Mostrar visor", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "tray-quit", "Salir", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&show, &quit])?;
        TrayIconBuilder::with_id(ID)
            .icon(icon)
            .tooltip("Visor de capturas")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|a, e| match e.id.as_ref() {
                "tray-show" => show_main(a),
                "tray-quit" => a.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|t, e| match e {
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
                | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => show_main(t.app_handle()),
                _ => {}
            })
            .build(app)?;
        Ok(())
    };
    build().map_err(|e| eprintln!("No se pudo crear el icono de la bandeja: {e}")).is_ok()
}

/// Pone o quita el icono segun el ajuste `keep_in_tray`. Si se desactiva con el visor oculto, lo
/// vuelve a mostrar antes de quitar el icono: nunca se deja el visor oculto sin icono.
pub fn sync(app: &AppHandle, on: bool) {
    if on {
        ensure(app);
    } else {
        if is_hidden() {
            show_main(app);
        }
        let _ = app.remove_tray_by_id(ID);
    }
}

/// Oculta "main" en vez de cerrarla. Si no hay icono de bandeja (o no se pudo crear), sale del todo.
pub fn hide_main(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return app.exit(0) };
    if !ensure(app) {
        return app.exit(0);
    }
    WAS_FULL.store(w.is_fullscreen().unwrap_or(true), Ordering::SeqCst);
    HIDDEN.store(true, Ordering::SeqCst);
    let _ = w.hide();
    crate::nexus::sync_visor_window_state(app, false);
}

/// Arranque en segundo plano: deja "main" oculta con el icono de la bandeja. `false` = no hay icono (se abre normal).
pub fn start_hidden(app: &AppHandle) -> bool {
    if !ensure(app) {
        return false;
    }
    WAS_FULL.store(true, Ordering::SeqCst);
    HIDDEN.store(true, Ordering::SeqCst);
    true
}

/// Vuelve a mostrar "main" tal y como estaba (mismo monitor, pantalla completa si la tenia).
pub fn show_main(app: &AppHandle) {
    HIDDEN.store(false, Ordering::SeqCst);
    let Some(w) = app.get_webview_window("main") else { return app.exit(0) };
    let _ = w.show();
    let _ = w.unminimize();
    if WAS_FULL.load(Ordering::SeqCst) && !w.is_fullscreen().unwrap_or(false) {
        let _ = w.set_fullscreen(true);
    }
    crate::platform::focus_window(&w);
    crate::nexus::sync_visor_window_state(app, true);
}

/// Trae "main" delante (desde la bandeja, minimizada o detras de otra ventana) en el monitor del raton.
pub fn summon_at_cursor(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    let target = crate::display::of_cursor();
    let want_full = WAS_FULL.load(Ordering::SeqCst) || w.is_fullscreen().unwrap_or(false);
    HIDDEN.store(false, Ordering::SeqCst);
    let _ = w.unminimize();
    let _ = w.show();
    if let Some(m) = target {
        let cur = crate::display::of_window(crate::launcher::main_hwnd(app));
        if cur.map(|c| !c.device.eq_ignore_ascii_case(&m.device)).unwrap_or(true) {
            if w.is_fullscreen().unwrap_or(false) {
                let _ = w.set_fullscreen(false);
            }
            let _ = w.set_position(tauri::PhysicalPosition::new(m.x + 40, m.y + 40));
            if want_full {
                let _ = w.set_fullscreen(true);
            }
        } else if want_full && !w.is_fullscreen().unwrap_or(false) {
            let _ = w.set_fullscreen(true);
        }
    } else if want_full && !w.is_fullscreen().unwrap_or(false) {
        let _ = w.set_fullscreen(true);
    }
    crate::platform::focus_window(&w);
    crate::nexus::sync_visor_window_state(app, true);
}

/// Minimiza "main" a la barra de tareas (no hace falta el icono de la bandeja).
pub fn minimize_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if !w.is_minimized().unwrap_or(false) {
            WAS_FULL.store(w.is_fullscreen().unwrap_or(true), Ordering::SeqCst);
        }
        let _ = w.minimize();
    }
    crate::nexus::sync_visor_window_state(app, false);
}

/// Alterna el visor al pulsar el boton Mute del DualSense: si esta delante y enfocado lo minimiza;
/// si no (minimizado, en bandeja o detras), lo trae al monitor donde esta el cursor.
pub fn toggle_main_for_mute(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    let up = !is_hidden()
        && w.is_visible().unwrap_or(false)
        && !w.is_minimized().unwrap_or(false)
        && w.is_focused().unwrap_or(false);
    if up {
        minimize_main(app);
    } else {
        summon_at_cursor(app);
    }
}

/// Boton del overlay sin partida: con el visor delante lo minimiza; si no, lo trae al monitor del raton.
/// Las repeticiones de una misma pulsacion (autorrepeticion del teclado) no cuentan.
pub fn toggle_main(app: &AppHandle) {
    use std::sync::atomic::AtomicU64;
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    if now.saturating_sub(LAST.swap(now, Ordering::SeqCst)) < 400 {
        return;
    }
    let Some(w) = app.get_webview_window("main") else { return };
    let up = !is_hidden() && w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) && w.is_focused().unwrap_or(false);
    if up {
        minimize_main(app);
    } else {
        summon_at_cursor(app);
    }
}

/// Cerrar el visor: a la bandeja si `keep_in_tray` esta activado, si no, sale del todo.
pub fn close_main(app: &AppHandle) {
    let keep = app.try_state::<AppState>().map(|s| { let c = s.config.lock().unwrap(); c.keep_in_tray || c.start_with_windows }).unwrap_or(false);
    if keep {
        hide_main(app);
    } else {
        app.exit(0);
    }
}
