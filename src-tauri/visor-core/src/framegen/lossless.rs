//! Localizador de Lossless Scaling (Steam AppID 993090 / ruta manual) y gestor transaccional de `Settings.xml`.
//!
//! Principios de seguridad:
//! - Parcheo quirurgico: modifica unicamente los nodos necesarios en `<Settings>` y en el primer `<Profile>` sin
//!   `<Path>` (perfil por defecto localizado, p. ej. `Por defecto` / `Default`), preservando intactos los nodos
//!   desconocidos, comentarios, atributos, finales de linea y demas perfiles del usuario.
//! - Transaccional con `dirty` flag: antes de escribir `Settings.xml` guarda respaldo persistente del original y
//!   marca `dirty = true` en `ls-settings-tx.json`. Si la app o el PC fallan a media partida, nunca sobreescribe el
//!   respaldo original con un XML ya parcheado y lo restaura automaticamente al arrancar.
//! - Escritura atomica (fichero temporal en la misma carpeta + renombrado) y vigilancia de
//!   `CorruptedSettingsBackup.xml`.

use super::router::{LosslessPlan, LsCaptureChoice, LsFgMode, LsScalingChoice};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const LOSSLESS_STEAM_APP_ID: &str = "993090";
pub const LOSSLESS_EXE_NAME: &str = "LosslessScaling.exe";
pub const SETTINGS_DIR_NAME: &str = "Lossless Scaling";
pub const SETTINGS_XML_NAME: &str = "Settings.xml";
pub const CORRUPTED_BACKUP_NAME: &str = "CorruptedSettingsBackup.xml";
pub const TX_STATE_FILE: &str = "ls-settings-tx.json";
pub const ACTIVE_BACKUP_FILE: &str = "Settings.xml.visor-orig";
pub const LAST_BACKUP_FILE: &str = "Settings.xml.visor-last-backup";

/* ------------------------------------------------------------------ */
/* Localizador de Lossless Scaling (Steam AppID 993090 / manual)       */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InstallSource {
    Manual,
    Steam,
    Fallback,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LosslessInstall {
    pub exe_path: PathBuf,
    pub source: InstallSource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_app_id: Option<String>,
}

/// Extrae todas las rutas `"path"` declaradas en `libraryfolders.vdf` de Steam.
pub fn parse_steam_library_paths(vdf: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in vdf.lines() {
        let Some((k, v)) = parse_vdf_kv(line) else { continue };
        if !k.eq_ignore_ascii_case("path") || v.trim().is_empty() {
            continue;
        }
        let unescaped = v.replace("\\\\", "\\");
        let norm = unescaped.to_lowercase();
        if seen.insert(norm) {
            out.push(PathBuf::from(unescaped));
        }
    }
    out
}

/// Extrae `"installdir"` de un fichero `appmanifest_<appid>.acf`.
pub fn parse_appmanifest_installdir(acf: &str) -> Option<String> {
    for line in acf.lines() {
        let Some((k, v)) = parse_vdf_kv(line) else { continue };
        if k.eq_ignore_ascii_case("installdir") && !v.trim().is_empty() {
            return Some(v.replace("\\\\", "\\"));
        }
    }
    None
}

/// Parsea una linea simple `"clave" "valor"` de VDF/ACF (soporta `\\` y `\"` escapados).
pub(crate) fn parse_vdf_kv(line: &str) -> Option<(String, String)> {
    let mut parts = Vec::with_capacity(2);
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut s = String::new();
            while let Some(ch) = chars.next() {
                if ch == '\\' {
                    if let Some(&next) = chars.peek() {
                        if next == '"' || next == '\\' {
                            s.push(ch);
                            s.push(chars.next().unwrap());
                            continue;
                        }
                    }
                }
                if ch == '"' {
                    break;
                }
                s.push(ch);
            }
            parts.push(s);
            if parts.len() == 2 {
                return Some((parts.remove(0), parts.remove(0)));
            }
        }
    }
    None
}

