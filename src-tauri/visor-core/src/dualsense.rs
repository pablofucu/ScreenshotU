//! Detector de compatibilidad DualSense nativo en 3 capas y modos por defecto por categoría (MDM-7).
//!
//! Regla fija respetada: las categorías de la biblioteca nunca se renombran, fusionan ni alteran;
//! este módulo solo clasifica de solo lectura cómo configurar el mando para cada categoría existente.

use crate::userdata::{PadMode, PadPref};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// Tipo funcional de categoría para los valores por defecto del mando (solo lectura).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CategoryPadKind {
    /// Juegos PC: Auto / DualSense (Nativo directo si compatible; si no, Inmersivo + Audio Haptics Mix 58%).
    PcGames,
    /// Switch / Emuladores: Mando + Giroscopio DSU/Cemuhook + Audio Haptics moderado.
    SwitchEmulators,
    /// Novelas visuales (no japonesas): Modo Ratón / Lectura (`Visor-Lectura`), sin Audio Haptics ni gatillos.
    VisualNovels,
    /// Novelas japonesas (`jvn`): Modo Ratón / Lectura JP (`Visor-Lectura-JP`) con atajos de estudio en cruceta/R1/L3/R3.
    JapaneseNovels,
}

impl CategoryPadKind {
    /// Clasifica una categoría existente sin tocar su nombre ni estructura.
    pub fn from_platform(id: &str, name: &str, kind: &str) -> Self {
        let joined = format!("{} {} {}", id, name, kind).to_ascii_lowercase();
        if id.eq_ignore_ascii_case("jvn")
            || id.eq_ignore_ascii_case("jp")
            || kind.eq_ignore_ascii_case("jvn")
            || kind.eq_ignore_ascii_case("jp")
            || joined.contains("japones")
            || joined.contains("japonés")
        {
            return CategoryPadKind::JapaneseNovels;
        }
        if joined.contains("novela")
            || joined.contains("visual")
            || joined.contains("lectura")
            || joined.contains("vn")
            || joined.contains("libro")
            || joined.contains("manga")
        {
            return CategoryPadKind::VisualNovels;
        }
        if joined.contains("switch")
            || joined.contains("nintendo")
            || joined.contains("wii")
            || joined.contains("3ds")
            || joined.contains("gamecube")
            || joined.contains("emul")
            || joined.contains("yuzu")
            || joined.contains("ryujinx")
            || joined.contains("cemu")
            || joined.contains("dolphin")
        {
            return CategoryPadKind::SwitchEmulators;
        }
        CategoryPadKind::PcGames
    }
}

/// Resultado de Capa 1 (escáner local de binarios/DLLs en la carpeta del juego, offline Día 1).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LocalBinaryScan {
    pub scanned: bool,
    pub native_sdk: bool,
    pub sdl_hidapi: bool,
    pub dsx_mod: bool,
    pub hid_marker: bool,
    pub signals: Vec<String>,
}

/// Resultado de Capa 2 (consulta online cacheada de PCGamingWiki / Steam Store).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OnlineDualSenseMeta {
    pub native_dualsense: bool,
    pub adaptive_triggers: bool,
    pub haptic_feedback: bool,
    pub light_bar: bool,
    pub wireless_support: bool,
    pub source: String,
    pub checked_at_ms: i64,
}

/// Informe completo de detección en 3 capas para un título.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DualSenseDetectionReport {
    pub game_id: String,
    pub category_kind: Option<CategoryPadKind>,
    pub layer1: LocalBinaryScan,
    pub layer2: Option<OnlineDualSenseMeta>,
    pub layer3_override: Option<PadMode>,
    /// Veredicto combinado de las capas 1 y 2 (sin contar sobreescritura manual).
    pub native_supported: bool,
    pub confidence: String, // "high" | "medium" | "low" | "unknown"
    pub summary: String,
}

/// Plan efectivo resuelto al lanzar un juego o al previsualizar en `GameSettings`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EffectivePadPlan {
    pub mode: PadMode,
    pub profile_name: String,
    pub audio_haptics_enabled: bool,
    pub audio_haptics_mix_pct: u8,
    pub triggers_enabled: bool,
    pub gyro_dsu_enabled: bool,
    pub reading_mouse_mode: bool,
    pub reason: String,
}

