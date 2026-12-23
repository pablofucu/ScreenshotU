//! Ventana overlay nativa de lectura japonesa (1 monitor / tele con mando):
//! - WebView2 transparente, sin bordes, `HWND_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`.
//! - Excluida de capturas locales (`WDA_EXCLUDEFROMCAPTURE`; visible en streaming como el resto de overlays).
//! - Motor click-through + hover simultaneo: en reposo mantiene `WS_EX_TRANSPARENT` para dejar pasar todos los
//!   clics al juego mientras un vigilante ligero (`GetCursorPos` cada 30 ms solo mientras esta visible) envia
//!   coordenadas a la webview para abrir el diccionario al pasar por una palabra. Al entrar en el popover,
//!   el borde derecho, el cajon o en calibracion retira `WS_EX_TRANSPARENT` manteniendo `WS_EX_NOACTIVATE`
//!   para pulsar `+ Anki`, `Ya la se` o `Traducir` sin robar foco ni cortar `VisorMagpie`.
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use visor_core::jp::overlay::{
    game_area_in_monitor_logical, logical_to_physical, HitHysteresis, LogicalRect, OverlayRect, ScreenRect,
};

pub const LABEL: &str = "reader-overlay";

static VISIBLE: AtomicBool = AtomicBool::new(false);
static WATCHER: AtomicBool = AtomicBool::new(false);
static INTERACTIVE_OPEN: AtomicBool = AtomicBool::new(false);
static ALLOW_FOCUS: AtomicBool = AtomicBool::new(false);
static OVERLAY_HWND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[derive(Debug, Clone)]
struct OverlayState {
    monitor: ScreenRect,
    game_area: ScreenRect,
    dpi_scale: f64,
    interactive_rects: Vec<ScreenRect>,
    calibrating: bool,
    allow_focus: bool,
    game_hwnd: isize,
    click_through: bool,
    last_allow_focus: bool,
    game_pids: Vec<u32>,
    hysteresis: HitHysteresis,
    epoch: Instant,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            monitor: ScreenRect::from_size(0, 0, 1920, 1080),
            game_area: ScreenRect::from_size(0, 0, 1920, 1080),
            dpi_scale: 1.0,
            interactive_rects: Vec::new(),
            calibrating: false,
            allow_focus: false,
            game_hwnd: 0,
            click_through: true,
            last_allow_focus: false,
            game_pids: Vec::new(),
            hysteresis: HitHysteresis::new(),
            epoch: Instant::now(),
        }
    }
}

/// Margen extra de salida (en px logicos sobre el rect de entrada) y tiempo de espera del disparador Schmitt.
const EXIT_EXTRA_PAD_LOGICAL: f64 = 22.0;
const EXIT_HOLD_MS: u64 = 180;

