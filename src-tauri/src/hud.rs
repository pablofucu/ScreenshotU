//! HUD nativo ligero fijado en una esquina (decision 1A del plan `docs/planes/frame-gen-y-hud.md`):
//! - Ventana nativa de Windows (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`),
//!   pintada con GDI 32bpp premultiplicado + `UpdateLayeredWindow`: ~0 MB VRAM y ~1 MB RAM, respetando «Juego primero».
//! - Click-through total, nunca roba foco, siempre encima (incluso sobre Lossless Scaling), excluida de capturas locales
//!   (`WDA_EXCLUDEFROMCAPTURE`) pero visible en streaming.
//! - Dos densidades (compacto y completo) y 4 esquinas recordadas en `config.hud_prefs`.
//! - El estado «fijado» NO persiste entre partidas: cada partida nueva arranca con el HUD desactivado.
//! - Consumo mínimo: caché persistente de superficies GDI, fuentes y fondo redondeado en el hilo del HUD;
//!   salta el repintado si el contenido y la geometría no cambiaron; libera los buffers al ocultarse.

use crate::perf::PerfState;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use visor_core::framegen::{FgEngine, FgHealthStatus, HudCorner, HudDensity, HudPrefs};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HudState {
    pub pinned: bool,
    pub corner: HudCorner,
    pub density: HudDensity,
}

static PINNED: AtomicBool = AtomicBool::new(false);
static PREFS: Mutex<HudPrefs> = Mutex::new(HudPrefs {
    corner: HudCorner::TopLeft,
    density: HudDensity::Compact,
});
static LAST_PERF: Mutex<Option<PerfState>> = Mutex::new(None);
static GAME_PID: Mutex<Option<u32>> = Mutex::new(None);

/// Indica si el HUD nativo esta visible ahora mismo (usado por `perf.rs` para activar telemetria FPS bajo demanda).
pub fn is_visible() -> bool {
    PINNED.load(Ordering::Relaxed)
}

/// Estado actual del HUD para el menu sobre el juego.
pub fn state(app: &AppHandle) -> HudState {
    let prefs = app.state::<AppState>().config.lock().unwrap().hud_prefs.clone();
    if let Ok(mut g) = PREFS.lock() {
        *g = prefs.clone();
    }
    HudState {
        pinned: is_visible(),
        corner: prefs.corner,
        density: prefs.density,
    }
}

/// Fija o quita el HUD nativo solo para la partida actual (no se persiste como fijado entre partidas).
pub fn set_pinned(app: &AppHandle, pinned: bool) -> HudState {
    let prefs = app.state::<AppState>().config.lock().unwrap().hud_prefs.clone();
    if let Ok(mut g) = PREFS.lock() {
        *g = prefs.clone();
    }
    if let Ok(mut pid) = GAME_PID.lock() {
        *pid = crate::overlay::active_pid(app);
    }
    if let Some(snap) = crate::perf::snapshot() {
        if let Ok(mut p) = LAST_PERF.lock() {
            *p = Some(snap);
        }
    }
    PINNED.store(pinned, Ordering::SeqCst);
    #[cfg(windows)]
    imp::sync_visibility(pinned);
    crate::perf::wake();
    HudState {
        pinned,
        corner: prefs.corner,
        density: prefs.density,
    }
}

/// Guarda esquina y densidad preferidas en `config.json` y actualiza el HUD en vivo si esta visible.
pub fn set_prefs(app: &AppHandle, corner: HudCorner, density: HudDensity) -> Result<HudState, String> {
    let new_prefs = HudPrefs { corner, density };
    {
        let st = app.state::<AppState>();
        let mut cfg = st.config.lock().unwrap_or_else(|e| e.into_inner());
        cfg.hud_prefs = new_prefs.clone();
        cfg.save(&st.config_file()).map_err(|e| e.to_string())?;
    }
    if let Ok(mut g) = PREFS.lock() {
        *g = new_prefs.clone();
    }
    if let Ok(mut pid) = GAME_PID.lock() {
        *pid = crate::overlay::active_pid(app);
    }
    if is_visible() {
        #[cfg(windows)]
        imp::request_repaint();
    }
    Ok(HudState {
        pinned: is_visible(),
        corner,
        density,
    })
}

/// Actualiza los datos mostrados en el HUD nativo (llamado desde `perf.rs` a 1 Hz cuando el HUD esta fijado).
pub fn update(perf: &PerfState) {
    if let Ok(mut p) = LAST_PERF.lock() {
        *p = Some(perf.clone());
    }
    if is_visible() {
        #[cfg(windows)]
        imp::request_repaint();
    }
}

/// Re-eleva el HUD nativo encima de `reader-overlay` si esta visible ahora mismo.
pub fn raise_if_visible() {
    if is_visible() {
        #[cfg(windows)]
        imp::raise_topmost();
    }
}

/// Reinicia el HUD a desactivado al empezar o terminar una partida (mantiene esquina y densidad guardadas).
pub fn reset_for_new_game() {
    PINNED.store(false, Ordering::SeqCst);
    if let Ok(mut p) = LAST_PERF.lock() {
        *p = None;
    }
    if let Ok(mut pid) = GAME_PID.lock() {
        *pid = None;
    }
    #[cfg(windows)]
    imp::sync_visibility(false);
}

const SPARK_POINTS: usize = 36;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct HudContent {
    /// FPS base del juego (solo si Frame Generation multiplica; si no, vacío).
    fps_base: String,
    /// FPS finales en pantalla ("--" sin datos).
    fps_out: String,
    frametime_text: String,
    low_text: String,
    /// Etiqueta completa de Frame Gen (modo completo, ej. "LSFG 3.1 · 2×").
    fg_tag: String,
    /// Etiqueta corta de Frame Gen (modo compacto, ej. "2×", "LS !", "LS").
    fg_short: String,
    status_kind: u8, // 0 = neutral, 1 = sano/verde, 2 = aviso/ámbar, 3 = fallo/rojo
    gpu_pct: u32,
    gpu_temp: Option<u32>,
    cpu_pct: u32,
    /// (porcentaje 0..=100, texto «6.1/8G»); `None` si no hay contador.
    vram: Option<(u32, String)>,
    ram: Option<(u32, String)>,
    /// RAM en uso corta para modo compacto (ej. «14.2G»).
    ram_short: String,
    /// Últimos FPS finales normalizados a 0..=100 para la minigráfica (modo completo).
    spark: Vec<u8>,
    /// Aviso corto de salud de Frame Generation o fuente de telemetría.
    note: String,
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0 * 1024.0)
}

