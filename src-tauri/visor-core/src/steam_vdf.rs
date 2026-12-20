//! Utilidades puras para leer y ajustar `localconfig.vdf` de Steam por juego (sin Tauri).
//!
//! Cuando un juego oficial de Steam opta por Steam Input (mascara `Opted-in Controller Mask`),
//! Steam intercepta incluso un mando Xbox 360 virtual de `VisorNexusEngine` (`045e:028e`),
//! reserva el slot XInput 0 y carga mapeos sin XInput (`Controller 0 mapping uses xinput : false`),
//! dejando el juego sin mando. Ademas, la overlay de Steam compite con la de Visor.
//!
//! Este modulo aplica los equivalentes por juego de la interfaz de Steam:
//! - `UserLocalConfigStore > apps > <app_id> > "UseSteamControllerConfig" "0"` (desactivar Steam Input)
//! - `UserLocalConfigStore > Software > Valve > Steam > apps > <app_id> > "OverlayAppEnable" "0"` (desactivar overlay)
//!
//! Respeta los cambios manuales del usuario: solo escribe `"UseSteamControllerConfig" "0"` cuando falta
//! o esta en `"1"` (automatico), nunca si el usuario lo forzo a `"2"`; y solo escribe `"OverlayAppEnable" "0"`
//! cuando falta.

use std::fs;
use std::path::{Path, PathBuf};

const STEAM_ID64_BASE: u64 = 76_561_197_960_265_728;

/// Convierte un SteamID64 (`76561198308496942`) al AccountID32 de la carpeta `userdata/<id>` (`348231214`).
pub fn steam_id64_to_account_id(raw: &str) -> Option<String> {
    let id: u64 = raw.trim().parse().ok()?;
    id.checked_sub(STEAM_ID64_BASE).filter(|&a| a > 0).map(|a| a.to_string())
}

/// Lee `config/loginusers.vdf` y devuelve los AccountID32 ordenados por prioridad (`MostRecent "1"` primero,
/// luego por `Timestamp` descendente).
pub fn parse_account_ids_from_loginusers(txt: &str) -> Vec<String> {
    let mut users: Vec<(bool, u64, String)> = Vec::new();
    let lines: Vec<&str> = txt.lines().collect();
    let mut depth = 0usize;
    let mut cur_id: Option<String> = None;
    let mut cur_recent = false;
    let mut cur_ts: u64 = 0;

    let mut i = 0;
    while i < lines.len() {
        let s = lines[i].trim();
        if depth == 1 && is_quoted_key_only(s) {
            let key = unquote(s);
            if i + 1 < lines.len() && lines[i + 1].trim() == "{" {
                cur_id = steam_id64_to_account_id(key);
                cur_recent = false;
                cur_ts = 0;
            }
        } else if s == "{" {
            depth += 1;
        } else if s == "}" {
            if depth == 2 {
                if let Some(acct) = cur_id.take() {
                    users.push((cur_recent, cur_ts, acct));
                }
            }
            depth = depth.saturating_sub(1);
        } else if depth == 2 && cur_id.is_some() {
            if let Some((k, v)) = parse_kv(s) {
                if k.eq_ignore_ascii_case("MostRecent") {
                    cur_recent = v == "1";
                } else if k.eq_ignore_ascii_case("Timestamp") {
                    cur_ts = v.parse().unwrap_or(0);
                }
            }
        }
        i += 1;
    }

    users.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    users.into_iter().map(|(_, _, id)| id).collect()
}

