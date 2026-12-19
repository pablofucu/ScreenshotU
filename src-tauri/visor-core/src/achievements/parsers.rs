//! Parsers de esquemas y progreso de logros:
//! - GSE / Goldberg JSON (`achievements.json`, `stats.json`)
//! - INI / DAT de RUNE, CODEX, SkidRow, SmartSteamEmu y ALI213 (`achievements.ini`, `achiev.ini`, `achieve.dat`)
//! - TENOKE (`tenoke.ini`)
//! - Binary VDF oficial de Steam (`UserGameStatsSchema_<appid>.bin` y `UserGameStats_<uid>_<appid>.bin`)

use super::Achievement;
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::path::Path;

/// Decodifica texto de archivos INI/TXT en Windows (UTF-8, UTF-8 BOM, UTF-16LE/BE o Latin-1).
pub fn decode_text_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    // Heuristica UTF-16LE sin BOM (muchos .ini de Windows llevan byte NUL alterno)
    if bytes.len() >= 4 && bytes.len() % 2 == 0 {
        let nulls_odd = bytes.iter().skip(1).step_by(2).filter(|&&b| b == 0).count();
        if nulls_odd * 4 >= bytes.len() {
            let u16s: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            return String::from_utf16_lossy(&u16s);
        }
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    }
}

