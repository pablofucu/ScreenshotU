//! Geometria en porcentaje, preferencias y seleccion de modo del overlay de lectura japonesa.
//! Puro (sin Win32 ni Tauri) para probarlo en `visor-core` con pantallas 4:3, 16:9 y distintas escalas DPI.
use serde::{Deserialize, Serialize};

pub const READER_MODE_AUTO: &str = "auto";
pub const READER_MODE_OVERLAY: &str = "overlay";
pub const READER_MODE_BROWSER: &str = "browser";
pub const READER_MODES: &[&str] = &[READER_MODE_AUTO, READER_MODE_OVERLAY, READER_MODE_BROWSER];

pub const HOVER_DIRECT: &str = "direct";
pub const HOVER_SHIFT: &str = "shift";

/// Normaliza el ajuste global `readerMode` a uno de los valores validos (`auto` por defecto).
pub fn normalize_reader_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        READER_MODE_OVERLAY => READER_MODE_OVERLAY,
        READER_MODE_BROWSER => READER_MODE_BROWSER,
        _ => READER_MODE_AUTO,
    }
}

/// Decide si se debe abrir el overlay nativo sobre el juego (`true`) o el navegador externo (`false`).
/// En modo `auto`: 1 monitor -> overlay; 2+ monitores -> navegador (como hasta ahora).
pub fn resolve_use_overlay(mode: &str, monitor_count: usize) -> bool {
    match normalize_reader_mode(mode) {
        READER_MODE_OVERLAY => true,
        READER_MODE_BROWSER => false,
        _ => monitor_count <= 1,
    }
}

/// Normaliza el modo de hover del overlay (`direct` | `shift`).
pub fn normalize_hover_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        HOVER_SHIFT => HOVER_SHIFT,
        _ => HOVER_DIRECT,
    }
}

/// Geometria y apariencia de la caja de dialogo del overlay, guardadas por juego en `NovelPrefs`.
/// `x, y, w, h` son porcentajes (`0.0..=100.0`) relativos al rectangulo real del juego (nunca al monitor completo).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OverlayRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub opacity: f64,
    pub font_size: u32,
    pub locked: bool,
    /// `"direct"` (hover inmediato) | `"shift"` (hover manteniendo Shift).
    pub hover_mode: String,
}

impl Default for OverlayRect {
    fn default() -> Self {
        Self {
            x: 8.0,
            y: 68.0,
            w: 84.0,
            h: 28.0,
            opacity: 0.94,
            font_size: 36,
            locked: false,
            hover_mode: HOVER_DIRECT.into(),
        }
    }
}

impl OverlayRect {
    /// Clampa todos los valores a rangos seguros para que la caja nunca desaparezca fuera del area del juego.
    pub fn normalized(&self) -> Self {
        let w = clamp_finite(self.w, 10.0, 100.0, 84.0);
        let h = clamp_finite(self.h, 8.0, 100.0, 28.0);
        let x = clamp_finite(self.x, 0.0, (100.0 - w).max(0.0), 8.0);
        let y = clamp_finite(self.y, 0.0, (100.0 - h).max(0.0), 68.0);
        let opacity = clamp_finite(self.opacity, 0.15, 1.0, 0.94);
        let font_size = self.font_size.clamp(18, 80);
        Self {
            x: round2(x),
            y: round2(y),
            w: round2(w),
            h: round2(h),
            opacity: round2(opacity),
            font_size,
            locked: self.locked,
            hover_mode: normalize_hover_mode(&self.hover_mode).into(),
        }
    }
}

/// Rectangulo en pixeles fisicos de pantalla (`left..right`, `top..bottom`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    pub const fn from_size(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self { left, top, right: left + width, bottom: top + height }
    }

    pub const fn width(&self) -> i32 {
        self.right - self.left
    }

    pub const fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub const fn is_valid(&self) -> bool {
        self.right > self.left && self.bottom > self.top
    }

    pub const fn contains_point(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub const fn inflated(&self, pad: i32) -> Self {
        Self {
            left: self.left.saturating_sub(pad),
            top: self.top.saturating_sub(pad),
            right: self.right.saturating_add(pad),
            bottom: self.bottom.saturating_add(pad),
        }
    }
}

