//! Enrutador inteligente (`FrameGenRouter`): decide entre OptiScaler y Lossless Scaling, aplica la
//! exclusion mutua con Magpie, calcula limites de FPS (VRR vs sin VRR) y aplica el auto-tuning de hardware.

use super::scanner::GameScanReport;
use super::{
    auto_flow_scale, compute_fps_caps, FgEngine, FgMode, FpsCapPref, FrameGenPref, HardwareSummary, LsCaptureApi,
    OptiFgType, PerfModePref,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LsScalingChoice {
    Off,
    Ls1 { sharpness: u32 },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LsFgMode {
    Fixed { multiplier: u32 },
    Adaptive { target_fps: u32 },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LsCaptureChoice {
    Dxgi,
    Wgc,
}

/// Plan completamente resuelto para Lossless Scaling (`Settings.xml` + Pre-Flight + NVAPI).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LosslessPlan {
    pub scaling: LsScalingChoice,
    pub fg_mode: LsFgMode,
    pub flow_scale: u32,
    pub performance_mode: bool,
    pub queue_target: u32,
    pub capture_api: LsCaptureChoice,
    pub gsync_support: bool,
    pub hdr_support: bool,
    pub multi_display: bool,
    pub draw_fps: bool,
    pub preferred_gpu_id: u32,
    pub dual_gpu_active: bool,
    pub delay_secs: u32,
    pub force_borderless: bool,
    /// Cap de FPS base a aplicar al proceso del juego (NVAPI pre-arranque / guia). `None` = sin limite.
    pub fps_cap_base: Option<u32>,
    /// Texto de recomendacion calculado por si no hay control de driver activo.
    pub cap_hint: Option<String>,
    pub warnings: Vec<String>,
}

/// Plan completamente resuelto para OptiScaler (`OptiScaler.ini` + despliegue DLL + Pre-Flight).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiScalerPlan {
    pub injection_dir: Option<String>,
    pub dll_name: String,
    pub fg_type: OptiFgType,
    pub hudfix: bool,
    pub load_asi_plugins: bool,
    pub spoof_hags: bool,
    pub force_reflex: u32,
    pub disable_flip_metering: bool,
    /// Limite de FPS final (`FramerateLimit` en `OptiScaler.ini`). `None` = sin limite.
    pub framerate_limit_final: Option<u32>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "backend", rename_all = "camelCase")]
pub enum RoutedPlan {
    Disabled,
    OptiScaler(OptiScalerPlan),
    LosslessScaling(LosslessPlan),
}

impl RoutedPlan {
    /// Si Frame Generation esta activo, Magpie queda estrictamente bloqueado para esta sesion.
    pub fn blocks_magpie(&self) -> bool {
        !matches!(self, RoutedPlan::Disabled)
    }

    pub fn engine(&self) -> FgEngine {
        match self {
            RoutedPlan::Disabled => FgEngine::Off,
            RoutedPlan::OptiScaler(_) => FgEngine::OptiScaler,
            RoutedPlan::LosslessScaling(_) => FgEngine::LosslessScaling,
        }
    }
}

pub struct RouteInput<'a> {
    pub pref: &'a FrameGenPref,
    pub scan: Option<&'a GameScanReport>,
    pub hw: &'a HardwareSummary,
    pub is_emulator: bool,
    /// FPS base estimados del juego (para decidir `QueueTarget = 2` en AFG si el ratio efectivo < 2.0).
    pub estimated_base_fps: Option<u32>,
}