/// Escáner local Capa 1 (offline, Día 1): busca DLLs del SDK PlayStation PC, SDL2/SDL3 HIDAPI y mods DSX.
pub fn scan_game_dir_layer1(root: &Path) -> LocalBinaryScan {
    let mut out = LocalBinaryScan::default();
    if !root.exists() {
        return out;
    }
    let dir = if root.is_file() {
        root.parent().unwrap_or(root)
    } else {
        root
    };
    out.scanned = true;
    walk_layer1(dir, 0, 4, &mut out);
    out.signals.sort();
    out.signals.dedup();
    out
}

fn walk_layer1(dir: &Path, depth: usize, max_depth: usize, out: &mut LocalBinaryScan) {
    if depth > max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if path.is_dir() {
            if matches!(
                name.as_str(),
                "node_modules" | ".git" | "__pycache__" | "saves" | "screenshots" | "logs"
            ) {
                continue;
            }
            if name.contains("dualsense") || name == "dsx" {
                out.dsx_mod = true;
                out.signals.push(format!("Carpeta {name}"));
            }
            walk_layer1(&path, depth + 1, max_depth, out);
            continue;
        }

        if name == "libscepad.dll"
            || name == "scepad.dll"
            || name.starts_with("playstationpc") && name.ends_with(".dll")
            || (name.starts_with("dualsense") && name.ends_with(".dll"))
            || name == "libpad.dll"
        {
            out.native_sdk = true;
            out.signals.push(format!("SDK nativo: {name}"));
        } else if name == "sdl2.dll" || name == "sdl3.dll" {
            out.sdl_hidapi = true;
            out.signals.push(format!("HIDAPI: {name}"));
        } else if (name.contains("dsx") || name.contains("adaptivetrigger"))
            && (name.ends_with(".dll") || name.ends_with(".asi") || name.ends_with(".json"))
        {
            out.dsx_mod = true;
            out.signals.push(format!("Mod DSX: {name}"));
        } else if (name.ends_with(".cfg") || name.ends_with(".ini") || name.ends_with(".json"))
            && entry.metadata().map(|m| m.len() <= 131_072).unwrap_or(false)
        {
            if let Ok(txt) = fs::read_to_string(&path) {
                let up = txt.to_ascii_uppercase();
                if up.contains("054C:0CE6") || up.contains("054C:0DF2") || up.contains("054C_0CE6") {
                    out.hid_marker = true;
                    out.signals.push(format!("HID DualSense en {name}"));
                }
            }
        }
    }
}

/// Combina Capa 1, Capa 2 y Capa 3 en un informe legible.
pub fn build_detection_report(
    game_id: &str,
    category_kind: CategoryPadKind,
    layer1: LocalBinaryScan,
    layer2: Option<OnlineDualSenseMeta>,
    user_pref: Option<&PadPref>,
) -> DualSenseDetectionReport {
    let layer3_override = user_pref
        .map(|p| p.mode)
        .filter(|m| *m != PadMode::Auto);

    let l2_native = layer2.as_ref().map(|m| m.native_dualsense).unwrap_or(false);
    let native_supported = layer1.native_sdk || layer1.hid_marker || l2_native;

    let (confidence, summary) = if layer1.native_sdk || layer1.hid_marker {
        (
            "high".to_string(),
            format!(
                "DualSense nativo detectado en local ({})",
                layer1.signals.first().cloned().unwrap_or_else(|| "SDK PS5".into())
            ),
        )
    } else if l2_native {
        let m = layer2.as_ref().unwrap();
        let mut feats = Vec::new();
        if m.adaptive_triggers {
            feats.push("gatillos");
        }
        if m.haptic_feedback {
            feats.push("háptica HD");
        }
        if m.light_bar {
            feats.push("barra de luz");
        }
        let extra = if feats.is_empty() {
            String::new()
        } else {
            format!(" ({})", feats.join(", "))
        };
        (
            "high".to_string(),
            format!("DualSense nativo verificado en {}{}", m.source, extra),
        )
    } else if layer1.dsx_mod {
        (
            "medium".to_string(),
            "Mod DSX detectado: recomendado modo PlayStation / DSX".to_string(),
        )
    } else if layer1.sdl_hidapi {
        (
            "medium".to_string(),
            "Usa SDL2/SDL3 HIDAPI (posible soporte PS5; modo Inmersivo o Nativo)".to_string(),
        )
    } else if layer1.scanned {
        (
            "low".to_string(),
            "Sin SDK DualSense nativo detectado; modo Inmersivo recomendado".to_string(),
        )
    } else {
        ("unknown".to_string(), "Pendiente de análisis".to_string())
    };

    DualSenseDetectionReport {
        game_id: game_id.to_string(),
        category_kind: Some(category_kind),
        layer1,
        layer2,
        layer3_override,
        native_supported,
        confidence,
        summary,
    }
}