/// Extrae texto de un valor JSON que puede ser cadena directa o mapa multiidioma
/// (`{"spanish": "...", "english": "...", "token": "..."}`, usado por Goldberg/GSE Fork).
fn pick_json_lang_str(val: Option<&serde_json::Value>) -> Option<String> {
    let v = val?;
    if let Some(s) = v.as_str() {
        let t = s.trim();
        return (!t.is_empty()).then(|| t.to_string());
    }
    if let Some(map) = v.as_object() {
        for pref in ["spanish", "latam", "english"] {
            if let Some(s) = map
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(pref))
                .and_then(|(_, x)| x.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(s.to_string());
            }
        }
        for (k, x) in map {
            if k.eq_ignore_ascii_case("token") {
                continue;
            }
            if let Some(s) = x.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// Parsea el fichero `achievements.json` de definiciones (schema).
/// Soporta arrays simples u objetos `{ "achievements": [...] }`, y textos directos o multiidioma.
pub fn parse_schema_json(
    app_id: &str,
    json_str: &str,
    base_dir: Option<&Path>,
) -> Result<Vec<Achievement>> {
    let root: serde_json::Value =
        serde_json::from_str(json_str).context("formato JSON invalido en schema")?;

    let items = if let Some(arr) = root.as_array() {
        arr
    } else if let Some(arr) = root.get("achievements").and_then(|v| v.as_array()) {
        arr
    } else {
        return Ok(Vec::new());
    };

    let mut list = Vec::new();

    for item in items {
        let api_name = item
            .get("name")
            .or_else(|| item.get("api_name"))
            .or_else(|| item.get("internal_name"))
            .or_else(|| item.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();

        if api_name.is_empty() {
            continue;
        }

        let display_name = pick_json_lang_str(item.get("displayName"))
            .or_else(|| pick_json_lang_str(item.get("display_name")))
            .or_else(|| pick_json_lang_str(item.get("localized_name")))
            .or_else(|| pick_json_lang_str(item.get("name")))
            .unwrap_or_else(|| api_name.to_string());

        let description = pick_json_lang_str(item.get("description"))
            .or_else(|| pick_json_lang_str(item.get("localized_desc")))
            .unwrap_or_default();

        let hidden = match item.get("hidden") {
            Some(v) if v.is_boolean() => v.as_bool().unwrap_or(false),
            Some(v) if v.is_number() => v.as_i64().unwrap_or(0) == 1,
            Some(v) if v.is_string() => {
                let s = v.as_str().unwrap_or("0");
                s == "1" || s.eq_ignore_ascii_case("true")
            }
            _ => false,
        };

        let resolve_img = |key: &str| -> Option<String> {
            let path_str = item.get(key).and_then(|v| v.as_str())?.trim();
            if path_str.is_empty() {
                return None;
            }
            if path_str.starts_with("http://") || path_str.starts_with("https://") || path_str.starts_with("data:") {
                return Some(path_str.to_string());
            }
            if path_str.starts_with(r"\\") || path_str.starts_with("//") {
                return None;
            }
            let rel = crate::backup::safe_rel(path_str)?;
            if let Some(base) = base_dir {
                Some(base.join(rel).to_string_lossy().to_string())
            } else {
                Some(rel.to_string_lossy().to_string())
            }
        };

        let icon = resolve_img("icon");
        let icon_gray = resolve_img("icongray").or_else(|| resolve_img("icon_gray"));

        list.push(Achievement {
            app_id: app_id.to_string(),
            api_name: api_name.to_string(),
            display_name,
            description,
            hidden,
            icon,
            icon_gray,
            earned: false,
            unlocked_at: None,
            source: "gse".to_string(),
            stat_current: None,
            stat_max: None,
            rarity_tier: 0,
            rarity_pct: None,
        });
    }

    Ok(list)
}

/// Parsea el runtime `achievements.json` (progreso de Goldberg/GSE).
/// Devuelve un mapa de `api_name` -> (earned, Option<unlocked_at_sec>).
pub fn parse_runtime_json(json_str: &str) -> Result<HashMap<String, (bool, Option<i64>)>> {
    let root: serde_json::Value =
        serde_json::from_str(json_str).context("formato JSON invalido en runtime")?;
    let mut map = HashMap::new();

    let obj = match root.as_object() {
        Some(o) => o,
        None => return Ok(map),
    };

    for (k, v) in obj {
        if let Some(b) = v.as_bool() {
            if b {
                map.insert(k.clone(), (true, None));
            }
            continue;
        }

        if let Some(item_obj) = v.as_object() {
            let earned = item_obj
                .get("earned")
                .or_else(|| item_obj.get("achieved"))
                .and_then(|val| {
                    if let Some(b) = val.as_bool() {
                        Some(b)
                    } else if let Some(n) = val.as_i64() {
                        Some(n > 0)
                    } else {
                        None
                    }
                })
                .unwrap_or(false);

            let time = item_obj
                .get("earned_time")
                .or_else(|| item_obj.get("unlock_time"))
                .or_else(|| item_obj.get("time"))
                .and_then(|val| val.as_i64())
                .filter(|&t| t > 0);

            if earned {
                map.insert(k.clone(), (true, time));
            }
        }
    }

    Ok(map)
}

/// Parsea `stats.json` para extraer valores de contadores.
pub fn parse_stats_json(json_str: &str) -> HashMap<String, u64> {
    let mut map = HashMap::new();
    let Ok(root) = serde_json::from_str::<serde_json::Value>(json_str) else {
        return map;
    };

    if let Some(obj) = root.as_object() {
        for (k, v) in obj {
            if let Some(n) = v.as_u64() {
                map.insert(k.clone(), n);
            } else if let Some(item_obj) = v.as_object() {
                if let Some(n) = item_obj.get("value").and_then(|x| x.as_u64()) {
                    map.insert(k.clone(), n);
                }
            }
        }
    }
    map
}

/// Parsea ficheros INI/DAT de progreso:
/// - RUNE / CODEX (`[API_NAME]` con `Achieved=1` y `UnlockTime=...`)
/// - SkidRow (`[Achievements]` + `[AchievementsUnlockTimes]`)
/// - SmartSteamEmu / SkidRow compacto (`API=1@name@desc@...@timestamp`)
/// - ALI213 / 3DM (`[ACHIEVE_DATA]` con `API=1` o `API=1,timestamp`)
pub fn parse_ini_runtime(content: &str) -> HashMap<String, (bool, Option<i64>)> {
    let mut out: HashMap<String, (bool, Option<i64>)> = HashMap::new();
    let mut section = String::new();
    let mut sec_achieved = false;
    let mut sec_time: Option<i64> = None;
    let mut skidrow_times: HashMap<String, i64> = HashMap::new();
    let mut skidrow_earned: HashMap<String, Option<i64>> = HashMap::new();

    let flush_codex = |sec: &str,
                       achieved: bool,
                       time: Option<i64>,
                       out: &mut HashMap<String, (bool, Option<i64>)>| {
        if !sec.is_empty()
            && !sec.eq_ignore_ascii_case("SteamAchievements")
            && !sec.eq_ignore_ascii_case("Achievements")
            && !sec.eq_ignore_ascii_case("AchievementsUnlockTimes")
            && !sec.eq_ignore_ascii_case("ACHIEVE_DATA")
            && achieved
        {
            out.insert(sec.to_string(), (true, time.filter(|&t| t > 0)));
        }
    };

    for raw in content.replace('\0', "").lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            flush_codex(&section, sec_achieved, sec_time, &mut out);
            section = line[1..line.len() - 1].trim().to_string();
            sec_achieved = false;
            sec_time = None;
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let key = k.trim();
        let val = v.trim();

        if section.eq_ignore_ascii_case("SteamAchievements") {
            continue;
        } else if section.eq_ignore_ascii_case("AchievementsUnlockTimes") {
            if let Ok(ts) = val.parse::<i64>() {
                if ts > 0 {
                    skidrow_times.insert(key.to_string(), ts);
                }
            }
        } else if section.eq_ignore_ascii_case("Achievements") {
            // Formato SmartSteamEmu/SkidRow compacto: `1@name@desc@...@1651704847`
            if val.contains('@') {
                let parts: Vec<&str> = val.split('@').collect();
                let ok = parts.first().is_some_and(|p| p.trim() == "1" || p.trim().eq_ignore_ascii_case("true"));
                if ok {
                    let ts = parts
                        .last()
                        .and_then(|p| p.trim().parse::<i64>().ok())
                        .filter(|&t| t > 0);
                    skidrow_earned.insert(key.to_string(), ts);
                }
            } else if val == "1" || val.eq_ignore_ascii_case("true") {
                skidrow_earned.insert(key.to_string(), None);
            }
        } else if section.eq_ignore_ascii_case("ACHIEVE_DATA") {
            // Formato ALI213: `API=1` o `API=1,1651704847`
            let mut parts = val.split(',');
            let first = parts.next().unwrap_or("").trim();
            if first == "1" || first.eq_ignore_ascii_case("true") {
                let ts = parts.next().and_then(|p| p.trim().parse::<i64>().ok()).filter(|&t| t > 0);
                out.insert(key.to_string(), (true, ts));
            }
        } else if !section.is_empty() {
            // Formato CODEX / RUNE: `[API_NAME]` con `Achieved=1` y `UnlockTime=...`
            if key.eq_ignore_ascii_case("Achieved") || key.eq_ignore_ascii_case("Earned") {
                sec_achieved = val == "1" || val.eq_ignore_ascii_case("true");
            } else if key.eq_ignore_ascii_case("UnlockTime")
                || key.eq_ignore_ascii_case("EarnedTime")
                || key.eq_ignore_ascii_case("Time")
            {
                if let Ok(ts) = val.parse::<i64>() {
                    if ts > 0 {
                        sec_time = Some(ts);
                    }
                }
            }
        }
    }
    flush_codex(&section, sec_achieved, sec_time, &mut out);

    for (api, ts_opt) in skidrow_earned {
        let ts = ts_opt.or_else(|| skidrow_times.get(&api).copied());
        out.insert(api, (true, ts));
    }

    out
}

/// Elige el mejor texto localizado (`spanish` -> `latam` -> `english` -> primer valor no vacio).
fn pick_lang_map(map: &HashMap<String, String>) -> Option<String> {
    for pref in ["spanish", "latam", "english"] {
        if let Some(s) = map.get(pref).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return Some(s.to_string());
        }
    }
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort();
    for k in keys {
        if k == "token" {
            continue;
        }
        if let Some(s) = map.get(k).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            return Some(s.to_string());
        }
    }
    None
}