/// Rectangulo en pixeles logicos (DIPs / CSS) para la webview y el posicionamiento Tauri.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct LogicalRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

fn clamp_finite(v: f64, min: f64, max: f64, fallback: f64) -> f64 {
    if !v.is_finite() {
        fallback.clamp(min, max)
    } else {
        v.clamp(min, max)
    }
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn safe_scale(dpi_scale: f64) -> f64 {
    if dpi_scale.is_finite() && dpi_scale > 0.25 {
        dpi_scale
    } else {
        1.0
    }
}

/// Calcula el rectangulo fisico centrado al escalar proporcionalmente un contenido (p. ej. VN 4:3 o 16:9)
/// dentro de un monitor (p. ej. 1920x1080 o 3840x2160). Util cuando no hay `DestRect` en vivo de Magpie.
pub fn fit_aspect_rect(monitor: ScreenRect, content: (u32, u32)) -> ScreenRect {
    if !monitor.is_valid() || content.0 == 0 || content.1 == 0 {
        return monitor;
    }
    let mw = monitor.width() as f64;
    let mh = monitor.height() as f64;
    let cw = content.0 as f64;
    let ch = content.1 as f64;
    let scale = (mw / cw).min(mh / ch);
    let dw = (cw * scale).round() as i32;
    let dh = (ch * scale).round() as i32;
    let left = monitor.left + ((monitor.width() - dw) as f64 / 2.0).round() as i32;
    let top = monitor.top + ((monitor.height() - dh) as f64 / 2.0).round() as i32;
    ScreenRect::from_size(left, top, dw.max(1), dh.max(1))
}

/// Convierte la caja en porcentaje (`OverlayRect`) a pixeles fisicos absolutos sobre `game_area`.
pub fn overlay_to_physical(game_area: ScreenRect, rect: &OverlayRect) -> ScreenRect {
    if !game_area.is_valid() {
        return ScreenRect::default();
    }
    let norm = rect.normalized();
    let gw = game_area.width() as f64;
    let gh = game_area.height() as f64;
    let left = game_area.left + (gw * norm.x / 100.0).round() as i32;
    let top = game_area.top + (gh * norm.y / 100.0).round() as i32;
    let width = (gw * norm.w / 100.0).round().max(1.0) as i32;
    let height = (gh * norm.h / 100.0).round().max(1.0) as i32;
    ScreenRect::from_size(left, top, width, height)
}

/// Inversa: convierte un rectangulo fisico (tras arrastrar/redimensionar) a porcentaje relativo a `game_area`,
/// conservando opacidad, tamano de fuente, candado y modo hover de `prev`.
pub fn physical_to_overlay(game_area: ScreenRect, box_rect: ScreenRect, prev: &OverlayRect) -> OverlayRect {
    if !game_area.is_valid() || !box_rect.is_valid() {
        return prev.normalized();
    }
    let gw = game_area.width() as f64;
    let gh = game_area.height() as f64;
    let x = ((box_rect.left - game_area.left) as f64 / gw) * 100.0;
    let y = ((box_rect.top - game_area.top) as f64 / gh) * 100.0;
    let w = (box_rect.width() as f64 / gw) * 100.0;
    let h = (box_rect.height() as f64 / gh) * 100.0;
    OverlayRect { x, y, w, h, ..prev.clone() }.normalized()
}

/// Convierte pixeles fisicos a pixeles logicos (DIPs) aplicando `dpi_scale` (p. ej. 1.0, 1.25, 1.5, 2.0).
pub fn physical_to_logical(rect: ScreenRect, dpi_scale: f64) -> LogicalRect {
    let s = safe_scale(dpi_scale);
    LogicalRect {
        x: round2(rect.left as f64 / s),
        y: round2(rect.top as f64 / s),
        w: round2(rect.width().max(0) as f64 / s),
        h: round2(rect.height().max(0) as f64 / s),
    }
}

/// Convierte pixeles logicos (DIPs) a pixeles fisicos aplicando `dpi_scale`.
pub fn logical_to_physical(rect: LogicalRect, dpi_scale: f64) -> ScreenRect {
    let s = safe_scale(dpi_scale);
    let left = (rect.x * s).round() as i32;
    let top = (rect.y * s).round() as i32;
    let width = (rect.w * s).round().max(0.0) as i32;
    let height = (rect.h * s).round().max(0.0) as i32;
    ScreenRect::from_size(left, top, width, height)
}

/// Posicion y tamano en pixeles CSS logicos de la caja de dialogo dentro de una ventana overlay
/// que cubre `monitor`, anclada sobre `game_area` (con barras negras si la VN es 4:3 en 16:9).
pub fn overlay_box_in_monitor_logical(
    monitor: ScreenRect,
    game_area: ScreenRect,
    rect: &OverlayRect,
    dpi_scale: f64,
) -> LogicalRect {
    let phys = overlay_to_physical(game_area, rect);
    let rel = ScreenRect::from_size(
        phys.left - monitor.left,
        phys.top - monitor.top,
        phys.width(),
        phys.height(),
    );
    physical_to_logical(rel, dpi_scale)
}

/// Convierte la posicion real del cursor del SO (atrapado dentro de `src` mientras Magpie captura el raton)
/// a la posicion visual real en pantalla sobre `dest` (misma formula que `SrcToScaling` en `Magpie.Core`).
pub fn map_magpie_cursor(
    pt: (i32, i32),
    src: ScreenRect,
    dest: ScreenRect,
    monitor: ScreenRect,
    skip_border: bool,
) -> (i32, i32) {
    if !src.is_valid() || !dest.is_valid() {
        return pt;
    }
    let map_axis = |v: i32, s_min: i32, s_max: i32, d_min: i32, d_max: i32, m_min: i32, m_max: i32| -> i32 {
        if v >= s_max {
            (if skip_border && monitor.is_valid() { m_max } else { d_max }) + (v - s_max)
        } else if v < s_min {
            (if skip_border && monitor.is_valid() { m_min } else { d_min }) + (v - s_min)
        } else {
            let s_span = (s_max - s_min - 1).max(1) as f64;
            let d_span = (d_max - d_min - 1).max(1) as f64;
            let pos = (v - s_min) as f64 / s_span;
            d_min + (pos * d_span).round() as i32
        }
    };
    let x = map_axis(pt.0, src.left, src.right, dest.left, dest.right, monitor.left, monitor.right);
    let y = map_axis(pt.1, src.top, src.bottom, dest.top, dest.bottom, monitor.top, monitor.bottom);
    (x, y)
}

/// Rectangulo logico del propio area del juego dentro de la ventana overlay (para mostrar guia al calibrar).
pub fn game_area_in_monitor_logical(
    monitor: ScreenRect,
    game_area: ScreenRect,
    dpi_scale: f64,
) -> LogicalRect {
    let rel = ScreenRect::from_size(
        game_area.left - monitor.left,
        game_area.top - monitor.top,
        game_area.width(),
        game_area.height(),
    );
    physical_to_logical(rel, dpi_scale)
}

/// Mapea botones recien pulsados (`newly_pressed`, bits `XI_*` de `capture.rs`) a acciones del overlay de lectura JP.
/// `panel_open`: `true` cuando el popover de diccionario o el cajon lateral estan abiertos (habilita X/Y/B/A/LB/LT).
pub fn map_overlay_pad_action(newly_pressed: u32, panel_open: bool) -> Option<&'static str> {
    use crate::capture::{
        XI_A, XI_B, XI_DOWN, XI_L3, XI_LB, XI_LEFT, XI_LT, XI_R3, XI_RB, XI_RIGHT, XI_UP, XI_X, XI_Y,
    };
    if newly_pressed == 0 {
        return None;
    }
    // Con popover o cajon abierto, X/Y/B/A/LB/LT actuan sobre el estudio.
    if panel_open {
        if newly_pressed & XI_B != 0 {
            return Some("close");
        }
        if newly_pressed & XI_X != 0 {
            return Some("anki");
        }
        if newly_pressed & XI_Y != 0 {
            return Some("known");
        }
        if newly_pressed & XI_A != 0 {
            return Some("advanceClose");
        }
        if newly_pressed & XI_LB != 0 {
            return Some("scrollUp");
        }
        if newly_pressed & XI_LT != 0 {
            return Some("scrollDown");
        }
    }
    // Controles libres de `Visor-Lectura-JP` siempre activos sobre el overlay.
    if newly_pressed & XI_RB != 0 {
        return Some("hoverToggle");
    }
    if newly_pressed & XI_LEFT != 0 {
        return Some("wordPrev");
    }
    if newly_pressed & XI_RIGHT != 0 {
        return Some("wordNext");
    }
    if newly_pressed & XI_UP != 0 {
        return Some("translate");
    }
    if newly_pressed & XI_DOWN != 0 {
        return Some("explain");
    }
    if newly_pressed & XI_R3 != 0 {
        return Some("drawerToggle");
    }
    if newly_pressed & XI_L3 != 0 {
        return Some("boxToggle");
    }
    None
}