fn state() -> &'static Mutex<OverlayState> {
    static S: OnceLock<Mutex<OverlayState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(OverlayState::default()))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayInitState {
    pub ws_url: String,
    pub http_url: String,
    pub theme: String,
    pub monitor: ScreenRect,
    pub game_area: ScreenRect,
    pub game_logical: LogicalRect,
    pub dpi_scale: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayLayoutEvent {
    pub monitor: ScreenRect,
    pub game_area: ScreenRect,
    pub game_logical: LogicalRect,
    pub dpi_scale: f64,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayCursorEvent {
    pub x: f64,
    pub y: f64,
    pub shift: bool,
    pub inside_game: bool,
    /// `true` cuando Magpie oculta el cursor del sistema y dibuja el suyo por debajo del overlay (en modo click-through).
    pub software_cursor: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractivePayload {
    pub rects: Vec<LogicalRect>,
    #[serde(default)]
    pub calibrating: bool,
    #[serde(default)]
    pub allow_focus: bool,
    #[serde(default)]
    pub panel_open: bool,
    #[serde(default)]
    pub translation_open: bool,
}

/// El overlay de lectura japonesa esta visible ahora mismo.
pub fn is_visible() -> bool {
    VISIBLE.load(Ordering::Relaxed)
}

/// Monitor fisico actual sobre el que vive `reader-overlay` mientras esta visible.
pub fn active_monitor() -> Option<ScreenRect> {
    if !is_visible() {
        return None;
    }
    let m = state().lock().ok()?.monitor;
    m.is_valid().then_some(m)
}

/// Hay un popover, cajon o modal abierto en el overlay (para interceptar botones de mando en Fase 3).
pub fn is_panel_open() -> bool {
    INTERACTIVE_OPEN.load(Ordering::Relaxed)
}

/// El overlay tiene un cuadro de texto o modal que requiere foco de teclado (p. ej. Anki o Código H).
pub fn is_allow_focus() -> bool {
    ALLOW_FOCUS.load(Ordering::Relaxed)
}

/// HWND de la ventana `reader-overlay` si está creada y visible.
pub fn window_hwnd_u64() -> Option<u64> {
    let h = OVERLAY_HWND.load(Ordering::Relaxed);
    (h != 0).then_some(h)
}

/// Resuelve si esta sesion debe usar el overlay nativo (1 pantalla / streaming) o el navegador (doble pantalla).
pub fn should_use_overlay(st: &AppState) -> bool {
    let mode = st.config.lock().unwrap().reader_mode.clone();
    let streaming = crate::stream::is_streaming() || crate::display::virtual_monitor().is_some();
    let monitors = if streaming { 1 } else { crate::display::monitors().len() };
    visor_core::jp::overlay::resolve_use_overlay(&mode, monitors)
}

/// Actualiza el tema claro/oscuro en el overlay si esta abierto.
pub fn set_theme(app: &AppHandle, theme: &str) {
    if is_visible() {
        let _ = app.emit_to(LABEL, "reader-overlay-theme", theme);
    }
}

/// Envia una accion de mando al overlay (`hoverToggle`, `wordPrev`, `wordNext`, `translate`, `explain`, `anki`, `known`, `drawerToggle`, `boxToggle`, `close`).
pub fn emit_pad_action(app: &AppHandle, action: &str) {
    if !is_visible() {
        return;
    }
    let _ = app.emit_to(LABEL, "reader-overlay-pad", action);
}

/// Abre (o muestra y reposiciona) el overlay nativo sobre el monitor del juego.
pub fn show(app: &AppHandle, pids: Vec<u32>) -> Result<(), String> {
    crate::reader::server::start(app)?;
    let (monitor, game_area, game_hwnd, dpi_scale) = imp::detect_layout(&pids);
    {
        let mut st = state().lock().unwrap();
        st.monitor = monitor;
        st.game_area = game_area;
        st.dpi_scale = dpi_scale;
        st.game_hwnd = game_hwnd;
        st.game_pids = pids;
        st.interactive_rects.clear();
        st.calibrating = false;
        st.allow_focus = false;
        st.click_through = true;
        st.last_allow_focus = false;
        st.hysteresis.reset(false);
    }
    INTERACTIVE_OPEN.store(false, Ordering::Relaxed);

    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        let win = match app2.get_webview_window(LABEL) {
            Some(w) => w,
            None => match build(&app2, monitor, dpi_scale) {
                Some(w) => w,
                None => return,
            },
        };
        imp::place_and_show(&win, monitor);
        imp::apply_window_styles(&win, true, false);
        crate::overlay::raise_overlays_above_reader(&app2);
        let hwnd_u64 = imp::window_hwnd_u64(&win);
        OVERLAY_HWND.store(hwnd_u64, Ordering::SeqCst);
        crate::magpie::set_reader_overlay_state(true, hwnd_u64);
        let real_dpi = imp::window_dpi_scale(&win).unwrap_or(dpi_scale);
        {
            let mut st = state().lock().unwrap();
            st.dpi_scale = real_dpi;
        }
        emit_layout(&app2);
    });

    VISIBLE.store(true, Ordering::SeqCst);
    start_watcher(app.clone());
    Ok(())
}

/// Oculta el overlay, detiene el vigilante y limpia la exencion de `VisorMagpie`.
pub fn hide(app: &AppHandle) {
    VISIBLE.store(false, Ordering::SeqCst);
    INTERACTIVE_OPEN.store(false, Ordering::Relaxed);
    ALLOW_FOCUS.store(false, Ordering::Relaxed);
    OVERLAY_HWND.store(0, Ordering::SeqCst);
    crate::reader::hotkey::set_translation_open(false);
    crate::magpie::set_reader_overlay_state(false, 0);
    let restore_hwnd = {
        let mut st = state().lock().unwrap();
        st.interactive_rects.clear();
        st.calibrating = false;
        st.allow_focus = false;
        st.click_through = true;
        st.last_allow_focus = false;
        st.hysteresis.reset(false);
        st.game_pids.clear();
        st.game_hwnd
    };
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = app2.get_webview_window(LABEL) {
            imp::apply_window_styles(&w, true, false);
            imp::hide_quiet(&w);
        }
        if restore_hwnd != 0 {
            imp::restore_focus(restore_hwnd);
        }
    });
}