fn mem_pair(used: Option<u64>, total: Option<u64>) -> Option<(u32, String)> {
    let (u, t) = (used?, total?);
    if t == 0 {
        return None;
    }
    let pct = ((u as f64 / t as f64) * 100.0).round().clamp(0.0, 100.0) as u32;
    Some((pct, format!("{:.1}/{:.0}G", gb(u), gb(t))))
}

fn build_content(perf: Option<&PerfState>) -> HudContent {
    let Some(p) = perf else {
        return HudContent {
            fps_out: "--".into(),
            frametime_text: "-- ms".into(),
            low_text: "--".into(),
            note: "Midiendo…".into(),
            ..Default::default()
        };
    };

    let (fps_base, fps_out) = match (p.fps_game, p.fps_output) {
        (Some(g), Some(o)) if g >= 5.0 && o >= g * 1.15 => (format!("{:.0}", g), format!("{:.0}", o)),
        (_, Some(o)) if o >= 1.0 => (String::new(), format!("{:.0}", o)),
        (Some(g), _) if g >= 1.0 => (String::new(), format!("{:.0}", g)),
        _ => (String::new(), "--".into()),
    };

    let frametime_text = p
        .frametime_ms
        .map(|ms| format!("{:.1} ms", ms))
        .unwrap_or_else(|| "-- ms".into());
    let low_text = p.fps_low_1pct.map(|l| format!("{:.0}", l)).unwrap_or_else(|| "--".into());

    let (fg_tag, fg_short, status_kind, issue_short) = match &p.fg {
        Some(fg) if fg.engine != FgEngine::Off => {
            let kind = match fg.health_status {
                Some(FgHealthStatus::Failed) => 3,
                Some(FgHealthStatus::Warning) => 2,
                _ => u8::from(fg.active),
            };
            let tag = match fg.engine {
                FgEngine::LosslessScaling => {
                    if fg.active && !fg.mode_label.is_empty() {
                        format!("{} · {}", fg.engine_label, fg.mode_label)
                    } else {
                        fg.engine_label.clone()
                    }
                }
                FgEngine::OptiScaler => "OptiScaler".into(),
                _ => String::new(),
            };
            let short = match fg.engine {
                FgEngine::LosslessScaling => {
                    if fg.active && !fg.mode_label.is_empty() {
                        fg.mode_label.clone()
                    } else if kind >= 2 {
                        "LS !".into()
                    } else {
                        "LS".into()
                    }
                }
                FgEngine::OptiScaler => "OS".into(),
                _ => String::new(),
            };
            let issue = fg
                .health_issues
                .first()
                .map(|&c| visor_core::framegen::health::issue_short_label(c).to_string());
            (tag, short, kind, issue)
        }
        _ => (String::new(), String::new(), 0, None),
    };

    let note = issue_short.unwrap_or_else(|| match p.telemetry_source.as_deref() {
        Some("etw") => "ETW".into(),
        Some("presentmon") => "PresentMon".into(),
        _ => String::new(),
    });

    let spark = {
        let tail = &p.fps_history[p.fps_history.len().saturating_sub(SPARK_POINTS)..];
        let max = (tail.iter().copied().fold(0.0_f32, f32::max).max(1.0) * 1.15).max(30.0);
        tail.iter()
            .map(|v| ((v / max) * 100.0).round().clamp(0.0, 100.0) as u8)
            .collect()
    };

    let ram = mem_pair(p.ram_used, p.ram_total);
    let ram_short = p
        .ram_used
        .filter(|&u| u > 0)
        .map(|u| format!("{:.1}G", gb(u)))
        .unwrap_or_default();

    HudContent {
        fps_base,
        fps_out,
        frametime_text,
        low_text,
        fg_tag,
        fg_short,
        status_kind,
        gpu_pct: p.gpu.last().copied().unwrap_or(0.0).round() as u32,
        gpu_temp: p.gpu_temp,
        cpu_pct: p.cpu.last().copied().unwrap_or(0.0).round() as u32,
        vram: mem_pair(p.vram_used, p.vram_total),
        ram,
        ram_short,
        spark,
        note,
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::cell::RefCell;
    use std::sync::atomic::AtomicIsize;
    use visor_core::framegen::health::{compute_hud_rect, HudRect};
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDC, MonitorFromPoint,
        ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
        DT_CALCRECT, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD,
        FW_MEDIUM, FW_SEMIBOLD, HBITMAP, HDC, HFONT, MONITOR_DEFAULTTONEAREST, OUT_TT_PRECIS, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindow, GetWindowLongPtrW, KillTimer,
        PostMessageW, RegisterClassW, SetTimer, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TranslateMessage,
        UpdateLayeredWindow, GWL_EXSTYLE, GW_HWNDPREV, HWND_TOPMOST, MSG, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
        WM_APP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    };

    const WM_APP_SYNC: u32 = WM_APP + 1;
    const WM_APP_REPAINT: u32 = WM_APP + 2;
    const TOPMOST_TIMER_ID: usize = 1;
    // 1.2 s en vez de 350 ms para reducir wakeups del hilo mientras se juega.
    const TOPMOST_INTERVAL_MS: u32 = 1200;

    // Paleta semántica compartida con el QuickMenu (colores --arc-*).
    const COL_FPS: (u8, u8, u8) = (126, 242, 166);
    const COL_FPS_LINE: (u8, u8, u8) = (59, 181, 74);
    const COL_CPU: (u8, u8, u8) = (0, 160, 216);
    const COL_GPU: (u8, u8, u8) = (154, 75, 216);
    const COL_VRAM: (u8, u8, u8) = (196, 125, 255);
    const COL_RAM: (u8, u8, u8) = (242, 122, 26);

    static HUD_HWND: AtomicIsize = AtomicIsize::new(0);
    static THREAD_STARTED: AtomicBool = AtomicBool::new(false);

    #[derive(PartialEq, Eq)]
    struct PaintKey {
        rect: HudRect,
        density: HudDensity,
        scale_bits: u32,
        content: HudContent,
    }

    struct RenderCache {
        w: i32,
        h: i32,
        scale_bits: u32,
        radius_bits: u32,
        surf: DibSurface,
        mask: DibSurface,
        card_bg: Vec<u32>,
        font_big: HFONT,
        font_fps: HFONT,
        font_med: HFONT,
        font_sub: HFONT,
        font_xs: HFONT,
        last_key: Option<PaintKey>,
    }

    impl Drop for RenderCache {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteObject(self.font_big.into());
                let _ = DeleteObject(self.font_fps.into());
                let _ = DeleteObject(self.font_med.into());
                let _ = DeleteObject(self.font_sub.into());
                let _ = DeleteObject(self.font_xs.into());
            }
        }
    }

    impl RenderCache {
        unsafe fn new(screen_dc: HDC, w: i32, h: i32, scale: f32, radius: f32) -> Option<Self> {
            let surf = DibSurface::new(screen_dc, w, h)?;
            let mask = DibSurface::new(screen_dc, w, h)?;
            let mut card_bg = vec![0u32; (w * h) as usize];
            draw_rounded_card(&mut card_bg, w, h, radius);
            let s = |v: f32| (v * scale).round() as i32;
            Some(Self {
                w,
                h,
                scale_bits: scale.to_bits(),
                radius_bits: radius.to_bits(),
                surf,
                mask,
                card_bg,
                font_big: make_font(s(22.0).max(16), FW_BOLD.0 as i32),
                font_fps: make_font(s(14.5).max(11), FW_BOLD.0 as i32),
                font_med: make_font(s(12.5).max(10), FW_SEMIBOLD.0 as i32),
                font_sub: make_font(s(11.0).max(9), FW_MEDIUM.0 as i32),
                font_xs: make_font(s(9.5).max(8), FW_BOLD.0 as i32),
                last_key: None,
            })
        }

        fn matches_geometry(&self, w: i32, h: i32, scale: f32, radius: f32) -> bool {
            self.w == w
                && self.h == h
                && self.scale_bits == scale.to_bits()
                && self.radius_bits == radius.to_bits()
        }
    }

    thread_local! {
        static CACHE: RefCell<Option<RenderCache>> = const { RefCell::new(None) };
    }

    pub fn sync_visibility(visible: bool) {
        if visible {
            ensure_thread();
        }
        let raw = HUD_HWND.load(Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(raw as *mut _)), WM_APP_SYNC, WPARAM(visible as usize), LPARAM(0));
            }
        }
    }

    pub fn request_repaint() {
        let raw = HUD_HWND.load(Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                let _ = PostMessageW(Some(HWND(raw as *mut _)), WM_APP_REPAINT, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn raise_topmost() {
        let raw = HUD_HWND.load(Ordering::SeqCst);
        if raw != 0 {
            unsafe {
                ensure_topmost(HWND(raw as *mut _));
            }
        }
    }

    fn ensure_thread() {
        if THREAD_STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::sync_channel::<()>(1);
        let spawned = std::thread::Builder::new().name("native-hud".into()).spawn(move || {
            run_window_loop(tx);
            CACHE.with(|c| *c.borrow_mut() = None);
            HUD_HWND.store(0, Ordering::SeqCst);
            THREAD_STARTED.store(false, Ordering::SeqCst);
        });
        if spawned.is_err() {
            THREAD_STARTED.store(false, Ordering::SeqCst);
            return;
        }
        let _ = rx.recv_timeout(std::time::Duration::from_millis(800));
    }

    fn run_window_loop(ready: std::sync::mpsc::SyncSender<()>) {
        unsafe {
            let hinst: HINSTANCE = GetModuleHandleW(None).map(|h| h.into()).unwrap_or_default();
            let class_name = w!("VisorCapturasNativeHud");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinst,
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            let Ok(hwnd) = CreateWindowExW(
                ex,
                class_name,
                w!("Visor HUD"),
                WS_POPUP,
                0,
                0,
                416,
                36,
                None,
                None,
                Some(hinst),
                None,
            ) else {
                let _ = ready.send(());
                return;
            };

            HUD_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
            sync_capture_affinity(hwnd);
            let _ = ready.send(());

            if PINNED.load(Ordering::SeqCst) {
                apply_visibility(hwnd, true);
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_APP_SYNC => {
                apply_visibility(hwnd, wparam.0 != 0);
                LRESULT(0)
            }
            WM_APP_REPAINT => {
                if PINNED.load(Ordering::Relaxed) {
                    paint_and_place(hwnd);
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TOPMOST_TIMER_ID => {
                if PINNED.load(Ordering::Relaxed) {
                    ensure_topmost(hwnd);
                } else {
                    let _ = KillTimer(Some(hwnd), TOPMOST_TIMER_ID);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn sync_capture_affinity(hwnd: HWND) {
        let exclude = !crate::stream::is_streaming() && crate::display::virtual_monitor().is_none();
        let affinity = if exclude { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        let _ = SetWindowDisplayAffinity(hwnd, affinity);
    }

    unsafe fn apply_visibility(hwnd: HWND, visible: bool) {
        if visible {
            sync_capture_affinity(hwnd);
            paint_and_place(hwnd);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            );
            let _ = SetTimer(Some(hwnd), TOPMOST_TIMER_ID, TOPMOST_INTERVAL_MS, None);
        } else {
            let _ = KillTimer(Some(hwnd), TOPMOST_TIMER_ID);
            let _ = ShowWindow(hwnd, SW_HIDE);
            // Liberar superficies GDI y caché cuando el HUD está oculto (0 bytes de buffers).
            CACHE.with(|c| *c.borrow_mut() = None);
        }
    }

    /// Re-eleva la ventana solo si otro `HWND_TOPMOST` (p. ej. Lossless Scaling) se ha colado por encima.
    unsafe fn ensure_topmost(hwnd: HWND) {
        let already_top = match GetWindow(hwnd, GW_HWNDPREV) {
            Ok(prev) if !prev.0.is_null() => (GetWindowLongPtrW(prev, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0) == 0,
            _ => true,
        };
        if !already_top {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }

    unsafe fn monitor_dpi_scale(mon_x: i32, mon_y: i32, mon_w: u32, mon_h: u32) -> f32 {
        let pt = POINT {
            x: mon_x + mon_w as i32 / 2,
            y: mon_y + mon_h as i32 / 2,
        };
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (96u32, 96u32);
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx >= 96 {
            (dx as f32 / 96.0).clamp(1.0, 3.0)
        } else {
            1.0
        }
    }

    unsafe fn paint_and_place(hwnd: HWND) {
        let prefs = PREFS.lock().map(|g| g.clone()).unwrap_or_default();
        let pid = GAME_PID.lock().ok().and_then(|g| *g);
        let mon = crate::reader::monitor::game_monitor(pid);
        let scale = monitor_dpi_scale(mon.x, mon.y, mon.w, mon.h);
        let rec_off = if prefs.corner == HudCorner::TopRight && crate::overlay::is_visible() {
            crate::overlay::corner_height(scale as f64)
        } else {
            0
        };
        let rect = compute_hud_rect(mon.x, mon.y, mon.w, mon.h, prefs.corner, prefs.density, scale, rec_off);
        let perf_snap = LAST_PERF.lock().ok().and_then(|g| g.clone());
        let content = build_content(perf_snap.as_ref());

        let key = PaintKey {
            rect,
            density: prefs.density,
            scale_bits: scale.to_bits(),
            content,
        };

        let unchanged = CACHE.with(|c| {
            c.borrow()
                .as_ref()
                .and_then(|rc| rc.last_key.as_ref())
                .is_some_and(|prev| *prev == key)
        });
        if unchanged {
            ensure_topmost(hwnd);
            return;
        }

        sync_capture_affinity(hwnd);
        render_layered(hwnd, &key, scale);
        ensure_topmost(hwnd);
    }

    /* ---------------- Renderizador 32bpp premultiplicado (0 MB VRAM) ---------------- */

    struct DibSurface {
        dc: HDC,
        bmp: HBITMAP,
        old: windows::Win32::Graphics::Gdi::HGDIOBJ,
        pixels: *mut u32,
        w: i32,
        h: i32,
    }

    impl DibSurface {
        unsafe fn new(screen_dc: HDC, w: i32, h: i32) -> Option<Self> {
            let dc = CreateCompatibleDC(Some(screen_dc));
            if dc.is_invalid() {
                return None;
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bmp.into());
            let pixels = bits as *mut u32;
            std::ptr::write_bytes(pixels, 0, (w * h) as usize);
            Some(Self { dc, bmp, old, pixels, w, h })
        }

        /// Limpia solo las filas `[y0..y1)` para no borrar todo el bitmap en cada texto.
        unsafe fn clear_rows(&mut self, y0: i32, y1: i32) {
            let r0 = y0.clamp(0, self.h);
            let r1 = y1.clamp(r0, self.h);
            if r1 > r0 {
                let offset = (r0 * self.w) as usize;
                let count = ((r1 - r0) * self.w) as usize;
                std::ptr::write_bytes(self.pixels.add(offset), 0, count);
            }
        }

        unsafe fn slice_mut(&mut self) -> &mut [u32] {
            std::slice::from_raw_parts_mut(self.pixels, (self.w * self.h) as usize)
        }

        unsafe fn slice(&self) -> &[u32] {
            std::slice::from_raw_parts(self.pixels, (self.w * self.h) as usize)
        }
    }

    impl Drop for DibSurface {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old);
                let _ = DeleteObject(self.bmp.into());
                let _ = DeleteDC(self.dc);
            }
        }
    }

    #[inline]
    fn premul_bgra(r: u8, g: u8, b: u8, a: u8) -> u32 {
        let a32 = a as u32;
        let pr = (r as u32 * a32 + 127) / 255;
        let pg = (g as u32 * a32 + 127) / 255;
        let pb = (b as u32 * a32 + 127) / 255;
        (a32 << 24) | (pr << 16) | (pg << 8) | pb
    }

    #[inline]
    fn blend_over_premul(dst: u32, r: u8, g: u8, b: u8, a: u8) -> u32 {
        if a == 0 {
            return dst;
        }
        let sa = a as u32;
        let inv = 255 - sa;
        let sr = (r as u32 * sa + 127) / 255;
        let sg = (g as u32 * sa + 127) / 255;
        let sb = (b as u32 * sa + 127) / 255;

        let da = (dst >> 24) & 0xFF;
        let dr = (dst >> 16) & 0xFF;
        let dg = (dst >> 8) & 0xFF;
        let db = dst & 0xFF;

        let oa = (sa + (da * inv + 127) / 255).min(255);
        let or = (sr + (dr * inv + 127) / 255).min(255);
        let og = (sg + (dg * inv + 127) / 255).min(255);
        let ob = (sb + (db * inv + 127) / 255).min(255);
        (oa << 24) | (or << 16) | (og << 8) | ob
    }

    /// Precalcula la tarjeta oscura translúcida con esquinas redondeadas suavizadas y borde sutil de 1 px.
    fn draw_rounded_card(buf: &mut [u32], w: i32, h: i32, radius: f32) {
        let fw = w as f32;
        let fh = h as f32;
        let r = radius.min(fw * 0.5).min(fh * 0.5);
        let half_w = fw * 0.5;
        let half_h = fh * 0.5;
        let inner_x = half_w - r;
        let inner_y = half_h - r;

        for y in 0..h {
            let py = (y as f32 + 0.5 - half_h).abs() - inner_y;
            let t = y as f32 / fh.max(1.0);
            // Gradiente vertical sutil (arriba algo más claro como el mockup).
            let bg_r = (16.0 - 6.0 * t).round() as u8;
            let bg_g = (20.0 - 8.0 * t).round() as u8;
            let bg_b = (34.0 - 12.0 * t).round() as u8;
            for x in 0..w {
                let px = (x as f32 + 0.5 - half_w).abs() - inner_x;
                let dist = (px.max(0.0).hypot(py.max(0.0))) + px.max(py).min(0.0) - r;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let bg_alpha = (224.0 * cov).round() as u8;
                let mut px_val = premul_bgra(bg_r, bg_g, bg_b, bg_alpha);
                if dist > -1.35 && dist <= 0.45 {
                    let b_cov = (1.0 - (dist + 0.5).abs()).clamp(0.0, 1.0) * cov;
                    let ba = (54.0 * b_cov).round() as u8;
                    px_val = blend_over_premul(px_val, 255, 255, 255, ba);
                }
                buf[(y * w + x) as usize] = px_val;
            }
        }
    }

    fn fill_rect(buf: &mut [u32], w: i32, h: i32, x: i32, y: i32, rw: i32, rh: i32, rgb: (u8, u8, u8), alpha: u8) {
        if rw <= 0 || rh <= 0 || alpha == 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + rw).min(w);
        let y1 = (y + rh).min(h);
        for py in y0..y1 {
            let row = (py * w) as usize;
            for px in x0..x1 {
                buf[row + px as usize] = blend_over_premul(buf[row + px as usize], rgb.0, rgb.1, rgb.2, alpha);
            }
        }
    }

    /// Dibuja una pastilla/cajita redondeada (solo itera sobre su propio rectángulo).
    #[allow(clippy::too_many_arguments)]
    fn draw_pill(
        buf: &mut [u32],
        w: i32,
        h: i32,
        x: i32,
        y: i32,
        rw: i32,
        rh: i32,
        radius: f32,
        bg: (u8, u8, u8),
        bg_a: u8,
        border: (u8, u8, u8),
        border_a: u8,
    ) {
        if rw <= 0 || rh <= 0 {
            return;
        }
        let r = radius.min(rw as f32 * 0.5).min(rh as f32 * 0.5);
        let half_w = rw as f32 * 0.5;
        let half_h = rh as f32 * 0.5;
        let inner_x = half_w - r;
        let inner_y = half_h - r;

        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + rw).min(w);
        let y1 = (y + rh).min(h);
        for py in y0..y1 {
            let ly = ((py - y) as f32 + 0.5 - half_h).abs() - inner_y;
            let row = (py * w) as usize;
            for px in x0..x1 {
                let lx = ((px - x) as f32 + 0.5 - half_w).abs() - inner_x;
                let dist = (lx.max(0.0).hypot(ly.max(0.0))) + lx.max(ly).min(0.0) - r;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let idx = row + px as usize;
                let a = (bg_a as f32 * cov).round() as u8;
                let mut v = blend_over_premul(buf[idx], bg.0, bg.1, bg.2, a);
                if border_a > 0 && dist > -1.25 && dist <= 0.45 {
                    let b_cov = (1.0 - (dist + 0.45).abs()).clamp(0.0, 1.0) * cov;
                    let ba = (border_a as f32 * b_cov).round() as u8;
                    v = blend_over_premul(v, border.0, border.1, border.2, ba);
                }
                buf[idx] = v;
            }
        }
    }

    fn draw_dot(buf: &mut [u32], w: i32, h: i32, cx: f32, cy: f32, radius: f32, rgb: (u8, u8, u8)) {
        let min_x = ((cx - radius - 1.5).floor() as i32).max(0);
        let max_x = ((cx + radius + 1.5).ceil() as i32).min(w - 1);
        let min_y = ((cy - radius - 1.5).floor() as i32).max(0);
        let max_y = ((cy + radius + 1.5).ceil() as i32).min(h - 1);
        for y in min_y..=max_y {
            let row = (y * w) as usize;
            for x in min_x..=max_x {
                let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) - radius;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (255.0 * cov).round() as u8;
                    buf[row + x as usize] = blend_over_premul(buf[row + x as usize], rgb.0, rgb.1, rgb.2, a);
                }
            }
        }
    }

    /// Minigráfica sparkline de FPS con área translúcida y trazo fino, en O(rw × rh) sin GDI.
    fn draw_sparkline(buf: &mut [u32], w: i32, h: i32, x: i32, y: i32, rw: i32, rh: i32, points: &[u8]) {
        fill_rect(buf, w, h, x, y, rw, rh, (255, 255, 255), 11);
        if points.len() < 2 || rw <= 2 || rh <= 4 {
            return;
        }
        let n = points.len();
        let inner_h = (rh - 4) as f32;
        let mut prev_y: Option<f32> = None;
        for col in 0..rw {
            let pos = (col as f32 / (rw - 1) as f32) * (n - 1) as f32;
            let i0 = (pos.floor() as usize).min(n - 1);
            let i1 = (i0 + 1).min(n - 1);
            let frac = pos - i0 as f32;
            let val = points[i0] as f32 * (1.0 - frac) + points[i1] as f32 * frac;
            let fy = (y + rh - 2) as f32 - (val / 100.0) * inner_h;
            let px = x + col;
            if px < 0 || px >= w {
                prev_y = Some(fy);
                continue;
            }
            // Área suave bajo la curva
            let fill_top = (fy.ceil() as i32).clamp(y, y + rh);
            for py in fill_top..(y + rh) {
                if py >= 0 && py < h {
                    let frac_y = 1.0 - ((py - fill_top) as f32 / (rh as f32).max(1.0));
                    let a = (68.0 * frac_y).round() as u8;
                    let idx = (py * w + px) as usize;
                    buf[idx] = blend_over_premul(buf[idx], COL_FPS_LINE.0, COL_FPS_LINE.1, COL_FPS_LINE.2, a);
                }
            }
            // Trazo conectado con la columna anterior
            let y_start = prev_y.unwrap_or(fy).min(fy).floor() as i32;
            let y_end = prev_y.unwrap_or(fy).max(fy).ceil() as i32;
            for py in y_start..=y_end {
                if py >= y && py < y + rh && py >= 0 && py < h {
                    let idx = (py * w + px) as usize;
                    buf[idx] = blend_over_premul(buf[idx], COL_FPS.0, COL_FPS.1, COL_FPS.2, 235);
                }
            }
            prev_y = Some(fy);
        }
    }

    /// Barra de progreso horizontal con fondo translúcido y relleno de color.
    fn draw_bar(buf: &mut [u32], w: i32, h: i32, x: i32, y: i32, rw: i32, rh: i32, pct: u32, rgb: (u8, u8, u8)) {
        fill_rect(buf, w, h, x, y, rw, rh, (255, 255, 255), 34);
        let fw = ((rw as f32 * pct.min(100) as f32) / 100.0).round() as i32;
        if fw > 0 {
            fill_rect(buf, w, h, x, y, fw, rh, rgb, 235);
        }
    }

    unsafe fn make_font(height_px: i32, weight: i32) -> HFONT {
        CreateFontW(
            -height_px,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            w!("Segoe UI"),
        )
    }

    unsafe fn measure_text_w(dc: HDC, font: HFONT, text: &str) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let old_f = SelectObject(dc, font.into());
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT::default();
        let _ = DrawTextW(dc, &mut wide, &mut rc, DT_SINGLELINE | DT_NOPREFIX | DT_CALCRECT);
        SelectObject(dc, old_f);
        rc.right - rc.left
    }

    /// Pinta texto con GDI sobre `mask` (limpiando solo la banda vertical usada) y lo compone en `dst`.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_text_alpha(
        dst: &mut DibSurface,
        mask: &mut DibSurface,
        font: HFONT,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        align: u8, // 0 = left, 1 = right, 2 = center
        rgb: (u8, u8, u8),
        alpha: u8,
    ) {
        if text.is_empty() || w <= 0 || h <= 0 {
            return;
        }
        let min_y = y.max(0);
        let max_y = (y + h).min(dst.h);
        if max_y <= min_y {
            return;
        }
        mask.clear_rows(min_y, max_y);

        let old_f = SelectObject(mask.dc, font.into());
        SetBkMode(mask.dc, TRANSPARENT);
        SetTextColor(mask.dc, COLORREF(0x00FF_FFFF));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT {
            left: x.max(0),
            top: min_y,
            right: (x + w).min(dst.w),
            bottom: max_y,
        };
        let al = match align {
            1 => DT_RIGHT,
            2 => DT_CENTER,
            _ => DT_LEFT,
        };
        let _ = DrawTextW(mask.dc, &mut wide, &mut rc, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | al);
        SelectObject(mask.dc, old_f);

        let min_x = rc.left.max(0);
        let max_x = rc.right.min(dst.w);
        let stride = dst.w;
        let m_slice = mask.slice();
        let d_slice = dst.slice_mut();
        for py in min_y..max_y {
            let row = (py * stride) as usize;
            for px in min_x..max_x {
                let p = m_slice[row + px as usize];
                let cov = ((p >> 16) & 0xFF).max((p >> 8) & 0xFF).max(p & 0xFF);
                if cov > 0 {
                    let a = ((cov * alpha as u32 + 127) / 255) as u8;
                    d_slice[row + px as usize] = blend_over_premul(d_slice[row + px as usize], rgb.0, rgb.1, rgb.2, a);
                }
            }
        }
    }

    fn status_colors(kind: u8) -> ((u8, u8, u8), (u8, u8, u8)) {
        // (texto/acento, fondo pastilla)
        match kind {
            1 => ((155, 247, 185), (59, 181, 74)),
            2 => ((255, 224, 125), (242, 184, 7)),
            3 => ((255, 153, 168), (232, 56, 79)),
            _ => ((203, 213, 225), (255, 255, 255)),
        }
    }

    unsafe fn render_layered(hwnd: HWND, key: &PaintKey, scale: f32) {
        let screen_dc = GetDC(None);
        let (w, h) = (key.rect.w, key.rect.h);
        let radius = match key.density {
            HudDensity::Compact => (h as f32) * 0.5,
            HudDensity::Full => 15.0 * scale,
        };

        CACHE.with(|cell| {
            let mut opt = cell.borrow_mut();
            let need_new = opt
                .as_ref()
                .is_none_or(|rc| !rc.matches_geometry(w, h, scale, radius));
            if need_new {
                *opt = RenderCache::new(screen_dc, w, h, scale, radius);
            }
            let Some(cache) = opt.as_mut() else {
                return;
            };

            // Copiar tarjeta redondeada precalculada (un único memcpy, sin hypot por píxel).
            cache.surf.slice_mut().copy_from_slice(&cache.card_bg);

            let c = &key.content;
            match key.density {
                HudDensity::Compact => paint_compact(cache, c, scale),
                HudDensity::Full => paint_full(cache, c, scale),
            }

            let pt_dst = POINT { x: key.rect.x, y: key.rect.y };
            let size = SIZE { cx: w, cy: h };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                hwnd,
                Some(screen_dc),
                Some(&pt_dst),
                Some(&size),
                Some(cache.surf.dc),
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );

            cache.last_key = Some(PaintKey {
                rect: key.rect,
                density: key.density,
                scale_bits: key.scale_bits,
                content: key.content.clone(),
            });
        });

        ReleaseDC(None, screen_dc);
    }

    unsafe fn paint_compact(cache: &mut RenderCache, c: &HudContent, scale: f32) {
        let (w, h) = (cache.w, cache.h);
        let s = |v: f32| (v * scale).round() as i32;
        let pad = s(12.0);
        let gap = s(7.0);
        let sep_h = s(14.0);
        let sep_y = (h - sep_h) / 2;
        let mut x = pad;

        let draw_sep = |surf: &mut DibSurface, cx: &mut i32| {
            *cx += gap;
            fill_rect(surf.slice_mut(), w, h, *cx, sep_y, 1.max(s(1.0)), sep_h, (255, 255, 255), 38);
            *cx += 1.max(s(1.0)) + gap;
        };

        // 1. FPS (base → generados) + pastilla FG
        if !c.fps_base.is_empty() {
            let txt = format!("{}→", c.fps_base);
            let tw = measure_text_w(cache.mask.dc, cache.font_sub, &txt);
            draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_sub, &txt, x, 0, tw + 2, h, 0, (190, 200, 215), 215);
            x += tw + s(2.0);
        }
        let fps_w = measure_text_w(cache.mask.dc, cache.font_fps, &c.fps_out);
        draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_fps, &c.fps_out, x, 0, fps_w + 2, h, 0, COL_FPS, 255);
        x += fps_w + s(3.0);

        let u_w = measure_text_w(cache.mask.dc, cache.font_xs, "FPS");
        draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_xs, "FPS", x, s(1.0), u_w + 2, h, 0, (255, 255, 255), 160);
        x += u_w;

        if !c.fg_short.is_empty() {
            x += s(6.0);
            let (fg_txt, fg_bg) = status_colors(c.status_kind);
            let tw = measure_text_w(cache.mask.dc, cache.font_xs, &c.fg_short);
            let pw = tw + s(12.0);
            let ph = s(18.0);
            let py = (h - ph) / 2;
            let bg_a = if c.status_kind == 0 { 28 } else { 60 };
            draw_pill(cache.surf.slice_mut(), w, h, x, py, pw, ph, ph as f32 * 0.5, fg_bg, bg_a, fg_bg, 110);
            draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_xs, &c.fg_short, x, py, pw, ph, 2, fg_txt, 250);
            x += pw;
        }

        // 2. Frametime
        draw_sep(&mut cache.surf, &mut x);
        let ft_w = measure_text_w(cache.mask.dc, cache.font_sub, &c.frametime_text);
        draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_sub, &c.frametime_text, x, 0, ft_w + 2, h, 0, (215, 224, 236), 225);
        x += ft_w;

        // 3. GPU % + °C
        draw_sep(&mut cache.surf, &mut x);
        draw_dot(cache.surf.slice_mut(), w, h, (x + s(3.0)) as f32, h as f32 * 0.5, 2.8 * scale, COL_GPU);
        x += s(9.0);
        let gpu_txt = match c.gpu_temp {
            Some(t) => format!("GPU {}% {}°", c.gpu_pct, t),
            None => format!("GPU {}%", c.gpu_pct),
        };
        let gw = measure_text_w(cache.mask.dc, cache.font_med, &gpu_txt);
        draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_med, &gpu_txt, x, 0, gw + 2, h, 0, (244, 247, 255), 245);
        x += gw;

        // 4. CPU %
        draw_sep(&mut cache.surf, &mut x);
        draw_dot(cache.surf.slice_mut(), w, h, (x + s(3.0)) as f32, h as f32 * 0.5, 2.8 * scale, COL_CPU);
        x += s(9.0);
        let cpu_txt = format!("CPU {}%", c.cpu_pct);
        let cw = measure_text_w(cache.mask.dc, cache.font_med, &cpu_txt);
        draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_med, &cpu_txt, x, 0, cw + 2, h, 0, (244, 247, 255), 245);
        x += cw;

        // 5. RAM (si cabe y existe)
        if !c.ram_short.is_empty() && x + s(56.0) < w - pad {
            draw_sep(&mut cache.surf, &mut x);
            draw_dot(cache.surf.slice_mut(), w, h, (x + s(3.0)) as f32, h as f32 * 0.5, 2.8 * scale, COL_RAM);
            x += s(9.0);
            let ram_txt = format!("RAM {}", c.ram_short);
            let rw = (w - pad - x).max(0);
            draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_med, &ram_txt, x, 0, rw, h, 0, (244, 247, 255), 245);
        }
    }

    unsafe fn paint_full(cache: &mut RenderCache, c: &HudContent, scale: f32) {
        let (w, h) = (cache.w, cache.h);
        let s = |v: f32| (v * scale).round() as i32;
        let pad = s(12.0);
        let inner_w = w - pad * 2;
        let mut y = s(9.0);

        // Fila 1: FPS grande en verde + "FPS" + "← base" | pastilla FG a la derecha
        let fps_h = s(22.0);
        let mut fx = pad;
        let out_w = measure_text_w(cache.mask.dc, cache.font_big, &c.fps_out);
        draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_big, &c.fps_out, fx, y, out_w + 2, fps_h, 0, COL_FPS, 255);
        fx += out_w + s(4.0);

        let u_w = measure_text_w(cache.mask.dc, cache.font_xs, "FPS");
        draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_xs, "FPS", fx, y + s(5.0), u_w + 2, s(14.0), 0, (255, 255, 255), 180);
        fx += u_w + s(5.0);

        if !c.fps_base.is_empty() {
            let btxt = format!("← {} base", c.fps_base);
            let bw = measure_text_w(cache.mask.dc, cache.font_sub, &btxt);
            draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_sub, &btxt, fx, y + s(4.0), bw + 2, s(15.0), 0, (203, 213, 225), 205);
        }

        if !c.fg_tag.is_empty() {
            let (fg_txt, fg_bg) = status_colors(c.status_kind);
            let tw = measure_text_w(cache.mask.dc, cache.font_xs, &c.fg_tag);
            let pw = (tw + s(14.0)).min(s(122.0));
            let ph = s(20.0);
            let px = w - pad - pw;
            let py = y + s(2.0);
            let bg_a = if c.status_kind == 0 { 28 } else { 58 };
            draw_pill(cache.surf.slice_mut(), w, h, px, py, pw, ph, ph as f32 * 0.5, fg_bg, bg_a, fg_bg, 115);
            draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_xs, &c.fg_tag, px, py, pw, ph, 2, fg_txt, 250);
        }

        // Subtítulo: 1% bajos · frametime
        y += fps_h + s(2.0);
        let sub_txt = format!("1% {}  ·  {}", c.low_text, c.frametime_text);
        draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_sub, &sub_txt, pad, y, inner_w, s(14.0), 0, (210, 220, 232), 215);
        y += s(18.0);

        // Minigráfica sparkline de FPS
        let sp_h = s(24.0);
        draw_sparkline(cache.surf.slice_mut(), w, h, pad, y, inner_w, sp_h, &c.spark);
        y += sp_h + s(7.0);

        // Cuadrícula 2×2: GPU / CPU arriba, VRAM / RAM abajo
        let col_gap = s(10.0);
        let col_w = (inner_w - col_gap) / 2;
        let x_left = pad;
        let x_right = pad + col_w + col_gap;
        let cell_h = s(24.0);
        let lbl_h = s(15.0);
        let bar_h = s(4.0).max(3);

        let mut draw_cell = |cx: i32, cy: i32, dot_rgb: (u8, u8, u8), label: &str, val: &str, pct: u32| {
            draw_dot(cache.surf.slice_mut(), w, h, (cx + s(3.0)) as f32, (cy + lbl_h / 2) as f32, 2.6 * scale, dot_rgb);
            draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_xs, label, cx + s(9.0), cy, col_w / 2, lbl_h, 0, (210, 220, 235), 200);
            draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_sub, val, cx, cy, col_w, lbl_h, 1, (248, 250, 255), 245);
            draw_bar(cache.surf.slice_mut(), w, h, cx, cy + lbl_h + s(3.0), col_w, bar_h, pct, dot_rgb);
        };

        let gpu_val = match c.gpu_temp {
            Some(t) => format!("{}% {}°", c.gpu_pct, t),
            None => format!("{}%", c.gpu_pct),
        };
        let cpu_val = format!("{}%", c.cpu_pct);
        draw_cell(x_left, y, COL_GPU, "GPU", &gpu_val, c.gpu_pct);
        draw_cell(x_right, y, COL_CPU, "CPU", &cpu_val, c.cpu_pct);
        y += cell_h + s(6.0);

        let (vram_pct, vram_txt) = c
            .vram
            .as_ref()
            .map(|(p, t)| (*p, t.as_str()))
            .unwrap_or((0, "—"));
        let (ram_pct, ram_txt) = c
            .ram
            .as_ref()
            .map(|(p, t)| (*p, t.as_str()))
            .unwrap_or((0, "—"));
        draw_cell(x_left, y, COL_VRAM, "VRAM", vram_txt, vram_pct);
        draw_cell(x_right, y, COL_RAM, "RAM", ram_txt, ram_pct);
        y += cell_h + s(6.0);

        // Pie: aviso de salud (cajita tintada) o fuente de telemetría
        if !c.note.is_empty() && y < h - s(6.0) {
            let foot_h = (h - y - s(6.0)).max(s(14.0));
            if c.status_kind >= 2 {
                let (txt_rgb, bg_rgb) = status_colors(c.status_kind);
                draw_pill(cache.surf.slice_mut(), w, h, pad, y, inner_w, foot_h, 6.0 * scale, bg_rgb, 48, bg_rgb, 115);
                draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_xs, &c.note, pad + s(7.0), y, inner_w - s(14.0), foot_h, 0, txt_rgb, 245);
            } else {
                draw_text_alpha(&mut cache.surf, &mut cache.mask, cache.font_xs, &c.note, pad, y, inner_w, foot_h, 1, (160, 174, 194), 205);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf::FgRuntimeState;

    #[test]
    fn hud_content_formats_base_to_gen_ram_and_sparkline() {
        let perf = PerfState {
            cpu: vec![34.0],
            gpu: vec![82.0],
            vram_used: Some(6 * 1024 * 1024 * 1024),
            vram_total: Some(8 * 1024 * 1024 * 1024),
            ram_used: Some(14_200_000_000),
            ram_total: Some(32 * 1024 * 1024 * 1024),
            gpu_temp: Some(69),
            fps_game: Some(58.0),
            fps_output: Some(116.0),
            fps_low_1pct: Some(52.0),
            frametime_ms: Some(17.2),
            fps_history: vec![110.0, 114.0, 116.0],
            telemetry_source: Some("presentmon".into()),
            fg: Some(FgRuntimeState {
                engine: FgEngine::LosslessScaling,
                engine_label: "LSFG 3.1".into(),
                mode_label: "2×".into(),
                active: true,
                phase: None,
                status_text: "Activo · 2×".into(),
                can_toggle: true,
                can_retry: false,
                health_status: Some(FgHealthStatus::Healthy),
                health_issues: Vec::new(),
                health_summary: None,
            }),
            ..Default::default()
        };
        let c = build_content(Some(&perf));
        assert_eq!(c.fps_base, "58");
        assert_eq!(c.fps_out, "116");
        assert_eq!(c.low_text, "52");
        assert_eq!(c.frametime_text, "17.2 ms");
        assert_eq!(c.fg_tag, "LSFG 3.1 · 2×");
        assert_eq!(c.fg_short, "2×");
        assert_eq!(c.status_kind, 1);
        assert_eq!(c.gpu_pct, 82);
        assert_eq!(c.gpu_temp, Some(69));
        assert_eq!(c.cpu_pct, 34);
        assert_eq!(c.vram, Some((75, "6.0/8G".into())));
        assert!(c.ram.is_some());
        assert!(!c.ram_short.is_empty());
        assert_eq!(c.spark.len(), 3);
        assert_eq!(c.note, "PresentMon");

        // Igualdad estable: dos ticks idénticos producen el mismo HudContent (permite saltar repintado).
        assert_eq!(c, build_content(Some(&perf)));
    }
}
