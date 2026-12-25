//! Perfiles de Magpie (v0.12) para escalar solos los juegos lanzados desde el visor. Todo es puro:
//! se lee y se escribe su `config.json` como JSON generico para no perder ningun campo que no conozcamos.
//! Magpie solo lee el archivo al arrancar, asi que quien llame tiene que reiniciarlo despues de guardar.
use crate::config::write_atomic;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Motor de escalado de Magpie: integrado (`sidecar`) o externo de respaldo (`external`).
pub const BACKEND_SIDECAR: &str = "sidecar";
pub const BACKEND_EXTERNAL: &str = "external";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SidecarScale {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SidecarEffect {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scaling_type: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<SidecarScale>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<BTreeMap<String, f32>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SidecarStartOptions {
    pub effects: Vec<SidecarEffect>,
    pub capture_method: String,
    pub windowed_mode: bool,
    pub adjust_cursor_speed: bool,
    pub disable_direct_flip: bool,
    /// Interpolacion del cursor escalado (`"bilinear"` para evitar cursor serrado).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_interpolation_mode: Option<String>,
    /// Deteccion de fotogramas duplicados: `"always"` (ahorra GPU en VNs/imagenes estaticas sin bajar calidad),
    /// `"dynamic"` o `"never"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duplicate_frame_detection_mode: Option<String>,
    /// Limite de FPS de salida de Magpie (acotado al refresco real del monitor).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_frame_rate: Option<f32>,
    /// HWND de ventana overlay exenta de cortar el escalado al recibir foco (p. ej. overlay de lectura JP).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exempt_hwnd: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum SidecarCommand {
    Start {
        gen: u64,
        hwnd: u64,
        force: bool,
        options: SidecarStartOptions,
    },
    Stop {
        gen: u64,
    },
    Toggle {
        windowed: bool,
    },
    /// Actualiza en vivo el HWND de overlay exento (0 = ninguno).
    SetExemptHwnd {
        hwnd: u64,
    },
    Shutdown,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SidecarRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl SidecarRect {
    pub const fn to_screen_rect(&self) -> crate::jp::ScreenRect {
        crate::jp::ScreenRect::new(self.left, self.top, self.right, self.bottom)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum SidecarEvent {
    #[serde(rename_all = "camelCase")]
    Ready {
        version: String,
        effects_dir: String,
        has_cunny: bool,
        /// `Some(false)` si fallo la junction NTFS y `Magpie.Core` desactivo la cache de shaders.
        #[serde(default)]
        cache_enabled: Option<bool>,
    },
    State {
        gen: u64,
        state: String,
    },
    /// Rectangulo fisico efectivo del area escalada (`dest`, sin barras negras en 4:3) y del monitor/renderer.
    Rect {
        gen: u64,
        dest: SidecarRect,
        monitor: SidecarRect,
    },
    Error {
        gen: u64,
        code: String,
        message: String,
    },
}

/// Prefijo de los modos de escalado que crea el visor (los demas son del usuario y no se tocan).
pub const MODE_PREFIX: &str = "Visor · ";

/// Valores de `autoScale` en Magpie.
pub const AUTO_OFF: i64 = 0;
pub const AUTO_FULLSCREEN: i64 = 1;
pub const AUTO_WINDOWED: i64 = 2;

/// Modos que elige el usuario por juego.
pub const MODES: &[&str] = &["off", "auto", "2x", "4x"];

/// Escalado elegido para un juego.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// Cuanto hay que ampliar la ventana para llenar el monitor (manteniendo la proporcion).
    pub factor: f64,
    /// 0 = no hace falta escalar (ya es nativa), 2 o 4 = pasos de ampliacion internos.
    pub scale: u8,
    /// Modelo principal (nombre corto, p. ej. "8x32").
    pub model: String,
    /// Nombre del modo de escalado en Magpie.
    pub mode_name: String,
    /// Cadena de efectos del modo (formato de `scalingModes[].effects`).
    pub effects: Value,
}

impl Plan {
    /// Resumen para la interfaz: «1280×720 → 2x · CuNNy 8x32».
    pub fn summary(&self, native: (u32, u32)) -> String {
        if self.scale == 0 {
            return format!("{}×{} · ya es nativa", native.0, native.1);
        }
        format!("{}×{} → {}x · {}", native.0, native.1, self.scale, self.model)
    }

    /// Convierte el plan a opciones listas para enviar por IPC al sidecar `VisorMagpie.exe`.
    /// Devuelve `None` si el juego ya corre a resolucion nativa (`scale == 0`).
    pub fn to_sidecar_options(&self) -> Option<SidecarStartOptions> {
        self.to_sidecar_options_with_overlay(false, None)
    }

    /// Variante que configura compatibilidad con overlay nativo (`disable_direct_flip: true` y HWND exento).
    pub fn to_sidecar_options_with_overlay(
        &self,
        reader_overlay: bool,
        exempt_hwnd: Option<u64>,
    ) -> Option<SidecarStartOptions> {
        self.to_sidecar_options_tuned(reader_overlay, exempt_hwnd, false, None)
    }

    /// Variante completa para el sidecar:
    /// - `reader_overlay`: desactiva DirectFlip para que el overlay nativo JP no quede tapado.
    /// - `exempt_hwnd`: HWND del overlay exento de cortar el escalado al tomar foco.
    /// - `is_novel`: usa `duplicateFrameDetectionMode: "always"` (misma calidad bit a bit, cero re-escalado en frames quietos).
    /// - `max_frame_rate`: opcional, acota el escalado al refresco real del monitor.
    pub fn to_sidecar_options_tuned(
        &self,
        reader_overlay: bool,
        exempt_hwnd: Option<u64>,
        is_novel: bool,
        max_frame_rate: Option<f32>,
    ) -> Option<SidecarStartOptions> {
        if self.scale == 0 {
            return None;
        }
        let effects: Vec<SidecarEffect> = serde_json::from_value(self.effects.clone()).ok()?;
        if effects.is_empty() {
            return None;
        }
        Some(SidecarStartOptions {
            effects,
            capture_method: "graphicsCapture".into(),
            windowed_mode: false,
            adjust_cursor_speed: true,
            disable_direct_flip: reader_overlay,
            cursor_interpolation_mode: Some("bilinear".into()),
            duplicate_frame_detection_mode: is_novel.then(|| "always".into()),
            max_frame_rate: max_frame_rate.filter(|&hz| hz.is_finite() && hz >= 30.0),
            exempt_hwnd: exempt_hwnd.filter(|&h| h != 0),
        })
    }
}

/// Donde se ve el juego: en el monitor del PC o en la tablet por streaming.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Pc,
    Tablet,
}

/// Modelo CuNNy (entrenado para novelas visuales) segun la altura nativa, para que vaya fluido. En la tablet
/// la GPU del PC va sobrada (solo codifica el vídeo), asi que 1080p tambien usa 8x32.
fn cunny_for(height: u32, target: Target) -> &'static str {
    if height <= 800 || (target == Target::Tablet && height <= 1100) {
        "8x32"
    } else if height <= 1100 {
        "4x16"
    } else {
        "fast"
    }
}

/// Archivos de efecto que necesita la seleccion automatica con CuNNy.
pub const CUNNY_FILES: &[&str] = &["CuNNy-8x32-NVL", "CuNNy-4x16-NVL", "CuNNy-fast-NVL", "CuNNy-3x12-NVL"];

fn lanczos_fit() -> Value {
    json!({
        "name": "Lanczos",
        "scalingType": 1,
        "scale": { "x": 1.0, "y": 1.0 },
        "parameters": { "ARStrength": 0.75 }
    })
}

fn ssim_downscale_fit() -> Value {
    json!({
        "name": "SSimDownscaler",
        "scalingType": 1,
        "scale": { "x": 1.0, "y": 1.0 },
        "parameters": { "oversharp": 1.0 }
    })
}

fn bicubic_half() -> Value {
    json!({
        "name": "Bicubic",
        "scalingType": 0,
        "scale": { "x": 0.5, "y": 0.5 },
        "parameters": { "paramB": 0.33, "paramC": 0.33 }
    })
}

/// Decide el escalado. `forced`: `Some(2|4)` para imponerlo; `None` = automatico segun el factor.
/// `has_cunny`: estan los efectos CuNNy2 (si no, se usa Anime4K).
pub fn choose(native: (u32, u32), monitor: (u32, u32), forced: Option<u8>, has_cunny: bool, target: Target) -> Plan {
    let (w, h) = (native.0.max(1) as f64, native.1.max(1) as f64);
    let factor = (monitor.0 as f64 / w).min(monitor.1 as f64 / h);
    let scale = match forced {
        Some(s @ (2 | 4)) => s,
        _ if factor <= 1.05 => 0,
        _ if factor <= 2.2 => 2,
        _ => 4,
    };
    let (model, first, second) = if has_cunny {
        let m = cunny_for(native.1, target);
        (format!("CuNNy {m}"), format!("CuNNy2\\CuNNy-{m}-NVL"), "CuNNy2\\CuNNy-3x12-NVL".to_string())
    } else {
        ("Anime4K".to_string(), "Anime4K\\Anime4K_Upscale_Denoise_L".to_string(), "Anime4K\\Anime4K_Upscale_S".to_string())
    };
    let mut effects = vec![json!({ "name": first })];
    if scale == 4 {
        effects.push(json!({ "name": second }));
    }
    // Ajuste final hasta el monitor sin dientes de sierra ni sobreenfoque:
    // - 1:1 exacto tras CuNNy/Anime4K -> sin paso extra.
    // - Reduccion > 2x (p. ej. 1080p forzado a 4x en 1440p) -> Bicubic Mitchell 0.5x + SSimDownscaler.
    // - Reduccion <= 2x -> SSimDownscaler (nitido y sin aliasing, al contrario que Lanczos al reducir).
    // - Ampliacion -> Lanczos con anti-ringing alto para lineas de novela visual.
    let fit_suffix = if scale == 0 {
        ""
    } else {
        let fit = factor / scale as f64;
        if fit < 0.48 {
            effects.push(bicubic_half());
            effects.push(ssim_downscale_fit());
            " · SSim2"
        } else if fit < 0.998 {
            effects.push(ssim_downscale_fit());
            " · SSim"
        } else if fit > 1.002 {
            effects.push(lanczos_fit());
            " · Lanczos"
        } else {
            ""
        }
    };
    let mode_name = match (scale, target) {
        (0, _) => String::new(),
        (_, Target::Pc) => format!("{MODE_PREFIX}{scale}x · {model}{fit_suffix}"),
        (_, Target::Tablet) => format!("{MODE_PREFIX}Tablet · {scale}x · {model}{fit_suffix}"),
    };
    Plan { factor, scale, model, mode_name, effects: Value::Array(effects) }
}

/* ------------------------------------------------------------------ */
/* Archivo de configuracion                                             */
/* ------------------------------------------------------------------ */

/// `config.json` que usa una instalacion de Magpie: el portable (`<carpeta>\config\config.json`) si existe;
/// si no, el de `%LOCALAPPDATA%\Magpie\config\vN\` con la version mas alta.
pub fn config_path(magpie_exe: &Path, local_appdata: &Path) -> Option<PathBuf> {
    let portable = magpie_exe.parent()?.join("config").join("config.json");
    if portable.is_file() {
        return Some(portable);
    }
    let base = local_appdata.join("Magpie").join("config");
    let best = fs::read_dir(&base)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let v: u32 = n.strip_prefix('v')?.parse().ok()?;
            e.path().join("config.json").is_file().then_some((v, e.path().join("config.json")))
        })
        .max_by_key(|(v, _)| *v)
        .map(|(_, p)| p);
    best.or_else(|| Some(base.join("config.json")).filter(|p| p.is_file()))
}