/// Cierra y destruye la ventana overlay al salir de la aplicacion.
pub fn destroy(app: &AppHandle) {
    hide(app);
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = app2.get_webview_window(LABEL) {
            let _ = w.destroy();
        }
    });
}

fn emit_layout(app: &AppHandle) {
    let ev = {
        let st = state().lock().unwrap();
        OverlayLayoutEvent {
            monitor: st.monitor,
            game_area: st.game_area,
            game_logical: game_area_in_monitor_logical(st.monitor, st.game_area, st.dpi_scale),
            dpi_scale: st.dpi_scale,
        }
    };
    let _ = app.emit_to(LABEL, "reader-overlay-layout", ev);
}

fn build(app: &AppHandle, monitor: ScreenRect, dpi_scale: f64) -> Option<tauri::WebviewWindow> {
    let w = (monitor.width().max(640) as f64 / dpi_scale.max(0.5)).round();
    let h = (monitor.height().max(480) as f64 / dpi_scale.max(0.5)).round();
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("reader-overlay.html".into()))
        .title("Lectura japonesa")
        .inner_size(w, h)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| eprintln!("No se pudo crear el overlay de lectura japonesa: {e}"))
        .ok()?;
    imp::apply_window_styles(&win, true, false);
    Some(win)
}

fn start_watcher(app: AppHandle) {
    if WATCHER.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("reader-overlay-watch".into())
        .spawn(move || {
            let mut last_pt: Option<(i32, i32, bool, bool)> = None;
            let mut ticks: u32 = 0;

            while VISIBLE.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(12));
                ticks = ticks.wrapping_add(1);

                // 1. Cursor visual (propiedades exactas de VisorMagpie o mapeo SrcToScaling) + Shift + histéresis Schmitt
                if let Some((px, py, shift, magpie_visible, magpie_sys_hidden)) = imp::visual_cursor_and_shift(ticks % 25 == 0) {
                    let (mon, game_area, dpi, want_ct, allow_focus, prev_ct, prev_focus, restore_hwnd) = {
                        let mut st = state().lock().unwrap();
                        let now_ms = st.epoch.elapsed().as_millis() as u64;
                        let exit_pad = (EXIT_EXTRA_PAD_LOGICAL * st.dpi_scale.max(0.5)).round() as i32;
                        let rects = st.interactive_rects.clone();
                        let over_hit = st.hysteresis.update((px, py), &rects, exit_pad, now_ms, EXIT_HOLD_MS);
                        let want_ct = !(st.calibrating || st.allow_focus || over_hit);
                        let prev_ct = st.click_through;
                        let prev_focus = st.last_allow_focus;
                        st.click_through = want_ct;
                        st.last_allow_focus = st.allow_focus;
                        (
                            st.monitor,
                            st.game_area,
                            st.dpi_scale,
                            want_ct,
                            st.allow_focus,
                            prev_ct,
                            prev_focus,
                            st.game_hwnd,
                        )
                    };

                    if want_ct != prev_ct || allow_focus != prev_focus {
                        let a = app.clone();
                        let should_restore = prev_focus && !allow_focus && restore_hwnd != 0;
                        let _ = app.run_on_main_thread(move || {
                            if let Some(w) = a.get_webview_window(LABEL) {
                                imp::apply_window_styles(&w, want_ct, allow_focus);
                            }
                            if should_restore {
                                imp::restore_focus(restore_hwnd);
                            }
                        });
                    }

                    if mon.contains_point(px, py) {
                        // Muestra cursor SVG siempre que Magpie tenga oculto el cursor del SO (o en click-through sobre Magpie).
                        let software_cursor = magpie_sys_hidden.unwrap_or(magpie_visible && want_ct);
                        let cur = (px, py, shift, software_cursor);
                        if last_pt != Some(cur) {
                            last_pt = Some(cur);
                            let scale = dpi.max(0.5);
                            let ev = OverlayCursorEvent {
                                x: ((px - mon.left) as f64 / scale * 100.0).round() / 100.0,
                                y: ((py - mon.top) as f64 / scale * 100.0).round() / 100.0,
                                shift,
                                inside_game: game_area.contains_point(px, py),
                                software_cursor,
                            };
                            let _ = app.emit_to(LABEL, "reader-overlay-cursor", ev);
                        }
                    }
                }

                // 2. Cada ~300 ms: sincroniza area escalada (VisorMagpie / ventana juego), DPI, TOPMOST y reconcilia GWL_EXSTYLE.
                if ticks % 25 == 0 {
                    let (pids, old_mon, old_game, old_dpi, cur_ct, cur_focus) = {
                        let st = state().lock().unwrap();
                        (st.game_pids.clone(), st.monitor, st.game_area, st.dpi_scale, st.click_through, st.allow_focus)
                    };
                    let (mon, game_area, hwnd, dpi) = imp::detect_layout(&pids);
                    let changed = mon != old_mon || game_area != old_game;
                    if changed {
                        let mut st = state().lock().unwrap();
                        st.monitor = mon;
                        st.game_area = game_area;
                        if hwnd != 0 {
                            st.game_hwnd = hwnd;
                        }
                        st.dpi_scale = dpi;
                    }
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let mut need_emit = changed;
                        if let Some(w) = a.get_webview_window(LABEL) {
                            let rect_mismatch = imp::window_rect(&w) != Some(mon);
                            let hidden = !imp::is_window_visible(&w);
                            if changed || rect_mismatch || hidden {
                                imp::place_and_show(&w, mon);
                                crate::overlay::raise_overlays_above_reader(&a);
                                need_emit = true;
                            } else if imp::keep_topmost(&w) {
                                crate::overlay::raise_overlays_above_reader(&a);
                            }
                            // Reconcilia GWL_EXSTYLE real contra Windows por si tao sobrescribio bits en reposicionamientos.
                            imp::apply_window_styles(&w, cur_ct, cur_focus);
                            if let Some(real_dpi) = imp::window_dpi_scale(&w) {
                                let mut st = state().lock().unwrap();
                                if (st.dpi_scale - real_dpi).abs() > 0.001 || (old_dpi - real_dpi).abs() > 0.001 {
                                    st.dpi_scale = real_dpi;
                                    need_emit = true;
                                }
                            }
                        }
                        if need_emit {
                            emit_layout(&a);
                        }
                    });
                }
            }
            WATCHER.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        WATCHER.store(false, Ordering::SeqCst);
    }
}

