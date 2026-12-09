//! Cliente de API publica de Steam para esquemas/iconos de logros (sin API key) e inyeccion
//! automatica de `steam_settings/achievements.json` para juegos Goldberg/GSE.

use super::Achievement;
use anyhow::{Context, Result};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn steam_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout(Duration::from_secs(20))
        .build()
}

/// Descarga el esquema oficial de logros y porcentajes globales desde
/// `IPlayerService/GetGameAchievements/v1/` (no requiere API key).
/// Devuelve `(logros, rarezas)` y rellena `icon`/`icon_gray` con rutas locales en `icon_cache_dir`
/// si se proporciona, o URLs de la CDN de Steam.
pub fn fetch_steam_game_achievements(
    app_id: &str,
    icon_cache_dir: Option<&Path>,
) -> Result<(Vec<Achievement>, Vec<(String, f32)>)> {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok((Vec::new(), Vec::new()));
    }
    let agent = steam_agent();
    let es = fetch_lang(&agent, app_id, "spanish")?;
    if es.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    // Si algun logro vino sin titulo localizado, consultar `english` como respaldo.
    let needs_en = es.iter().any(|x| x.localized_name.trim().is_empty());
    let en_map: std::collections::HashMap<String, SteamAchItem> = if needs_en {
        fetch_lang(&agent, app_id, "english")
            .unwrap_or_default()
            .into_iter()
            .map(|x| (x.internal_name.clone(), x))
            .collect()
    } else {
        Default::default()
    };

    let cache_app_dir = icon_cache_dir.map(|d| d.join(app_id));
    let mut list = Vec::with_capacity(es.len());
    let mut rarities = Vec::with_capacity(es.len());

    for item in es {
        let fallback = en_map.get(&item.internal_name);
        let display_name = {
            let s = item.localized_name.trim();
            if !s.is_empty() {
                s.to_string()
            } else if let Some(fb) = fallback.map(|f| f.localized_name.trim()).filter(|s| !s.is_empty()) {
                fb.to_string()
            } else {
                item.internal_name.clone()
            }
        };
        let description = {
            let s = item.localized_desc.trim();
            if !s.is_empty() {
                s.to_string()
            } else if let Some(fb) = fallback.map(|f| f.localized_desc.trim()).filter(|s| !s.is_empty()) {
                fb.to_string()
            } else {
                String::new()
            }
        };

        let pct = item
            .player_percent_unlocked
            .as_deref()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|p| p.is_finite() && (0.0..=100.0).contains(p));
        if let Some(p) = pct {
            rarities.push((item.internal_name.clone(), p));
        }

        let resolve_icon = |fname: &str| -> Option<String> {
            let clean = fname.trim();
            if clean.is_empty() {
                return None;
            }
            if clean.starts_with("http://") || clean.starts_with("https://") {
                return Some(clean.to_string());
            }
            if let Some(ref dir) = cache_app_dir {
                Some(dir.join(clean).to_string_lossy().into_owned())
            } else {
                Some(format!(
                    "https://shared.fastly.steamstatic.com/community_assets/images/apps/{app_id}/{clean}"
                ))
            }
        };

        list.push(Achievement {
            app_id: app_id.to_string(),
            api_name: item.internal_name,
            display_name,
            description,
            hidden: item.hidden,
            icon: resolve_icon(&item.icon),
            icon_gray: resolve_icon(&item.icon_gray),
            earned: false,
            unlocked_at: None,
            source: "steam_api".to_string(),
            stat_current: None,
            stat_max: None,
            rarity_tier: pct.map(super::rarity_tier_for).unwrap_or(0),
            rarity_pct: pct,
        });
    }

    if let Some(ref dir) = cache_app_dir {
        download_icons_to_dir(&agent, app_id, &list, dir);
    }

    Ok((list, rarities))
}

#[derive(Debug, Default)]
pub(crate) struct SteamAchItem {
    pub(crate) internal_name: String,
    localized_name: String,
    localized_desc: String,
    icon: String,
    icon_gray: String,
    hidden: bool,
    player_percent_unlocked: Option<String>,
}