/// Devuelve los ficheros `userdata/<id>/config/localconfig.vdf` candidatos, poniendo primero el usuario activo
/// segun `config/loginusers.vdf`.
pub fn find_localconfig_paths(steam_root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let userdata = steam_root.join("userdata");
    if !userdata.is_dir() {
        return out;
    }
    let loginusers = steam_root.join("config").join("loginusers.vdf");
    if let Ok(txt) = fs::read_to_string(&loginusers) {
        for acct in parse_account_ids_from_loginusers(&txt) {
            let p = userdata.join(&acct).join("config").join("localconfig.vdf");
            if p.is_file() && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    if out.is_empty() {
        if let Ok(entries) = fs::read_dir(&userdata) {
            let mut found: Vec<PathBuf> = entries
                .filter_map(|e| e.ok())
                .map(|e| e.path().join("config").join("localconfig.vdf"))
                .filter(|p| p.is_file())
                .collect();
            found.sort();
            out.extend(found);
        }
    }
    out
}

/// Devuelve `true` si `txt` tiene llaves `{}` perfectamente balanceadas.
pub fn validate_vdf_braces(txt: &str) -> Result<(), String> {
    let mut depth: isize = 0;
    for (idx, line) in txt.lines().enumerate() {
        let s = line.trim();
        if s == "{" {
            depth += 1;
        } else if s == "}" {
            depth -= 1;
            if depth < 0 {
                return Err(format!("VDF invalido: llave de cierre inesperada en linea {}", idx + 1));
            }
        }
    }
    if depth != 0 {
        return Err(format!("VDF invalido: llaves sin cerrar (balance {depth})"));
    }
    Ok(())
}

/// Ajusta `localconfig.vdf` para `app_id`:
/// - `Ok(None)` si no hace falta cambiar nada (idempotente o el usuario forzo otro valor manualmente).
/// - `Ok(Some(nuevo_texto))` si se desactivo Steam Input y/o la overlay para este `app_id`.
pub fn patch_localconfig_vdf(txt: &str, app_id: &str) -> Result<Option<String>, String> {
    let app_id = app_id.trim();
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("AppID de Steam no valido: {app_id}"));
    }
    validate_vdf_braces(txt)?;

    let nl = if txt.contains("\r\n") { "\r\n" } else { "\n" };
    let trailing_nl = txt.ends_with('\n');
    let mut lines: Vec<String> = txt.lines().map(|l| l.to_string()).collect();

    let mut depth = 0usize;
    let mut stack: Vec<(usize, String)> = Vec::new();

    let mut root_apps_end: Option<usize> = None;
    let mut root_app_open: Option<usize> = None;
    let mut root_use_sc_line: Option<(usize, String)> = None;

    let mut sw_apps_end: Option<usize> = None;
    let mut sw_app_open: Option<usize> = None;
    let mut sw_overlay_present = false;

    for (i, line) in lines.iter().enumerate() {
        let s = line.trim();
        if is_quoted_key_only(s) && i + 1 < lines.len() && lines[i + 1].trim() == "{" {
            let key = unquote(s).to_string();
            stack.push((depth, key));
            let path = stack_path(&stack);
            if path_eq(&path, &["UserLocalConfigStore", "apps", app_id]) {
                root_app_open = Some(i + 1);
            } else if path_eq(&path, &["UserLocalConfigStore", "Software", "Valve", "Steam", "apps", app_id]) {
                sw_app_open = Some(i + 1);
            }
        } else if s == "{" {
            depth += 1;
        } else if s == "}" {
            if let Some(&(top_depth, ref top_key)) = stack.last() {
                if depth == top_depth + 1 {
                    let path = stack_path(&stack);
                    if top_key.eq_ignore_ascii_case("apps") && path_eq(&path, &["UserLocalConfigStore", "apps"]) {
                        root_apps_end = Some(i);
                    } else if top_key.eq_ignore_ascii_case("apps")
                        && path_eq(&path, &["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"])
                    {
                        sw_apps_end = Some(i);
                    }
                }
            }
            depth = depth.saturating_sub(1);
            while stack.last().is_some_and(|(d, _)| *d >= depth) {
                stack.pop();
            }
        } else if let Some((k, v)) = parse_kv(s) {
            let path = stack_path(&stack);
            if path_eq(&path, &["UserLocalConfigStore", "apps", app_id])
                && k.eq_ignore_ascii_case("UseSteamControllerConfig")
            {
                root_use_sc_line = Some((i, v.to_string()));
            } else if path_eq(&path, &["UserLocalConfigStore", "Software", "Valve", "Steam", "apps", app_id])
                && k.eq_ignore_ascii_case("OverlayAppEnable")
            {
                sw_overlay_present = true;
            }
        }
    }

    // Lista de operaciones (indice_linea, es_reemplazo, nuevas_lineas) aplicadas de abajo arriba.
    let mut edits: Vec<(usize, bool, Vec<String>)> = Vec::new();

    if let Some((line_idx, val)) = root_use_sc_line {
        // Solo cambiamos "1" (automatico). Respetamos "0" (ya ok) y "2" (forzado por el usuario).
        if val == "1" {
            let indent = leading_ws(&lines[line_idx]);
            edits.push((line_idx, true, vec![format!("{indent}\"UseSteamControllerConfig\"\t\t\"0\"")]));
        }
    } else if let Some(open_idx) = root_app_open {
        let indent = format!("{}\t", leading_ws(&lines[open_idx]));
        edits.push((open_idx + 1, false, vec![format!("{indent}\"UseSteamControllerConfig\"\t\t\"0\"")]));
    } else if let Some(end_idx) = root_apps_end {
        let base_indent = leading_ws(&lines[end_idx]);
        let app_indent = format!("{base_indent}\t");
        let kv_indent = format!("{app_indent}\t");
        edits.push((
            end_idx,
            false,
            vec![
                format!("{app_indent}\"{app_id}\""),
                format!("{app_indent}{{"),
                format!("{kv_indent}\"UseSteamControllerConfig\"\t\t\"0\""),
                format!("{kv_indent}\"SteamControllerRumble\"\t\t\"-1\""),
                format!("{kv_indent}\"SteamControllerRumbleIntensity\"\t\t\"320\""),
                format!("{app_indent}}}"),
            ],
        ));
    }

    if !sw_overlay_present {
        if let Some(open_idx) = sw_app_open {
            let indent = format!("{}\t", leading_ws(&lines[open_idx]));
            edits.push((open_idx + 1, false, vec![format!("{indent}\"OverlayAppEnable\"\t\t\"0\"")]));
        } else if let Some(end_idx) = sw_apps_end {
            let base_indent = leading_ws(&lines[end_idx]);
            let app_indent = format!("{base_indent}\t");
            let kv_indent = format!("{app_indent}\t");
            edits.push((
                end_idx,
                false,
                vec![
                    format!("{app_indent}\"{app_id}\""),
                    format!("{app_indent}{{"),
                    format!("{kv_indent}\"OverlayAppEnable\"\t\t\"0\""),
                    format!("{app_indent}}}"),
                ],
            ));
        }
    }

    if edits.is_empty() {
        return Ok(None);
    }

    edits.sort_by(|a, b| b.0.cmp(&a.0));
    for (idx, replace, new_lines) in edits {
        if replace {
            lines.splice(idx..=idx, new_lines);
        } else {
            lines.splice(idx..idx, new_lines);
        }
    }

    let mut out = lines.join(nl);
    if trailing_nl {
        out.push_str(nl);
    }
    validate_vdf_braces(&out)?;
    Ok(Some(out))
}