/// Una instalacion encontrada: version del ejecutable (si se pudo leer), ultimo uso segun sus registros y ruta.
pub type Install = (Option<[u16; 4]>, std::time::SystemTime, PathBuf);

/// La instalacion a usar: la de version mas alta y, a igual version, la usada mas recientemente. Una copia cuya
/// version no se pudo leer solo gana si no hay ninguna con version conocida.
pub fn newest_install(list: Vec<Install>) -> Option<PathBuf> {
    list.into_iter().max_by_key(|(version, used, _)| (*version, *used)).map(|(_, _, path)| path)
}

/// Estan los modelos CuNNy2 en la carpeta `effects` de Magpie.
pub fn has_cunny(magpie_exe: &Path) -> bool {
    let Some(dir) = magpie_exe.parent().map(|d| d.join("effects").join("CuNNy2")) else { return false };
    CUNNY_FILES.iter().all(|f| dir.join(format!("{f}.hlsl")).is_file())
}

pub fn load(path: &Path) -> Result<Value> {
    let s = fs::read_to_string(path).with_context(|| format!("leyendo {}", path.display()))?;
    let v: Value = serde_json::from_str(s.trim_start_matches('\u{feff}')).with_context(|| format!("{} no es JSON valido", path.display()))?;
    if !v.get("profiles").map(Value::is_array).unwrap_or(false) {
        anyhow::bail!("{} no parece una configuracion de Magpie", path.display());
    }
    Ok(v)
}

