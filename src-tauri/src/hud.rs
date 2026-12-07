//! HUD nativo ligero fijado en una esquina (decision 1A del plan `docs/planes/frame-gen-y-hud.md`):
//! - Ventana nativa de Windows (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST`),
//!   pintada con GDI 32bpp premultiplicado + `UpdateLayeredWindow`: ~0 MB VRAM y ~1 MB RAM, respetando «Juego primero».
//! - Click-through total, nunca roba foco, siempre encima (incluso sobre Lossless Scaling), excluida de capturas locales
//!   (`WDA_EXCLUDEFROMCAPTURE`) pero visible en streaming.
//! - Dos densidades (compacto y completo) y 4 esquinas recordadas en `config.hud_prefs`.
//! - El estado «fijado» NO persiste entre partidas: cada partida nueva arranca con el HUD desactivado.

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

#[derive(Clone, Debug, PartialEq, Eq)]
struct HudContent {
    fps_text: String,
    frametime_text: String,
    fg_tag: String,
    status_kind: u8, // 0 = neutral, 1 = healthy/green, 2 = warning/amber, 3 = failed/red
    row2: String,
    row3: String,
    row4_left: String,
    row4_right: String,
}

fn format_vram_gb(bytes: u64) -> String {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    format!("{:.1}", gb)
}