/// Selecciona el indice de token de la primera palabra nueva (no en `known`) con definicion en una `ReaderLine`.
/// Si todas son conocidas, cae a la primera palabra con definicion (o la primera de `words`).
pub fn pick_first_new_word_tok(
    words: &[crate::jp::WordInfo],
    is_known: impl Fn(&str) -> bool,
) -> Option<u32> {
    if words.is_empty() {
        return None;
    }
    let with_def: Vec<&crate::jp::WordInfo> = words.iter().filter(|w| !w.defs.is_empty()).collect();
    let pool: Vec<&crate::jp::WordInfo> = if with_def.is_empty() {
        words.iter().collect()
    } else {
        with_def
    };
    pool.iter()
        .find(|w| !is_known(&w.base))
        .or_else(|| pool.first())
        .map(|w| w.tok)
}

/// Histéresis espacial + temporal (disparador Schmitt) para alternar el modo click-through del overlay
/// sin provocar ping-pong con `VisorMagpie`:
/// - Entrada inmediata (`0 ms`) al tocar cualquier rectángulo interactivo.
/// - Salida con margen adicional (`exit_extra_pad_px`, p. ej. +22 px sobre el rect de entrada) y retardo
///   continuo (`exit_hold_ms`, p. ej. 180 ms) para absorber saltos de sensibilidad (`adjust_cursor_speed`).
#[derive(Debug, Clone, Default)]
pub struct HitHysteresis {
    active: bool,
    outside_since_ms: Option<u64>,
}