/// Guarda la configuracion. La primera vez deja una copia `config.json.bak-visor` del original.
pub fn save(path: &Path, cfg: &Value) -> Result<()> {
    let bak = path.with_file_name("config.json.bak-visor");
    if path.is_file() && !bak.exists() {
        fs::copy(path, &bak).with_context(|| format!("copiando {}", bak.display()))?;
    }
    write_atomic(path, serde_json::to_string_pretty(cfg)?.as_bytes())
}

/* ------------------------------------------------------------------ */
/* Modos y perfiles                                                     */
/* ------------------------------------------------------------------ */

fn arr_mut<'a>(cfg: &'a mut Value, key: &str) -> &'a mut Vec<Value> {
    if !cfg.get(key).map(Value::is_array).unwrap_or(false) {
        cfg[key] = Value::Array(Vec::new());
    }
    cfg[key].as_array_mut().unwrap()
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Indice del modo de escalado con ese nombre; lo crea (o corrige sus efectos) si hace falta.
pub fn ensure_mode(cfg: &mut Value, name: &str, effects: &Value) -> usize {
    let modes = arr_mut(cfg, "scalingModes");
    if let Some(i) = modes.iter().position(|m| str_of(m, "name") == name) {
        if modes[i].get("effects") != Some(effects) {
            modes[i]["effects"] = effects.clone();
        }
        return i;
    }
    modes.push(json!({ "name": name, "effects": effects }));
    modes.len() - 1
}