/// Parsea las definiciones `[ACHIEVEMENTS.<API_NAME>]` dentro de `tenoke.ini` (hashes de iconos, `hidden`
/// y las subsecciones localizadas `[ACHIEVEMENTS.<API_NAME>.name]` / `[ACHIEVEMENTS.<API_NAME>.desc]`,
/// sin crear logros fantasma a partir de `.name`/`.desc`).
pub fn parse_tenoke_schema(app_id: &str, ini_str: &str, cache_icons_dir: Option<&Path>) -> Vec<Achievement> {
    #[derive(Clone, Copy)]
    enum SecKind {
        Meta,
        Name,
        Desc,
    }
    #[derive(Default)]
    struct TenokeEntry {
        icon: Option<String>,
        icon_gray: Option<String>,
        hidden: bool,
        names: HashMap<String, String>,
        descs: HashMap<String, String>,
    }

    let mut order: Vec<String> = Vec::new();
    let mut entries: HashMap<String, TenokeEntry> = HashMap::new();
    let mut cur: Option<(String, SecKind)> = None;

    for raw in ini_str.replace('\0', "").lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with("//") {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            cur = None;
            let sec = line[1..line.len() - 1].trim();
            let rest = if sec.len() > 13 && sec[..13].eq_ignore_ascii_case("achievements.") {
                sec[13..].trim()
            } else {
                ""
            };
            if rest.is_empty() {
                continue;
            }
            let lower = rest.to_ascii_lowercase();
            let (api, kind) = if lower.ends_with(".name") && rest.len() > 5 {
                (&rest[..rest.len() - 5], SecKind::Name)
            } else if lower.ends_with(".desc") && rest.len() > 5 {
                (&rest[..rest.len() - 5], SecKind::Desc)
            } else if lower.ends_with(".display_name") && rest.len() > 13 {
                (&rest[..rest.len() - 13], SecKind::Name)
            } else if lower.ends_with(".description") && rest.len() > 12 {
                (&rest[..rest.len() - 12], SecKind::Desc)
            } else {
                (rest, SecKind::Meta)
            };
            let api = api.trim();
            if api.is_empty() {
                continue;
            }
            if !entries.contains_key(api) {
                order.push(api.to_string());
                entries.insert(api.to_string(), TenokeEntry::default());
            }
            cur = Some((api.to_string(), kind));
            continue;
        }
        let Some((ref api, kind)) = cur else { continue };
        let Some((k, v)) = line.split_once('=') else { continue };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().trim_matches('"').to_string();
        if val.is_empty() {
            continue;
        }
        let entry = entries.get_mut(api).unwrap();
        match kind {
            SecKind::Meta => match key.as_str() {
                "icon" => entry.icon = Some(val),
                "icon_gray" | "icongray" => entry.icon_gray = Some(val),
                "hidden" => entry.hidden = val == "1" || val.eq_ignore_ascii_case("true"),
                _ => {}
            },
            SecKind::Name => {
                entry.names.insert(key, val);
            }
            SecKind::Desc => {
                entry.descs.insert(key, val);
            }
        }
    }

    let resolve = |val: Option<String>| -> Option<String> {
        let name = val?;
        let clean = name.trim().trim_matches('"');
        if clean.is_empty() {
            return None;
        }
        if let Some(dir) = cache_icons_dir {
            Some(dir.join(clean).to_string_lossy().into_owned())
        } else {
            Some(format!(
                "https://shared.fastly.steamstatic.com/community_assets/images/apps/{app_id}/{clean}"
            ))
        }
    };

    let mut list = Vec::with_capacity(order.len());
    for api in order {
        let Some(e) = entries.remove(&api) else { continue };
        let display_name = pick_lang_map(&e.names).unwrap_or_else(|| api.clone());
        let description = pick_lang_map(&e.descs).unwrap_or_default();
        list.push(Achievement {
            app_id: app_id.to_string(),
            api_name: api,
            display_name,
            description,
            hidden: e.hidden,
            icon: resolve(e.icon),
            icon_gray: resolve(e.icon_gray),
            earned: false,
            unlocked_at: None,
            source: "tenoke".to_string(),
            stat_current: None,
            stat_max: None,
            rarity_tier: 0,
            rarity_pct: None,
        });
    }
    list
}