/// Comprueba (solo lectura) si `localconfig` necesita parche para `app_id`.
pub fn localconfig_needs_patch(localconfig: &Path, app_id: &str) -> Result<bool, String> {
    let txt = fs::read_to_string(localconfig).map_err(|e| format!("No se pudo leer {}: {e}", localconfig.display()))?;
    Ok(patch_localconfig_vdf(&txt, app_id)?.is_some())
}

/// Escribe `localconfig.vdf` de forma atomica si hace falta parchear `app_id`.
/// Crea una copia de seguridad `.bak-visor` la primera vez. Devuelve `true` si se modifico.
pub fn ensure_localconfig_steam_safe(localconfig: &Path, app_id: &str) -> Result<bool, String> {
    let txt = fs::read_to_string(localconfig).map_err(|e| format!("No se pudo leer {}: {e}", localconfig.display()))?;
    let Some(patched) = patch_localconfig_vdf(&txt, app_id)? else {
        return Ok(false);
    };
    let bak = localconfig.with_extension("vdf.bak-visor");
    if !bak.exists() {
        let _ = fs::copy(localconfig, &bak);
    }
    let tmp = localconfig.with_extension("vdf.visor-tmp");
    fs::write(&tmp, patched.as_bytes()).map_err(|e| format!("No se pudo escribir {}: {e}", tmp.display()))?;
    if let Err(e) = fs::rename(&tmp, localconfig) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("No se pudo reemplazar {}: {e}", localconfig.display()));
    }
    Ok(true)
}

fn is_quoted_key_only(s: &str) -> bool {
    s.len() >= 2 && s.starts_with('"') && s.ends_with('"') && s[1..s.len() - 1].chars().all(|c| c != '"')
}

fn unquote(s: &str) -> &str {
    s.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(s)
}

fn parse_kv(s: &str) -> Option<(&str, &str)> {
    let rest = s.strip_prefix('"')?;
    let end_k = rest.find('"')?;
    let k = &rest[..end_k];
    let after_k = rest[end_k + 1..].trim_start();
    let rest_v = after_k.strip_prefix('"')?;
    let end_v = rest_v.find('"')?;
    let v = &rest_v[..end_v];
    Some((k, v))
}

fn stack_path(stack: &[(usize, String)]) -> Vec<&str> {
    stack.iter().map(|(_, k)| k.as_str()).collect()
}

fn path_eq(actual: &[&str], expected: &[&str]) -> bool {
    actual.len() == expected.len() && actual.iter().zip(expected).all(|(a, b)| a.eq_ignore_ascii_case(b))
}

