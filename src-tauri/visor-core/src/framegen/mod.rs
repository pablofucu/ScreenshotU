//! Frame Generation (Lossless Scaling + OptiScaler) y preferencias del HUD nativo.
//! Todo en este modulo es logica pura (sin Tauri ni llamadas Win32) para poder probarlo con `cargo test`.

pub mod health;
pub mod lossless;
pub mod lossless_state;
pub mod optiscaler;
pub mod router;
pub mod scanner;

use serde::{Deserialize, Serialize};

/// Migracion de esquema para Frame Generation: preferencias por juego, manifiestos de OptiScaler y resumen de salud.
pub const SCHEMA: &str = r#"
CREATE TABLE title_framegen (
    title_id    TEXT PRIMARY KEY,
    config_json TEXT NOT NULL,
    updated_ms  INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE optiscaler_manifests (
    title_id      TEXT PRIMARY KEY,
    manifest_json TEXT NOT NULL,
    installed_ms  INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE fg_session_health (
    title_id    TEXT PRIMARY KEY,
    health_json TEXT NOT NULL,
    recorded_ms INTEGER NOT NULL DEFAULT 0
);
"#;

/* ------------------------------------------------------------------ */
/* Preferencias por juego                                              */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum FgEngine {
    #[default]
    Off,
    Auto,
    OptiScaler,
    LosslessScaling,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum FgMode {
    /// 1. Frame Gen 2x (OptiScaler prioritario en SP DX12, o LSFG 3.1 Fixed 2x).
    #[default]
    Fg2x,
    /// 2. Rescate 4K (VRAM <= 8 GB): LS1 + LSFG 3.1 Fixed 2x + Performance Mode.
    Rescue4k,
    /// 3. Adaptive FG (AFG): LSFG 3.1 Adaptive -> Hz - 3.
    Adaptive,
    /// 4. Desbloqueo 30/60 FPS (emuladores o juegos capados): LSFG 3.1 Fixed 2x o 3x sin cap externo.
    Unlock30_60,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum PerfModePref {
    #[default]
    Auto,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "kind", content = "fps", rename_all = "camelCase")]
pub enum FpsCapPref {
    #[default]
    Auto,
    Off,
    Manual(u32),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum LsCaptureApi {
    #[default]
    Auto,
    Dxgi,
    Wgc,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum OptiDllChoice {
    #[default]
    Auto,
    Dxgi,
    Winmm,
    Version,
}

impl OptiDllChoice {
    pub fn as_filename(self) -> Option<&'static str> {
        match self {
            OptiDllChoice::Auto => None,
            OptiDllChoice::Dxgi => Some("dxgi.dll"),
            OptiDllChoice::Winmm => Some("winmm.dll"),
            OptiDllChoice::Version => Some("version.dll"),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum OptiFgType {
    #[default]
    Auto,
    OptiFg,
    Nukems,
    NoFg,
}

impl OptiFgType {
    pub fn as_ini_value(self) -> &'static str {
        match self {
            OptiFgType::Auto => "auto",
            OptiFgType::OptiFg => "optifg",
            OptiFgType::Nukems => "nukems",
            OptiFgType::NoFg => "nofg",
        }
    }
}

/// Ajustes avanzados (ocultos por defecto en la UI).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct FgAdvanced {
    /// Retardo de estabilizacion antes de enviar el atajo de Lossless Scaling (segundos, 2..15).
    pub ls_delay_secs: u32,
    /// Flow Scale manual (25..100). `None` = automatico segun resolucion (50% 4K / 75% 1440p / 100% 1080p).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ls_flow_scale: Option<u32>,
    /// API de captura de Lossless Scaling.
    pub ls_capture_api: LsCaptureApi,
    /// Queue Target manual (0..2). `None` = automatico.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ls_queue_target: Option<u32>,
    /// Multiplicador fijo para Desbloqueo 30/60 (2 o 3).
    pub ls_unlock_multiplier: u32,
    /// Mostrar contador interno de FPS de Lossless Scaling (`DrawFps`).
    pub ls_draw_fps: bool,
    /// Modo Dual GPU: indice `PreferredGpuId` de la GPU secundaria (`None` = GPU principal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ls_dual_gpu_id: Option<u32>,
    /// Forzar modo sin bordes (opt-in estricto; siempre bloqueado con Anti-Cheat).
    pub ls_force_borderless: bool,
    /// DLL de inyeccion de OptiScaler.
    pub opti_dll: OptiDllChoice,
    /// Motor FG de OptiScaler.
    pub opti_fg_type: OptiFgType,
    /// Activar HUDfix en OptiScaler (`None` = automatico segun compatibilidad/OptiFG).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opti_hudfix: Option<bool>,
    /// Desplegar `OptiPatcher.asi` (util en AMD/Intel).
    pub opti_patcher: bool,
    /// Mitigacion G-Sync + FG en algunos drivers NVIDIA (`DisableFlipMetering=true`).
    pub opti_disable_flip_metering: bool,
    /// Marcar manualmente como juego online/competitivo (bloquea OptiScaler y forzado borderless).
    pub online_multiplayer: bool,
    /// Activar telemetria y verificacion de salud F1-F7 durante la sesion.
    pub health_monitor: bool,
}

impl Default for FgAdvanced {
    fn default() -> Self {
        Self {
            ls_delay_secs: 5,
            ls_flow_scale: None,
            ls_capture_api: LsCaptureApi::Auto,
            ls_queue_target: None,
            ls_unlock_multiplier: 2,
            ls_draw_fps: false,
            ls_dual_gpu_id: None,
            ls_force_borderless: false,
            opti_dll: OptiDllChoice::Auto,
            opti_fg_type: OptiFgType::Auto,
            opti_hudfix: None,
            opti_patcher: false,
            opti_disable_flip_metering: false,
            online_multiplayer: false,
            health_monitor: true,
        }
    }
}

/// Preferencia de Frame Generation guardada para un juego. Desactivado por defecto (`FgEngine::Off`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FrameGenPref {
    pub engine: FgEngine,
    pub mode: FgMode,
    pub performance_mode: PerfModePref,
    pub fps_cap: FpsCapPref,
    pub advanced: FgAdvanced,
}

impl FrameGenPref {
    pub fn enabled(&self) -> bool {
        self.engine != FgEngine::Off
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/* ------------------------------------------------------------------ */
/* Manifiesto de instalacion de OptiScaler                             */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiScalerFileEntry {
    /// Ruta relativa a `target_dir`.
    pub relative_path: String,
    /// Hash SHA-256 en minusculas del archivo desplegado.
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiScalerBackupEntry {
    /// Ruta relativa original que existia antes de desplegar OptiScaler.
    pub relative_path: String,
    /// Ruta relativa del respaldo creado junto al juego (p. ej. `dxgi.dll.visor-bak`).
    pub backup_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OptiScalerManifest {
    pub target_dir: String,
    pub optiscaler_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optipatcher_version: Option<String>,
    pub injection_dll_name: String,
    #[serde(default)]
    pub launch_args_added: Vec<String>,
    #[serde(default)]
    pub files: Vec<OptiScalerFileEntry>,
    #[serde(default)]
    pub original_backups: Vec<OptiScalerBackupEntry>,
    pub installed_ms: i64,
}

/* ------------------------------------------------------------------ */
/* Salud de sesion de Frame Generation (reglas F1-F7)                  */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FgHealthStatus {
    Healthy,
    Warning,
    Failed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum FgIssueCode {
    /// F1: LS esperado pero sin actividad/overlay (FSE o bloqueo UAC/UIPI).
    F1LsNotActivated,
    /// F2: LS captura pero no genera fotogramas (`FPS_LS / FPS_juego < 1.15`).
    F2FgNotEngaged,
    /// F3: Captura secuestrada por overlay externo (Discord / NVIDIA Overlay).
    F3OverlayConflict,
    /// F4: GPU saturada (>= 97 %) sin headroom.
    F4GpuSaturated,
    /// F5: Desbordamiento de VRAM (>= 95 % del presupuesto).
    F5VramSpillover,
    /// F6: OptiScaler cargado pero sin upscaler/FG activo in-game o fallo de hook.
    F6OptiInactiveOrHookFailed,
    /// F7: V-Sync interno activo o limite de FPS ignorado en el techo de Hz.
    F7VsyncOrCapBypassed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FgSessionHealth {
    pub status: FgHealthStatus,
    pub engine_used: FgEngine,
    #[serde(default)]
    pub issues: Vec<FgIssueCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_game_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_output_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_1pct_fps: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_vram_mb: Option<u64>,
    pub recorded_ms: i64,
}

/* ------------------------------------------------------------------ */
/* HUD nativo fijado (preferencias globales de esquina y densidad)     */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum HudCorner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum HudDensity {
    #[default]
    Compact,
    Full,
}

/// Preferencias recordadas del HUD nativo. El estado «fijado» no persiste entre partidas:
/// cada partida nueva arranca con el HUD desactivado.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HudPrefs {
    pub corner: HudCorner,
    pub density: HudDensity,
}

/* ------------------------------------------------------------------ */
/* Hardware inspeccionado (puente puro entre hw.rs y FrameGenRouter)   */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Other,
}

impl GpuVendor {
    pub fn from_pci_vendor_id(id: u32) -> Self {
        match id {
            0x10DE => GpuVendor::Nvidia,
            0x1002 | 0x1022 => GpuVendor::Amd,
            0x8086 => GpuVendor::Intel,
            _ => GpuVendor::Other,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub index: u32,
    pub name: String,
    pub vendor: GpuVendor,
    pub vendor_id: u32,
    pub dedicated_vram_bytes: u64,
    pub luid_low: u32,
    pub luid_high: i32,
}

impl GpuInfo {
    /// Considera GPU de VRAM justa (<= 8 GB) con un pequeño margen por redondeo de firmware.
    pub fn is_tight_vram_8gb(&self) -> bool {
        self.dedicated_vram_bytes > 0 && self.dedicated_vram_bytes <= 8_600_000_000
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub device: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub hdr_active: bool,
    pub vrr_supported: bool,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HardwareSummary {
    pub windows_build: u32,
    /// `Some(true)` = HAGS activo (`HwSchMode == 2`), `Some(false)` = desactivado (`1`), `None` = por defecto.
    pub hags_enabled: Option<bool>,
    pub monitor_count: u32,
    pub target_monitor: MonitorInfo,
    pub primary_gpu: Option<GpuInfo>,
    pub gpus: Vec<GpuInfo>,
    pub dual_gpu_capable: bool,
}

impl HardwareSummary {
    /// Windows 11 24H2 o superior (build >= 26100).
    pub fn is_win11_24h2_or_newer(&self) -> bool {
        self.windows_build >= 26100
    }
}

/* ------------------------------------------------------------------ */
/* Formulas exactas de limite de FPS (VRR vs V-Sync fijo)              */
/* ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FpsCapTargets {
    /// FPS base del juego (usado para Lossless Scaling Fixed Nx).
    pub base_fps: u32,
    /// FPS final seguro bajo techo VRR (usado para `FramerateLimit` en `OptiScaler.ini`).
    pub final_fps: u32,
    /// Objetivo para Adaptive FG (`Hz - 3` con VRR, `Hz` sin VRR).
    pub adaptive_target_fps: u32,
}

/// Calcula limites exactos diferenciando VRR (margen 4 FPS para evitar el techo de V-Sync) vs sin VRR.
pub fn compute_fps_caps(refresh_hz: u32, vrr: bool, multiplier: u32) -> FpsCapTargets {
    let hz = refresh_hz.max(30);
    let mult = multiplier.clamp(1, 4);
    if vrr {
        let final_fps = hz.saturating_sub(4).max(30);
        let adaptive_target_fps = hz.saturating_sub(3).max(30);
        let base_fps = (final_fps / mult).max(15);
        FpsCapTargets { base_fps, final_fps, adaptive_target_fps }
    } else {
        let base_fps = (hz / mult).max(15);
        FpsCapTargets { base_fps, final_fps: hz, adaptive_target_fps: hz }
    }
}

/// Flow Scale automatico de LSFG 3.1 segun resolucion vertical del monitor objetivo.
pub fn auto_flow_scale(monitor_height: u32) -> u32 {
    if monitor_height >= 2160 {
        50
    } else if monitor_height >= 1440 {
        75
    } else {
        100
    }
}

#[cfg(test)]
mod tests {
    use super::router::*;
    use super::scanner::*;
    use super::*;
    use std::fs;

    fn rtx3070_4k_vrr() -> HardwareSummary {
        HardwareSummary {
            windows_build: 26100,
            hags_enabled: Some(false),
            monitor_count: 2,
            target_monitor: MonitorInfo {
                device: "\\\\.\\DISPLAY1".into(),
                width: 3840,
                height: 2160,
                refresh_hz: 120,
                hdr_active: true,
                vrr_supported: true,
                primary: true,
            },
            primary_gpu: Some(GpuInfo {
                index: 0,
                name: "NVIDIA GeForce RTX 3070".into(),
                vendor: GpuVendor::Nvidia,
                vendor_id: 0x10DE,
                dedicated_vram_bytes: 8 * 1024 * 1024 * 1024,
                luid_low: 1,
                luid_high: 0,
            }),
            gpus: vec![GpuInfo {
                index: 0,
                name: "NVIDIA GeForce RTX 3070".into(),
                vendor: GpuVendor::Nvidia,
                vendor_id: 0x10DE,
                dedicated_vram_bytes: 8 * 1024 * 1024 * 1024,
                luid_low: 1,
                luid_high: 0,
            }],
            dual_gpu_capable: false,
        }
    }

    #[test]
    fn fps_caps_vrr_vs_fixed_and_flow_scale() {
        let vrr_120 = compute_fps_caps(120, true, 2);
        assert_eq!(vrr_120.base_fps, 58);
        assert_eq!(vrr_120.final_fps, 116);
        assert_eq!(vrr_120.adaptive_target_fps, 117);

        let fixed_120 = compute_fps_caps(120, false, 2);
        assert_eq!(fixed_120.base_fps, 60);
        assert_eq!(fixed_120.final_fps, 120);

        let vrr_165 = compute_fps_caps(165, true, 2);
        assert_eq!(vrr_165.adaptive_target_fps, 162);
        assert_eq!(vrr_165.final_fps, 161);
        assert_eq!(vrr_165.base_fps, 80);

        let vrr_144 = compute_fps_caps(144, true, 2);
        assert_eq!(vrr_144.final_fps, 140);
        assert_eq!(vrr_144.base_fps, 70);
        assert_eq!(vrr_144.adaptive_target_fps, 141);

        let vrr_240_3x = compute_fps_caps(240, true, 3);
        assert_eq!(vrr_240_3x.final_fps, 236);
        assert_eq!(vrr_240_3x.base_fps, 78);
        assert_eq!(vrr_240_3x.adaptive_target_fps, 237);

        let fixed_60_2x = compute_fps_caps(60, false, 2);
        assert_eq!(fixed_60_2x.base_fps, 30);
        assert_eq!(fixed_60_2x.final_fps, 60);
        assert_eq!(fixed_60_2x.adaptive_target_fps, 60);

        // Refresco bajo / invalido y multiplicador fuera de rango se acotan con seguridad.
        let low_hz = compute_fps_caps(24, true, 9);
        assert_eq!(low_hz.final_fps, 30);
        assert_eq!(low_hz.base_fps, 15);
        assert_eq!(low_hz.adaptive_target_fps, 30);

        assert_eq!(auto_flow_scale(4320), 50);
        assert_eq!(auto_flow_scale(2160), 50);
        assert_eq!(auto_flow_scale(1600), 75);
        assert_eq!(auto_flow_scale(1440), 75);
        assert_eq!(auto_flow_scale(1080), 100);
        assert_eq!(auto_flow_scale(720), 100);
    }

    #[test]
    fn scanner_detects_ue5_upscalers_gamepass_and_anticheat() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("MyGame/Binaries/Win64");
        fs::create_dir_all(&bin).unwrap();
        fs::write(dir.path().join("Launcher.exe"), b"").unwrap();
        fs::write(bin.join("MyGame-Win64-Shipping.exe"), b"").unwrap();
        fs::write(bin.join("nvngx_dlss.dll"), b"").unwrap();
        fs::write(bin.join("denuvo_drm.dll"), b"").unwrap();

        let report = scan_game_dir(dir.path(), Some(&dir.path().join("Launcher.exe")));
        assert_eq!(report.engine, GameEngineKind::UnrealEngine);
        assert!(!report.has_anti_cheat(), "Denuvo DRM no debe disparar alerta Anti-Cheat");
        assert!(report.optiscaler_eligible());
        assert_eq!(report.recommended_opti_dll(), "dxgi.dll");
        assert!(report.real_exe_path.as_deref().unwrap().ends_with("MyGame-Win64-Shipping.exe"));
        assert!(report.injection_dir.as_deref().unwrap().ends_with("Win64"));

        // Conflicto con dxgi.dll preexistente -> recomienda winmm.dll.
        fs::write(bin.join("dxgi.dll"), b"").unwrap();
        let report_conflict = scan_game_dir(dir.path(), None);
        assert!(report_conflict.existing_dxgi_dll);
        assert_eq!(report_conflict.recommended_opti_dll(), "winmm.dll");

        // Anti-Cheat -> bloquea elegibilidad de OptiScaler.
        let eac = dir.path().join("EasyAntiCheat");
        fs::create_dir_all(&eac).unwrap();
        fs::write(eac.join("EasyAntiCheat_EOS.exe"), b"").unwrap();
        let report_ac = scan_game_dir(dir.path(), None);
        assert!(report_ac.has_anti_cheat());
        assert_eq!(report_ac.anti_cheat[0].kind, AntiCheatKind::EasyAntiCheat);
        assert!(!report_ac.optiscaler_eligible());
    }

    #[test]
    fn scanner_detects_gamepass_wingdk() {
        let dir = tempfile::tempdir().unwrap();
        let gdk = dir.path().join("Content/Binaries/WinGDK");
        fs::create_dir_all(&gdk).unwrap();
        fs::write(dir.path().join("Content/MicrosoftGame.config"), b"").unwrap();
        fs::write(gdk.join("Game-WinGDK-Shipping.exe"), b"").unwrap();
        fs::write(gdk.join("nvngx_dlssg.dll"), b"").unwrap();

        let report = scan_game_dir(dir.path(), None);
        assert!(report.is_game_pass);
        assert!(report.has_dlssg());
        assert_eq!(report.recommended_opti_dll(), "winmm.dll");
    }

    #[test]
    fn router_selects_optiscaler_or_lossless_with_autotuning() {
        let hw = rtx3070_4k_vrr();
        let sp_scan = GameScanReport {
            install_dir: "C:\\Games\\Cyber".into(),
            real_exe_path: Some("C:\\Games\\Cyber\\Binaries\\Win64\\Cyber-Win64-Shipping.exe".into()),
            injection_dir: Some("C:\\Games\\Cyber\\Binaries\\Win64".into()),
            engine: GameEngineKind::UnrealEngine,
            is_game_pass: false,
            dx12_hint: true,
            upscalers: vec![UpscalerDll::Dlss],
            anti_cheat: vec![],
            existing_dxgi_dll: false,
        };

        // 1) Auto en SP DX12 con DLSS -> OptiScaler + SpoofHAGS (HAGS=OFF) + FramerateLimit=116.
        let pref_auto = FrameGenPref { engine: FgEngine::Auto, mode: FgMode::Fg2x, ..Default::default() };
        let plan = route(RouteInput { pref: &pref_auto, scan: Some(&sp_scan), hw: &hw, is_emulator: false, estimated_base_fps: None });
        assert!(plan.blocks_magpie());
        match plan {
            RoutedPlan::OptiScaler(op) => {
                assert_eq!(op.dll_name, "dxgi.dll");
                assert_eq!(op.fg_type, OptiFgType::OptiFg);
                assert!(op.hudfix);
                assert!(op.spoof_hags);
                assert_eq!(op.framerate_limit_final, Some(116));
            }
            other => panic!("esperaba OptiScaler, salio {other:?}"),
        }

        // 2) Anti-Cheat bloquea OptiScaler incluso forzado y bloquea force_borderless.
        let mut ac_scan = sp_scan.clone();
        ac_scan.anti_cheat.push(AntiCheatHit { kind: AntiCheatKind::BattlEye, matched_path: "BattlEye".into() });
        let mut pref_opti_forced = FrameGenPref { engine: FgEngine::OptiScaler, mode: FgMode::Fg2x, ..Default::default() };
        pref_opti_forced.advanced.ls_force_borderless = true;
        let plan_ac = route(RouteInput { pref: &pref_opti_forced, scan: Some(&ac_scan), hw: &hw, is_emulator: false, estimated_base_fps: None });
        match plan_ac {
            RoutedPlan::LosslessScaling(ls) => {
                assert!(!ls.force_borderless);
                assert_eq!(ls.flow_scale, 50);
                assert!(ls.performance_mode, "4K + 8GB single-GPU activa Performance Mode");
                assert_eq!(ls.fps_cap_base, Some(58));
                assert!(ls.hdr_support);
                assert!(ls.gsync_support);
                assert!(ls.multi_display);
                assert!(!ls.warnings.is_empty());
            }
            other => panic!("esperaba LosslessScaling por bloqueo Anti-Cheat, salio {other:?}"),
        }

        // 3) Emulador en Auto siempre va a Lossless Scaling.
        let pref_emu = FrameGenPref { engine: FgEngine::Auto, mode: FgMode::Unlock30_60, ..Default::default() };
        let plan_emu = route(RouteInput { pref: &pref_emu, scan: None, hw: &hw, is_emulator: true, estimated_base_fps: None });
        match plan_emu {
            RoutedPlan::LosslessScaling(ls) => {
                assert_eq!(ls.fg_mode, LsFgMode::Fixed { multiplier: 2 });
                assert_eq!(ls.fps_cap_base, None);
            }
            other => panic!("esperaba LosslessScaling para emulador, salio {other:?}"),
        }

        // 4) Dual GPU en Win11 24H2 -> WGC y sin forzar Performance Mode por VRAM principal.
        let mut hw_dual = hw.clone();
        hw_dual.dual_gpu_capable = true;
        let mut pref_dual = FrameGenPref { engine: FgEngine::LosslessScaling, mode: FgMode::Fg2x, ..Default::default() };
        pref_dual.advanced.ls_dual_gpu_id = Some(1);
        let plan_dual = route(RouteInput { pref: &pref_dual, scan: None, hw: &hw_dual, is_emulator: false, estimated_base_fps: None });
        match plan_dual {
            RoutedPlan::LosslessScaling(ls) => {
                assert!(ls.dual_gpu_active);
                assert_eq!(ls.preferred_gpu_id, 1);
                assert_eq!(ls.capture_api, LsCaptureChoice::Wgc);
                assert!(!ls.performance_mode);
            }
            other => panic!("esperaba LosslessScaling Dual GPU, salio {other:?}"),
        }

        // 5) Adaptive FG con ratio < 2.0 -> QueueTarget = 2; ratio >= 2.0 -> QueueTarget = 1.
        let pref_afg = FrameGenPref { engine: FgEngine::LosslessScaling, mode: FgMode::Adaptive, ..Default::default() };
        let plan_afg_low = route(RouteInput { pref: &pref_afg, scan: None, hw: &hw, is_emulator: false, estimated_base_fps: Some(80) });
        let plan_afg_high = route(RouteInput { pref: &pref_afg, scan: None, hw: &hw, is_emulator: false, estimated_base_fps: Some(50) });
        match (plan_afg_low, plan_afg_high) {
            (RoutedPlan::LosslessScaling(a), RoutedPlan::LosslessScaling(b)) => {
                assert_eq!(a.fg_mode, LsFgMode::Adaptive { target_fps: 117 });
                assert_eq!(a.queue_target, 2);
                assert_eq!(b.queue_target, 1);
            }
            _ => panic!("esperaba LosslessScaling para AFG"),
        }
    }
}
