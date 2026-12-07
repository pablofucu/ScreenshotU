//! Limitador de FPS nativo por driver NVIDIA mediante **NVAPI DRS** (`nvapi64.dll` cargado dinamicamente).
//!
//! - Sin dependencia de RTSS y sin inyeccion de DLLs en procesos de juego (seguro con Anti-Cheat).
//! - Aplica `Max Frame Rate` (`FRL_FPS_ID = 0x10835002`) al perfil de ejecutable del juego ANTES de arrancarlo
//!   y guarda un diario persistente (`nvapi-drs-restore.json`) para restaurar exactamente el valor previo al salir
//!   o tras un cierre inesperado.
//! - Sanea el perfil NVIDIA de `LosslessScaling.exe` (`Max Frame Rate = Off`, `Background Max Frame Rate = Off`)
//!   para que el driver nunca cape los fotogramas generados por LSFG.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use visor_core::framegen::lossless::atomic_write;

pub const NVAPI_JOURNAL_FILE: &str = "nvapi-drs-restore.json";
pub const FRL_FPS_ID: u32 = 0x1083_5002;
pub const BACKGROUND_FRL_FPS_ID: u32 = 0x1083_5005;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NvapiRestoreJournal {
    pub exe_name: String,
    pub profile_name: String,
    pub setting_id: u32,
    pub had_user_setting: bool,
    pub previous_value: u32,
    pub applied_value: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SanitizeOutcome {
    pub checked: bool,
    pub modified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_frl: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_bg_frl: Option<u32>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CapApplyOutcome {
    pub applied_fps: u32,
    pub exe_name: String,
    pub profile_name: String,
    pub message: String,
}

fn journal_path(state_dir: &Path) -> PathBuf {
    state_dir.join(NVAPI_JOURNAL_FILE)
}

fn normalize_exe_basename(exe: &str) -> String {
    Path::new(exe)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(exe)
        .trim()
        .to_ascii_lowercase()
}

/// Comprueba si `nvapi64.dll` esta disponible y acepta sesiones DRS en este equipo.
pub fn is_available() -> bool {
    imp::is_available()
}

/// Asegura que `LosslessScaling.exe` tenga `Max Frame Rate = Off` y `Background Max Frame Rate = Off` en DRS.
pub fn sanitize_lossless_profile() -> Result<SanitizeOutcome, String> {
    imp::sanitize_lossless_profile()
}

/// Aplica `FRL_FPS` (`fps`) al perfil DRS del ejecutable del juego, guardando diario previo para restauracion.
pub fn apply_game_fps_cap(exe_name: &str, fps: u32, state_dir: &Path) -> Result<CapApplyOutcome, String> {
    let base = normalize_exe_basename(exe_name);
    if base.is_empty() {
        return Err("Nombre de ejecutable vacio para perfil NVAPI DRS.".into());
    }
    let clamped = fps.clamp(20, 1000);
    imp::apply_game_fps_cap(&base, clamped, state_dir)
}

/// Restaura el valor previo de `FRL_FPS` anotado en `nvapi-drs-restore.json` (al salir o al recuperar tras crash).
pub fn restore_game_fps_cap(state_dir: &Path) -> Result<bool, String> {
    let jp = journal_path(state_dir);
    if !jp.is_file() {
        return Ok(false);
    }
    let raw = std::fs::read_to_string(&jp)
        .map_err(|e| format!("No se pudo leer diario NVAPI {}: {e}", jp.display()))?;
    let journal: NvapiRestoreJournal = serde_json::from_str(&raw)
        .map_err(|e| format!("Diario NVAPI corrupto: {e}"))?;
    imp::restore_from_journal(&journal)?;
    let _ = std::fs::remove_file(&jp);
    Ok(true)
}

pub fn has_pending_restore(state_dir: &Path) -> bool {
    journal_path(state_dir).is_file()
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::mem::size_of;

    const NVAPI_UNICODE_STRING_MAX: usize = 2048;
    const NVAPI_BINARY_DATA_MAX: usize = 4096;

    const NVAPI_OK: i32 = 0;
    const NVAPI_SETTING_NOT_FOUND: i32 = -160;
    const NVAPI_PROFILE_NOT_FOUND: i32 = -163;
    const NVAPI_EXECUTABLE_NOT_FOUND: i32 = -166;
    const NVAPI_EXECUTABLE_ALREADY_IN_USE: i32 = -167;

    const NVDRS_DWORD_TYPE: u32 = 0;

    // IDs oficiales de `nvapi_QueryInterface`.
    const QI_INITIALIZE: u32 = 0x0150_E828;
    const QI_UNLOAD: u32 = 0xD22B_DD7E;
    const QI_DRS_CREATE_SESSION: u32 = 0x0694_D52E;
    const QI_DRS_DESTROY_SESSION: u32 = 0xDAD9_CFF8;
    const QI_DRS_LOAD_SETTINGS: u32 = 0x375D_BD6B;
    const QI_DRS_SAVE_SETTINGS: u32 = 0xFCBC_7E14;
    const QI_DRS_FIND_PROFILE_BY_NAME: u32 = 0x7E4A_9A0B;
    const QI_DRS_CREATE_PROFILE: u32 = 0xCC17_6068;
    const QI_DRS_FIND_APPLICATION_BY_NAME: u32 = 0xEEE5_66B2;
    const QI_DRS_CREATE_APPLICATION: u32 = 0x4347_A9DE;
    const QI_DRS_GET_SETTING: u32 = 0x73BF_8338;
    const QI_DRS_SET_SETTING: u32 = 0x577D_D202;
    const QI_DRS_DELETE_PROFILE_SETTING: u32 = 0xE4A2_6362;

    type NvApiUnicodeString = [u16; NVAPI_UNICODE_STRING_MAX];
    type NvDrsSessionHandle = *mut c_void;
    type NvDrsProfileHandle = *mut c_void;

    const fn make_nvapi_version<T>(ver: u32) -> u32 {
        (size_of::<T>() as u32) | (ver << 16)
    }

    #[repr(C)]
    struct NvdrsProfileV1 {
        version: u32,
        profile_name: NvApiUnicodeString,
        gpu_support: u32,
        is_predefined: u32,
        num_of_apps: u32,
        num_of_settings: u32,
    }

    impl NvdrsProfileV1 {
        fn new(name: &str) -> Self {
            Self {
                version: make_nvapi_version::<Self>(1),
                profile_name: encode_nv_unicode(name),
                gpu_support: 0,
                is_predefined: 0,
                num_of_apps: 0,
                num_of_settings: 0,
            }
        }
    }

    #[repr(C)]
    struct NvdrsApplicationV3 {
        version: u32,
        is_predefined: u32,
        app_name: NvApiUnicodeString,
        user_friendly_name: NvApiUnicodeString,
        launcher: NvApiUnicodeString,
        file_in_folder: NvApiUnicodeString,
        flags: u32,
    }

    impl NvdrsApplicationV3 {
        fn new(app_name: &str) -> Self {
            Self {
                version: make_nvapi_version::<Self>(3),
                is_predefined: 0,
                app_name: encode_nv_unicode(app_name),
                user_friendly_name: encode_nv_unicode(app_name),
                launcher: [0u16; NVAPI_UNICODE_STRING_MAX],
                file_in_folder: [0u16; NVAPI_UNICODE_STRING_MAX],
                flags: 0,
            }
        }
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    struct NvdrsBinarySetting {
        value_length: u32,
        value_data: [u8; NVAPI_BINARY_DATA_MAX],
    }

    #[repr(C)]
    #[derive(Copy, Clone)]
    union NvdrsSettingValue {
        u32_value: u32,
        binary_value: NvdrsBinarySetting,
        wsz_value: NvApiUnicodeString,
    }

    #[repr(C)]
    struct NvdrsSettingV1 {
        version: u32,
        setting_name: NvApiUnicodeString,
        setting_id: u32,
        setting_type: u32,
        setting_location: u32,
        is_current_predefined: u32,
        is_predefined_valid: u32,
        predefined_value: NvdrsSettingValue,
        current_value: NvdrsSettingValue,
    }

    impl NvdrsSettingV1 {
        fn zeroed_dword(setting_id: u32, value: u32) -> Self {
            let mut s = Self::empty();
            s.setting_id = setting_id;
            s.setting_type = NVDRS_DWORD_TYPE;
            s.current_value = NvdrsSettingValue { u32_value: value };
            s
        }

        fn empty() -> Self {
            Self {
                version: make_nvapi_version::<Self>(1),
                setting_name: [0u16; NVAPI_UNICODE_STRING_MAX],
                setting_id: 0,
                setting_type: NVDRS_DWORD_TYPE,
                setting_location: 0,
                is_current_predefined: 0,
                is_predefined_valid: 0,
                predefined_value: NvdrsSettingValue { u32_value: 0 },
                current_value: NvdrsSettingValue { u32_value: 0 },
            }
        }
    }

    fn encode_nv_unicode(s: &str) -> NvApiUnicodeString {
        let mut buf = [0u16; NVAPI_UNICODE_STRING_MAX];
        for (dst, ch) in buf.iter_mut().take(NVAPI_UNICODE_STRING_MAX - 1).zip(s.encode_utf16()) {
            *dst = ch;
        }
        buf
    }

    type FnQueryInterface = unsafe extern "C" fn(u32) -> *const c_void;
    type FnInitialize = unsafe extern "C" fn() -> i32;
    type FnUnload = unsafe extern "C" fn() -> i32;
    type FnDrsCreateSession = unsafe extern "C" fn(*mut NvDrsSessionHandle) -> i32;
    type FnDrsDestroySession = unsafe extern "C" fn(NvDrsSessionHandle) -> i32;
    type FnDrsLoadSettings = unsafe extern "C" fn(NvDrsSessionHandle) -> i32;
    type FnDrsSaveSettings = unsafe extern "C" fn(NvDrsSessionHandle) -> i32;
    type FnDrsFindProfileByName =
        unsafe extern "C" fn(NvDrsSessionHandle, *mut u16, *mut NvDrsProfileHandle) -> i32;
    type FnDrsCreateProfile =
        unsafe extern "C" fn(NvDrsSessionHandle, *mut NvdrsProfileV1, *mut NvDrsProfileHandle) -> i32;
    type FnDrsFindApplicationByName = unsafe extern "C" fn(
        NvDrsSessionHandle,
        *mut u16,
        *mut NvDrsProfileHandle,
        *mut NvdrsApplicationV3,
    ) -> i32;
    type FnDrsCreateApplication =
        unsafe extern "C" fn(NvDrsSessionHandle, NvDrsProfileHandle, *mut NvdrsApplicationV3) -> i32;
    type FnDrsGetSetting =
        unsafe extern "C" fn(NvDrsSessionHandle, NvDrsProfileHandle, u32, *mut NvdrsSettingV1) -> i32;
    type FnDrsSetSetting =
        unsafe extern "C" fn(NvDrsSessionHandle, NvDrsProfileHandle, *mut NvdrsSettingV1) -> i32;
    type FnDrsDeleteProfileSetting =
        unsafe extern "C" fn(NvDrsSessionHandle, NvDrsProfileHandle, u32) -> i32;

    struct NvApiDrs {
        _lib: libloading::Library,
        session: NvDrsSessionHandle,
        fn_unload: FnUnload,
        fn_destroy_session: FnDrsDestroySession,
        fn_save_settings: FnDrsSaveSettings,
        fn_find_profile_by_name: FnDrsFindProfileByName,
        fn_create_profile: FnDrsCreateProfile,
        fn_find_app_by_name: FnDrsFindApplicationByName,
        fn_create_app: FnDrsCreateApplication,
        fn_get_setting: FnDrsGetSetting,
        fn_set_setting: FnDrsSetSetting,
        fn_delete_setting: FnDrsDeleteProfileSetting,
    }

    unsafe fn resolve<T: Copy>(qi: FnQueryInterface, id: u32, name: &str) -> Result<T, String> {
        let ptr = qi(id);
        if ptr.is_null() {
            return Err(format!("nvapi_QueryInterface no devolvio {name} (0x{id:08X})"));
        }
        Ok(std::mem::transmute_copy(&ptr))
    }

    impl NvApiDrs {
        fn open() -> Result<Self, String> {
            unsafe {
                let lib = libloading::Library::new("nvapi64.dll")
                    .map_err(|e| format!("nvapi64.dll no disponible: {e}"))?;
                let qi: FnQueryInterface = *lib
                    .get::<FnQueryInterface>(b"nvapi_QueryInterface")
                    .map_err(|e| format!("Simbolo nvapi_QueryInterface ausente: {e}"))?;

                let fn_init: FnInitialize = resolve(qi, QI_INITIALIZE, "NvAPI_Initialize")?;
                let fn_unload: FnUnload = resolve(qi, QI_UNLOAD, "NvAPI_Unload")?;
                let fn_create_session: FnDrsCreateSession =
                    resolve(qi, QI_DRS_CREATE_SESSION, "NvAPI_DRS_CreateSession")?;
                let fn_destroy_session: FnDrsDestroySession =
                    resolve(qi, QI_DRS_DESTROY_SESSION, "NvAPI_DRS_DestroySession")?;
                let fn_load_settings: FnDrsLoadSettings =
                    resolve(qi, QI_DRS_LOAD_SETTINGS, "NvAPI_DRS_LoadSettings")?;
                let fn_save_settings: FnDrsSaveSettings =
                    resolve(qi, QI_DRS_SAVE_SETTINGS, "NvAPI_DRS_SaveSettings")?;
                let fn_find_profile_by_name: FnDrsFindProfileByName =
                    resolve(qi, QI_DRS_FIND_PROFILE_BY_NAME, "NvAPI_DRS_FindProfileByName")?;
                let fn_create_profile: FnDrsCreateProfile =
                    resolve(qi, QI_DRS_CREATE_PROFILE, "NvAPI_DRS_CreateProfile")?;
                let fn_find_app_by_name: FnDrsFindApplicationByName =
                    resolve(qi, QI_DRS_FIND_APPLICATION_BY_NAME, "NvAPI_DRS_FindApplicationByName")?;
                let fn_create_app: FnDrsCreateApplication =
                    resolve(qi, QI_DRS_CREATE_APPLICATION, "NvAPI_DRS_CreateApplication")?;
                let fn_get_setting: FnDrsGetSetting =
                    resolve(qi, QI_DRS_GET_SETTING, "NvAPI_DRS_GetSetting")?;
                let fn_set_setting: FnDrsSetSetting =
                    resolve(qi, QI_DRS_SET_SETTING, "NvAPI_DRS_SetSetting")?;
                let fn_delete_setting: FnDrsDeleteProfileSetting =
                    resolve(qi, QI_DRS_DELETE_PROFILE_SETTING, "NvAPI_DRS_DeleteProfileSetting")?;

                let st = fn_init();
                if st != NVAPI_OK {
                    return Err(format!("NvAPI_Initialize fallo (codigo {st})"));
                }

                let mut session: NvDrsSessionHandle = std::ptr::null_mut();
                let st = fn_create_session(&mut session);
                if st != NVAPI_OK || session.is_null() {
                    let _ = fn_unload();
                    return Err(format!("NvAPI_DRS_CreateSession fallo (codigo {st})"));
                }

                let st = fn_load_settings(session);
                if st != NVAPI_OK {
                    let _ = fn_destroy_session(session);
                    let _ = fn_unload();
                    return Err(format!("NvAPI_DRS_LoadSettings fallo (codigo {st})"));
                }

                Ok(Self {
                    _lib: lib,
                    session,
                    fn_unload,
                    fn_destroy_session,
                    fn_save_settings,
                    fn_find_profile_by_name,
                    fn_create_profile,
                    fn_find_app_by_name,
                    fn_create_app,
                    fn_get_setting,
                    fn_set_setting,
                    fn_delete_setting,
                })
            }
        }

        fn find_app_profile(&self, exe_name: &str) -> Result<Option<NvDrsProfileHandle>, String> {
            unsafe {
                let mut app_w = encode_nv_unicode(exe_name);
                let mut profile: NvDrsProfileHandle = std::ptr::null_mut();
                let mut app = NvdrsApplicationV3::new(exe_name);
                let st = (self.fn_find_app_by_name)(self.session, app_w.as_mut_ptr(), &mut profile, &mut app);
                if st == NVAPI_OK && !profile.is_null() {
                    Ok(Some(profile))
                } else if st == NVAPI_EXECUTABLE_NOT_FOUND || st == NVAPI_PROFILE_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(format!("NvAPI_DRS_FindApplicationByName({exe_name}) devolvio {st}"))
                }
            }
        }

        fn find_profile_by_name(&self, name: &str) -> Result<Option<NvDrsProfileHandle>, String> {
            unsafe {
                let mut name_w = encode_nv_unicode(name);
                let mut profile: NvDrsProfileHandle = std::ptr::null_mut();
                let st = (self.fn_find_profile_by_name)(self.session, name_w.as_mut_ptr(), &mut profile);
                if st == NVAPI_OK && !profile.is_null() {
                    Ok(Some(profile))
                } else if st == NVAPI_PROFILE_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(format!("NvAPI_DRS_FindProfileByName({name}) devolvio {st}"))
                }
            }
        }

        fn find_or_create_profile_for_exe(
            &self,
            exe_name: &str,
            fallback_profile_name: &str,
        ) -> Result<NvDrsProfileHandle, String> {
            if let Some(p) = self.find_app_profile(exe_name)? {
                return Ok(p);
            }
            let profile = match self.find_profile_by_name(fallback_profile_name)? {
                Some(p) => p,
                None => unsafe {
                    let mut pinfo = NvdrsProfileV1::new(fallback_profile_name);
                    let mut handle: NvDrsProfileHandle = std::ptr::null_mut();
                    let st = (self.fn_create_profile)(self.session, &mut pinfo, &mut handle);
                    if st != NVAPI_OK || handle.is_null() {
                        return Err(format!("NvAPI_DRS_CreateProfile fallo (codigo {st})"));
                    }
                    handle
                },
            };
            unsafe {
                let mut app = NvdrsApplicationV3::new(exe_name);
                let st = (self.fn_create_app)(self.session, profile, &mut app);
                if st != NVAPI_OK && st != NVAPI_EXECUTABLE_ALREADY_IN_USE {
                    return Err(format!("NvAPI_DRS_CreateApplication({exe_name}) fallo (codigo {st})"));
                }
            }
            Ok(profile)
        }

        /// Devuelve `Ok(Some((is_user_defined, value)))` o `Ok(None)` si el ajuste no existe en el perfil.
        fn get_dword(&self, profile: NvDrsProfileHandle, setting_id: u32) -> Result<Option<(bool, u32)>, String> {
            unsafe {
                let mut s = NvdrsSettingV1::empty();
                let st = (self.fn_get_setting)(self.session, profile, setting_id, &mut s);
                if st == NVAPI_OK {
                    let user_defined = s.is_current_predefined == 0;
                    Ok(Some((user_defined, s.current_value.u32_value)))
                } else if st == NVAPI_SETTING_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(format!("NvAPI_DRS_GetSetting(0x{setting_id:08X}) devolvio {st}"))
                }
            }
        }

        fn set_dword(&self, profile: NvDrsProfileHandle, setting_id: u32, value: u32) -> Result<(), String> {
            unsafe {
                let mut s = NvdrsSettingV1::zeroed_dword(setting_id, value);
                let st = (self.fn_set_setting)(self.session, profile, &mut s);
                if st == NVAPI_OK {
                    Ok(())
                } else {
                    Err(format!("NvAPI_DRS_SetSetting(0x{setting_id:08X}={value}) devolvio {st}"))
                }
            }
        }

        fn delete_setting(&self, profile: NvDrsProfileHandle, setting_id: u32) -> Result<(), String> {
            unsafe {
                let st = (self.fn_delete_setting)(self.session, profile, setting_id);
                if st == NVAPI_OK || st == NVAPI_SETTING_NOT_FOUND {
                    Ok(())
                } else {
                    Err(format!("NvAPI_DRS_DeleteProfileSetting(0x{setting_id:08X}) devolvio {st}"))
                }
            }
        }

        fn save(&self) -> Result<(), String> {
            unsafe {
                let st = (self.fn_save_settings)(self.session);
                if st == NVAPI_OK {
                    Ok(())
                } else {
                    Err(format!("NvAPI_DRS_SaveSettings fallo (codigo {st})"))
                }
            }
        }
    }

    impl Drop for NvApiDrs {
        fn drop(&mut self) {
            unsafe {
                if !self.session.is_null() {
                    let _ = (self.fn_destroy_session)(self.session);
                }
                let _ = (self.fn_unload)();
            }
        }
    }

    pub fn is_available() -> bool {
        NvApiDrs::open().is_ok()
    }

    pub fn sanitize_lossless_profile() -> Result<SanitizeOutcome, String> {
        let drs = NvApiDrs::open()?;
        let profile = drs.find_or_create_profile_for_exe("losslessscaling.exe", "Lossless Scaling")?;

        let prev_frl = drs.get_dword(profile, FRL_FPS_ID)?;
        let prev_bg = drs.get_dword(profile, BACKGROUND_FRL_FPS_ID)?;

        let mut modified = false;
        // Asegurar explicitamente `0` (Off) en ambos para que ni un limite global de NVIDIA cape LSFG.
        if !matches!(prev_frl, Some((true, 0))) {
            drs.set_dword(profile, FRL_FPS_ID, 0)?;
            modified = true;
        }
        if !matches!(prev_bg, Some((true, 0))) {
            // En drivers muy antiguos puede no existir 0x10835005; ignorar error sin romper el saneado principal.
            if drs.set_dword(profile, BACKGROUND_FRL_FPS_ID, 0).is_ok() {
                modified = true;
            }
        }
        if modified {
            drs.save()?;
        }

        let msg = if modified {
            "Perfil NVIDIA de LosslessScaling.exe saneado (Max Frame Rate = Off, Background Max Frame Rate = Off).".into()
        } else {
            "Perfil NVIDIA de LosslessScaling.exe ya estaba limpio (sin limite de FPS).".into()
        };

        Ok(SanitizeOutcome {
            checked: true,
            modified,
            prev_frl: prev_frl.map(|(_, v)| v),
            prev_bg_frl: prev_bg.map(|(_, v)| v),
            message: msg,
        })
    }

    pub fn apply_game_fps_cap(exe_name: &str, fps: u32, state_dir: &Path) -> Result<CapApplyOutcome, String> {
        // Si quedo un diario de una sesion anterior colgada para otro ejecutable, restaurarlo primero.
        let jp = journal_path(state_dir);
        let existing_same = if jp.is_file() {
            let prev: Option<NvapiRestoreJournal> = std::fs::read_to_string(&jp)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok());
            match prev {
                Some(j) if j.exe_name.eq_ignore_ascii_case(exe_name) => Some(j),
                Some(other) => {
                    let _ = restore_from_journal(&other);
                    let _ = std::fs::remove_file(&jp);
                    None
                }
                None => None,
            }
        } else {
            None
        };

        let drs = NvApiDrs::open()?;
        let profile_name = format!("Visor - {exe_name}");
        let profile = drs.find_or_create_profile_for_exe(exe_name, &profile_name)?;

        let (had_user_setting, previous_value) = match existing_same {
            Some(j) => (j.had_user_setting, j.previous_value),
            None => match drs.get_dword(profile, FRL_FPS_ID)? {
                Some((user_def, val)) => (user_def, val),
                None => (false, 0),
            },
        };

        let journal = NvapiRestoreJournal {
            exe_name: exe_name.to_string(),
            profile_name: profile_name.clone(),
            setting_id: FRL_FPS_ID,
            had_user_setting,
            previous_value,
            applied_value: fps,
        };
        let bytes = serde_json::to_vec_pretty(&journal).map_err(|e| e.to_string())?;
        atomic_write(&jp, &bytes).map_err(|e| format!("No se pudo guardar diario NVAPI: {e}"))?;

        drs.set_dword(profile, FRL_FPS_ID, fps)?;
        drs.save()?;

        Ok(CapApplyOutcome {
            applied_fps: fps,
            exe_name: exe_name.to_string(),
            profile_name,
            message: format!("Limite NVAPI DRS aplicado a {exe_name}: {fps} FPS (se restaurara al salir)."),
        })
    }

    pub fn restore_from_journal(journal: &NvapiRestoreJournal) -> Result<(), String> {
        let drs = NvApiDrs::open()?;
        let profile = drs
            .find_app_profile(&journal.exe_name)?
            .or(drs.find_profile_by_name(&journal.profile_name)?);
        let Some(profile) = profile else {
            return Ok(());
        };
        if journal.had_user_setting {
            drs.set_dword(profile, journal.setting_id, journal.previous_value)?;
        } else {
            drs.delete_setting(profile, journal.setting_id)?;
        }
        drs.save()
    }

    #[cfg(test)]
    pub fn test_abi_and_readonly_session() {
        assert_eq!(size_of::<NvdrsProfileV1>(), 4116);
        assert_eq!(size_of::<NvdrsApplicationV3>(), 16396);
        assert_eq!(size_of::<NvdrsSettingV1>(), 12320);
        if let Ok(drs) = NvApiDrs::open() {
            // Consultas de solo lectura contra el driver real (no modifica ni guarda ningun perfil).
            let res = drs.find_app_profile("losslessscaling.exe");
            assert!(res.is_ok(), "find_app_profile fallo con ABI real: {res:?}");
            let base = drs.find_profile_by_name("Base Profile");
            assert!(base.is_ok(), "find_profile_by_name fallo con ABI real: {base:?}");
            if let Ok(Some(prof)) = base.or(res) {
                let frl = drs.get_dword(prof, FRL_FPS_ID);
                assert!(frl.is_ok(), "get_dword(FRL_FPS_ID) fallo: {frl:?}");
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn is_available() -> bool {
        false
    }
    pub fn sanitize_lossless_profile() -> Result<SanitizeOutcome, String> {
        Err("NVAPI DRS solo esta disponible en Windows".into())
    }
    pub fn apply_game_fps_cap(_exe_name: &str, _fps: u32, _state_dir: &Path) -> Result<CapApplyOutcome, String> {
        Err("NVAPI DRS solo esta disponible en Windows".into())
    }
    pub fn restore_from_journal(_journal: &NvapiRestoreJournal) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn nvapi_drs_struct_sizes_and_readonly_probe() {
        // Verifica el layout C exacto que exige `MAKE_NVAPI_VERSION` en nvapi64.dll.
        assert_eq!(FRL_FPS_ID, 0x1083_5002);
        assert_eq!(BACKGROUND_FRL_FPS_ID, 0x1083_5005);
        imp::test_abi_and_readonly_session();
    }
}
