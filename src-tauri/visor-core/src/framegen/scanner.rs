//! Escáner local de carpeta de juego: detección de sistemas Anti-Cheat (bloqueo de OptiScaler y de forzado
//! borderless), localización del ejecutable real (UE4/UE5 `*-Win64-Shipping.exe`, `WinGDK`) y detección de DLLs
//! nativas de reescalado (DLSS 2+/DLSSG/Streamline/FSR 2+/XeSS) y pistas de DirectX 12.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const MAX_SCAN_DEPTH: usize = 6;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum AntiCheatKind {
    EasyAntiCheat,
    BattlEye,
    EaAntiCheat,
    Vanguard,
    Ricochet,
    GameGuard,
    Ace,
    Xigncode,
    DenuvoAntiCheat,
}

impl AntiCheatKind {
    pub fn label(self) -> &'static str {
        match self {
            AntiCheatKind::EasyAntiCheat => "Easy Anti-Cheat",
            AntiCheatKind::BattlEye => "BattlEye",
            AntiCheatKind::EaAntiCheat => "EA Anti-Cheat",
            AntiCheatKind::Vanguard => "Riot Vanguard",
            AntiCheatKind::Ricochet => "Ricochet",
            AntiCheatKind::GameGuard => "nProtect GameGuard",
            AntiCheatKind::Ace => "Anti-Cheat Expert (ACE)",
            AntiCheatKind::Xigncode => "XIGNCODE3",
            AntiCheatKind::DenuvoAntiCheat => "Denuvo Anti-Cheat",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AntiCheatHit {
    pub kind: AntiCheatKind,
    /// Ruta relativa al directorio del juego donde se encontro la firma.
    pub matched_path: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum UpscalerDll {
    Dlss,
    DlssG,
    Streamline,
    FsrDx12,
    FsrVk,
    Fsr2,
    XeSs,
}

impl UpscalerDll {
    pub fn label(self) -> &'static str {
        match self {
            UpscalerDll::Dlss => "DLSS",
            UpscalerDll::DlssG => "DLSS-G",
            UpscalerDll::Streamline => "Streamline",
            UpscalerDll::FsrDx12 => "FSR DX12",
            UpscalerDll::FsrVk => "FSR Vulkan",
            UpscalerDll::Fsr2 => "FSR 2",
            UpscalerDll::XeSs => "XeSS",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GameEngineKind {
    UnrealEngine,
    Unity,
    Generic,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameScanReport {
    pub install_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub real_exe_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub injection_dir: Option<String>,
    pub engine: GameEngineKind,
    pub is_game_pass: bool,
    pub dx12_hint: bool,
    pub upscalers: Vec<UpscalerDll>,
    pub anti_cheat: Vec<AntiCheatHit>,
    /// Ya existe un `dxgi.dll` en `injection_dir` (p. ej. ReShade o mod), conviene elegir `winmm.dll`.
    pub existing_dxgi_dll: bool,
}

impl GameScanReport {
    pub fn has_anti_cheat(&self) -> bool {
        !self.anti_cheat.is_empty()
    }

    pub fn has_native_upscaler(&self) -> bool {
        !self.upscalers.is_empty()
    }

    pub fn has_dlssg(&self) -> bool {
        self.upscalers.contains(&UpscalerDll::DlssG)
    }

    /// Elegible para recomendar OptiScaler automaticamente (sin Anti-Cheat, con upscaler nativo y DX12).
    pub fn optiscaler_eligible(&self) -> bool {
        !self.has_anti_cheat() && self.has_native_upscaler() && self.dx12_hint && self.injection_dir.is_some()
    }

    /// DLL recomendada por defecto para inyectar OptiScaler en este juego.
    pub fn recommended_opti_dll(&self) -> &'static str {
        if self.is_game_pass || self.existing_dxgi_dll {
            "winmm.dll"
        } else {
            "dxgi.dll"
        }
    }
}

fn classify_anti_cheat(name_lower: &str, is_dir: bool) -> Option<AntiCheatKind> {
    if name_lower.contains("easyanticheat") {
        return Some(AntiCheatKind::EasyAntiCheat);
    }
    if name_lower == "battleye"
        || name_lower.starts_with("beservice")
        || name_lower.starts_with("beclient")
    {
        return Some(AntiCheatKind::BattlEye);
    }
    if name_lower.contains("eaanticheat") {
        return Some(AntiCheatKind::EaAntiCheat);
    }
    if name_lower == "vgk.sys" || name_lower == "vgc.exe" || (is_dir && name_lower == "riot vanguard") {
        return Some(AntiCheatKind::Vanguard);
    }
    if name_lower == "randgrid.sys" || (is_dir && name_lower == "ricochet") {
        return Some(AntiCheatKind::Ricochet);
    }
    if name_lower == "gameguard"
        || name_lower == "gameguard.des"
        || name_lower == "npggnt.des"
        || name_lower.contains("nprotect")
    {
        return Some(AntiCheatKind::GameGuard);
    }
    if name_lower.contains("anticheatexpert")
        || name_lower.contains("anti-cheat expert")
        || name_lower == "ace-base.sys"
        || name_lower == "ace-game.sys"
        || name_lower == "sguard64.exe"
    {
        return Some(AntiCheatKind::Ace);
    }
    if name_lower.contains("xigncode") || name_lower == "x3.xem" || name_lower == "xhunter1.sys" {
        return Some(AntiCheatKind::Xigncode);
    }
    // Importante: no confundir Denuvo DRM con Denuvo Anti-Cheat.
    if name_lower.contains("denuvo-anti-cheat")
        || name_lower.contains("denuvo_anti_cheat")
        || name_lower.contains("denuvoanticheat")
    {
        return Some(AntiCheatKind::DenuvoAntiCheat);
    }
    None
}

fn classify_upscaler_dll(file_lower: &str) -> Option<UpscalerDll> {
    match file_lower {
        "nvngx_dlss.dll" => Some(UpscalerDll::Dlss),
        "nvngx_dlssg.dll" => Some(UpscalerDll::DlssG),
        "sl.interposer.dll" => Some(UpscalerDll::Streamline),
        "amd_fidelityfx_dx12.dll" | "amd_fidelityfx_framegeneration_dx12.dll" => Some(UpscalerDll::FsrDx12),
        "amd_fidelityfx_vk.dll" => Some(UpscalerDll::FsrVk),
        "libxess.dll" | "libxess_fg.dll" => Some(UpscalerDll::XeSs),
        _ if file_lower.starts_with("ffx_fsr2") && file_lower.ends_with(".dll") => Some(UpscalerDll::Fsr2),
        _ => None,
    }
}

/// Escanea solo firmas de Anti-Cheat dentro de una carpeta de juego.
pub fn detect_anti_cheat(root: &Path) -> Vec<AntiCheatHit> {
    if !root.is_dir() {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut hits = Vec::new();
    for entry in WalkDir::new(root).max_depth(MAX_SCAN_DEPTH).into_iter().flatten() {
        if entry.depth() == 0 {
            continue;
        }
        let name_lower = entry.file_name().to_string_lossy().to_lowercase();
        let is_dir = entry.file_type().is_dir();
        if let Some(kind) = classify_anti_cheat(&name_lower, is_dir) {
            if seen.insert(kind) {
                let rel = entry
                    .path()
                    .strip_prefix(root)
                    .unwrap_or_else(|_| entry.path())
                    .to_string_lossy()
                    .replace('\\', "/");
                hits.push(AntiCheatHit { kind, matched_path: rel });
            }
        }
    }
    hits
}

/// Escanea la carpeta de un juego y su ejecutable configurado (si lo hay) para ubicar la carpeta real de
/// inyeccion, el motor, los upscalers nativos, DX12 y cualquier sistema Anti-Cheat.
pub fn scan_game_dir(root: &Path, configured_exe: Option<&Path>) -> GameScanReport {
    let install_dir = root.to_string_lossy().to_string();
    let mut anti_cheat_seen = HashSet::new();
    let mut anti_cheat = Vec::new();
    let mut upscalers_seen = HashSet::new();
    let mut upscalers = Vec::new();
    let mut ue_shipping_exe: Option<PathBuf> = None;
    let mut upscaler_exe_dir: Option<PathBuf> = None;
    let mut is_game_pass = false;
    let mut is_unity = false;
    let mut is_unreal = false;
    let mut dx12_hint = false;

    if root.is_dir() {
        let mut dirs_with_upscaler: Vec<PathBuf> = Vec::new();
        let mut exe_files: Vec<PathBuf> = Vec::new();

        for entry in WalkDir::new(root).max_depth(MAX_SCAN_DEPTH).into_iter().flatten() {
            if entry.depth() == 0 {
                continue;
            }
            let path = entry.path();
            let name_lower = entry.file_name().to_string_lossy().to_lowercase();
            let is_dir = entry.file_type().is_dir();

            if let Some(kind) = classify_anti_cheat(&name_lower, is_dir) {
                if anti_cheat_seen.insert(kind) {
                    let rel = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
                    anti_cheat.push(AntiCheatHit { kind, matched_path: rel });
                }
            }

            if is_dir {
                if name_lower == "wingdk" {
                    is_game_pass = true;
                }
                continue;
            }

            if name_lower == "microsoftgame.config" {
                is_game_pass = true;
            }
            if name_lower == "unityplayer.dll" {
                is_unity = true;
            }
            if name_lower == "d3d12core.dll" || name_lower == "d3d12.dll" {
                dx12_hint = true;
            }

            if let Some(u) = classify_upscaler_dll(&name_lower) {
                if upscalers_seen.insert(u) {
                    upscalers.push(u);
                }
                if matches!(u, UpscalerDll::FsrDx12 | UpscalerDll::DlssG | UpscalerDll::Streamline) {
                    dx12_hint = true;
                }
                if let Some(parent) = path.parent() {
                    dirs_with_upscaler.push(parent.to_path_buf());
                }
            }

            if name_lower.ends_with(".exe") {
                let path_lower = path.to_string_lossy().to_lowercase().replace('\\', "/");
                if name_lower.ends_with("-win64-shipping.exe")
                    || name_lower.ends_with("-wingdk-shipping.exe")
                    || (path_lower.contains("/binaries/win64/") && !name_lower.contains("crashreport"))
                    || (path_lower.contains("/binaries/wingdk/") && !name_lower.contains("crashreport"))
                {
                    is_unreal = true;
                    dx12_hint = true;
                    if name_lower.ends_with("-wingdk-shipping.exe") || path_lower.contains("/binaries/wingdk/") {
                        is_game_pass = true;
                    }
                    // Priorizar *-Shipping.exe frente a otros ejecutables en Binaries/Win64.
                    let is_shipping = name_lower.contains("shipping.exe");
                    if ue_shipping_exe.is_none() || is_shipping {
                        ue_shipping_exe = Some(path.to_path_buf());
                    }
                }
                exe_files.push(path.to_path_buf());
            }
        }

        // Prioridad 2: carpeta que contiene a la vez un .exe y alguna DLL de upscaler.
        for udir in &dirs_with_upscaler {
            if exe_files.iter().any(|e| e.parent() == Some(udir.as_path())) {
                upscaler_exe_dir = Some(udir.clone());
                break;
            }
        }
        // Si hay DLLs de DLSS/FSR2/XeSS en una carpeta Unreal o junto al exe, tambien suele soportar DX12.
        if !dx12_hint && upscalers.iter().any(|u| matches!(u, UpscalerDll::Dlss | UpscalerDll::Fsr2 | UpscalerDll::XeSs)) {
            dx12_hint = true;
        }
    }

    let real_exe = ue_shipping_exe
        .or_else(|| {
            upscaler_exe_dir.as_ref().and_then(|d| {
                std::fs::read_dir(d)
                    .ok()?
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| p.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("exe")).unwrap_or(false))
            })
        })
        .or_else(|| configured_exe.map(Path::to_path_buf));

    let injection_dir_path = real_exe
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .or(upscaler_exe_dir)
        .or_else(|| root.is_dir().then(|| root.to_path_buf()));

    let existing_dxgi_dll = injection_dir_path
        .as_ref()
        .map(|d| d.join("dxgi.dll").is_file())
        .unwrap_or(false);

    let engine = if is_unreal {
        GameEngineKind::UnrealEngine
    } else if is_unity {
        GameEngineKind::Unity
    } else {
        GameEngineKind::Generic
    };

    GameScanReport {
        install_dir,
        real_exe_path: real_exe.map(|p| p.to_string_lossy().to_string()),
        injection_dir: injection_dir_path.map(|p| p.to_string_lossy().to_string()),
        engine,
        is_game_pass,
        dx12_hint,
        upscalers,
        anti_cheat,
        existing_dxgi_dll,
    }
}