/* ------------------------------------------------------------------ */
/* Binary VDF oficial de Steam                                        */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
pub enum BvdfVal {
    Map(HashMap<String, BvdfVal>),
    Str(String),
    I32(i32),
    F32(f32),
    U64(u64),
    Other,
}

impl BvdfVal {
    pub fn as_map(&self) -> Option<&HashMap<String, BvdfVal>> {
        match self {
            BvdfVal::Map(m) => Some(m),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            BvdfVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            BvdfVal::I32(n) => Some(*n as i64),
            BvdfVal::U64(n) => Some(*n as i64),
            _ => None,
        }
    }
}

fn read_cstr(data: &[u8], pos: &mut usize) -> Result<String> {
    let rel_end = data[*pos..]
        .iter()
        .position(|&b| b == 0)
        .context("cadena Binary VDF sin terminador")?;
    let s = String::from_utf8_lossy(&data[*pos..*pos + rel_end]).into_owned();
    *pos += rel_end + 1;
    Ok(s)
}

fn parse_bvdf_map(data: &[u8], pos: &mut usize, depth: usize) -> Result<HashMap<String, BvdfVal>> {
    if depth > 32 {
        bail!("Binary VDF demasiado profundo");
    }
    let mut map = HashMap::new();
    while *pos < data.len() {
        let tag = data[*pos];
        *pos += 1;
        if tag == 0x08 {
            return Ok(map);
        }
        let key = read_cstr(data, pos)?;
        let val = match tag {
            0x00 => BvdfVal::Map(parse_bvdf_map(data, pos, depth + 1)?),
            0x01 => BvdfVal::Str(read_cstr(data, pos)?),
            0x02 => {
                if *pos + 4 > data.len() {
                    bail!("Binary VDF truncado en i32");
                }
                let n = i32::from_le_bytes(data[*pos..*pos + 4].try_into().unwrap());
                *pos += 4;
                BvdfVal::I32(n)
            }
            0x03 => {
                if *pos + 4 > data.len() {
                    bail!("Binary VDF truncado en f32");
                }
                let f = f32::from_le_bytes(data[*pos..*pos + 4].try_into().unwrap());
                *pos += 4;
                BvdfVal::F32(f)
            }
            0x04 | 0x06 => {
                if *pos + 4 > data.len() {
                    bail!("Binary VDF truncado en u32");
                }
                let n = i32::from_le_bytes(data[*pos..*pos + 4].try_into().unwrap());
                *pos += 4;
                BvdfVal::I32(n)
            }
            0x05 => {
                // Wide string UTF-16 terminada en 0x0000
                let mut end = *pos;
                while end + 1 < data.len() && (data[end] != 0 || data[end + 1] != 0) {
                    end += 2;
                }
                *pos = (end + 2).min(data.len());
                BvdfVal::Other
            }
            0x07 | 0x0A => {
                if *pos + 8 > data.len() {
                    bail!("Binary VDF truncado en u64");
                }
                let n = u64::from_le_bytes(data[*pos..*pos + 8].try_into().unwrap());
                *pos += 8;
                BvdfVal::U64(n)
            }
            other => bail!("etiqueta Binary VDF desconocida: 0x{other:02x}"),
        };
        map.insert(key, val);
    }
    Ok(map)
}