/* ------------------------------------------------------------------ */
/* Comandos Tauri del overlay                                         */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn reader_overlay_get_state(app: AppHandle) -> OverlayInitState {
    let http_url = crate::reader::server::url();
    let ws_url = http_url.replacen("http://", "ws://", 1).trim_end_matches('/').to_string() + "/ws";
    let theme = app.state::<AppState>().config.lock().unwrap().theme.clone();
    let st = state().lock().unwrap();
    OverlayInitState {
        ws_url,
        http_url,
        theme,
        monitor: st.monitor,
        game_area: st.game_area,
        game_logical: game_area_in_monitor_logical(st.monitor, st.game_area, st.dpi_scale),
        dpi_scale: st.dpi_scale,
    }
}

#[tauri::command]
pub fn reader_overlay_set_interactive(app: AppHandle, payload: InteractivePayload) {
    INTERACTIVE_OPEN.store(
        payload.panel_open || payload.calibrating || payload.allow_focus || payload.translation_open,
        Ordering::Relaxed,
    );
    ALLOW_FOCUS.store(payload.allow_focus, Ordering::Relaxed);
    crate::reader::hotkey::set_translation_open(payload.translation_open);
    let (want_ct, allow_focus, should_restore, restore_hwnd) = {
        let mut st = state().lock().unwrap();
        let mon = st.monitor;
        let dpi = st.dpi_scale;
        st.calibrating = payload.calibrating;
        let prev_focus = st.allow_focus;
        st.allow_focus = payload.allow_focus;
        st.interactive_rects = payload
            .rects
            .into_iter()
            .filter_map(|lr| {
                let p = logical_to_physical(lr, dpi);
                let abs = ScreenRect::from_size(mon.left + p.left, mon.top + p.top, p.width(), p.height());
                abs.is_valid().then_some(abs)
            })
            .collect();
        let now_ms = st.epoch.elapsed().as_millis() as u64;
        let exit_pad = (EXIT_EXTRA_PAD_LOGICAL * dpi.max(0.5)).round() as i32;
        let rects = st.interactive_rects.clone();
        let over_now = if rects.is_empty() {
            st.hysteresis.reset(false);
            false
        } else if let Some((px, py, _, _, _)) = imp::visual_cursor_and_shift(false) {
            st.hysteresis.update((px, py), &rects, exit_pad, now_ms, EXIT_HOLD_MS)
        } else {
            false
        };
        let want_ct = !(st.calibrating || st.allow_focus || over_now);
        st.click_through = want_ct;
        st.last_allow_focus = st.allow_focus;
        (want_ct, st.allow_focus, prev_focus && !st.allow_focus && st.game_hwnd != 0, st.game_hwnd)
    };
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = a.get_webview_window(LABEL) {
            imp::apply_window_styles(&w, want_ct, allow_focus);
        }
        if should_restore {
            imp::restore_focus(restore_hwnd);
        }
    });
}