/// Enruta el juego hacia OptiScaler o Lossless Scaling aplicando las reglas de seguridad y auto-tuning.
pub fn route(input: RouteInput<'_>) -> RoutedPlan {
    let pref = input.pref;
    if !pref.enabled() {
        return RoutedPlan::Disabled;
    }

    let anti_cheat = input.scan.is_some_and(GameScanReport::has_anti_cheat);
    let blocked_opti = anti_cheat || pref.advanced.online_multiplayer;
    let mut warnings = Vec::new();

    if blocked_opti && pref.engine == FgEngine::OptiScaler {
        if anti_cheat {
            let names: Vec<&str> = input
                .scan
                .map(|s| s.anti_cheat.iter().map(|h| h.kind.label()).collect())
                .unwrap_or_default();
            warnings.push(format!(
                "OptiScaler bloqueado por seguridad Anti-Cheat ({}). Se usa Lossless Scaling.",
                names.join(", ")
            ));
        } else {
            warnings.push("OptiScaler bloqueado en juego marcado como online/multijugador. Se usa Lossless Scaling.".into());
        }
    }

    let choose_opti = match pref.engine {
        FgEngine::Off => false,
        FgEngine::LosslessScaling => false,
        FgEngine::OptiScaler => {
            if blocked_opti {
                false
            } else if input.is_emulator {
                warnings.push("OptiScaler no aplica a emuladores. Se usa Lossless Scaling.".into());
                false
            } else {
                true
            }
        }
        FgEngine::Auto => {
            !blocked_opti
                && !input.is_emulator
                && pref.mode == FgMode::Fg2x
                && pref.advanced.ls_dual_gpu_id.is_none()
                && input.scan.is_some_and(GameScanReport::optiscaler_eligible)
        }
    };

    if choose_opti {
        RoutedPlan::OptiScaler(build_optiscaler_plan(pref, input.scan, input.hw, warnings))
    } else {
        RoutedPlan::LosslessScaling(build_lossless_plan(
            pref,
            input.hw,
            blocked_opti,
            input.estimated_base_fps,
            warnings,
        ))
    }
}

fn build_optiscaler_plan(
    pref: &FrameGenPref,
    scan: Option<&GameScanReport>,
    hw: &HardwareSummary,
    mut warnings: Vec<String>,
) -> OptiScalerPlan {
    let mon = &hw.target_monitor;
    let caps = compute_fps_caps(mon.refresh_hz, mon.vrr_supported, 2);

    if scan.is_some_and(|s| !s.has_native_upscaler()) {
        warnings.push("No se detectó ninguna DLL de DLSS/FSR/XeSS: OptiScaler requiere un upscaler nativo en el juego.".into());
    }

    let dll_name = pref
        .advanced
        .opti_dll
        .as_filename()
        .unwrap_or_else(|| scan.map(GameScanReport::recommended_opti_dll).unwrap_or("dxgi.dll"))
        .to_string();

    let fg_type = match pref.advanced.opti_fg_type {
        OptiFgType::Auto => {
            if scan.is_some_and(GameScanReport::has_dlssg) {
                OptiFgType::Nukems
            } else {
                OptiFgType::OptiFg
            }
        }
        explicit => explicit,
    };

    let hudfix = pref.advanced.opti_hudfix.unwrap_or(fg_type == OptiFgType::OptiFg);
    let spoof_hags = hw.hags_enabled == Some(false);

    let framerate_limit_final = match pref.fps_cap {
        FpsCapPref::Off => None,
        FpsCapPref::Manual(v) => Some(v.clamp(30, 500)),
        FpsCapPref::Auto => Some(caps.final_fps),
    };

    OptiScalerPlan {
        injection_dir: scan.and_then(|s| s.injection_dir.clone()),
        dll_name,
        fg_type,
        hudfix,
        load_asi_plugins: pref.advanced.opti_patcher,
        spoof_hags,
        force_reflex: 2,
        disable_flip_metering: pref.advanced.opti_disable_flip_metering,
        framerate_limit_final,
        warnings,
    }
}