/// Perfil de Magpie para ese ejecutable (sin distinguir mayusculas). Prefiere el que tenga la misma clase de
/// ventana si hay varios. El perfil 0 son los valores por defecto y nunca cuenta.
pub fn find_profile(cfg: &Value, exe: &str, class: &str) -> Option<usize> {
    let profiles = cfg.get("profiles")?.as_array()?;
    let same_exe = |p: &Value| str_of(p, "pathRule").eq_ignore_ascii_case(exe) && !p.get("packaged").and_then(Value::as_bool).unwrap_or(false);
    let found = profiles.iter().enumerate().skip(1).filter(|(_, p)| same_exe(p));
    let all: Vec<usize> = found.map(|(i, _)| i).collect();
    all.iter().copied().find(|&i| str_of(&profiles[i], "classNameRule") == class).or_else(|| all.first().copied())
}

/// Ajusta (o crea) el perfil del juego para que Magpie lo escale solo con el plan dado. Si el usuario ya tenia
/// un perfil, solo se cambian la clase de ventana, `autoScale` y `scalingMode`; el resto (cursor, recorte...) se
/// respeta. Si el plan dice que no hace falta escalar, se desactiva el escalado automatico. Devuelve si cambio algo.
pub fn apply(cfg: &mut Value, exe: &str, class: &str, name: &str, plan: &Plan) -> bool {
    let before = cfg.clone();
    let mode = (plan.scale != 0).then(|| ensure_mode(cfg, &plan.mode_name, &plan.effects));
    let idx = match find_profile(cfg, exe, class) {
        Some(i) => i,
        None if mode.is_none() => return *cfg != before, // nada que escalar ni perfil que desactivar
        None => {
            let profiles = arr_mut(cfg, "profiles");
            let mut p = profiles.first().cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
            let obj = p.as_object_mut().unwrap();
            obj.insert("name".into(), json!(name));
            obj.insert("packaged".into(), json!(false));
            obj.insert("pathRule".into(), json!(exe));
            obj.insert("classNameRule".into(), json!(class));
            obj.insert("launcherPath".into(), json!(""));
            obj.insert("launchParameters".into(), json!(""));
            profiles.push(p);
            profiles.len() - 1
        }
    };
    let p = &mut cfg["profiles"][idx];
    p["classNameRule"] = json!(class);
    match mode {
        Some(m) => {
            // Si el usuario lo tenia en modo ventana, se respeta; si no, pantalla completa.
            let auto = if p.get("autoScale").and_then(Value::as_i64) == Some(AUTO_WINDOWED) { AUTO_WINDOWED } else { AUTO_FULLSCREEN };
            p["autoScale"] = json!(auto);
            p["scalingMode"] = json!(m);
        }
        None => p["autoScale"] = json!(AUTO_OFF),
    }
    *cfg != before
}

/// Quita el escalado automatico del perfil de ese ejecutable (el perfil se conserva). Devuelve si cambio algo.
pub fn disable(cfg: &mut Value, exe: &str) -> bool {
    let Some(profiles) = cfg.get_mut("profiles").and_then(Value::as_array_mut) else { return false };
    let mut changed = false;
    for p in profiles.iter_mut().skip(1) {
        if str_of(p, "pathRule").eq_ignore_ascii_case(exe) && p.get("autoScale").and_then(Value::as_i64).unwrap_or(0) != AUTO_OFF {
            p["autoScale"] = json!(AUTO_OFF);
            changed = true;
        }
    }
    changed
}

/// Modo forzado a partir del que elige el usuario ("2x", "4x"; el resto es automatico).
pub fn forced_scale(mode: &str) -> Option<u8> {
    match mode {
        "2x" => Some(2),
        "4x" => Some(4),
        _ => None,
    }
}