#[tauri::command]
pub fn reader_overlay_save_rect(app: AppHandle, rect: OverlayRect) -> Result<OverlayRect, String> {
    crate::novel::save_active_overlay_rect(&app, rect)
}

#[tauri::command]
pub fn reader_overlay_open(app: AppHandle) -> Result<(), String> {
    let pids = app
        .state::<AppState>()
        .active
        .lock()
        .unwrap()
        .as_ref()
        .map(|a| a.pids.lock().unwrap().clone())
        .unwrap_or_default();
    show(&app, pids)
}

#[tauri::command]
pub fn reader_overlay_close(app: AppHandle) {
    hide(&app);
}

#[tauri::command]
pub fn reader_overlay_switch_mode(app: AppHandle, mode: String) -> Result<(), String> {
    let norm = visor_core::jp::overlay::normalize_reader_mode(&mode).to_string();
    {
        let st = app.state::<AppState>();
        let mut cfg = st.config.lock().unwrap();
        cfg.reader_mode = norm.clone();
        if st.lib_mode != crate::state::LibMode::Missing {
            let _ = cfg.save(&st.config_file());
        }
    }
    let _ = app.emit("reader-mode-changed", &norm);
    let want_overlay = if norm == visor_core::jp::overlay::READER_MODE_OVERLAY {
        true
    } else if norm == visor_core::jp::overlay::READER_MODE_BROWSER {
        false
    } else {
        should_use_overlay(&app.state::<AppState>())
    };
    if want_overlay {
        if let Some(w) = app.get_webview_window("texthook") {
            let _ = w.close();
        }
        reader_overlay_open(app)?;
    } else {
        hide(&app);
        if crate::novel::current_game().is_some() {
            crate::novel::open_reader_browser(&app)?;
        }
    }
    Ok(())
}

/// Abre el overlay nativo de una pantalla y despliega directamente el panel de Texthook sobre el juego (tele/mando).
#[tauri::command]
pub fn reader_overlay_open_hook(app: AppHandle) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("texthook") {
        let _ = w.close();
    }
    if !is_visible() {
        reader_overlay_open(app.clone())?;
    }
    let _ = app.emit_to(LABEL, "reader-overlay-open-hook", true);
    let app2 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(450));
        if is_visible() {
            let _ = app2.emit_to(LABEL, "reader-overlay-open-hook", true);
        }
    });
    Ok(())
}

/* ------------------------------------------------------------------ */
/* Implementacion Windows                                             */
/* ------------------------------------------------------------------ */