fn check_steam_library(lib_root: &Path) -> Option<PathBuf> {
    let steamapps = lib_root.join("steamapps");
    let manifest = steamapps.join(format!("appmanifest_{LOSSLESS_STEAM_APP_ID}.acf"));
    if let Ok(text) = fs::read_to_string(&manifest) {
        if let Some(dir) = parse_appmanifest_installdir(&text) {
            let exe = steamapps.join("common").join(dir).join(LOSSLESS_EXE_NAME);
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    let fallback = steamapps.join("common").join("Lossless Scaling").join(LOSSLESS_EXE_NAME);
    fallback.is_file().then_some(fallback)
}

/// Localiza `LosslessScaling.exe` por prioridad:
/// 1. Ruta manual configurada por la persona.
/// 2. Bibliotecas Steam declaradas en `steam_root/steamapps/libraryfolders.vdf` (AppID `993090`).
/// 3. Carpetas candidatas adicionales (`extra_roots`).
pub fn locate_executable(
    configured_exe: &str,
    steam_root: Option<&Path>,
    extra_roots: &[PathBuf],
) -> Option<LosslessInstall> {
    let manual = configured_exe.trim();
    if !manual.is_empty() {
        let p = PathBuf::from(manual);
        if p.is_file() {
            return Some(LosslessInstall {
                exe_path: p,
                source: InstallSource::Manual,
                steam_app_id: None,
            });
        }
    }

    let mut steam_libs: Vec<PathBuf> = Vec::new();
    let mut seen = HashSet::new();
    let mut push_lib = |p: PathBuf| {
        let key = p.to_string_lossy().to_lowercase();
        if seen.insert(key) {
            steam_libs.push(p);
        }
    };

    if let Some(root) = steam_root {
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        if let Ok(vdf) = fs::read_to_string(&vdf_path) {
            for lib in parse_steam_library_paths(&vdf) {
                push_lib(lib);
            }
        }
        push_lib(root.to_path_buf());
    }

    for lib in &steam_libs {
        if let Some(exe) = check_steam_library(lib) {
            return Some(LosslessInstall {
                exe_path: exe,
                source: InstallSource::Steam,
                steam_app_id: Some(LOSSLESS_STEAM_APP_ID.into()),
            });
        }
    }

    for root in extra_roots {
        if let Some(exe) = check_steam_library(root) {
            return Some(LosslessInstall {
                exe_path: exe,
                source: InstallSource::Fallback,
                steam_app_id: Some(LOSSLESS_STEAM_APP_ID.into()),
            });
        }
        let direct = root.join("Lossless Scaling").join(LOSSLESS_EXE_NAME);
        if direct.is_file() {
            return Some(LosslessInstall {
                exe_path: direct,
                source: InstallSource::Fallback,
                steam_app_id: None,
            });
        }
        let here = root.join(LOSSLESS_EXE_NAME);
        if here.is_file() {
            return Some(LosslessInstall {
                exe_path: here,
                source: InstallSource::Fallback,
                steam_app_id: None,
            });
        }
    }

    None
}

pub fn settings_dir(local_appdata: &Path) -> PathBuf {
    local_appdata.join(SETTINGS_DIR_NAME)
}

pub fn settings_xml_path(local_appdata: &Path) -> PathBuf {
    settings_dir(local_appdata).join(SETTINGS_XML_NAME)
}

pub fn corrupted_backup_path(local_appdata: &Path) -> PathBuf {
    settings_dir(local_appdata).join(CORRUPTED_BACKUP_NAME)
}

/* ------------------------------------------------------------------ */
/* Atajo de teclado de Lossless Scaling (<Hotkey> + <HotkeyModifierKeys>) */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum LsModifier {
    Ctrl,
    Alt,
    Shift,
    Win,
}

impl LsModifier {
    /// Virtual-Key Win32 del modificador.
    pub fn vk(self) -> u16 {
        match self {
            LsModifier::Ctrl => 0x11,  // VK_CONTROL
            LsModifier::Alt => 0x12,   // VK_MENU
            LsModifier::Shift => 0x10, // VK_SHIFT
            LsModifier::Win => 0x5B,   // VK_LWIN
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LsModifier::Ctrl => "Ctrl",
            LsModifier::Alt => "Alt",
            LsModifier::Shift => "Shift",
            LsModifier::Win => "Win",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LsHotkey {
    pub key: String,
    pub modifiers: Vec<LsModifier>,
}

impl Default for LsHotkey {
    fn default() -> Self {
        Self {
            key: "S".into(),
            modifiers: vec![LsModifier::Ctrl, LsModifier::Alt],
        }
    }
}

impl LsHotkey {
    /// Parsea `<Hotkey>` y `<HotkeyModifierKeys>` (flags separados por espacio o coma en .NET `ModifierKeys`).
    pub fn parse(key_raw: &str, mods_raw: &str) -> Option<Self> {
        let key = key_raw.trim();
        if key.is_empty() || key.eq_ignore_ascii_case("none") {
            return None;
        }
        let mut modifiers = Vec::new();
        for tok in mods_raw.split(|c: char| c.is_whitespace() || c == ',' || c == '|') {
            let t = tok.trim().to_ascii_lowercase();
            let m = match t.as_str() {
                "control" | "ctrl" => Some(LsModifier::Ctrl),
                "alt" | "menu" => Some(LsModifier::Alt),
                "shift" => Some(LsModifier::Shift),
                "windows" | "win" | "lwin" | "rwin" => Some(LsModifier::Win),
                "" | "none" => None,
                _ => None,
            };
            if let Some(m) = m {
                if !modifiers.contains(&m) {
                    modifiers.push(m);
                }
            }
        }
        let hk = Self { key: key.to_string(), modifiers };
        hk.key_vk()?;
        Some(hk)
    }

    /// Traduce el nombre de tecla de .NET / WPF (`System.Windows.Input.Key`) a Virtual-Key Win32.
    pub fn key_vk(&self) -> Option<u16> {
        key_name_to_vk(&self.key)
    }

    pub fn display(&self) -> String {
        let mut parts: Vec<String> = self.modifiers.iter().map(|m| m.label().to_string()).collect();
        parts.push(self.key.clone());
        parts.join(" + ")
    }
}

/// Mapea nombres de tecla de `Settings.xml` (WPF `Key` enum) a Virtual-Key Win32.
pub fn key_name_to_vk(raw: &str) -> Option<u16> {
    let k = raw.trim();
    if k.len() == 1 {
        let b = k.as_bytes()[0].to_ascii_uppercase();
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(b as u16);
        }
    }
    let upper = k.to_ascii_uppercase();
    // WPF usa D0..D9 para la fila superior de numeros.
    if upper.len() == 2 && upper.starts_with('D') {
        let d = upper.as_bytes()[1];
        if d.is_ascii_digit() {
            return Some(d as u16);
        }
    }
    if let Some(rest) = upper.strip_prefix('F') {
        if let Ok(n) = rest.parse::<u16>() {
            if (1..=24).contains(&n) {
                return Some(0x70 + (n - 1));
            }
        }
    }
    if let Some(rest) = upper.strip_prefix("NUMPAD") {
        if let Ok(n) = rest.parse::<u16>() {
            if n <= 9 {
                return Some(0x60 + n);
            }
        }
    }
    match upper.as_str() {
        "SPACE" => Some(0x20),
        "TAB" => Some(0x09),
        "RETURN" | "ENTER" => Some(0x0D),
        "ESCAPE" | "ESC" => Some(0x1B),
        "BACK" | "BACKSPACE" => Some(0x08),
        "INSERT" => Some(0x2D),
        "DELETE" => Some(0x2E),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAGEUP" | "PRIOR" => Some(0x21),
        "PAGEDOWN" | "NEXT" => Some(0x22),
        "UP" => Some(0x26),
        "DOWN" => Some(0x28),
        "LEFT" => Some(0x25),
        "RIGHT" => Some(0x27),
        "PAUSE" => Some(0x13),
        "SCROLL" => Some(0x91),
        "MULTIPLY" => Some(0x6A),
        "ADD" => Some(0x6B),
        "SUBTRACT" => Some(0x6D),
        "DECIMAL" => Some(0x6E),
        "DIVIDE" => Some(0x6F),
        "OEM1" | "OEMSEMICOLON" => Some(0xBA),
        "OEMPLUS" => Some(0xBB),
        "OEMCOMMA" => Some(0xBC),
        "OEMMINUS" => Some(0xBD),
        "OEMPERIOD" => Some(0xBE),
        "OEM2" | "OEMQUESTION" => Some(0xBF),
        "OEM3" | "OEMTILDE" => Some(0xC0),
        "OEM4" | "OEMOPENBRACKETS" => Some(0xDB),
        "OEM5" | "OEMPIPE" => Some(0xDC),
        "OEM6" | "OEMCLOSEBRACKETS" => Some(0xDD),
        "OEM7" | "OEMQUOTES" => Some(0xDE),
        "OEM8" => Some(0xDF),
        "OEM102" | "OEMBACKSLASH" => Some(0xE2),
        _ => None,
    }
}

/* ------------------------------------------------------------------ */
/* Parcheo quirurgico de Settings.xml                                  */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedSettingsMeta {
    pub hotkey: LsHotkey,
    pub start_as_admin: bool,
    pub minimize_to_tray: bool,
    pub close_to_tray: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_profile_title: Option<String>,
    pub has_default_profile: bool,
}

#[derive(Debug, Clone, Copy)]
struct TagMatch {
    /// Inicio de `<Tag...`
    start: usize,
    /// Fin tras `</Tag>` o `/>`
    end: usize,
    /// Rango del contenido interno (None si es self-closing `<Tag />`).
    inner: Option<(usize, usize)>,
}

fn detect_newline(s: &str) -> &'static str {
    if s.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Busca el siguiente tag XML de apertura exacto `<tag` (respetando limite de nombre e ignorando comentarios).
fn find_tag_from(xml: &str, tag: &str, mut from: usize) -> Option<TagMatch> {
    let bytes = xml.as_bytes();
    let tag_bytes = tag.as_bytes();
    let close_pat = format!("</{tag}>");

    while from < bytes.len() {
        let rel = xml[from..].find('<')?;
        let pos = from + rel;

        // Saltar comentarios XML `<!-- ... -->`.
        if xml[pos..].starts_with("<!--") {
            let end_c = xml[pos + 4..].find("-->")?;
            from = pos + 4 + end_c + 3;
            continue;
        }
        // Saltar declaraciones `<?...?>` o CDATA `<![CDATA[...]]>`.
        if xml[pos..].starts_with("<?") {
            let end_p = xml[pos + 2..].find("?>")?;
            from = pos + 2 + end_p + 2;
            continue;
        }
        if xml[pos..].starts_with("<![CDATA[") {
            let end_cd = xml[pos + 9..].find("]]>")?;
            from = pos + 9 + end_cd + 3;
            continue;
        }

        let after_lt = pos + 1;
        if xml[after_lt..].starts_with(tag) {
            let after_name = after_lt + tag_bytes.len();
            let boundary = bytes.get(after_name).copied();
            if matches!(boundary, Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')) {
                let open_gt = xml[after_name..].find('>')? + after_name;
                let before_gt = xml[after_name..open_gt].trim_end();
                if before_gt.ends_with('/') {
                    return Some(TagMatch { start: pos, end: open_gt + 1, inner: None });
                }
                let inner_start = open_gt + 1;
                let close_rel = xml[inner_start..].find(&close_pat)?;
                let inner_end = inner_start + close_rel;
                return Some(TagMatch {
                    start: pos,
                    end: inner_end + close_pat.len(),
                    inner: Some((inner_start, inner_end)),
                });
            }
        }
        from = pos + 1;
    }
    None
}

fn find_tag(xml: &str, tag: &str) -> Option<TagMatch> {
    find_tag_from(xml, tag, 0)
}

fn read_tag_value(xml: &str, tag: &str) -> Option<String> {
    let m = find_tag(xml, tag)?;
    match m.inner {
        Some((a, b)) => Some(xml[a..b].trim().to_string()),
        None => Some(String::new()),
    }
}

/// Busca un tag a nivel raiz de `<Settings>` sin entrar en `<GameProfiles>...</GameProfiles>`.
fn find_root_tag(xml: &str, tag: &str) -> Option<TagMatch> {
    let gp = find_tag(xml, "GameProfiles");
    let mut from = 0;
    while let Some(m) = find_tag_from(xml, tag, from) {
        if let Some(g) = gp {
            if m.start >= g.start && m.end <= g.end {
                from = g.end;
                continue;
            }
        }
        return Some(m);
    }
    None
}

fn read_root_tag_value(xml: &str, tag: &str) -> Option<String> {
    let m = find_root_tag(xml, tag)?;
    match m.inner {
        Some((a, b)) => Some(xml[a..b].trim().to_string()),
        None => Some(String::new()),
    }
}

/// Encuentra el rango del primer `<Profile>...</Profile>` dentro de `<GameProfiles>` que NO contiene `<Path>`.
/// Es la forma canonica e independiente del idioma de localizar el perfil base (`Por defecto`, `Default`, etc.).
fn find_default_profile_match(xml: &str) -> Option<TagMatch> {
    let gp = find_tag(xml, "GameProfiles")?;
    let (gp_a, gp_b) = gp.inner?;
    let mut cursor = gp_a;
    while cursor < gp_b {
        let Some(p) = find_tag_from(xml, "Profile", cursor) else { break };
        if p.start >= gp_b {
            break;
        }
        let body = &xml[p.start..p.end];
        let has_path = match find_tag(body, "Path") {
            Some(pm) => pm.inner.map(|(a, b)| !body[a..b].trim().is_empty()).unwrap_or(false),
            None => false,
        };
        if !has_path {
            return Some(p);
        }
        cursor = p.end;
    }
    None
}

fn xml_escape(val: &str) -> String {
    val.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Actualiza un tag dentro de una region XML (o lo inserta justo antes de `closing_tag` preservando sangria y EOL).
fn upsert_tag_in_region(
    region: &str,
    tag: &str,
    value: &str,
    closing_tag: &str,
    fallback_indent: &str,
    newline: &str,
) -> String {
    let escaped = xml_escape(value);
    if let Some(m) = find_tag(region, tag) {
        let mut out = String::with_capacity(region.len() + escaped.len());
        match m.inner {
            Some((a, b)) => {
                out.push_str(&region[..a]);
                out.push_str(&escaped);
                out.push_str(&region[b..]);
            }
            None => {
                out.push_str(&region[..m.start]);
                out.push('<');
                out.push_str(tag);
                out.push('>');
                out.push_str(&escaped);
                out.push_str("</");
                out.push_str(tag);
                out.push('>');
                out.push_str(&region[m.end..]);
            }
        }
        return out;
    }

    // Insertar antes de la etiqueta de cierre del contenedor, respetando la indentacion existente.
    if let Some(close_pos) = region.rfind(closing_tag) {
        let line_start = region[..close_pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let indent = infer_child_indent(region, fallback_indent);
        let mut out = String::with_capacity(region.len() + tag.len() * 2 + escaped.len() + 16);
        out.push_str(&region[..line_start]);
        out.push_str(&indent);
        out.push('<');
        out.push_str(tag);
        out.push('>');
        out.push_str(&escaped);
        out.push_str("</");
        out.push_str(tag);
        out.push('>');
        out.push_str(newline);
        out.push_str(&region[line_start..]);
        return out;
    }

    region.to_string()
}

fn infer_child_indent(region: &str, fallback: &str) -> String {
    for line in region.lines().skip(1) {
        let trimmed = line.trim_start();
        if trimmed.starts_with('<') && !trimmed.starts_with("</") && !trimmed.starts_with("<!--") {
            let n = line.len() - trimmed.len();
            return line[..n].to_string();
        }
    }
    fallback.to_string()
}

/// Valida que el texto parece un `Settings.xml` integro de Lossless Scaling.
pub fn validate_settings_xml(xml: &str) -> Result<()> {
    let trimmed = xml.trim();
    if trimmed.is_empty() {
        bail!("Settings.xml esta vacio");
    }
    if find_tag(xml, "Settings").is_none() {
        bail!("Settings.xml no contiene un bloque raiz <Settings>...</Settings> valido");
    }
    if find_tag(xml, "GameProfiles").is_none() {
        bail!("Settings.xml no contiene <GameProfiles>");
    }
    Ok(())
}

/// Lee los metadatos clave de `Settings.xml` (atajo real, `StartAsAdmin`, bandeja y perfil por defecto).
pub fn parse_settings_meta(xml: &str) -> ParsedSettingsMeta {
    let hk_key = read_root_tag_value(xml, "Hotkey").unwrap_or_default();
    let hk_mods = read_root_tag_value(xml, "HotkeyModifierKeys").unwrap_or_default();
    let hotkey = LsHotkey::parse(&hk_key, &hk_mods).unwrap_or_default();

    let parse_bool = |tag: &str| {
        read_root_tag_value(xml, tag)
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    };

    let def_prof = find_default_profile_match(xml);
    let default_profile_title = def_prof.and_then(|p| read_tag_value(&xml[p.start..p.end], "Title"));

    ParsedSettingsMeta {
        hotkey,
        start_as_admin: parse_bool("StartAsAdmin"),
        minimize_to_tray: parse_bool("MinimizeToTray"),
        close_to_tray: parse_bool("CloseToTray"),
        default_profile_title,
        has_default_profile: def_prof.is_some(),
    }
}

/// Aplica quirurgicamente `plan` sobre `Settings.xml` sin perder ningun nodo desconocido ni otros perfiles.
pub fn patch_settings_xml(xml: &str, plan: &LosslessPlan) -> Result<String> {
    validate_settings_xml(xml)?;
    let nl = detect_newline(xml);

    // 1) Nivel raiz: asegurar `<MinimizeToTray>true</MinimizeToTray>` y `<CloseToTray>false</CloseToTray>`
    // (para que `-StartMinimized` quede discreto y `WM_CLOSE` cierre limpiamente al salir; ambos se restauran al cerrar).
    let mut patched = xml.to_string();
    for (root_tag, root_val) in [("MinimizeToTray", "true"), ("CloseToTray", "false")] {
        patched = if let Some(m) = find_root_tag(&patched, root_tag) {
            let mut out = String::with_capacity(patched.len() + 8);
            match m.inner {
                Some((a, b)) => {
                    out.push_str(&patched[..a]);
                    out.push_str(root_val);
                    out.push_str(&patched[b..]);
                }
                None => {
                    out.push_str(&patched[..m.start]);
                    out.push('<');
                    out.push_str(root_tag);
                    out.push('>');
                    out.push_str(root_val);
                    out.push_str("</");
                    out.push_str(root_tag);
                    out.push('>');
                    out.push_str(&patched[m.end..]);
                }
            }
            out
        } else if let Some(gp) = find_tag(&patched, "GameProfiles") {
            let line_start = patched[..gp.start].rfind('\n').map(|i| i + 1).unwrap_or(gp.start);
            let indent = &patched[line_start..gp.start];
            let mut out = String::with_capacity(patched.len() + 48);
            out.push_str(&patched[..line_start]);
            out.push_str(indent);
            out.push('<');
            out.push_str(root_tag);
            out.push('>');
            out.push_str(root_val);
            out.push_str("</");
            out.push_str(root_tag);
            out.push('>');
            out.push_str(nl);
            out.push_str(&patched[line_start..]);
            out
        } else {
            patched
        };
    }

    // 2) Perfil por defecto: primer `<Profile>` sin `<Path>`.
    let prof_match = find_default_profile_match(&patched)
        .ok_or_else(|| anyhow!("No se encontro el perfil por defecto (sin <Path>) en Settings.xml"))?;
    let mut profile = patched[prof_match.start..prof_match.end].to_string();

    let bool_str = |b: bool| if b { "true" } else { "false" };
    let flow = plan.flow_scale.clamp(25, 100).to_string();
    let queue = plan.queue_target.min(2).to_string();
    let gpu_id = plan.preferred_gpu_id.to_string();
    let size_str = if plan.performance_mode { "PERFORMANCE" } else { "BALANCED" };
    let capture_str = match plan.capture_api {
        LsCaptureChoice::Dxgi => "DXGI",
        LsCaptureChoice::Wgc => "WGC",
    };

    let mut updates: Vec<(&str, String)> = vec![
        ("AutoScale", "false".into()),
        ("FrameGeneration", "LSFG3".into()),
        ("LSFGFlowScale", flow),
        ("LSFGSize", size_str.into()),
        ("CaptureApi", capture_str.into()),
        ("QueueTarget", queue),
        ("SyncMode", "DEFAULT".into()),
        ("GsyncSupport", bool_str(plan.gsync_support).into()),
        ("HdrSupport", bool_str(plan.hdr_support).into()),
        ("MultiDisplayMode", bool_str(plan.multi_display).into()),
        ("PreferredGpuId", gpu_id),
        ("DrawFps", bool_str(plan.draw_fps).into()),
    ];

    match plan.fg_mode {
        LsFgMode::Fixed { multiplier } => {
            updates.push(("LSFG3Mode1", "FIXED".into()));
            updates.push(("LSFG3Multiplier", multiplier.clamp(2, 4).to_string()));
        }
        LsFgMode::Adaptive { target_fps } => {
            updates.push(("LSFG3Mode1", "ADAPTIVE".into()));
            updates.push(("LSFG3Target", target_fps.clamp(30, 500).to_string()));
        }
    }

    match plan.scaling {
        LsScalingChoice::Off => {
            updates.push(("ScalingType", "Off".into()));
        }
        LsScalingChoice::Ls1 { sharpness } => {
            updates.push(("ScalingType", "LS1".into()));
            updates.push(("LS1Type", size_str.into()));
            updates.push(("LS1Sharpness", sharpness.min(10).to_string()));
        }
    }

    for (tag, val) in updates {
        profile = upsert_tag_in_region(&profile, tag, &val, "</Profile>", "      ", nl);
    }

    let mut result = String::with_capacity(patched.len() + 256);
    result.push_str(&patched[..prof_match.start]);
    result.push_str(&profile);
    result.push_str(&patched[prof_match.end..]);
    patched = result;

    validate_settings_xml(&patched)?;
    Ok(patched)
}

/* ------------------------------------------------------------------ */
/* Gestor transaccional de Settings.xml (backup + dirty + atomico)     */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SettingsTxState {
    pub dirty: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_id: Option<String>,
    pub settings_path: String,
    pub backup_path: String,
    pub original_sha256: String,
    pub patched_sha256: String,
    pub started_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CorruptedBackupInfo {
    pub present: bool,
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_ms: Option<i64>,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOutcome {
    pub meta_before: ParsedSettingsMeta,
    pub backup_created: bool,
    pub recovered_previous_dirty: bool,
    pub corrupted_backup_before: CorruptedBackupInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutcome {
    pub restored: bool,
    pub from_backup: PathBuf,
    pub corrupted_backup_detected: bool,
    pub message: String,
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// Escribe un fichero de forma atomica (temporal en el mismo directorio + renombrado).
pub fn atomic_write(target: &Path, content: &[u8]) -> Result<()> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).with_context(|| format!("No se pudo crear carpeta {}", parent.display()))?;
    }
    let tmp_name = format!(
        ".{}.visor-tmp-{}",
        target.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id()
    );
    let tmp = target.with_file_name(tmp_name);
    fs::write(&tmp, content).with_context(|| format!("Error escribiendo temporal {}", tmp.display()))?;
    if let Err(err) = fs::rename(&tmp, target) {
        // En Windows, si el destino existe y rename falla por permisos/lock transitorio, intentar reemplazo limpio.
        let backup_err = fs::write(target, content);
        let _ = fs::remove_file(&tmp);
        if backup_err.is_err() {
            return Err(anyhow!("Error reemplazando {} atomically: {err}", target.display()));
        }
    }
    Ok(())
}

pub struct SettingsXmlManager {
    settings_path: PathBuf,
    state_dir: PathBuf,
}

impl SettingsXmlManager {
    pub fn new(settings_path: PathBuf, state_dir: PathBuf) -> Self {
        Self { settings_path, state_dir }
    }

    pub fn settings_path(&self) -> &Path {
        &self.settings_path
    }

    pub fn tx_path(&self) -> PathBuf {
        self.state_dir.join(TX_STATE_FILE)
    }

    pub fn active_backup_path(&self) -> PathBuf {
        self.state_dir.join(ACTIVE_BACKUP_FILE)
    }

    pub fn last_backup_path(&self) -> PathBuf {
        self.state_dir.join(LAST_BACKUP_FILE)
    }

    pub fn corrupted_backup_file(&self) -> PathBuf {
        self.settings_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(CORRUPTED_BACKUP_NAME)
    }

    /// Comprueba si Lossless Scaling ha generado `CorruptedSettingsBackup.xml`.
    pub fn inspect_corrupted_backup(&self) -> CorruptedBackupInfo {
        let path = self.corrupted_backup_file();
        match fs::metadata(&path) {
            Ok(meta) if meta.is_file() => {
                let modified_ms = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64);
                CorruptedBackupInfo {
                    present: true,
                    path,
                    modified_ms,
                    size_bytes: meta.len(),
                }
            }
            _ => CorruptedBackupInfo {
                present: false,
                path,
                modified_ms: None,
                size_bytes: 0,
            },
        }
    }

    pub fn tx_state(&self) -> Option<SettingsTxState> {
        let data = fs::read_to_string(self.tx_path()).ok()?;
        serde_json::from_str(&data).ok()
    }

    pub fn is_dirty(&self) -> bool {
        self.tx_state().is_some_and(|s| s.dirty)
    }

    pub fn has_restorable_backup(&self) -> bool {
        self.active_backup_path().is_file() || self.last_backup_path().is_file()
    }

    pub fn read_meta(&self) -> Result<ParsedSettingsMeta> {
        let xml = fs::read_to_string(&self.settings_path)
            .with_context(|| format!("No se pudo leer {}", self.settings_path.display()))?;
        validate_settings_xml(&xml)?;
        Ok(parse_settings_meta(&xml))
    }

    /// Inicia una transaccion sobre `Settings.xml`:
    /// 1. Si habia una transaccion `dirty` previa sin cerrar, restaura primero el original para no perderlo.
    /// 2. Guarda backup persistente del original y escribe `dirty = true` antes de tocar `Settings.xml`.
    /// 3. Parchea quirurgicamente y escribe `Settings.xml` de forma atomica.
    pub fn apply_plan(&self, game_id: &str, plan: &LosslessPlan, now_ms: i64) -> Result<ApplyOutcome> {
        fs::create_dir_all(&self.state_dir)?;
        let corrupted_backup_before = self.inspect_corrupted_backup();

        // Proteccion critica ante crash previo: nunca tomar un XML ya parcheado como nuevo "original".
        let mut recovered_previous_dirty = false;
        let original_xml = if let Some(prev) = self.tx_state().filter(|s| s.dirty) {
            let prev_bak = PathBuf::from(&prev.backup_path);
            if prev_bak.is_file() {
                let restored = fs::read_to_string(&prev_bak)
                    .with_context(|| format!("No se pudo leer backup previo {}", prev_bak.display()))?;
                validate_settings_xml(&restored)?;
                recovered_previous_dirty = true;
                restored
            } else {
                fs::read_to_string(&self.settings_path)
                    .with_context(|| format!("No se pudo leer {}", self.settings_path.display()))?
            }
        } else {
            fs::read_to_string(&self.settings_path)
                .with_context(|| format!("No se pudo leer {}", self.settings_path.display()))?
        };

        validate_settings_xml(&original_xml)?;
        let meta_before = parse_settings_meta(&original_xml);
        let patched_xml = patch_settings_xml(&original_xml, plan)?;

        let backup_path = self.active_backup_path();
        atomic_write(&backup_path, original_xml.as_bytes())?;
        let _ = atomic_write(&self.last_backup_path(), original_xml.as_bytes());

        let tx = SettingsTxState {
            dirty: true,
            game_id: Some(game_id.to_string()),
            settings_path: self.settings_path.to_string_lossy().to_string(),
            backup_path: backup_path.to_string_lossy().to_string(),
            original_sha256: sha256_hex(original_xml.as_bytes()),
            patched_sha256: sha256_hex(patched_xml.as_bytes()),
            started_ms: now_ms,
        };
        let tx_json = serde_json::to_vec_pretty(&tx)?;
        atomic_write(&self.tx_path(), &tx_json)?;

        atomic_write(&self.settings_path, patched_xml.as_bytes())?;

        Ok(ApplyOutcome {
            meta_before,
            backup_created: true,
            recovered_previous_dirty,
            corrupted_backup_before,
        })
    }

    /// Restaura `Settings.xml` desde el backup activo (o el ultimo backup disponible) y limpia el flag `dirty`.
    pub fn restore(&self) -> Result<RestoreOutcome> {
        let corrupted = self.inspect_corrupted_backup().present;
        let tx = self.tx_state();
        let source = tx
            .as_ref()
            .map(|t| PathBuf::from(&t.backup_path))
            .filter(|p| p.is_file())
            .or_else(|| self.active_backup_path().is_file().then(|| self.active_backup_path()))
            .or_else(|| self.last_backup_path().is_file().then(|| self.last_backup_path()));

        let Some(backup_file) = source else {
            let _ = fs::remove_file(self.tx_path());
            return Ok(RestoreOutcome {
                restored: false,
                from_backup: self.active_backup_path(),
                corrupted_backup_detected: corrupted,
                message: "No hay ningun respaldo de Settings.xml disponible para restaurar.".into(),
            });
        };

        let content = fs::read_to_string(&backup_file)
            .with_context(|| format!("No se pudo leer el respaldo {}", backup_file.display()))?;
        validate_settings_xml(&content)?;

        atomic_write(&self.settings_path, content.as_bytes())?;
        let _ = fs::remove_file(self.tx_path());
        if backup_file == self.active_backup_path() {
            let _ = fs::remove_file(&backup_file);
        }

        let msg = if corrupted {
            "Settings.xml restaurado desde el respaldo (se detecto CorruptedSettingsBackup.xml).".into()
        } else {
            "Settings.xml restaurado limpiamente desde el respaldo original.".into()
        };

        Ok(RestoreOutcome {
            restored: true,
            from_backup: backup_file,
            corrupted_backup_detected: corrupted,
            message: msg,
        })
    }

    /// Recuperacion automatica al arrancar la app: si la ultima sesion quedo `dirty`, restaura `Settings.xml`.
    pub fn recover_if_dirty(&self) -> Result<Option<RestoreOutcome>> {
        if !self.is_dirty() {
            return Ok(None);
        }
        self.restore().map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_REAL_XML: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n\
<Settings xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\">\r\n\
  <!-- Comentario del usuario que debe conservarse -->\r\n\
  <Hotkey>U</Hotkey>\r\n\
  <HotkeyModifierKeys>Shift</HotkeyModifierKeys>\r\n\
  <StartAsAdmin>false</StartAsAdmin>\r\n\
  <MinimizeToTray>false</MinimizeToTray>\r\n\
  <CloseToTray>true</CloseToTray>\r\n\
  <FutureUnknownRootNode>preserve_root</FutureUnknownRootNode>\r\n\
  <GameProfiles>\r\n\
    <Profile>\r\n\
      <Title>Por defecto</Title>\r\n\
      <AutoScale>true</AutoScale>\r\n\
      <ScalingType>Off</ScalingType>\r\n\
      <LS1Type>BALANCED</LS1Type>\r\n\
      <LS1Sharpness>1</LS1Sharpness>\r\n\
      <LSFG3Mode1>FIXED</LSFG3Mode1>\r\n\
      <LSFG3Multiplier>2</LSFG3Multiplier>\r\n\
      <LSFG3Target>60</LSFG3Target>\r\n\
      <LSFGFlowScale>85</LSFGFlowScale>\r\n\
      <LSFGSize>BALANCED</LSFGSize>\r\n\
      <FrameGeneration>Off</FrameGeneration>\r\n\
      <SyncMode>DEFAULT</SyncMode>\r\n\
      <GsyncSupport>false</GsyncSupport>\r\n\
      <HdrSupport>false</HdrSupport>\r\n\
      <DrawFps>true</DrawFps>\r\n\
      <CaptureApi>DXGI</CaptureApi>\r\n\
      <QueueTarget>1</QueueTarget>\r\n\
      <PreferredGpuId>0</PreferredGpuId>\r\n\
      <MultiDisplayMode>false</MultiDisplayMode>\r\n\
      <UnknownFutureProfileTag>keep_intact</UnknownFutureProfileTag>\r\n\
    </Profile>\r\n\
    <Profile>\r\n\
      <Title>Juego Personal</Title>\r\n\
      <Path>C:\\Games\\Otro\\otro.exe</Path>\r\n\
      <FrameGeneration>Off</FrameGeneration>\r\n\
      <LSFGFlowScale>100</LSFGFlowScale>\r\n\
    </Profile>\r\n\
  </GameProfiles>\r\n\
</Settings>\r\n";

    fn sample_plan_rescue4k() -> LosslessPlan {
        LosslessPlan {
            scaling: LsScalingChoice::Ls1 { sharpness: 2 },
            fg_mode: LsFgMode::Fixed { multiplier: 2 },
            flow_scale: 50,
            performance_mode: true,
            queue_target: 1,
            capture_api: LsCaptureChoice::Dxgi,
            gsync_support: true,
            hdr_support: true,
            multi_display: true,
            draw_fps: false,
            preferred_gpu_id: 0,
            dual_gpu_active: false,
            delay_secs: 5,
            force_borderless: false,
            fps_cap_base: Some(58),
            cap_hint: None,
            warnings: vec![],
        }
    }

    #[test]
    fn parses_real_settings_meta_and_hotkeys() {
        let meta = parse_settings_meta(SAMPLE_REAL_XML);
        assert_eq!(meta.hotkey.key, "U");
        assert_eq!(meta.hotkey.modifiers, vec![LsModifier::Shift]);
        assert_eq!(meta.hotkey.key_vk(), Some(b'U' as u16));
        assert_eq!(meta.hotkey.display(), "Shift + U");
        assert!(!meta.start_as_admin);
        assert!(!meta.minimize_to_tray);
        assert!(meta.close_to_tray);
        assert!(meta.has_default_profile);
        assert_eq!(meta.default_profile_title.as_deref(), Some("Por defecto"));

        let hk_multi = LsHotkey::parse("F9", "Control Alt").unwrap();
        assert_eq!(hk_multi.modifiers, vec![LsModifier::Ctrl, LsModifier::Alt]);
        assert_eq!(hk_multi.key_vk(), Some(0x78));
        assert_eq!(hk_multi.display(), "Ctrl + Alt + F9");

        let hk_d = LsHotkey::parse("D5", "Shift, Windows").unwrap();
        assert_eq!(hk_d.key_vk(), Some(b'5' as u16));
        assert_eq!(hk_d.modifiers, vec![LsModifier::Shift, LsModifier::Win]);

        assert!(LsHotkey::parse("None", "Control").is_none());
        assert!(LsHotkey::parse("InvalidKeyName", "Alt").is_none());
    }

    #[test]
    fn surgical_patch_preserves_unknown_nodes_comments_eol_and_other_profiles() {
        let plan = sample_plan_rescue4k();
        let patched = patch_settings_xml(SAMPLE_REAL_XML, &plan).unwrap();

        // Conserva CRLF, comentario, nodos desconocidos y atajo del usuario.
        assert!(patched.contains("\r\n"));
        assert!(patched.contains("<!-- Comentario del usuario que debe conservarse -->"));
        assert!(patched.contains("<FutureUnknownRootNode>preserve_root</FutureUnknownRootNode>"));
        assert!(patched.contains("<UnknownFutureProfileTag>keep_intact</UnknownFutureProfileTag>"));
        assert!(patched.contains("<Hotkey>U</Hotkey>"));
        assert!(patched.contains("<HotkeyModifierKeys>Shift</HotkeyModifierKeys>"));

        // Nivel raiz: MinimizeToTray=true, CloseToTray=false.
        assert!(patched.contains("<MinimizeToTray>true</MinimizeToTray>"));
        assert!(patched.contains("<CloseToTray>false</CloseToTray>"));

        // Perfil por defecto actualizado.
        let def_prof = find_default_profile_match(&patched).unwrap();
        let def_body = &patched[def_prof.start..def_prof.end];
        assert!(def_body.contains("<AutoScale>false</AutoScale>"));
        assert!(def_body.contains("<FrameGeneration>LSFG3</FrameGeneration>"));
        assert!(def_body.contains("<LSFG3Mode1>FIXED</LSFG3Mode1>"));
        assert!(def_body.contains("<LSFG3Multiplier>2</LSFG3Multiplier>"));
        assert!(def_body.contains("<LSFGFlowScale>50</LSFGFlowScale>"));
        assert!(def_body.contains("<LSFGSize>PERFORMANCE</LSFGSize>"));
        assert!(def_body.contains("<ScalingType>LS1</ScalingType>"));
        assert!(def_body.contains("<LS1Type>PERFORMANCE</LS1Type>"));
        assert!(def_body.contains("<LS1Sharpness>2</LS1Sharpness>"));
        assert!(def_body.contains("<GsyncSupport>true</GsyncSupport>"));
        assert!(def_body.contains("<HdrSupport>true</HdrSupport>"));
        assert!(def_body.contains("<MultiDisplayMode>true</MultiDisplayMode>"));
        assert!(def_body.contains("<DrawFps>false</DrawFps>"));

        // Segundo perfil (con <Path>) intacto!
        let second_start = patched.find("<Title>Juego Personal</Title>").unwrap();
        let second_profile = &patched[second_start..];
        assert!(second_profile.contains("<FrameGeneration>Off</FrameGeneration>"));
        assert!(second_profile.contains("<LSFGFlowScale>100</LSFGFlowScale>"));
    }

    #[test]
    fn patch_handles_adaptive_dual_gpu_and_missing_tags_on_localized_profile() {
        let minimal_jp_xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
<Settings>\n\
  <Hotkey>S</Hotkey>\n\
  <HotkeyModifierKeys>Control Alt</HotkeyModifierKeys>\n\
  <GameProfiles>\n\
    <Profile>\n\
      <Title>デフォルト</Title>\n\
      <FrameGeneration />\n\
    </Profile>\n\
  </GameProfiles>\n\
</Settings>\n";

        let mut plan = sample_plan_rescue4k();
        plan.scaling = LsScalingChoice::Off;
        plan.fg_mode = LsFgMode::Adaptive { target_fps: 117 };
        plan.performance_mode = false;
        plan.queue_target = 2;
        plan.capture_api = LsCaptureChoice::Wgc;
        plan.preferred_gpu_id = 1;
        plan.dual_gpu_active = true;

        let patched = patch_settings_xml(minimal_jp_xml, &plan).unwrap();
        assert!(patched.contains("<MinimizeToTray>true</MinimizeToTray>"));
        assert!(patched.contains("<Title>デフォルト</Title>"));
        assert!(patched.contains("<FrameGeneration>LSFG3</FrameGeneration>"));
        assert!(patched.contains("<LSFG3Mode1>ADAPTIVE</LSFG3Mode1>"));
        assert!(patched.contains("<LSFG3Target>117</LSFG3Target>"));
        assert!(patched.contains("<CaptureApi>WGC</CaptureApi>"));
        assert!(patched.contains("<QueueTarget>2</QueueTarget>"));
        assert!(patched.contains("<PreferredGpuId>1</PreferredGpuId>"));
        assert!(patched.contains("<LSFGSize>BALANCED</LSFGSize>"));
        assert!(patched.contains("<ScalingType>Off</ScalingType>"));
        assert!(!patched.contains("\r\n"), "Debe conservar finales LF del fichero original");
    }

    #[test]
    fn transactional_manager_backup_restore_crash_recovery_and_corruption_watch() {
        let dir = tempfile::tempdir().unwrap();
        let ls_dir = dir.path().join("Lossless Scaling");
        let state_dir = dir.path().join("visor_state");
        fs::create_dir_all(&ls_dir).unwrap();
        let xml_path = ls_dir.join(SETTINGS_XML_NAME);
        fs::write(&xml_path, SAMPLE_REAL_XML).unwrap();

        let mgr = SettingsXmlManager::new(xml_path.clone(), state_dir.clone());
        assert!(!mgr.is_dirty());
        assert!(!mgr.inspect_corrupted_backup().present);

        // 1) Aplicar plan y verificar dirty flag + backup.
        let plan1 = sample_plan_rescue4k();
        let out1 = mgr.apply_plan("game-1", &plan1, 1000).unwrap();
        assert!(out1.backup_created);
        assert!(!out1.recovered_previous_dirty);
        assert!(mgr.is_dirty());
        assert!(mgr.has_restorable_backup());
        let after_patch = fs::read_to_string(&xml_path).unwrap();
        assert!(after_patch.contains("<LSFGFlowScale>50</LSFGFlowScale>"));

        // 2) Simular crash + nueva aplicacion sin restaurar: NO debe pisar el original con el parcheado!
        let mut plan2 = sample_plan_rescue4k();
        plan2.flow_scale = 75;
        let out2 = mgr.apply_plan("game-2", &plan2, 2000).unwrap();
        assert!(out2.recovered_previous_dirty);
        assert!(fs::read_to_string(&xml_path).unwrap().contains("<LSFGFlowScale>75</LSFGFlowScale>"));

        // 3) Simular aparicion de CorruptedSettingsBackup.xml y recuperacion al arrancar.
        fs::write(ls_dir.join(CORRUPTED_BACKUP_NAME), "<bad/>").unwrap();
        assert!(mgr.inspect_corrupted_backup().present);

        let rec = mgr.recover_if_dirty().unwrap().expect("Debia recuperar transaccion dirty");
        assert!(rec.restored);
        assert!(rec.corrupted_backup_detected);
        assert!(!mgr.is_dirty());
        // El XML restaurado debe ser identico byte a byte al original antes de plan1!
        assert_eq!(fs::read_to_string(&xml_path).unwrap(), SAMPLE_REAL_XML);

        // 4) Una segunda llamada a recover_if_dirty no hace nada.
        assert!(mgr.recover_if_dirty().unwrap().is_none());
    }

    #[test]
    fn steam_locator_parses_vdf_acf_and_respects_priority() {
        let dir = tempfile::tempdir().unwrap();
        let steam_root = dir.path().join("Steam");
        let lib2 = dir.path().join("SteamLibrary2");
        fs::create_dir_all(steam_root.join("steamapps")).unwrap();
        fs::create_dir_all(lib2.join("steamapps/common/Lossless Scaling")).unwrap();

        let lib2_escaped = lib2.to_string_lossy().replace('\\', "\\\\");
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t\t\"apps\"\n\t\t{{\n\t\t\t\"993090\"\t\t\"12345\"\n\t\t}}\n\t}}\n}}\n",
            steam_root.to_string_lossy().replace('\\', "\\\\"),
            lib2_escaped
        );
        fs::write(steam_root.join("steamapps/libraryfolders.vdf"), &vdf).unwrap();
        fs::write(
            lib2.join("steamapps/appmanifest_993090.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"993090\"\n\t\"installdir\"\t\t\"Lossless Scaling\"\n}\n",
        )
        .unwrap();
        let steam_exe = lib2.join("steamapps/common/Lossless Scaling/LosslessScaling.exe");
        fs::write(&steam_exe, b"MZ").unwrap();

        let libs = parse_steam_library_paths(&vdf);
        assert_eq!(libs.len(), 2);

        let found_steam = locate_executable("", Some(&steam_root), &[]).unwrap();
        assert_eq!(found_steam.source, InstallSource::Steam);
        assert_eq!(found_steam.exe_path, steam_exe);
        assert_eq!(found_steam.steam_app_id.as_deref(), Some("993090"));

        // Ruta manual tiene prioridad sobre Steam.
        let manual_exe = dir.path().join("CustomLS/LosslessScaling.exe");
        fs::create_dir_all(manual_exe.parent().unwrap()).unwrap();
        fs::write(&manual_exe, b"MZ").unwrap();
        let found_manual = locate_executable(&manual_exe.to_string_lossy(), Some(&steam_root), &[]).unwrap();
        assert_eq!(found_manual.source, InstallSource::Manual);
        assert_eq!(found_manual.exe_path, manual_exe);
    }
}