impl HitHysteresis {
    pub const fn new() -> Self {
        Self { active: false, outside_since_ms: None }
    }

    pub const fn is_active(&self) -> bool {
        self.active
    }

    pub fn reset(&mut self, active: bool) {
        self.active = active;
        self.outside_since_ms = None;
    }

    pub fn update(
        &mut self,
        pt: (i32, i32),
        enter_rects: &[ScreenRect],
        exit_extra_pad_px: i32,
        now_ms: u64,
        exit_hold_ms: u64,
    ) -> bool {
        let in_enter = enter_rects.iter().any(|r| r.contains_point(pt.0, pt.1));
        if in_enter {
            self.active = true;
            self.outside_since_ms = None;
            return true;
        }
        if !self.active {
            self.outside_since_ms = None;
            return false;
        }
        let pad = exit_extra_pad_px.max(0);
        let in_exit = enter_rects.iter().any(|r| r.inflated(pad).contains_point(pt.0, pt.1));
        if in_exit {
            self.outside_since_ms = None;
            return true;
        }
        match self.outside_since_ms {
            None => {
                self.outside_since_ms = Some(now_ms);
                true
            }
            Some(since) => {
                if now_ms.saturating_sub(since) >= exit_hold_ms {
                    self.active = false;
                    self.outside_since_ms = None;
                    false
                } else {
                    true
                }
            }
        }
    }
}

/// Comprueba si un hilo candidato (`code|ctx|ctx2`) es compatible con el hilo guardado de la partida anterior.
/// Acepta coincidencia exacta o mismo código de hook + mismo contexto principal (`ctx` 16 bits) cuando el
/// subcontexto (`ctx2`, p. ej. puntero de pila/objeto) cambia entre ejecuciones del juego.
pub fn thread_key_compatible(saved: &str, candidate: &str) -> bool {
    if saved.is_empty() || candidate.is_empty() {
        return false;
    }
    if saved == candidate {
        return true;
    }
    let mut sp = saved.split('|');
    let mut cp = candidate.split('|');
    match (sp.next(), sp.next(), sp.next(), cp.next(), cp.next(), cp.next()) {
        (Some(s_code), Some(s_ctx), Some(_), Some(c_code), Some(c_ctx), Some(_)) => {
            !s_code.is_empty() && s_code == c_code && s_ctx == c_ctx
        }
        _ => false,
    }
}