#[cfg(windows)]
mod imp {
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
    use visor_core::jp::overlay::map_magpie_cursor;
    use visor_core::jp::ScreenRect;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HANDLE, HWND, POINT, RECT};
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        MONITOR_DEFAULTTOPRIMARY,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetClientRect, GetCursorPos, GetForegroundWindow, GetPropW, GetWindow, GetWindowLongPtrW,
        GetWindowRect, GetWindowThreadProcessId, IsWindow, IsWindowVisible, RemovePropW, SetForegroundWindow, SetPropW,
        SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, GW_HWNDPREV,
        HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
        SWP_SHOWWINDOW, SW_HIDE, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    };

    static CACHED_MAGPIE_HWND: AtomicIsize = AtomicIsize::new(0);
    static LAST_AFF_HWND: AtomicIsize = AtomicIsize::new(0);
    static LAST_AFF_VAL: AtomicU32 = AtomicU32::new(u32::MAX);

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    pub fn window_hwnd_u64(w: &tauri::WebviewWindow) -> u64 {
        w.hwnd().map(|h| h.0 as usize as u64).unwrap_or(0)
    }

    pub fn window_rect(w: &tauri::WebviewWindow) -> Option<ScreenRect> {
        let h = w.hwnd().ok()?;
        let mut rc = RECT::default();
        unsafe { GetWindowRect(HWND(h.0), &mut rc) }.ok()?;
        let sr = ScreenRect::new(rc.left, rc.top, rc.right, rc.bottom);
        sr.is_valid().then_some(sr)
    }

    pub fn window_dpi_scale(w: &tauri::WebviewWindow) -> Option<f64> {
        let h = w.hwnd().ok()?;
        let dpi = unsafe { GetDpiForWindow(HWND(h.0)) };
        (dpi > 0).then_some(dpi as f64 / 96.0)
    }

    fn monitor_dpi_scale(hmon: windows::Win32::Graphics::Gdi::HMONITOR) -> f64 {
        let mut x = 96u32;
        let mut y = 96u32;
        if unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut x, &mut y) }.is_ok() && x > 0 {
            x as f64 / 96.0
        } else {
            1.0
        }
    }

    fn should_exclude_from_capture() -> bool {
        !crate::stream::is_streaming() && crate::display::virtual_monitor().is_none()
    }

    pub fn is_window_visible(w: &tauri::WebviewWindow) -> bool {
        let Ok(h) = w.hwnd() else { return false };
        unsafe { IsWindowVisible(HWND(h.0)).as_bool() }
    }

    pub fn sync_affinity(hwnd: HWND) {
        let aff = if should_exclude_from_capture() { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        let h_raw = hwnd.0 as isize;
        if LAST_AFF_HWND.load(Ordering::Relaxed) == h_raw && LAST_AFF_VAL.load(Ordering::Relaxed) == aff.0 {
            return;
        }
        unsafe {
            if SetWindowDisplayAffinity(hwnd, aff).is_ok() {
                LAST_AFF_HWND.store(h_raw, Ordering::Relaxed);
                LAST_AFF_VAL.store(aff.0, Ordering::Relaxed);
            }
        }
    }

    /// Propiedad Win32 leida por `VisorMagpie` (`CursorManager`) para pausar la captura del cursor de forma
    /// determinista mientras el overlay es interactivo (elimina el ping-pong y libera el clip en 4:3).
    fn set_visor_interactive_prop(hwnd: HWND, interactive: bool) {
        let name = wide("Visor.OverlayInteractive");
        unsafe {
            if interactive {
                let _ = SetPropW(hwnd, PCWSTR(name.as_ptr()), Some(HANDLE(1usize as *mut std::ffi::c_void)));
            } else {
                let _ = RemovePropW(hwnd, PCWSTR(name.as_ptr()));
            }
        }
    }

    /// Aplica los estilos Win32 directamente sin llamar a `w.set_ignore_cursor_events`:
    /// en `tao` (Windows), cambiar `WindowFlags::IGNORE_CURSOR_EVENT` cuando `WindowFlags::VISIBLE` es falso
    /// (ventana creada oculta y mostrada con `SWP_SHOWWINDOW`) dispara `ShowWindow(SW_HIDE)` y oculta el overlay.
    pub fn apply_window_styles(w: &tauri::WebviewWindow, click_through: bool, allow_focus: bool) {
        let Ok(h) = w.hwnd() else { return };
        let hwnd = HWND(h.0);
        // Al entrar en modo interactivo avisamos primero a VisorMagpie antes de retirar WS_EX_TRANSPARENT.
        if !click_through {
            set_visor_interactive_prop(hwnd, true);
        }
        unsafe {
            let old_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let mut ex = old_ex | WS_EX_TOOLWINDOW.0 as isize;
            let ct_bits = (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
            if click_through {
                ex |= ct_bits;
            } else {
                ex &= !ct_bits;
            }
            if allow_focus {
                ex &= !(WS_EX_NOACTIVATE.0 as isize);
            } else {
                ex |= WS_EX_NOACTIVATE.0 as isize;
            }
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
        // Al volver a click-through limpiamos la bandera despues de restaurar WS_EX_TRANSPARENT.
        if click_through {
            set_visor_interactive_prop(hwnd, false);
        }
        sync_affinity(hwnd);
    }

    pub fn place_and_show(w: &tauri::WebviewWindow, monitor: ScreenRect) {
        let Ok(h) = w.hwnd() else { return };
        let hwnd = HWND(h.0);
        sync_affinity(hwnd);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                monitor.left,
                monitor.top,
                monitor.width(),
                monitor.height(),
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            );
        }
    }

    /// Devuelve `true` solo si hay una ventana topmost **ajena** (p. ej. Magpie o el juego) por encima de
    /// `reader-overlay`. Ignora ventanas del propio proceso (`shotpeek`, `achpop`, `recindicator`, `hud`, `quickmenu`)
    /// para no tapar nunca los avisos de captura, logro, audio/pantalla o racha.
    unsafe fn has_foreign_topmost_above(hwnd: HWND) -> bool {
        let own_pid = std::process::id();
        let mut cur = hwnd;
        for _ in 0..64 {
            let Ok(prev) = GetWindow(cur, GW_HWNDPREV) else { break };
            if prev.0.is_null() {
                break;
            }
            cur = prev;
            let ex = GetWindowLongPtrW(prev, GWL_EXSTYLE) as u32;
            if (ex & WS_EX_TOPMOST.0) == 0 {
                break;
            }
            if !IsWindowVisible(prev).as_bool() {
                continue;
            }
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(prev, Some(&mut pid));
            if pid != 0 && pid != own_pid {
                return true;
            }
        }
        false
    }

    /// Mantiene `reader-overlay` por encima de Magpie/juego sin pisar nuestros avisos. Devuelve `true` si tuvo que subir.
    pub fn keep_topmost(w: &tauri::WebviewWindow) -> bool {
        let Ok(h) = w.hwnd() else { return false };
        let hwnd = HWND(h.0);
        sync_affinity(hwnd);
        unsafe {
            if has_foreign_topmost_above(hwnd) {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
                return true;
            }
        }
        false
    }

    pub fn hide_quiet(w: &tauri::WebviewWindow) {
        if let Ok(h) = w.hwnd() {
            unsafe {
                let _ = ShowWindow(HWND(h.0), SW_HIDE);
            }
        }
    }

    pub fn restore_focus(hwnd_raw: isize) {
        if hwnd_raw == 0 {
            return;
        }
        let hwnd = HWND(hwnd_raw as *mut std::ffi::c_void);
        unsafe {
            if IsWindow(Some(hwnd)).as_bool() {
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }

    fn find_magpie_hwnd(force_refresh: bool) -> Option<HWND> {
        let cached = CACHED_MAGPIE_HWND.load(Ordering::Relaxed);
        if !force_refresh && cached != 0 {
            let h = HWND(cached as *mut std::ffi::c_void);
            if unsafe { IsWindow(Some(h)).as_bool() && IsWindowVisible(h).as_bool() } {
                return Some(h);
            }
            CACHED_MAGPIE_HWND.store(0, Ordering::Relaxed);
        }
        let cls = wide("Window_Magpie_967EB565-6F73-4E94-AE53-00CC42592A22");
        if let Ok(h) = unsafe { FindWindowW(PCWSTR(cls.as_ptr()), PCWSTR::null()) } {
            if !h.0.is_null() && unsafe { IsWindowVisible(h).as_bool() } {
                CACHED_MAGPIE_HWND.store(h.0 as isize, Ordering::Relaxed);
                return Some(h);
            }
        }
        CACHED_MAGPIE_HWND.store(0, Ordering::Relaxed);
        None
    }

    fn magpie_prop(hwnd: HWND, name: &str) -> i32 {
        let w = wide(name);
        unsafe { GetPropW(hwnd, PCWSTR(w.as_ptr())).0 as isize as i32 }
    }

    /// Devuelve `(vis_x, vis_y, shift, magpie_visible, magpie_sys_cursor_hidden)`.
    /// Si `VisorMagpie` publica `Magpie.CursorValid = 1`, lee directamente las coordenadas visuales exactas
    /// (`Magpie.CursorX/Y`) y el estado real de ocultacion del cursor del SO (`Magpie.CursorSystemHidden`).
    /// En caso contrario (versiones anteriores de Magpie) cae al mapeo `SrcToScaling`.
    pub fn visual_cursor_and_shift(refresh_magpie: bool) -> Option<(i32, i32, bool, bool, Option<bool>)> {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt) }.ok()?;
        let shift = unsafe { (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16) & 0x8000 != 0 };
        if let Some(mh) = find_magpie_hwnd(refresh_magpie) {
            if magpie_prop(mh, "Magpie.CursorValid") != 0 {
                let vx = magpie_prop(mh, "Magpie.CursorX");
                let vy = magpie_prop(mh, "Magpie.CursorY");
                let sys_hidden = magpie_prop(mh, "Magpie.CursorSystemHidden") != 0;
                return Some((vx, vy, shift, true, Some(sys_hidden)));
            }
            let ex = unsafe { GetWindowLongPtrW(mh, GWL_EXSTYLE) };
            let capturing = (ex & WS_EX_TRANSPARENT.0 as isize) != 0;
            if capturing {
                let src = ScreenRect::new(
                    magpie_prop(mh, "Magpie.SrcLeft"),
                    magpie_prop(mh, "Magpie.SrcTop"),
                    magpie_prop(mh, "Magpie.SrcRight"),
                    magpie_prop(mh, "Magpie.SrcBottom"),
                );
                let dest = ScreenRect::new(
                    magpie_prop(mh, "Magpie.DestLeft"),
                    magpie_prop(mh, "Magpie.DestTop"),
                    magpie_prop(mh, "Magpie.DestRight"),
                    magpie_prop(mh, "Magpie.DestBottom"),
                );
                let mut wr = RECT::default();
                let mon = if unsafe { GetWindowRect(mh, &mut wr) }.is_ok() {
                    ScreenRect::new(wr.left, wr.top, wr.right, wr.bottom)
                } else {
                    dest
                };
                if src.is_valid() && dest.is_valid() {
                    let (vx, vy) = map_magpie_cursor((pt.x, pt.y), src, dest, mon, true);
                    return Some((vx, vy, shift, true, None));
                }
            }
            return Some((pt.x, pt.y, shift, true, None));
        }
        Some((pt.x, pt.y, shift, false, Some(false)))
    }

    fn client_screen_rect(hwnd: HWND) -> Option<ScreenRect> {
        let mut rc = RECT::default();
        unsafe { GetClientRect(hwnd, &mut rc) }.ok()?;
        let mut tl = POINT { x: rc.left, y: rc.top };
        let mut br = POINT { x: rc.right, y: rc.bottom };
        unsafe {
            if !ClientToScreen(hwnd, &mut tl).as_bool() || !ClientToScreen(hwnd, &mut br).as_bool() {
                return None;
            }
        }
        let sr = ScreenRect::new(tl.x, tl.y, br.x, br.y);
        sr.is_valid().then_some(sr)
    }

    /// Detecta `(monitor_fisico, area_efectiva_del_juego, game_hwnd, dpi_scale)`.
    /// Prioriza el `DestRect` exacto de `VisorMagpie` (clave para VNs 4:3 en pantallas 16:9), luego el area
    /// cliente de la ventana del juego y por ultimo el monitor principal.
    pub fn detect_layout(pids: &[u32]) -> (ScreenRect, ScreenRect, isize, f64) {
        let game_win = (!pids.is_empty()).then(|| crate::magpie::find_game_window(pids)).flatten();
        let game_hwnd = game_win.as_ref().map(|w| w.hwnd).unwrap_or(0);

        if let Some((dest, mon)) = crate::magpie::active_scaled_rect() {
            let cx = (mon.left + mon.right) / 2;
            let cy = (mon.top + mon.bottom) / 2;
            let hmon = unsafe { MonitorFromPoint(POINT { x: cx, y: cy }, MONITOR_DEFAULTTONEAREST) };
            return (mon, dest, game_hwnd, monitor_dpi_scale(hmon));
        }

        if let Some(gw) = game_win {
            let hwnd = HWND(gw.hwnd as *mut std::ffi::c_void);
            let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let mon = if unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
                ScreenRect::new(mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom)
            } else {
                ScreenRect::from_size(0, 0, gw.monitor.0 as i32, gw.monitor.1 as i32)
            };
            let area = client_screen_rect(hwnd).unwrap_or(mon);
            return (mon, area, gw.hwnd, monitor_dpi_scale(hmon));
        }

        // Respaldo: monitor de la ventana en primer plano o principal.
        let fg = unsafe { GetForegroundWindow() };
        let hmon = if !fg.is_invalid() && !fg.0.is_null() {
            unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY) }
        } else {
            unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
        };
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mon = if unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
            ScreenRect::new(mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom)
        } else {
            ScreenRect::from_size(0, 0, 1920, 1080)
        };
        (mon, mon, 0, monitor_dpi_scale(hmon))
    }
}

#[cfg(not(windows))]
mod imp {
    use visor_core::jp::ScreenRect;
    pub fn window_hwnd_u64(_: &tauri::WebviewWindow) -> u64 { 0 }
    pub fn window_rect(_: &tauri::WebviewWindow) -> Option<ScreenRect> { None }
    pub fn is_window_visible(_: &tauri::WebviewWindow) -> bool { true }
    pub fn window_dpi_scale(_: &tauri::WebviewWindow) -> Option<f64> { Some(1.0) }
    pub fn apply_window_styles(_: &tauri::WebviewWindow, _: bool, _: bool) {}
    pub fn place_and_show(_: &tauri::WebviewWindow, _: ScreenRect) {}
    pub fn keep_topmost(_: &tauri::WebviewWindow) -> bool { false }
    pub fn hide_quiet(_: &tauri::WebviewWindow) {}
    pub fn restore_focus(_: isize) {}
    pub fn visual_cursor_and_shift(_: bool) -> Option<(i32, i32, bool, bool, Option<bool>)> { None }
    pub fn detect_layout(_: &[u32]) -> (ScreenRect, ScreenRect, isize, f64) {
        let r = ScreenRect::from_size(0, 0, 1920, 1080);
        (r, r, 0, 1.0)
    }
}