/// Parsea un fichero Binary VDF completo (`UserGameStatsSchema_*.bin` o `UserGameStats_*.bin`).
pub fn parse_bvdf(bytes: &[u8]) -> Result<HashMap<String, BvdfVal>> {
    let mut pos = 0;
    parse_bvdf_map(bytes, &mut pos, 0)
}

/// Definicion de un bit de logro dentro de `UserGameStatsSchema_<appid>.bin`.
#[derive(Debug, Clone)]
pub struct SteamBitDef {
    pub stat_id: String,
    pub bit_id: u32,
    pub achievement: Achievement,
}

fn pick_lang_str(val: Option<&BvdfVal>) -> String {
    let Some(v) = val else { return String::new() };
    if let Some(s) = v.as_str() {
        return s.trim().to_string();
    }
    if let Some(m) = v.as_map() {
        for lang in ["spanish", "latam", "english"] {
            if let Some(s) = m.get(lang).and_then(|x| x.as_str()) {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
        }
        for (k, x) in m {
            if k != "token" {
                if let Some(s) = x.as_str() {
                    if !s.trim().is_empty() {
                        return s.trim().to_string();
                    }
                }
            }
        }
    }
    String::new()
}

/// Parsea `UserGameStatsSchema_<appid>.bin` -> `(Option<gamename>, Vec<SteamBitDef>)`.
pub fn parse_steam_schema_bin(app_id: &str, bytes: &[u8]) -> Result<(Option<String>, Vec<SteamBitDef>)> {
    let top = parse_bvdf(bytes)?;
    let root = top
        .get(app_id)
        .or_else(|| top.values().next())
        .and_then(|v| v.as_map())
        .context("schema binario de Steam sin nodo raiz")?;

    let gamename = root
        .get("gamename")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut defs = Vec::new();
    let Some(stats) = root.get("stats").and_then(|v| v.as_map()) else {
        return Ok((gamename, defs));
    };

    for (stat_id, sv) in stats {
        let Some(sm) = sv.as_map() else { continue };
        let is_ach = sm
            .get("type")
            .and_then(|v| v.as_str())
            .is_some_and(|t| t.eq_ignore_ascii_case("ACHIEVEMENTS"));
        if !is_ach {
            continue;
        }
        let Some(bits) = sm.get("bits").and_then(|v| v.as_map()) else { continue };
        for (bit_key, bv) in bits {
            let Ok(bit_id) = bit_key.parse::<u32>() else { continue };
            let Some(bm) = bv.as_map() else { continue };
            let api_name = bm
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if api_name.is_empty() {
                continue;
            }
            let disp = bm.get("display").and_then(|v| v.as_map());
            let display_name = {
                let s = pick_lang_str(disp.and_then(|d| d.get("name")));
                if s.is_empty() { api_name.clone() } else { s }
            };
            let description = pick_lang_str(disp.and_then(|d| d.get("desc")));
            let hidden = disp
                .and_then(|d| d.get("hidden"))
                .and_then(|v| match v {
                    BvdfVal::I32(n) => Some(*n != 0),
                    BvdfVal::Str(s) => Some(s == "1" || s.eq_ignore_ascii_case("true")),
                    _ => None,
                })
                .unwrap_or(false);
            let make_url = |key: &str| -> Option<String> {
                let f = disp?.get(key)?.as_str()?.trim();
                if f.is_empty() {
                    None
                } else if f.starts_with("http") {
                    Some(f.to_string())
                } else {
                    Some(format!(
                        "https://shared.fastly.steamstatic.com/community_assets/images/apps/{app_id}/{f}"
                    ))
                }
            };
            let icon = make_url("icon");
            let icon_gray = make_url("icon_gray").or_else(|| make_url("icongray"));

            defs.push(SteamBitDef {
                stat_id: stat_id.clone(),
                bit_id,
                achievement: Achievement {
                    app_id: app_id.to_string(),
                    api_name,
                    display_name,
                    description,
                    hidden,
                    icon,
                    icon_gray,
                    earned: false,
                    unlocked_at: None,
                    source: "steam".to_string(),
                    stat_current: None,
                    stat_max: None,
                    rarity_tier: 0,
                    rarity_pct: None,
                },
            });
        }
    }
    Ok((gamename, defs))
}

/// Parsea `UserGameStats_<account>_<appid>.bin` usando las definiciones de `SteamBitDef`.
pub fn parse_steam_user_stats_bin(
    bytes: &[u8],
    defs: &[SteamBitDef],
) -> Result<HashMap<String, (bool, Option<i64>)>> {
    let top = parse_bvdf(bytes)?;
    let mut out = HashMap::new();
    let Some(cache) = top.get("cache").and_then(|v| v.as_map()) else {
        return Ok(out);
    };
    let top_times = cache.get("AchievementTimes").and_then(|v| v.as_map());

    for def in defs {
        if def.bit_id >= 32 {
            continue;
        }
        let Some(stat_map) = cache.get(&def.stat_id).and_then(|v| v.as_map()) else {
            continue;
        };
        let mask = stat_map
            .get("data")
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as u32;
        if ((mask >> def.bit_id) & 1) != 0 {
            let bit_str = def.bit_id.to_string();
            let ts = stat_map
                .get("AchievementTimes")
                .and_then(|v| v.as_map())
                .and_then(|m| m.get(&bit_str))
                .and_then(|v| v.as_i64())
                .or_else(|| {
                    top_times
                        .and_then(|m| m.get(&bit_str))
                        .and_then(|v| v.as_i64())
                })
                .map(|t| (t as u32) as i64)
                .filter(|&t| t > 0);
            out.insert(def.achievement.api_name.clone(), (true, ts));
        }
    }
    Ok(out)
}