fn leading_ws(line: &str) -> &str {
    let end = line.len() - line.trim_start().len();
    &line[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_VDF: &str = concat!(
        "\"UserLocalConfigStore\"\n",
        "{\n",
        "\t\"Software\"\n",
        "\t{\n",
        "\t\t\"Valve\"\n",
        "\t\t{\n",
        "\t\t\t\"Steam\"\n",
        "\t\t\t{\n",
        "\t\t\t\t\"apps\"\n",
        "\t\t\t\t{\n",
        "\t\t\t\t\t\"4379410\"\n",
        "\t\t\t\t\t{\n",
        "\t\t\t\t\t\t\"4379410_eula_0\"\t\t\"1\"\n",
        "\t\t\t\t\t}\n",
        "\t\t\t\t}\n",
        "\t\t\t}\n",
        "\t\t}\n",
        "\t}\n",
        "\t\"apps\"\n",
        "\t{\n",
        "\t\t\"413080\"\n",
        "\t\t{\n",
        "\t\t\t\"UseSteamControllerConfig\"\t\t\"2\"\n",
        "\t\t}\n",
        "\t}\n",
        "}\n",
    );

    #[test]
    fn loginusers_prefers_most_recent() {
        let lu = concat!(
            "\"users\"\n{\n",
            "\t\"76561198000000001\"\n\t{\n",
            "\t\t\"MostRecent\"\t\t\"0\"\n",
            "\t\t\"Timestamp\"\t\t\"100\"\n",
            "\t}\n",
            "\t\"76561198308496942\"\n\t{\n",
            "\t\t\"MostRecent\"\t\t\"1\"\n",
            "\t\t\"Timestamp\"\t\t\"50\"\n",
            "\t}\n",
            "}\n",
        );
        assert_eq!(parse_account_ids_from_loginusers(lu), vec!["348231214", "39734273"]);
    }

    #[test]
    fn patches_existing_sw_app_and_creates_root_app_block() {
        let patched = patch_localconfig_vdf(SAMPLE_VDF, "4379410").unwrap().unwrap();
        assert!(patched.contains("\"OverlayAppEnable\"\t\t\"0\""));
        assert!(patched.contains("\"4379410\"\n\t\t{\n\t\t\t\"UseSteamControllerConfig\"\t\t\"0\""));
        assert!(patched.contains("\"SteamControllerRumble\"\t\t\"-1\""));
        assert!(patched.contains("\"SteamControllerRumbleIntensity\"\t\t\"320\""));
        assert!(validate_vdf_braces(&patched).is_ok());
        // Segunda pasada: idempotente.
        assert_eq!(patch_localconfig_vdf(&patched, "4379410").unwrap(), None);
    }

    #[test]
    fn creates_both_blocks_for_new_game_and_preserves_crlf() {
        let crlf = SAMPLE_VDF.replace('\n', "\r\n");
        let patched = patch_localconfig_vdf(&crlf, "999999").unwrap().unwrap();
        assert!(patched.contains("\r\n"));
        assert!(!patched.replace("\r\n", "").contains('\n'));
        assert!(patched.contains("\t\t\t\t\t\"999999\"\r\n\t\t\t\t\t{\r\n\t\t\t\t\t\t\"OverlayAppEnable\"\t\t\"0\"\r\n\t\t\t\t\t}"));
        assert!(patched.contains("\t\t\"999999\"\r\n\t\t{\r\n\t\t\t\"UseSteamControllerConfig\"\t\t\"0\""));
        assert_eq!(patch_localconfig_vdf(&patched, "999999").unwrap(), None);
    }

    #[test]
    fn respects_explicit_user_overrides() {
        let vdf = concat!(
            "\"UserLocalConfigStore\"\n",
            "{\n",
            "\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n",
            "\t\t\t\t\t\"123\"\n\t\t\t\t\t{\n",
            "\t\t\t\t\t\t\"OverlayAppEnable\"\t\t\"1\"\n",
            "\t\t\t\t\t}\n",
            "\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n",
            "\t\"apps\"\n\t{\n",
            "\t\t\"123\"\n\t\t{\n",
            "\t\t\t\"UseSteamControllerConfig\"\t\t\"2\"\n",
            "\t\t}\n",
            "\t}\n",
            "}\n",
        );
        assert_eq!(patch_localconfig_vdf(vdf, "123").unwrap(), None);
    }

    #[test]
    fn upgrades_default_steam_input_1_to_0() {
        let vdf = SAMPLE_VDF.replace("\"413080\"\n\t\t{\n\t\t\t\"UseSteamControllerConfig\"\t\t\"2\"", "\"413080\"\n\t\t{\n\t\t\t\"UseSteamControllerConfig\"\t\t\"1\"");
        let patched = patch_localconfig_vdf(&vdf, "413080").unwrap().unwrap();
        assert!(patched.contains("\"UseSteamControllerConfig\"\t\t\"0\""));
        assert!(patched.contains("\"OverlayAppEnable\"\t\t\"0\""));
    }

    #[test]
    fn rejects_invalid_appid_and_unbalanced_vdf() {
        assert!(patch_localconfig_vdf(SAMPLE_VDF, "abc").is_err());
        assert!(patch_localconfig_vdf("\"UserLocalConfigStore\"\n{\n", "4379410").is_err());
    }
}