fn fetch_lang(agent: &ureq::Agent, app_id: &str, lang: &str) -> Result<Vec<SteamAchItem>> {
    let url = format!(
        "https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/?appid={app_id}&language={lang}"
    );
    let resp = match agent.get(&url).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, _)) if (400..500).contains(&code) && code != 404 && code != 429 => {
            return Ok(Vec::new());
        }
        Err(e) => return Err(anyhow::anyhow!(e)),
    };
    let mut body = String::new();
    std::io::Read::read_to_string(&mut resp.into_reader().take(6_000_000), &mut body)
        .context("leyendo respuesta GetGameAchievements")?;
    parse_get_game_achievements_json(&body)
}

/// Parsea la respuesta JSON de `IPlayerService/GetGameAchievements/v1/`.
pub(crate) fn parse_get_game_achievements_json(text: &str) -> Result<Vec<SteamAchItem>> {
    let v: serde_json::Value = serde_json::from_str(text).context("JSON invalido en GetGameAchievements")?;
    let Some(arr) = v.pointer("/response/achievements").and_then(|a| a.as_array()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for e in arr {
        let internal_name = e
            .get("internal_name")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        if internal_name.is_empty() {
            continue;
        }
        let localized_name = e
            .get("localized_name")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let localized_desc = e
            .get("localized_desc")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let icon = e
            .get("icon")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let icon_gray = e
            .get("icon_gray")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let hidden = e.get("hidden").and_then(|x| x.as_bool()).unwrap_or(false);
        let pct_str = match e.get("player_percent_unlocked") {
            Some(serde_json::Value::String(s)) => Some(s.clone()),
            Some(serde_json::Value::Number(n)) => Some(n.to_string()),
            _ => None,
        };
        out.push(SteamAchItem {
            internal_name,
            localized_name,
            localized_desc,
            icon,
            icon_gray,
            hidden,
            player_percent_unlocked: pct_str,
        });
    }
    Ok(out)
}

/// Consulta el nombre oficial en Steam Store (`appdetails?filters=basic`) para emparejar juegos `captures`
/// con sus carpetas de emulador.
pub fn fetch_steam_app_name(app_id: &str) -> Result<Option<String>> {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(None);
    }
    let agent = steam_agent();
    let url = format!("https://store.steampowered.com/api/appdetails?appids={app_id}&filters=basic");
    let resp = match agent.get(&url).call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, _)) if (400..500).contains(&code) && code != 429 => return Ok(None),
        Err(e) => return Err(anyhow::anyhow!(e)),
    };
    let mut body = String::new();
    std::io::Read::read_to_string(&mut resp.into_reader().take(2_000_000), &mut body)?;
    let v: serde_json::Value = serde_json::from_str(&body)?;
    let entry = v.get(app_id);
    let ok = entry.and_then(|e| e.get("success")).and_then(|s| s.as_bool()).unwrap_or(false);
    if !ok {
        return Ok(None);
    }
    Ok(entry
        .and_then(|e| e.get("data"))
        .and_then(|d| d.get("name"))
        .and_then(|n| n.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty()))
}

fn icon_filename_from_ref(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    let name = Path::new(trimmed)
        .file_name()
        .and_then(|n| n.to_str())?
        .trim();
    let stem = Path::new(name).file_stem().and_then(|x| x.to_str()).unwrap_or("");
    if stem.len() == 40 && stem.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(name.to_string())
    } else {
        None
    }
}