/// Resuelve el plan efectivo combinando categoría + detector 3 capas + preferencia manual.
pub fn resolve_effective_pad_plan(
    category_kind: CategoryPadKind,
    user_pref: Option<&PadPref>,
    report: Option<&DualSenseDetectionReport>,
    global_default: &str,
) -> EffectivePadPlan {
    let mut plan = resolve_base_pad_plan(category_kind, user_pref, report, global_default);
    if let Some(pref) = user_pref {
        if plan.mode != PadMode::Reading && plan.mode != PadMode::Native {
            if let Some(h) = pref.haptics {
                plan.audio_haptics_enabled = h;
            }
            if let Some(g) = pref.haptics_gain {
                plan.audio_haptics_mix_pct = g.clamp(25, 200);
            }
            if let Some(tr) = pref.triggers {
                plan.triggers_enabled = tr;
            }
            if let Some(gy) = pref.gyro_dsu {
                plan.gyro_dsu_enabled = gy;
            }
        }
    }
    plan
}

fn resolve_base_pad_plan(
    category_kind: CategoryPadKind,
    user_pref: Option<&PadPref>,
    report: Option<&DualSenseDetectionReport>,
    global_default: &str,
) -> EffectivePadPlan {
    // Capa 3: sobreescritura manual del usuario siempre gana.
    if let Some(pref) = user_pref {
        if pref.mode != PadMode::Auto {
            return match pref.mode {
                PadMode::Native => EffectivePadPlan {
                    mode: PadMode::Native,
                    profile_name: "Default".into(),
                    audio_haptics_enabled: false,
                    audio_haptics_mix_pct: 0,
                    triggers_enabled: false,
                    gyro_dsu_enabled: false,
                    reading_mouse_mode: false,
                    reason: "Fijado manualmente en Modo nativo directo".into(),
                },
                PadMode::Playstation => EffectivePadPlan {
                    mode: PadMode::Playstation,
                    profile_name: "Default".into(),
                    audio_haptics_enabled: true,
                    audio_haptics_mix_pct: 55,
                    triggers_enabled: true,
                    gyro_dsu_enabled: category_kind == CategoryPadKind::SwitchEmulators,
                    reading_mouse_mode: false,
                    reason: "Fijado manualmente en PlayStation / DSX".into(),
                },
                PadMode::Reading => {
                    let is_jp = category_kind == CategoryPadKind::JapaneseNovels;
                    EffectivePadPlan {
                        mode: PadMode::Reading,
                        profile_name: if is_jp { "Visor-Lectura-JP" } else { "Visor-Lectura" }.into(),
                        audio_haptics_enabled: false,
                        audio_haptics_mix_pct: 0,
                        triggers_enabled: false,
                        gyro_dsu_enabled: false,
                        reading_mouse_mode: true,
                        reason: if is_jp {
                            "Fijado manualmente en Modo Ratón / Lectura JP"
                        } else {
                            "Fijado manualmente en Modo Ratón / Lectura"
                        }
                        .into(),
                    }
                }
                PadMode::Immersive | PadMode::Auto => EffectivePadPlan {
                    mode: PadMode::Immersive,
                    profile_name: "Default".into(),
                    audio_haptics_enabled: true,
                    audio_haptics_mix_pct: 58,
                    triggers_enabled: true,
                    gyro_dsu_enabled: category_kind == CategoryPadKind::SwitchEmulators,
                    reading_mouse_mode: false,
                    reason: "Fijado manualmente en Modo inmersivo".into(),
                },
            };
        }
    }

    // Por categoría (sin tocar ni mezclar categorías).
    match category_kind {
        CategoryPadKind::JapaneseNovels => EffectivePadPlan {
            mode: PadMode::Reading,
            profile_name: "Visor-Lectura-JP".into(),
            audio_haptics_enabled: false,
            audio_haptics_mix_pct: 0,
            triggers_enabled: false,
            gyro_dsu_enabled: false,
            reading_mouse_mode: true,
            reason: "Novelas japonesas: Modo Ratón/Lectura JP (Visor-Lectura-JP con atajos de estudio)".into(),
        },
        CategoryPadKind::VisualNovels => EffectivePadPlan {
            mode: PadMode::Reading,
            profile_name: "Visor-Lectura".into(),
            audio_haptics_enabled: false,
            audio_haptics_mix_pct: 0,
            triggers_enabled: false,
            gyro_dsu_enabled: false,
            reading_mouse_mode: true,
            reason: "Categoría de lectura: Modo Ratón/Lectura (sin háptica ni gatillos)".into(),
        },
        CategoryPadKind::SwitchEmulators => EffectivePadPlan {
            mode: PadMode::Immersive,
            profile_name: "Visor-Switch-Gyro".into(),
            audio_haptics_enabled: true,
            audio_haptics_mix_pct: 40,
            triggers_enabled: false,
            gyro_dsu_enabled: true,
            reading_mouse_mode: false,
            reason: "Categoría Switch/Emuladores: Mando + Giroscopio DSU + Audio Haptics moderado".into(),
        },
        CategoryPadKind::PcGames => {
            if let Some(rep) = report {
                if rep.native_supported {
                    return EffectivePadPlan {
                        mode: PadMode::Native,
                        profile_name: "Default".into(),
                        audio_haptics_enabled: false,
                        audio_haptics_mix_pct: 0,
                        triggers_enabled: false,
                        gyro_dsu_enabled: false,
                        reading_mouse_mode: false,
                        reason: rep.summary.clone(),
                    };
                }
                if rep.layer1.dsx_mod {
                    return EffectivePadPlan {
                        mode: PadMode::Playstation,
                        profile_name: "Default".into(),
                        audio_haptics_enabled: true,
                        audio_haptics_mix_pct: 55,
                        triggers_enabled: true,
                        gyro_dsu_enabled: false,
                        reading_mouse_mode: false,
                        reason: rep.summary.clone(),
                    };
                }
            }
            let fallback = match PadMode::parse(global_default) {
                Some(PadMode::Native) => PadMode::Native,
                Some(PadMode::Playstation) => PadMode::Playstation,
                _ => PadMode::Immersive,
            };
            EffectivePadPlan {
                mode: fallback,
                profile_name: "Default".into(),
                audio_haptics_enabled: fallback != PadMode::Native,
                audio_haptics_mix_pct: if fallback == PadMode::Native { 0 } else { 58 },
                triggers_enabled: fallback != PadMode::Native,
                gyro_dsu_enabled: false,
                reading_mouse_mode: false,
                reason: "Modo por defecto de Juegos PC (Inmersivo con Audio Haptics Mix 58%)".into(),
            }
        }
    }
}