/// Comprueba si dos claves `code|ctx|ctx2` comparten el mismo código de hook (`code`),
/// ignorando `ctx` y `ctx2` (útil para hilos de nombre cuyos contextos cambian entre arranques,
/// como en SiglusEngine). Descarta `"UserHook"` genérico, que debe emparejarse por contexto.
pub fn thread_key_same_code(saved: &str, candidate: &str) -> bool {
    if saved.is_empty() || candidate.is_empty() {
        return false;
    }
    if saved == candidate {
        return true;
    }
    let mut sp = saved.split('|');
    let mut cp = candidate.split('|');
    match (sp.next(), cp.next()) {
        (Some(s_code), Some(c_code)) => !s_code.is_empty() && s_code != "UserHook" && s_code == c_code,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jp::NovelPrefs;

    #[test]
    fn resolves_reader_mode_for_single_and_multi_monitor() {
        assert!(resolve_use_overlay("auto", 1));
        assert!(resolve_use_overlay("auto", 0));
        assert!(!resolve_use_overlay("auto", 2));
        assert!(!resolve_use_overlay("auto", 3));

        assert!(resolve_use_overlay("overlay", 1));
        assert!(resolve_use_overlay("overlay", 2));
        assert!(!resolve_use_overlay("browser", 1));
        assert!(!resolve_use_overlay("browser", 2));

        // Valor desconocido cae a `auto`.
        assert!(resolve_use_overlay("desconocido", 1));
        assert!(!resolve_use_overlay("desconocido", 2));
    }

    #[test]
    fn fits_4_3_and_16_9_inside_1080p_and_4k_monitors() {
        let mon_1080 = ScreenRect::from_size(0, 0, 1920, 1080);
        // VN 4:3 (800x600) en 1920x1080 -> 1440x1080 centrado (barras laterales de 240 px).
        let fitted_43 = fit_aspect_rect(mon_1080, (800, 600));
        assert_eq!(fitted_43, ScreenRect::new(240, 0, 1680, 1080));

        // VN 16:9 (1280x720) en 3840x2160 (4K) con desplazamiento de monitor secundario.
        let mon_4k_right = ScreenRect::from_size(1920, 0, 3840, 2160);
        let fitted_169 = fit_aspect_rect(mon_4k_right, (1280, 720));
        assert_eq!(fitted_169, ScreenRect::new(1920, 0, 5760, 2160));
    }

    #[test]
    fn percentage_geometry_survives_4_3_scaling_and_dpi() {
        let mon_4k = ScreenRect::from_size(0, 0, 3840, 2160);
        // VN 4:3 escalada en tele 4K -> 2880x2160 con pilares de 480 px a cada lado.
        let game_43 = fit_aspect_rect(mon_4k, (1024, 768));
        assert_eq!(game_43, ScreenRect::new(480, 0, 3360, 2160));

        let ov = OverlayRect {
            x: 10.0,
            y: 75.0,
            w: 80.0,
            h: 20.0,
            opacity: 0.82,
            font_size: 32,
            locked: true,
            hover_mode: "shift".into(),
        };

        // En pixeles fisicos: left = 480 + 288 = 768, top = 1620, width = 2304, height = 432.
        let phys = overlay_to_physical(game_43, &ov);
        assert_eq!(phys, ScreenRect::from_size(768, 1620, 2304, 432));

        // En tele 4K al 200% DPI (scale = 2.0): las coordenadas logicas CSS se dividen por 2.
        let css = overlay_box_in_monitor_logical(mon_4k, game_43, &ov, 2.0);
        assert_eq!(css, LogicalRect { x: 384.0, y: 810.0, w: 1152.0, h: 216.0 });

        // Roundtrip fisico -> porcentaje conserva posicion y metadatos.
        let back = physical_to_overlay(game_43, phys, &ov);
        assert_eq!(back, ov);
    }

    #[test]
    fn normalizes_out_of_bounds_overlay_rect() {
        let bad = OverlayRect {
            x: 92.0,
            y: -10.0,
            w: 30.0,
            h: 2.0,
            opacity: 5.0,
            font_size: 4,
            locked: false,
            hover_mode: "invalid".into(),
        };
        let norm = bad.normalized();
        assert_eq!(norm.w, 30.0);
        assert_eq!(norm.x, 70.0); // clamped a 100 - w
        assert_eq!(norm.y, 0.0);
        assert_eq!(norm.h, 8.0);
        assert_eq!(norm.opacity, 1.0);
        assert_eq!(norm.font_size, 18);
        assert_eq!(norm.hover_mode, HOVER_DIRECT);
    }

    #[test]
    fn maps_magpie_source_cursor_to_scaled_screen_coords() {
        // Caso real en tele 4K: ventana fuente 1274x717 en (659, 446) escalada a 3840x2160.
        let src = ScreenRect::new(659, 446, 1933, 1163);
        let dest = ScreenRect::new(0, 0, 3840, 2160);
        let mon = dest;
        // Esquina superior izquierda y esquina inferior derecha del area fuente
        assert_eq!(map_magpie_cursor((659, 446), src, dest, mon, true), (0, 0));
        assert_eq!(map_magpie_cursor((1932, 1162), src, dest, mon, true), (3839, 2159));
        // Punto al 80% vertical (sobre la caja de dialogo) -> ~1728 px en 4K
        let y_src = 446 + ((716.0_f64 * 0.80).round() as i32);
        let (_, y_vis) = map_magpie_cursor((1296, y_src), src, dest, mon, true);
        assert!((y_vis - 1728).abs() <= 4, "y_vis={y_vis}");

        // Caso 4:3 (1024x768) escalado con pilares laterales en 4K (480..3360)
        let src43 = ScreenRect::from_size(100, 100, 1024, 768);
        let dest43 = ScreenRect::new(480, 0, 3360, 2160);
        assert_eq!(map_magpie_cursor((100, 100), src43, dest43, mon, true), (480, 0));
        assert_eq!(map_magpie_cursor((1123, 867), src43, dest43, mon, true), (3359, 2159));
    }

    #[test]
    fn novel_prefs_deserialization_is_backwards_compatible() {
        // JSON antiguo sin campo `overlay` debe cargar los defaults limpios.
        let legacy = r#"{"hookCodes":[],"characters":[],"reader":{"furigana":"all","posColors":true,"fontSize":30}}"#;
        let prefs: NovelPrefs = serde_json::from_str(legacy).expect("parse legacy NovelPrefs");
        assert_eq!(prefs.overlay, OverlayRect::default());
        assert_eq!(prefs.overlay.hover_mode, HOVER_DIRECT);
        assert!(!prefs.overlay.locked);
    }

    #[test]
    fn maps_overlay_pad_actions_in_rest_and_panel_modes() {
        use crate::capture::{XI_A, XI_B, XI_DOWN, XI_L3, XI_LB, XI_LEFT, XI_LT, XI_R3, XI_RB, XI_RIGHT, XI_UP, XI_X, XI_Y};
        // En reposo: RB, cruceta, L3 y R3 responden; X/Y/B/A/LB/LT quedan libres para el juego.
        assert_eq!(map_overlay_pad_action(XI_RB, false), Some("hoverToggle"));
        assert_eq!(map_overlay_pad_action(XI_LEFT, false), Some("wordPrev"));
        assert_eq!(map_overlay_pad_action(XI_RIGHT, false), Some("wordNext"));
        assert_eq!(map_overlay_pad_action(XI_UP, false), Some("translate"));
        assert_eq!(map_overlay_pad_action(XI_DOWN, false), Some("explain"));
        assert_eq!(map_overlay_pad_action(XI_R3, false), Some("drawerToggle"));
        assert_eq!(map_overlay_pad_action(XI_L3, false), Some("boxToggle"));
        assert_eq!(map_overlay_pad_action(XI_X, false), None);
        assert_eq!(map_overlay_pad_action(XI_Y, false), None);
        assert_eq!(map_overlay_pad_action(XI_B, false), None);
        assert_eq!(map_overlay_pad_action(XI_A, false), None);

        // Con popover/cajon abierto: X=Anki, Y=Ya la se, B=Cerrar, A=Avanzar y cerrar, LB/LT=Scroll.
        assert_eq!(map_overlay_pad_action(XI_X, true), Some("anki"));
        assert_eq!(map_overlay_pad_action(XI_Y, true), Some("known"));
        assert_eq!(map_overlay_pad_action(XI_B, true), Some("close"));
        assert_eq!(map_overlay_pad_action(XI_A, true), Some("advanceClose"));
        assert_eq!(map_overlay_pad_action(XI_LB, true), Some("scrollUp"));
        assert_eq!(map_overlay_pad_action(XI_LT, true), Some("scrollDown"));
    }

    #[test]
    fn picks_first_new_word_tok_with_fallback() {
        use crate::jp::{Sense, WordDef, WordInfo};
        let mk = |tok: u32, base: &str, has_def: bool| WordInfo {
            tok,
            surface: base.into(),
            base: base.into(),
            pos: "n".into(),
            defs: if has_def {
                vec![WordDef {
                    term: base.into(),
                    reading: base.into(),
                    dict: "JMdict".into(),
                    senses: vec![Sense { tags: vec![], glosses: vec!["ok".into()] }],
                }]
            } else {
                vec![]
            },
            freq: None,
            kanji: vec![],
        };
        let words = vec![mk(0, "既知", true), mk(2, "未登録", false), mk(4, "不思議", true)];
        assert_eq!(pick_first_new_word_tok(&words, |b| b == "既知"), Some(4));
        assert_eq!(pick_first_new_word_tok(&words, |_| true), Some(0));
        assert_eq!(pick_first_new_word_tok(&[], |_| false), None);
    }

    #[test]
    fn schmitt_hysteresis_enters_immediately_and_holds_on_exit() {
        let rect = ScreenRect::from_size(1000, 100, 300, 600);
        let rects = [rect];
        let mut h = HitHysteresis::new();

        // Fuera inicialmente -> inactivo
        assert!(!h.update((500, 200), &rects, 22, 0, 180));
        // Entrada en el rect -> activo al instante
        assert!(h.update((1010, 200), &rects, 22, 10, 180));
        // En la banda de salida (+22 px a la izquierda: x=985) -> sigue activo sin iniciar cuenta atras
        assert!(h.update((985, 200), &rects, 22, 20, 180));
        assert!(h.update((985, 200), &rects, 22, 500, 180));
        // Sale del margen de salida (x=950) -> aguanta durante 180 ms
        assert!(h.update((950, 200), &rects, 22, 600, 180));
        assert!(h.update((950, 200), &rects, 22, 750, 180));
        // Vuelve a la banda antes de cumplir 180 ms -> reinicia la cuenta
        assert!(h.update((990, 200), &rects, 22, 760, 180));
        assert!(h.update((950, 200), &rects, 22, 800, 180));
        assert!(h.update((950, 200), &rects, 22, 970, 180));
        // A los >=180 ms fuera -> suelta
        assert!(!h.update((950, 200), &rects, 22, 980, 180));
    }

    #[test]
    fn thread_key_compatibility_handles_exact_and_shifted_ctx2() {
        assert!(thread_key_compatible("BGI|ABCD|0002", "BGI|ABCD|0002"));
        assert!(thread_key_compatible("BGI|ABCD|0002", "BGI|ABCD|9F10"));
        assert!(!thread_key_compatible("BGI|ABCD|0002", "BGI|ABCE|0002"));
        assert!(!thread_key_compatible("BGI|ABCD|0002", "Siglus|ABCD|0002"));
        assert!(!thread_key_compatible("", "BGI|ABCD|0002"));

        assert!(thread_key_same_code("EXHWX0@263009:SiglusEngine.exe|626F|0000", "EXHWX0@263009:SiglusEngine.exe|434C|0000"));
        assert!(thread_key_same_code("EXHWX0@263009:SiglusEngine.exe|434C|0000", "EXHWX0@263009:SiglusEngine.exe|2017|0000"));
        assert!(!thread_key_same_code("EXHWX0@263009:SiglusEngine.exe|2017|0000", "EXHWX0@265220:SiglusEngine.exe|33C0|0000"));
        assert!(!thread_key_same_code("UserHook|1111|0000", "UserHook|2222|0000"));
        assert!(thread_key_same_code("UserHook|1111|0000", "UserHook|1111|0000"));
        assert!(!thread_key_same_code("", "BGI|ABCD|0002"));
    }
}
