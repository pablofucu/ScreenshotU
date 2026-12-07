//! Inspector de hardware en Windows (`HardwareInspector`):
//! - Resolucion fisica y tasa de refresco reales del monitor objetivo (`EnumDisplaySettingsExW`, inmune a DPI).
//! - Enumeracion DXGI de GPUs con preferencia `HIGH_PERFORMANCE`, VRAM dedicada y deteccion Dual GPU (sin WARP/IDD).
//! - Deteccion exacta de HDR en Windows 11 24H2+ (`RtlGetVersion` + `DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2`,
//!   evitando falsos positivos cuando ACM esta activo en SDR).
//! - Soporte de VRR (`DXGI_FEATURE_PRESENT_ALLOW_TEARING`) y estado de HAGS (`HwSchMode` en el Registro).

use visor_core::framegen::{GpuInfo, GpuVendor, HardwareSummary, MonitorInfo};

/// Inspecciona el hardware del sistema respecto al monitor `target_device` (o el principal si es `None`).
pub fn inspect(target_device: Option<&str>) -> HardwareSummary {
    #[cfg(windows)]
    {
        imp::inspect(target_device)
    }
    #[cfg(not(windows))]
    {
        let _ = target_device;
        HardwareSummary {
            windows_build: 0,
            hags_enabled: None,
            monitor_count: 1,
            target_monitor: MonitorInfo {
                device: String::new(),
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                hdr_active: false,
                vrr_supported: false,
                primary: true,
            },
            primary_gpu: None,
            gpus: Vec::new(),
            dual_gpu_capable: false,
        }
    }
}