/// Resoluciones estandar de PC / novelas visuales que un usuario puede elegir a proposito en los ajustes del juego.
const STANDARD_RESOLUTIONS: &[(u32, u32)] = &[
    (640, 480),
    (800, 600),
    (960, 540),
    (1024, 576),
    (1024, 768),
    (1152, 648),
    (1280, 720),
    (1280, 800),
    (1280, 960),
    (1280, 1024),
    (1366, 768),
    (1440, 900),
    (1440, 1080),
    (1600, 900),
    (1600, 1200),
    (1680, 1050),
    (1920, 1080),
    (1920, 1200),
    (2560, 1440),
    (2560, 1600),
    (3840, 2160),
];

/// Decide si la resolucion recien medida `measured` debe sustituir a la ya conocida `prev`.
/// Evita que una ventana encogida por error (p. ej. al cruzar monitores con distinto PPP en juegos
/// Kirikiri/PerMonitorV2) sobrescriba la resolucion nativa real y cambie el perfil de Magpie a 4x.
pub fn should_accept_native(prev: Option<(u32, u32)>, measured: (u32, u32)) -> bool {
    let Some(p) = prev else { return true };
    if measured == p || measured.0 >= p.0 || measured.1 >= p.1 {
        return true;
    }
    if STANDARD_RESOLUTIONS.contains(&measured) {
        return true;
    }
    // Si se encogio mas de un 15% en ambos ejes a un tamano no estandar, casi seguro es un encogimiento
    // accidental por cambio de PPP o redimensionado de ventana.
    let w_ratio = measured.0 as f64 / p.0.max(1) as f64;
    let h_ratio = measured.1 as f64 / p.1.max(1) as f64;
    !(w_ratio < 0.85 && h_ratio < 0.85)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fragmento de una configuracion real de Magpie v0.12.1.
    fn sample() -> Value {
        serde_json::from_str(
            r#"{
            "language": "", "theme": 2, "overlay": { "x": 1 },
            "scalingModes": [
                { "name": "ACNet", "effects": [ { "name": "ACNet" } ] },
                { "name": "VN", "effects": [ { "name": "CuNNy2\\CuNNy-8x32-NVL" } ] }
            ],
            "profiles": [
                { "scalingMode": 1, "captureMethod": 0, "cursorScaling": 2, "croppingEnabled": true },
                { "name": "GINKA", "packaged": false, "pathRule": "P:\\Visual Novels\\Ginka\\GINKA.exe",
                  "classNameRule": "TVPMainWindow", "autoScale": 1, "scalingMode": 0, "cursorScaling": 5, "3DGameMode": false },
                { "name": "Gore", "pathRule": "P:\\VN\\gss.exe", "classNameRule": "bcyc", "autoScale": 2, "scalingMode": 0 }
            ]
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn newest_install_prefers_version_over_recent_use() {
        use std::time::{Duration, UNIX_EPOCH};
        let (old, new) = (UNIX_EPOCH + Duration::from_secs(100), UNIX_EPOCH + Duration::from_secs(200));
        let path = |s: &str| PathBuf::from(s);
        // El caso real: la 0.10.3 se abrio despues que la 0.12.1, pero sigue ganando la nueva.
        let list = vec![(Some([0, 10, 3, 0]), new, path("vieja")), (Some([0, 12, 1, 0]), old, path("nueva"))];
        assert_eq!(newest_install(list), Some(path("nueva")));
        // A igual version, la usada por ultima vez.
        let list = vec![(Some([0, 12, 1, 0]), old, path("a")), (Some([0, 12, 1, 0]), new, path("b"))];
        assert_eq!(newest_install(list), Some(path("b")));
        // Sin version conocida no gana a una con version.
        let list = vec![(None, new, path("sin")), (Some([0, 9, 1, 0]), old, path("con"))];
        assert_eq!(newest_install(list), Some(path("con")));
        assert_eq!(newest_install(vec![]), None);
    }

    #[test]
    fn tablet_usa_8x32_en_1080p_y_otro_nombre() {
        let mon = (2560, 1440);
        let pc = choose((1920, 1080), mon, None, true, Target::Pc);
        let tab = choose((1920, 1080), mon, None, true, Target::Tablet);
        assert_eq!(pc.model, "CuNNy 4x16");
        assert_eq!(tab.model, "CuNNy 8x32");
        assert_eq!(tab.mode_name, "Visor · Tablet · 2x · CuNNy 8x32 · SSim");
        assert_ne!(pc.mode_name, tab.mode_name);
        assert_eq!(choose((1280, 720), mon, None, true, Target::Tablet).model, "CuNNy 8x32");
    }

    #[test]
    fn decision_table_follows_native_resolution() {
        let mon = (2560, 1440);
        // 720p -> 1440p: 2x exacto 1:1, solo CuNNy sin pasos extra ni RCAS.
        let p = choose((1280, 720), mon, None, true, Target::Pc);
        assert_eq!((p.scale, p.model.as_str()), (2, "CuNNy 8x32"));
        assert!((p.factor - 2.0).abs() < 1e-9);
        assert_eq!(p.mode_name, "Visor · 2x · CuNNy 8x32");
        let names: Vec<&str> = p.effects.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["CuNNy2\\CuNNy-8x32-NVL"]);
        // 1274x717 -> 1440p: 2x queda ligeramente por debajo -> Lanczos Fit con anti-ringing.
        let p = choose((1274, 717), mon, None, true, Target::Pc);
        let names: Vec<&str> = p.effects.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["CuNNy2\\CuNNy-8x32-NVL", "Lanczos"]);
        assert_eq!(p.effects[1]["parameters"]["ARStrength"], 0.75);
        // 800x600 en 1440p = 2,4: sobremuestreo 4x (3200x2400 -> 1440p) baja con SSimDownscaler.
        let p = choose((800, 600), mon, None, true, Target::Pc);
        assert_eq!(p.scale, 4);
        let names: Vec<&str> = p.effects.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["CuNNy2\\CuNNy-8x32-NVL", "CuNNy2\\CuNNy-3x12-NVL", "SSimDownscaler"]);
        // 1080p -> 1440p en 2x (3840x2160 -> 2560x1440, reduccion 1.5x): SSimDownscaler.
        let p = choose((1920, 1080), mon, None, true, Target::Pc);
        assert_eq!(p.model, "CuNNy 4x16");
        let names: Vec<&str> = p.effects.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["CuNNy2\\CuNNy-4x16-NVL", "SSimDownscaler"]);
        // 1080p forzado a 4x en 1440p (7680x4320 -> 2560x1440, reduccion 3x): Bicubic 0.5x + SSimDownscaler.
        let p = choose((1920, 1080), mon, Some(4), true, Target::Pc);
        assert_eq!(p.scale, 4);
        let names: Vec<&str> = p.effects.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["CuNNy2\\CuNNy-4x16-NVL", "CuNNy2\\CuNNy-3x12-NVL", "Bicubic", "SSimDownscaler"]);
        assert_eq!(p.mode_name, "Visor · 4x · CuNNy 4x16 · SSim2");
        // 1440p en 1440p: ya es nativa.
        assert_eq!(choose((2560, 1440), mon, None, true, Target::Pc).scale, 0);
        // En un monitor 4K una 720p pasa a 4x (5120x2880 -> 3840x2160 con SSim); forzar manda sobre la tabla.
        let p4k = choose((1280, 720), (3840, 2160), None, true, Target::Pc);
        assert_eq!(p4k.scale, 4);
        assert_eq!(p4k.effects.as_array().unwrap().last().unwrap()["name"], "SSimDownscaler");
        assert_eq!(choose((1280, 720), mon, Some(4), true, Target::Pc).scale, 4);
        assert_eq!(choose((2560, 1440), mon, Some(2), true, Target::Pc).scale, 2);
        // Sin CuNNy2, Anime4K.
        assert_eq!(choose((1280, 720), mon, None, false, Target::Pc).model, "Anime4K");
        assert_eq!(choose((1280, 720), mon, None, true, Target::Pc).summary((1280, 720)), "1280×720 → 2x · CuNNy 8x32");
    }

    #[test]
    fn new_profile_copies_defaults_and_keeps_everything_else() {
        let mut c = sample();
        let plan = choose((1280, 720), (2560, 1440), None, true, Target::Pc);
        assert!(apply(&mut c, "P:\\VN\\Nueva\\nueva.exe", "TVPMainWindow", "Nueva", &plan));
        let modes = c["scalingModes"].as_array().unwrap();
        assert_eq!(modes.len(), 3, "se anade el modo del visor sin tocar los del usuario");
        assert_eq!(modes[0]["name"], "ACNet");
        let p = c["profiles"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(p["name"], "Nueva");
        assert_eq!(p["pathRule"], "P:\\VN\\Nueva\\nueva.exe");
        assert_eq!((p["autoScale"].as_i64(), p["scalingMode"].as_i64()), (Some(1), Some(2)));
        assert_eq!(p["cursorScaling"], 2, "copia los valores por defecto del perfil 0");
        assert_eq!(c["overlay"]["x"], 1, "campos desconocidos intactos");
        // Aplicar otra vez lo mismo no cambia nada (no hace falta reiniciar Magpie).
        assert!(!apply(&mut c, "p:\\vn\\nueva\\NUEVA.exe", "TVPMainWindow", "Nueva", &plan));
        assert_eq!(c["scalingModes"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn existing_profile_only_changes_scaling_fields() {
        let mut c = sample();
        let plan = choose((800, 600), (2560, 1440), None, true, Target::Pc);
        assert!(apply(&mut c, "p:\\visual novels\\ginka\\ginka.exe", "TVPMainWindow", "otro nombre", &plan));
        let p = &c["profiles"][1];
        assert_eq!(p["name"], "GINKA", "el nombre del usuario se respeta");
        assert_eq!(p["cursorScaling"], 5);
        assert_eq!(p["scalingMode"], 2);
        assert_eq!(c["profiles"].as_array().unwrap().len(), 3, "no se duplica el perfil");
        // Un perfil en modo ventana sigue en modo ventana.
        let plan2 = choose((1280, 720), (2560, 1440), None, true, Target::Pc);
        apply(&mut c, "P:\\VN\\gss.exe", "bcyc", "Gore", &plan2);
        assert_eq!((c["profiles"][2]["autoScale"].as_i64(), c["profiles"][2]["scalingMode"].as_i64()), (Some(2), Some(3)));
    }

    #[test]
    fn native_resolution_and_disable_turn_autoscale_off() {
        let mut c = sample();
        let native = choose((2560, 1440), (2560, 1440), None, true, Target::Pc);
        assert!(apply(&mut c, "P:\\Visual Novels\\Ginka\\GINKA.exe", "TVPMainWindow", "GINKA", &native));
        assert_eq!(c["profiles"][1]["autoScale"], 0);
        assert!(!apply(&mut c, "P:\\otra\\sin_perfil.exe", "X", "X", &native), "sin perfil y sin escalar: nada");
        let mut c = sample();
        assert!(disable(&mut c, "p:\\vn\\GSS.exe"));
        assert_eq!(c["profiles"][2]["autoScale"], 0);
        assert!(!disable(&mut c, "p:\\vn\\GSS.exe"));
    }

    #[test]
    fn config_file_roundtrip_with_backup_and_paths() {
        let d = tempfile::tempdir().unwrap();
        let la = d.path().join("la");
        for v in ["v3", "v4"] {
            fs::create_dir_all(la.join("Magpie/config").join(v)).unwrap();
            fs::write(la.join("Magpie/config").join(v).join("config.json"), "\u{feff}".to_string() + &sample().to_string()).unwrap();
        }
        let exe = d.path().join("Magpie v.2/Magpie.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        let p = config_path(&exe, &la).unwrap();
        assert!(p.ends_with("v4/config.json"), "la version mas alta: {}", p.display());
        let mut c = load(&p).unwrap();
        disable(&mut c, "P:\\VN\\gss.exe");
        save(&p, &c).unwrap();
        assert!(p.with_file_name("config.json.bak-visor").is_file());
        assert_eq!(load(&p).unwrap()["profiles"][2]["autoScale"], 0);
        // La copia es del original y no se pisa en guardados posteriores.
        save(&p, &sample()).unwrap();
        assert_eq!(load(&p.with_file_name("config.json.bak-visor")).unwrap()["profiles"][2]["autoScale"], 2);
        // Portable: config junto al exe.
        fs::create_dir_all(exe.parent().unwrap().join("config")).unwrap();
        fs::write(exe.parent().unwrap().join("config/config.json"), "{}").unwrap();
        assert!(config_path(&exe, &la).unwrap().starts_with(exe.parent().unwrap()));
        assert!(!has_cunny(&exe));
        fs::write(d.path().join("x.json"), "{\"a\":1}").unwrap();
        assert!(load(&d.path().join("x.json")).is_err(), "un JSON que no es de Magpie no se acepta");
    }

    #[test]
    fn should_accept_native_rejects_accidental_dpi_shrink() {
        // Primera medicion siempre se acepta.
        assert!(should_accept_native(None, (1920, 1080)));
        assert!(should_accept_native(None, (765, 430)));
        // Encogimiento accidental por cambio de PPP (1920x1080 -> 765x430 o 302x170): se rechaza.
        assert!(!should_accept_native(Some((1920, 1080)), (765, 430)));
        assert!(!should_accept_native(Some((1920, 1080)), (302, 170)));
        assert!(!should_accept_native(Some((1280, 720)), (512, 288)));
        // Cambio intencionado a una resolucion estandar: se acepta.
        assert!(should_accept_native(Some((1920, 1080)), (1280, 720)));
        assert!(should_accept_native(Some((1280, 720)), (800, 600)));
        // Crecimiento o recuperacion (p. ej. 765x430 -> 1920x1080): se acepta.
        assert!(should_accept_native(Some((765, 430)), (1920, 1080)));
        assert!(should_accept_native(Some((1920, 1080)), (1920, 1080)));
    }

    #[test]
    fn sidecar_ipc_roundtrip_and_options() {
        let native_plan = choose((2560, 1440), (2560, 1440), None, true, Target::Pc);
        assert!(native_plan.to_sidecar_options().is_none());

        let plan = choose((1920, 1080), (2560, 1440), None, true, Target::Pc);
        let opts = plan.to_sidecar_options().expect("plan 2x debe producir opciones");
        assert_eq!(opts.effects.len(), 2);
        assert_eq!(opts.effects[0].name, "CuNNy2\\CuNNy-4x16-NVL");
        assert_eq!(opts.effects[1].name, "SSimDownscaler");
        assert_eq!(opts.effects[1].scaling_type, Some(1));
        assert_eq!(opts.effects[1].parameters.as_ref().and_then(|m| m.get("oversharp")).copied(), Some(1.0));
        assert_eq!(opts.cursor_interpolation_mode.as_deref(), Some("bilinear"));

        let cmd = SidecarCommand::Start {
            gen: 7,
            hwnd: 0x1234,
            force: true,
            options: opts,
        };
        let raw = serde_json::to_string(&cmd).unwrap();
        assert!(raw.contains("\"cmd\":\"start\""));
        assert!(raw.contains("\"captureMethod\":\"graphicsCapture\""));
        assert!(raw.contains("\"cursorInterpolationMode\":\"bilinear\""));
        let decoded: SidecarCommand = serde_json::from_str(&raw).unwrap();
        assert_eq!(decoded, cmd);

        let ready: SidecarEvent = serde_json::from_str(r#"{"event":"ready","version":"0.13.0","effectsDir":"C:\\effects","hasCunny":true}"#).unwrap();
        assert_eq!(
            ready,
            SidecarEvent::Ready {
                version: "0.13.0".into(),
                effects_dir: "C:\\effects".into(),
                has_cunny: true,
                cache_enabled: None,
            }
        );
        let ready_nocache: SidecarEvent = serde_json::from_str(
            r#"{"event":"ready","version":"0.13.0","effectsDir":"C:\\effects","hasCunny":true,"cacheEnabled":false}"#,
        )
        .unwrap();
        assert_eq!(
            ready_nocache,
            SidecarEvent::Ready {
                version: "0.13.0".into(),
                effects_dir: "C:\\effects".into(),
                has_cunny: true,
                cache_enabled: Some(false),
            }
        );
        let tuned = plan
            .to_sidecar_options_tuned(false, None, true, Some(60.0))
            .expect("plantuned");
        assert_eq!(tuned.duplicate_frame_detection_mode.as_deref(), Some("always"));
        assert_eq!(tuned.max_frame_rate, Some(60.0));
        let tuned_raw = serde_json::to_string(&tuned).unwrap();
        assert!(tuned_raw.contains("\"duplicateFrameDetectionMode\":\"always\""));
        assert!(tuned_raw.contains("\"maxFrameRate\":60.0"));
        assert!(plan.to_sidecar_options_tuned(false, None, false, Some(10.0)).unwrap().max_frame_rate.is_none());
        let err: SidecarEvent = serde_json::from_str(r#"{"event":"error","gen":7,"code":"LowIntegrityLevel","message":"elevated"}"#).unwrap();
        assert_eq!(
            err,
            SidecarEvent::Error {
                gen: 7,
                code: "LowIntegrityLevel".into(),
                message: "elevated".into()
            }
        );

        let ov_opts = plan
            .to_sidecar_options_with_overlay(true, Some(0xABCD))
            .expect("plan con overlay");
        assert!(ov_opts.disable_direct_flip);
        assert_eq!(ov_opts.exempt_hwnd, Some(0xABCD));

        let ex_cmd = SidecarCommand::SetExemptHwnd { hwnd: 0xABCD };
        let ex_raw = serde_json::to_string(&ex_cmd).unwrap();
        assert!(ex_raw.contains("\"cmd\":\"setExemptHwnd\""));
        assert_eq!(serde_json::from_str::<SidecarCommand>(&ex_raw).unwrap(), ex_cmd);

        let rect_ev: SidecarEvent = serde_json::from_str(
            r#"{"event":"rect","gen":7,"dest":{"left":240,"top":0,"right":1680,"bottom":1080},"monitor":{"left":0,"top":0,"right":1920,"bottom":1080}}"#,
        )
        .unwrap();
        assert_eq!(
            rect_ev,
            SidecarEvent::Rect {
                gen: 7,
                dest: SidecarRect { left: 240, top: 0, right: 1680, bottom: 1080 },
                monitor: SidecarRect { left: 0, top: 0, right: 1920, bottom: 1080 },
            }
        );
    }
}
