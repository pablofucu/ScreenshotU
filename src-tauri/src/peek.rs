//! Miniatura de la captura recien hecha, muy pequena, en la esquina superior derecha del monitor del juego (debajo del
//! indicador REC si esta a la vista). Misma ventana que el indicador: transparente, siempre encima, sin foco, sin clics
//! y fuera de las capturas (`peek.html`). Se va sola a los `SHOW_MS`.
use crate::overlay;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "shotpeek";
/// Ancho logico de la miniatura; el alto sale de la proporcion de la captura.
const W: f64 = 112.0;
const MARGIN: i32 = 18;
const GAP: i32 = 8;
/// Algo mas larga que TOTAL (1700 ms en peek/main.ts) para que el fundido a opacity:0 termine antes de ocultar la ventana
/// y no quede un fotograma viejo congelado al volver a mostrarla.
const SHOW_MS: u64 = 1850;
/// Margen extra la primera vez que se crea la webview, mientras carga `peek.html`.
const FIRST_EXTRA_MS: u64 = 350;
/// Ancho del JPEG que se manda (algo mas que `W` para pantallas con escalado).
pub const THUMB_W: u32 = 240;

/// Cada aparicion tiene su numero: solo la ultima la oculta.
static GEN: AtomicU64 = AtomicU64::new(0);

fn height_for(width: u32, height: u32) -> f64 {
    if width == 0 {
        return W * 9.0 / 16.0;
    }
    (W * height as f64 / width as f64).clamp(40.0, W)
}

/// Muestra `jpeg` (miniatura de una captura de `width`x`height`) sobre el monitor del proceso `pid`.
pub fn show(app: &AppHandle, jpeg: &[u8], width: u32, height: u32, pid: Option<u32>) {
    let url = format!("data:image/jpeg;base64,{}", visor_core::capture::base64(jpeg));
    let h = height_for(width, height);
    let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let _ = std::thread::Builder::new().name("shot-peek".into()).spawn(move || {
        let is_first = app.get_webview_window(LABEL).is_none();
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            let (win, is_new) = match a.get_webview_window(LABEL) {
                Some(w) => (w, false),
                // La primera vez la imagen va en el fragmento: la pagina aun no ha cargado para recibir `eval`.
                None => match build(&a, &url) {
                    Some(w) => (w, true),
                    None => return,
                },
            };
            place(&win, h, pid);
            if !is_new {
                let _ = win.eval(format!("window.__peek&&window.__peek('{url}')"));
            }
            if !win.is_visible().unwrap_or(false) {
                overlay::show_quiet(&win);
            } else {
                overlay::to_top(&win);
            }
        });

        // Se mantiene encima (al hacer clic en el juego Windows lo bajaria) y se oculta al acabar.
        let mut left = SHOW_MS + if is_first { FIRST_EXTRA_MS } else { 0 };
        while left > 0 {
            let step = left.min(250);
            std::thread::sleep(Duration::from_millis(step));
            left -= step;
            if GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(w) = a.get_webview_window(LABEL) {
                    if left == 0 {
                        overlay::hide_quiet(&w);
                    } else {
                        overlay::to_top(&w);
                    }
                }
            });
        }
    });
}

fn build(app: &AppHandle, data_url: &str) -> Option<tauri::WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(format!("peek.html#{data_url}").into()))
        .title("Captura")
        .inner_size(W, W * 9.0 / 16.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| eprintln!("No se pudo crear la miniatura de captura: {e}"))
        .ok()?;
    let _ = w.set_ignore_cursor_events(true);
    overlay::no_activate(&w);
    Some(w)
}

/// Esquina superior derecha del monitor del juego, debajo del indicador REC si se ve.
fn place(win: &tauri::WebviewWindow, h: f64, pid: Option<u32>) {
    let m = crate::reader::monitor::game_monitor(pid);
    // Solo se mueve antes a la esquina superior izquierda si la ventana viene de otro monitor (para tomar su escala);
    // si ya esta en este monitor, saltar y volver la hacia parpadear cuando ya estaba visible.
    let in_mon = win
        .outer_position()
        .map(|p| p.x >= m.x && p.x < m.x + m.w as i32 && p.y >= m.y && p.y < m.y + m.h as i32)
        .unwrap_or(false);
    if !in_mon {
        let _ = win.set_position(tauri::PhysicalPosition::new(m.x + 10, m.y + 10));
    }
    let scale = win.scale_factor().unwrap_or(1.0);
    let wpx = (W * scale).round() as u32;
    let hpx = (h * scale).round() as u32;
    let same_size = win.inner_size().map(|s| s.width.abs_diff(wpx) <= 1 && s.height.abs_diff(hpx) <= 1).unwrap_or(false);
    if !same_size {
        let _ = win.set_size(tauri::LogicalSize::new(W, h));
    }
    let top = if overlay::is_visible() { overlay::corner_height(scale) + GAP } else { MARGIN };
    let tx = m.x + m.w as i32 - wpx as i32 - MARGIN;
    let ty = m.y + top;
    let same_pos = win.outer_position().map(|p| p.x == tx && p.y == ty).unwrap_or(false);
    if !same_pos {
        let _ = win.set_position(tauri::PhysicalPosition::new(tx, ty));
    }
}