fn build_lossless_plan(
    pref: &FrameGenPref,
    hw: &HardwareSummary,
    blocked_anti_cheat_or_online: bool,
    estimated_base_fps: Option<u32>,
    mut warnings: Vec<String>,
) -> LosslessPlan {
    let mon = &hw.target_monitor;
    let dual_gpu_active = hw.dual_gpu_capable && pref.advanced.ls_dual_gpu_id.is_some();
    let preferred_gpu_id = if dual_gpu_active {
        pref.advanced.ls_dual_gpu_id.unwrap_or(0)
    } else {
        0
    };

    let (scaling, fg_mode, effective_mult) = match pref.mode {
        FgMode::Fg2x => (LsScalingChoice::Off, LsFgMode::Fixed { multiplier: 2 }, 2),
        FgMode::Rescue4k => (LsScalingChoice::Ls1 { sharpness: 2 }, LsFgMode::Fixed { multiplier: 2 }, 2),
        FgMode::Adaptive => {
            let caps = compute_fps_caps(mon.refresh_hz, mon.vrr_supported, 2);
            (LsScalingChoice::Off, LsFgMode::Adaptive { target_fps: caps.adaptive_target_fps }, 2)
        }
        FgMode::Unlock30_60 => {
            let m = pref.advanced.ls_unlock_multiplier.clamp(2, 3);
            (LsScalingChoice::Off, LsFgMode::Fixed { multiplier: m }, m)
        }
    };

    let caps = compute_fps_caps(mon.refresh_hz, mon.vrr_supported, effective_mult);

    let flow_scale = pref
        .advanced
        .ls_flow_scale
        .map(|v| v.clamp(25, 100))
        .unwrap_or_else(|| auto_flow_scale(mon.height));

    let tight_vram_4k = !dual_gpu_active
        && mon.height >= 2160
        && hw.primary_gpu.as_ref().is_some_and(|g| g.is_tight_vram_8gb());

    let performance_mode = match pref.performance_mode {
        PerfModePref::On => true,
        PerfModePref::Off => false,
        PerfModePref::Auto => pref.mode == FgMode::Rescue4k || tight_vram_4k,
    };

    let capture_api = match pref.advanced.ls_capture_api {
        LsCaptureApi::Dxgi => LsCaptureChoice::Dxgi,
        LsCaptureApi::Wgc => LsCaptureChoice::Wgc,
        LsCaptureApi::Auto => {
            if dual_gpu_active && hw.is_win11_24h2_or_newer() {
                LsCaptureChoice::Wgc
            } else {
                LsCaptureChoice::Dxgi
            }
        }
    };

    let queue_target = pref.advanced.ls_queue_target.map(|q| q.min(2)).unwrap_or_else(|| match fg_mode {
        LsFgMode::Adaptive { target_fps } => {
            // Regla oficial LSFG 3.1: QueueTarget = 2 cuando el ratio efectivo < 2.0 (p. ej. 80 -> 120 Hz).
            match estimated_base_fps {
                Some(base) if base > 0 && (base * 2) <= target_fps => 1,
                _ => 2,
            }
        }
        LsFgMode::Fixed { .. } => 1,
    });

    let fps_cap_base = match pref.fps_cap {
        FpsCapPref::Off => None,
        FpsCapPref::Manual(v) => Some(v.clamp(15, 360)),
        FpsCapPref::Auto => match pref.mode {
            FgMode::Fg2x | FgMode::Rescue4k => Some(caps.base_fps),
            FgMode::Adaptive | FgMode::Unlock30_60 => None,
        },
    };

    let cap_hint = fps_cap_base.map(|cap| {
        if mon.vrr_supported {
            format!("Monitor {} Hz (VRR): limita el juego a {} FPS para mantener headroom.", mon.refresh_hz, cap)
        } else {
            format!("Monitor {} Hz (sin VRR): limita el juego a {} FPS para cadencia uniforme.", mon.refresh_hz, cap)
        }
    });

    let force_borderless = if pref.advanced.ls_force_borderless && blocked_anti_cheat_or_online {
        warnings.push("Forzado a ventana sin bordes deshabilitado por Anti-Cheat / modo online.".into());
        false
    } else {
        pref.advanced.ls_force_borderless
    };

    LosslessPlan {
        scaling,
        fg_mode,
        flow_scale,
        performance_mode,
        queue_target,
        capture_api,
        gsync_support: mon.vrr_supported,
        hdr_support: mon.hdr_active,
        multi_display: hw.monitor_count > 1,
        draw_fps: pref.advanced.ls_draw_fps,
        preferred_gpu_id,
        dual_gpu_active,
        delay_secs: pref.advanced.ls_delay_secs.clamp(2, 15),
        force_borderless,
        fps_cap_base,
        cap_hint,
        warnings,
    }
}