fn build_content(perf: Option<&PerfState>) -> HudContent {
    let Some(p) = perf else {
        return HudContent {
            fps_text: "-- FPS".into(),
            frametime_text: "-- ms".into(),
            fg_tag: String::new(),
            status_kind: 0,
            row2: "Midiendo telemetría…".into(),
            row3: "GPU -- %".into(),
            row4_left: "CPU -- %".into(),
            row4_right: String::new(),
        };
    };

    let fps_text = match (p.fps_game, p.fps_output) {
        (Some(g), Some(o)) if g >= 5.0 && o >= g * 1.15 => format!("{:.0} → {:.0} FPS", g, o),
        (_, Some(o)) if o >= 1.0 => format!("{:.0} FPS", o),
        (Some(g), _) if g >= 1.0 => format!("{:.0} FPS", g),
        _ => "-- FPS".into(),
    };

    let frametime_text = p
        .frametime_ms
        .map(|ms| format!("{:.1} ms", ms))
        .unwrap_or_else(|| "-- ms".into());

    let (fg_tag, status_kind, issue_short) = match &p.fg {
        Some(fg) if fg.engine != FgEngine::Off => {
            let tag = match fg.engine {
                FgEngine::LosslessScaling => format!("LS {}", fg.mode_label),
                FgEngine::OptiScaler => "OptiScaler".into(),
                _ => String::new(),
            };
            let kind = match fg.health_status {
                Some(FgHealthStatus::Failed) => 3,
                Some(FgHealthStatus::Warning) => 2,
                Some(FgHealthStatus::Healthy) => {
                    if fg.active {
                        1
                    } else {
                        0
                    }
                }
                None => {
                    if fg.active {
                        1
                    } else {
                        0
                    }
                }
            };
            let short = fg
                .health_issues
                .first()
                .map(|&c| visor_core::framegen::health::issue_short_label(c).to_string());
            (tag, kind, short)
        }
        _ => (String::new(), 0, None),
    };

    let low_str = p
        .fps_low_1pct
        .map(|l| format!("1% bajos {:.0}", l))
        .unwrap_or_else(|| "1% bajos --".into());
    let row2 = format!("{low_str}  ·  {frametime_text}");

    let gpu_pct = p.gpu.last().copied().unwrap_or(0.0).round() as u32;
    let mut row3 = format!("GPU {gpu_pct}%");
    if let Some(t) = p.gpu_temp {
        row3.push_str(&format!("  ·  {t} °C"));
    }
    if let (Some(used), Some(tot)) = (p.vram_used, p.vram_total) {
        row3.push_str(&format!("  ·  {}/{} GB", format_vram_gb(used), (tot as f64 / 1_073_741_824.0).round() as u64));
    }

    let cpu_pct = p.cpu.last().copied().unwrap_or(0.0).round() as u32;
    let row4_left = format!("CPU {cpu_pct}%");
    let row4_right = issue_short.unwrap_or_else(|| match p.telemetry_source.as_deref() {
        Some("etw") => "ETW".into(),
        Some("presentmon") => "PresentMon".into(),
        _ => String::new(),
    });

    HudContent {
        fps_text,
        frametime_text,
        fg_tag,
        status_kind,
        row2,
        row3,
        row4_left,
        row4_right,
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::AtomicIsize;
    use visor_core::framegen::health::compute_hud_rect;
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDC, MonitorFromPoint,
        ReleaseDC, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS,
        DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD, FW_MEDIUM, FW_SEMIBOLD,
        HBITMAP, HDC, HFONT, MONITOR_DEFAULTTONEAREST, OUT_TT_PRECIS, TRANSPARENT,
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
    const TOPMOST_INTERVAL_MS: u32 = 350;

    static HUD_HWND: AtomicIsize = AtomicIsize::new(0);
    static THREAD_STARTED: AtomicBool = AtomicBool::new(false);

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

    fn ensure_thread() {
        if THREAD_STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        let (tx, rx) = std::sync::mpsc::sync_channel::<()>(1);
        let spawned = std::thread::Builder::new().name("native-hud".into()).spawn(move || {
            run_window_loop(tx);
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
                232,
                38,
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

        sync_capture_affinity(hwnd);
        render_layered(hwnd, rect.x, rect.y, rect.w, rect.h, scale, prefs.density, &content);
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

        unsafe fn clear(&mut self) {
            std::ptr::write_bytes(self.pixels, 0, (self.w * self.h) as usize);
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

    /// Dibuja tarjeta oscura translucida con esquinas redondeadas suavizadas y borde sutil de 1 px.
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
            for x in 0..w {
                let px = (x as f32 + 0.5 - half_w).abs() - inner_x;
                let dist = (px.max(0.0).hypot(py.max(0.0))) + px.max(py).min(0.0) - r;
                // Suavizado 1 px en el contorno exterior.
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let bg_alpha = (212.0 * cov).round() as u8;
                let mut px_val = premul_bgra(12, 15, 24, bg_alpha);
                // Borde sutil de 1 px interior.
                if dist > -1.35 && dist <= 0.45 {
                    let b_cov = (1.0 - (dist + 0.5).abs()).clamp(0.0, 1.0) * cov;
                    let ba = (46.0 * b_cov).round() as u8;
                    px_val = blend_over_premul(px_val, 255, 255, 255, ba);
                }
                buf[(y * w + x) as usize] = px_val;
            }
        }
    }

    /// Dibuja un circulo suavizado (indicador de estado de FG).
    fn draw_dot(buf: &mut [u32], w: i32, h: i32, cx: f32, cy: f32, radius: f32, rgb: (u8, u8, u8)) {
        let min_x = ((cx - radius - 1.5).floor() as i32).max(0);
        let max_x = ((cx + radius + 1.5).ceil() as i32).min(w - 1);
        let min_y = ((cy - radius - 1.5).floor() as i32).max(0);
        let max_y = ((cy + radius + 1.5).ceil() as i32).min(h - 1);
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) - radius;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (255.0 * cov).round() as u8;
                    let idx = (y * w + x) as usize;
                    buf[idx] = blend_over_premul(buf[idx], rgb.0, rgb.1, rgb.2, a);
                }
            }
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

    /// Pinta texto con GDI sobre una mascara negra y lo compone con alfa premultiplicado sobre `dst`.
    unsafe fn draw_text_alpha(
        dst: &mut DibSurface,
        mask: &mut DibSurface,
        font: HFONT,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        right_align: bool,
        rgb: (u8, u8, u8),
        alpha: u8,
    ) {
        if text.is_empty() || w <= 0 || h <= 0 {
            return;
        }
        mask.clear();
        let old_f = SelectObject(mask.dc, font.into());
        SetBkMode(mask.dc, TRANSPARENT);
        SetTextColor(mask.dc, COLORREF(0x00FF_FFFF));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT {
            left: x.max(0),
            top: y.max(0),
            right: (x + w).min(dst.w),
            bottom: (y + h).min(dst.h),
        };
        let fmt = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | if right_align { DT_RIGHT } else { DT_LEFT };
        let _ = DrawTextW(mask.dc, &mut wide, &mut rc, fmt);
        SelectObject(mask.dc, old_f);

        let min_x = rc.left.max(0);
        let max_x = rc.right.min(dst.w);
        let min_y = rc.top.max(0);
        let max_y = rc.bottom.min(dst.h);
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

    unsafe fn render_layered(
        hwnd: HWND,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        scale: f32,
        density: HudDensity,
        c: &HudContent,
    ) {
        let screen_dc = GetDC(None);
        let Some(mut surf) = DibSurface::new(screen_dc, w, h) else {
            ReleaseDC(None, screen_dc);
            return;
        };
        let Some(mut mask) = DibSurface::new(screen_dc, w, h) else {
            ReleaseDC(None, screen_dc);
            return;
        };

        let s = |v: f32| (v * scale).round() as i32;
        draw_rounded_card(surf.slice_mut(), w, h, 11.0 * scale);

        let status_rgb = match c.status_kind {
            1 => (74, 222, 128),  // verde sano
            2 => (251, 191, 36),  // ambar aviso
            3 => (248, 113, 113), // rojo fallo
            _ => (108, 198, 255), // acento azul suave
        };

        let font_fps = make_font(s(16.0).max(12), FW_BOLD.0 as i32);
        let font_med = make_font(s(12.5).max(10), FW_SEMIBOLD.0 as i32);
        let font_sub = make_font(s(11.5).max(10), FW_MEDIUM.0 as i32);

        let pad = s(12.0);

        match density {
            HudDensity::Compact => {
                // Linea unica limpia: "58 → 116 FPS   8.6 ms   ● LS 2×"
                draw_text_alpha(
                    &mut surf,
                    &mut mask,
                    font_fps,
                    &c.fps_text,
                    pad,
                    0,
                    w - pad * 2,
                    h,
                    false,
                    (248, 250, 255),
                    255,
                );
                let right_text = if !c.fg_tag.is_empty() {
                    format!("{}  ·  {}", c.frametime_text, c.fg_tag)
                } else {
                    c.frametime_text.clone()
                };
                let right_pad = if !c.fg_tag.is_empty() { pad + s(12.0) } else { pad };
                draw_text_alpha(
                    &mut surf,
                    &mut mask,
                    font_sub,
                    &right_text,
                    pad,
                    0,
                    w - pad - right_pad,
                    h,
                    true,
                    (203, 213, 225),
                    235,
                );
                if !c.fg_tag.is_empty() {
                    draw_dot(
                        surf.slice_mut(),
                        w,
                        h,
                        (w - pad - s(4.0)) as f32,
                        h as f32 * 0.5,
                        3.5 * scale,
                        status_rgb,
                    );
                }
            }
            HudDensity::Full => {
                let row_h1 = s(30.0);
                let row_h = s(22.0);
                let top = s(10.0);

                // Fila 1: FPS grande + etiqueta FG con punto de estado
                draw_text_alpha(
                    &mut surf,
                    &mut mask,
                    font_fps,
                    &c.fps_text,
                    pad,
                    top,
                    w - pad * 2,
                    row_h1,
                    false,
                    (248, 250, 255),
                    255,
                );
                if !c.fg_tag.is_empty() {
                    draw_dot(
                        surf.slice_mut(),
                        w,
                        h,
                        (w - pad - s(4.0)) as f32,
                        (top + row_h1 / 2) as f32,
                        3.5 * scale,
                        status_rgb,
                    );
                    draw_text_alpha(
                        &mut surf,
                        &mut mask,
                        font_med,
                        &c.fg_tag,
                        pad,
                        top,
                        w - pad * 2 - s(12.0),
                        row_h1,
                        true,
                        status_rgb,
                        245,
                    );
                }

                // Linea separadora sutil
                let sep_y = top + row_h1 + s(3.0);
                if sep_y >= 0 && sep_y < h {
                    let sl = surf.slice_mut();
                    for px in pad..(w - pad) {
                        let idx = (sep_y * w + px) as usize;
                        sl[idx] = blend_over_premul(sl[idx], 255, 255, 255, 28);
                    }
                }

                // Fila 2: 1% bajos y frametime
                let y2 = sep_y + s(5.0);
                draw_text_alpha(
                    &mut surf,
                    &mut mask,
                    font_sub,
                    &c.row2,
                    pad,
                    y2,
                    w - pad * 2,
                    row_h,
                    false,
                    (226, 232, 240),
                    240,
                );

                // Fila 3: GPU %, temperatura y VRAM
                let y3 = y2 + row_h;
                draw_text_alpha(
                    &mut surf,
                    &mut mask,
                    font_sub,
                    &c.row3,
                    pad,
                    y3,
                    w - pad * 2,
                    row_h,
                    false,
                    (203, 213, 225),
                    235,
                );

                // Fila 4: CPU % + aviso de salud o fuente de telemetria
                let y4 = y3 + row_h;
                draw_text_alpha(
                    &mut surf,
                    &mut mask,
                    font_sub,
                    &c.row4_left,
                    pad,
                    y4,
                    w - pad * 2,
                    row_h,
                    false,
                    (186, 198, 216),
                    230,
                );
                if !c.row4_right.is_empty() {
                    let r_rgb = if c.status_kind >= 2 { status_rgb } else { (148, 163, 184) };
                    draw_text_alpha(
                        &mut surf,
                        &mut mask,
                        font_sub,
                        &c.row4_right,
                        pad,
                        y4,
                        w - pad * 2,
                        row_h,
                        true,
                        r_rgb,
                        230,
                    );
                }
            }
        }

        let _ = DeleteObject(font_fps.into());
        let _ = DeleteObject(font_med.into());
        let _ = DeleteObject(font_sub.into());

        let pt_dst = POINT { x, y };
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
            Some(surf.dc),
            Some(&pt_src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        ReleaseDC(None, screen_dc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf::FgRuntimeState;

    #[test]
    fn hud_content_formats_base_to_gen_fps() {
        let perf = PerfState {
            cpu: vec![34.0],
            gpu: vec![82.0],
            vram_used: Some(6 * 1024 * 1024 * 1024),
            vram_total: Some(8 * 1024 * 1024 * 1024),
            gpu_temp: Some(69),
            fps_game: Some(58.0),
            fps_output: Some(116.0),
            fps_low_1pct: Some(52.0),
            frametime_ms: Some(17.2),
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
        assert_eq!(c.fps_text, "58 → 116 FPS");
        assert_eq!(c.fg_tag, "LS 2×");
        assert_eq!(c.status_kind, 1);
        assert!(c.row2.contains("1% bajos 52"));
        assert!(c.row3.contains("GPU 82%") && c.row3.contains("69 °C"));
        assert_eq!(c.row4_left, "CPU 34%");
        assert_eq!(c.row4_right, "PresentMon");
    }
}