/// Descarga los iconos `<sha1>.jpg` que falten en `dir` desde la CDN de Steam.
pub fn download_icons_to_dir(
    agent: &ureq::Agent,
    app_id: &str,
    list: &[Achievement],
    dir: &Path,
) {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return;
    }
    let mut names: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for a in list {
        for raw in [a.icon.as_deref(), a.icon_gray.as_deref()].into_iter().flatten() {
            if let Some(fname) = icon_filename_from_ref(raw) {
                if seen.insert(fname.to_ascii_lowercase()) && !dir.join(&fname).is_file() {
                    names.push(fname);
                }
            }
        }
    }
    if names.is_empty() {
        return;
    }
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let chunk = names.len().div_ceil(8).max(1);
    std::thread::scope(|sc| {
        for part in names.chunks(chunk) {
            sc.spawn(move || {
                for fname in part {
                    let target = dir.join(fname);
                    if target.is_file() {
                        continue;
                    }
                    let url = format!(
                        "https://shared.fastly.steamstatic.com/community_assets/images/apps/{app_id}/{fname}"
                    );
                    if let Ok(resp) = agent.get(&url).call() {
                        let mut bytes = Vec::new();
                        if std::io::Read::read_to_end(&mut resp.into_reader().take(2_000_000), &mut bytes).is_ok()
                            && !bytes.is_empty()
                        {
                            let tmp = target.with_extension("part");
                            if fs::write(&tmp, &bytes).is_ok() {
                                let _ = fs::rename(&tmp, &target);
                            }
                        }
                    }
                }
            });
        }
    });
}

/// Genera `achievements.json` en formato Goldberg/GSE dentro de `settings_dir` (solo si aun no existe),
/// junto con `achievement_images/<sha1>.jpg` descargados de Steam para que el emulador registre logros en disco.
pub fn write_gse_schema_if_missing(
    settings_dir: &Path,
    app_id: &str,
    list: &[Achievement],
) -> Result<bool> {
    if list.is_empty() {
        return Ok(false);
    }
    // Comprobar de forma insensible a mayusculas si ya existe un achievements.json valido
    if let Ok(rd) = fs::read_dir(settings_dir) {
        for e in rd.flatten() {
            if e.file_name()
                .to_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("achievements.json"))
            {
                if e.metadata().is_ok_and(|m| m.len() > 2) {
                    return Ok(false);
                }
            }
        }
    }

    fs::create_dir_all(settings_dir)?;
    let img_dir = settings_dir.join("achievement_images");
    let agent = steam_agent();
    download_icons_to_dir(&agent, app_id, list, &img_dir);

    let payload: Vec<serde_json::Value> = list
        .iter()
        .map(|a| {
            let ico = a
                .icon
                .as_deref()
                .and_then(icon_filename_from_ref)
                .map(|f| format!("achievement_images/{f}"))
                .unwrap_or_default();
            let ico_gray = a
                .icon_gray
                .as_deref()
                .and_then(icon_filename_from_ref)
                .map(|f| format!("achievement_images/{f}"))
                .unwrap_or_else(|| ico.clone());
            serde_json::json!({
                "name": a.api_name,
                "displayName": a.display_name,
                "description": a.description,
                "hidden": if a.hidden { 1 } else { 0 },
                "icon": ico,
                "icongray": ico_gray,
            })
        })
        .collect();

    let json_bytes = serde_json::to_vec_pretty(&payload)?;
    let target = settings_dir.join("achievements.json");
    let tmp = settings_dir.join("achievements.json.tmp");
    fs::write(&tmp, json_bytes)?;
    fs::rename(&tmp, &target)?;
    Ok(true)
}

/// Busca iconos `<sha1>.jpg` que falten en `list` (cuando usan rutas locales) y los descarga si no existen.
pub fn ensure_cached_icons(app_id: &str, cache_dir: &Path, list: &mut [Achievement]) {
    let dir = cache_dir.join(app_id);
    let agent = steam_agent();
    download_icons_to_dir(&agent, app_id, list, &dir);
    for a in list {
        for slot in [&mut a.icon, &mut a.icon_gray] {
            if let Some(ref val) = *slot {
                if val.starts_with("http://") || val.starts_with("https://") {
                    if let Some(fname) = icon_filename_from_ref(val) {
                        let local = dir.join(&fname);
                        if local.is_file() {
                            *slot = Some(local.to_string_lossy().into_owned());
                        }
                    }
                } else if !val.starts_with("data:") {
                    let p = PathBuf::from(val);
                    if !p.is_file() {
                        if let Some(fname) = icon_filename_from_ref(val) {
                            let local = dir.join(&fname);
                            if local.is_file() {
                                *slot = Some(local.to_string_lossy().into_owned());
                            }
                        }
                    }
                }
            }
        }
    }
}