/// Caché en disco de metadatos online Capa 2 (`dualsense_cache.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DualSenseCacheFile {
    pub entries: HashMap<String, OnlineDualSenseMeta>,
}

pub fn load_cache(path: &Path) -> DualSenseCacheFile {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_cache(path: &Path, cache: &DualSenseCacheFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cache).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::userdata::NativeBtPolicy;

    #[test]
    fn category_classification_respects_existing_categories() {
        assert_eq!(
            CategoryPadKind::from_platform("juegos", "Juegos", "pc"),
            CategoryPadKind::PcGames
        );
        assert_eq!(
            CategoryPadKind::from_platform("switch", "Switch", "console"),
            CategoryPadKind::SwitchEmulators
        );
        assert_eq!(
            CategoryPadKind::from_platform("vn", "Novelas visuales", "vn"),
            CategoryPadKind::VisualNovels
        );
        assert_eq!(
            CategoryPadKind::from_platform("jp", "Novelas japonesas", "jp"),
            CategoryPadKind::JapaneseNovels
        );
        assert_eq!(
            CategoryPadKind::from_platform("jvn", "Novelas japonesas", "jvn"),
            CategoryPadKind::JapaneseNovels
        );
    }

    #[test]
    fn layer1_detects_playstation_sdk_and_dsx_mod() {
        let tmp = std::env::temp_dir().join(format!("visor-ds-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("bin")).unwrap();
        fs::write(tmp.join("bin").join("libScePad.dll"), b"stub").unwrap();
        fs::write(tmp.join("SDL3.dll"), b"stub").unwrap();

        let scan = scan_game_dir_layer1(&tmp);
        assert!(scan.scanned);
        assert!(scan.native_sdk);
        assert!(scan.sdl_hidapi);
        assert!(!scan.dsx_mod);

        let rep = build_detection_report("g1", CategoryPadKind::PcGames, scan, None, None);
        assert!(rep.native_supported);
        assert_eq!(rep.confidence, "high");

        let plan = resolve_effective_pad_plan(CategoryPadKind::PcGames, None, Some(&rep), "immersive");
        assert_eq!(plan.mode, PadMode::Native);
        assert!(!plan.audio_haptics_enabled);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn visual_novels_default_to_reading_mouse_mode_and_user_override_wins() {
        let plan = resolve_effective_pad_plan(CategoryPadKind::VisualNovels, None, None, "immersive");
        assert_eq!(plan.mode, PadMode::Reading);
        assert!(plan.reading_mouse_mode);
        assert_eq!(plan.profile_name, "Visor-Lectura");
        assert!(!plan.audio_haptics_enabled);
        assert!(!plan.triggers_enabled);

        let override_pref = PadPref {
            mode: PadMode::Playstation,
            bt_policy: NativeBtPolicy::NativeOnly,
            ..Default::default()
        };
        let forced = resolve_effective_pad_plan(
            CategoryPadKind::VisualNovels,
            Some(&override_pref),
            None,
            "immersive",
        );
        assert_eq!(forced.mode, PadMode::Playstation);
        assert!(!forced.reading_mouse_mode);

        let reading_override = PadPref {
            mode: PadMode::Reading,
            bt_policy: NativeBtPolicy::NativeOnly,
            ..Default::default()
        };
        let pc_reading = resolve_effective_pad_plan(
            CategoryPadKind::PcGames,
            Some(&reading_override),
            None,
            "immersive",
        );
        assert_eq!(pc_reading.mode, PadMode::Reading);
        assert!(pc_reading.reading_mouse_mode);
        assert_eq!(pc_reading.profile_name, "Visor-Lectura");
        assert!(!pc_reading.audio_haptics_enabled);
        assert!(!pc_reading.triggers_enabled);
    }

    #[test]
    fn japanese_novels_select_visor_lectura_jp_without_touching_visual_novels() {
        let jp = resolve_effective_pad_plan(CategoryPadKind::JapaneseNovels, None, None, "immersive");
        assert_eq!(jp.mode, PadMode::Reading);
        assert!(jp.reading_mouse_mode);
        assert_eq!(jp.profile_name, "Visor-Lectura-JP");
        assert!(!jp.audio_haptics_enabled);
        assert!(!jp.triggers_enabled);

        let vn = resolve_effective_pad_plan(CategoryPadKind::VisualNovels, None, None, "immersive");
        assert_eq!(vn.mode, PadMode::Reading);
        assert_eq!(vn.profile_name, "Visor-Lectura");
    }
}