/// Inspecciona el hardware tomando como monitor objetivo el de la ventana dada (`hwnd`).
pub fn inspect_for_window(hwnd: isize) -> HardwareSummary {
    let dev = crate::display::of_window(hwnd).map(|m| m.device);
    inspect(dev.as_deref())
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_TYPE,
        DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        QDC_ONLY_ACTIVE_PATHS,
    };
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, IDXGIFactory5, IDXGIFactory6, DXGI_ADAPTER_FLAG,
        DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_FEATURE_PRESENT_ALLOW_TEARING, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
    };
    use windows::Win32::Graphics::Gdi::{EnumDisplaySettingsExW, DEVMODEW, ENUM_CURRENT_SETTINGS};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD};

    const DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2: i32 = 15;
    const DISPLAYCONFIG_ADVANCED_COLOR_MODE_HDR: i32 = 2;

    #[repr(C)]
    struct OsVersionInfoW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }

    #[repr(C)]
    struct DisplayConfigGetAdvancedColorInfo2 {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        flags: u32,
        color_encoding: i32,
        bits_per_color_channel: u32,
        active_color_mode: i32,
    }

    fn wide(s: &str) -> Vec<u16> {
        std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn from_wide(b: &[u16]) -> String {
        let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        String::from_utf16_lossy(&b[..n])
    }

    /// Build real de Windows mediante `RtlGetVersion` en `ntdll.dll` (no depende del manifiesto).
    fn windows_build() -> u32 {
        unsafe {
            let Ok(lib) = libloading::Library::new("ntdll.dll") else { return 0 };
            let Ok(rtl_get_version) = lib.get::<unsafe extern "system" fn(*mut OsVersionInfoW) -> i32>(b"RtlGetVersion") else {
                return 0;
            };
            let mut info = OsVersionInfoW {
                dw_os_version_info_size: std::mem::size_of::<OsVersionInfoW>() as u32,
                dw_major_version: 0,
                dw_minor_version: 0,
                dw_build_number: 0,
                dw_platform_id: 0,
                sz_csd_version: [0; 128],
            };
            if rtl_get_version(&mut info) == 0 {
                info.dw_build_number
            } else {
                0
            }
        }
    }

    /// Lee HAGS (`HwSchMode`): `2` = ON, `1` = OFF, ausente = `None`.
    fn hags_enabled() -> Option<bool> {
        unsafe {
            let mut val: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let st = RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers"),
                w!("HwSchMode"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut val as *mut u32 as *mut c_void),
                Some(&mut size),
            );
            if st.is_err() {
                return None;
            }
            match val {
                2 => Some(true),
                1 => Some(false),
                _ => None,
            }
        }
    }

    /// Enumera GPUs fisicas por preferencia `HIGH_PERFORMANCE` y comprueba soporte de tearing/VRR en DXGI.
    fn enumerate_dxgi() -> (Vec<GpuInfo>, bool) {
        unsafe {
            let mut gpus = Vec::new();
            let vrr_tearing = match CreateDXGIFactory1::<IDXGIFactory5>() {
                Ok(f5) => {
                    let mut allow: i32 = 0;
                    f5.CheckFeatureSupport(
                        DXGI_FEATURE_PRESENT_ALLOW_TEARING,
                        &mut allow as *mut i32 as *mut c_void,
                        std::mem::size_of::<i32>() as u32,
                    )
                    .is_ok()
                        && allow != 0
                }
                Err(_) => false,
            };

            let push_adapter = |gpus: &mut Vec<GpuInfo>, a: IDXGIAdapter1| {
                let Ok(d) = a.GetDesc1() else { return };
                if DXGI_ADAPTER_FLAG(d.Flags as i32) & DXGI_ADAPTER_FLAG_SOFTWARE != DXGI_ADAPTER_FLAG(0) {
                    return;
                }
                let name = from_wide(&d.Description).trim().to_string();
                let lower = name.to_ascii_lowercase();
                if lower.contains("microsoft basic render") || lower.contains("sudomaker") {
                    return;
                }
                let vram = d.DedicatedVideoMemory as u64;
                // Evita duplicar el mismo adaptador por LUID si la enumeracion lo devuelve mas de una vez.
                if gpus.iter().any(|g| g.luid_low == d.AdapterLuid.LowPart && g.luid_high == d.AdapterLuid.HighPart) {
                    return;
                }
                let idx = gpus.len() as u32;
                gpus.push(GpuInfo {
                    index: idx,
                    name,
                    vendor: GpuVendor::from_pci_vendor_id(d.VendorId),
                    vendor_id: d.VendorId,
                    dedicated_vram_bytes: vram,
                    luid_low: d.AdapterLuid.LowPart,
                    luid_high: d.AdapterLuid.HighPart,
                });
            };

            if let Ok(f6) = CreateDXGIFactory1::<IDXGIFactory6>() {
                let mut i = 0u32;
                while let Ok(a) = f6.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE) {
                    i += 1;
                    push_adapter(&mut gpus, a);
                }
            } else if let Ok(f1) = CreateDXGIFactory1::<IDXGIFactory1>() {
                let mut i = 0u32;
                while let Ok(a) = f1.EnumAdapters1(i) {
                    i += 1;
                    push_adapter(&mut gpus, a);
                }
            }

            (gpus, vrr_tearing)
        }
    }

    /// Resolucion fisica y tasa de refresco real del dispositivo (`\\.\DISPLAY1`).
    fn display_mode(device: &str) -> Option<(u32, u32, u32)> {
        unsafe {
            let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
            let wdev = wide(device);
            if EnumDisplaySettingsExW(PCWSTR(wdev.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm, Default::default()).as_bool() {
                let hz = if dm.dmDisplayFrequency >= 24 { dm.dmDisplayFrequency } else { 60 };
                Some((dm.dmPelsWidth, dm.dmPelsHeight, hz))
            } else {
                None
            }
        }
    }

    /// Deteccion exacta de HDR en el dispositivo `device`, distinguiendo HDR de SDR+ACM en Win11 24H2+.
    fn monitor_hdr_active(device: &str, build: u32) -> bool {
        unsafe {
            let mut path_count = 0u32;
            let mut mode_count = 0u32;
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count).is_err()
                || path_count == 0
            {
                return false;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
            if QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
            .is_err()
            {
                return false;
            }

            for path in paths.iter().take(path_count as usize) {
                let mut src_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
                src_name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
                src_name.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
                src_name.header.adapterId = path.sourceInfo.adapterId;
                src_name.header.id = path.sourceInfo.id;
                if DisplayConfigGetDeviceInfo(&mut src_name.header) != 0 {
                    continue;
                }
                let gdi_name = from_wide(&src_name.viewGdiDeviceName);
                if !gdi_name.eq_ignore_ascii_case(device) {
                    continue;
                }

                if build >= 26100 {
                    let mut info2 = DisplayConfigGetAdvancedColorInfo2 {
                        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                            r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO_2),
                            size: std::mem::size_of::<DisplayConfigGetAdvancedColorInfo2>() as u32,
                            adapterId: path.targetInfo.adapterId,
                            id: path.targetInfo.id,
                        },
                        flags: 0,
                        color_encoding: 0,
                        bits_per_color_channel: 0,
                        active_color_mode: 0,
                    };
                    if DisplayConfigGetDeviceInfo(&mut info2.header) == 0 {
                        return info2.active_color_mode == DISPLAYCONFIG_ADVANCED_COLOR_MODE_HDR;
                    }
                }

                // Fallback clasico (< Win11 24H2 o si v2 devolvio error).
                let mut info1 = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
                info1.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
                info1.header.size = std::mem::size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
                info1.header.adapterId = path.targetInfo.adapterId;
                info1.header.id = path.targetInfo.id;
                if DisplayConfigGetDeviceInfo(&mut info1.header) == 0 {
                    // Bit 1 (`advancedColorEnabled`) indica HDR activo en versiones previas a ACM 24H2.
                    let val = info1.Anonymous.value;
                    return (val & 0x2) != 0;
                }
            }
            false
        }
    }

    pub fn inspect(target_device: Option<&str>) -> HardwareSummary {
        let build = windows_build();
        let hags = hags_enabled();
        let (gpus, vrr_supported) = enumerate_dxgi();

        // Segunda GPU fisica capaz (dGPU adicional o iGPU moderna con >= 512 MB dedicados/asignados).
        let capable_gpus = gpus
            .iter()
            .filter(|g| g.vendor != GpuVendor::Other && g.dedicated_vram_bytes >= 512 * 1024 * 1024)
            .count();
        let dual_gpu_capable = capable_gpus >= 2;
        let primary_gpu = gpus.first().cloned();

        let mons = crate::display::monitors();
        let monitor_count = mons.len().max(1) as u32;
        let chosen = target_device
            .and_then(|d| mons.iter().find(|m| m.device.eq_ignore_ascii_case(d)))
            .or_else(|| mons.iter().find(|m| m.primary))
            .or_else(|| mons.first());

        let target_monitor = match chosen {
            Some(m) => {
                let (w, h, hz) = display_mode(&m.device).unwrap_or((m.w, m.h, 60));
                let hdr_active = monitor_hdr_active(&m.device, build);
                MonitorInfo {
                    device: m.device.clone(),
                    width: w,
                    height: h,
                    refresh_hz: hz,
                    hdr_active,
                    vrr_supported,
                    primary: m.primary,
                }
            }
            None => MonitorInfo {
                device: String::new(),
                width: 1920,
                height: 1080,
                refresh_hz: 60,
                hdr_active: false,
                vrr_supported,
                primary: true,
            },
        };

        HardwareSummary {
            windows_build: build,
            hags_enabled: hags,
            monitor_count,
            target_monitor,
            primary_gpu,
            gpus,
            dual_gpu_capable,
        }
    }
}
