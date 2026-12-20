//! Interfaz C ABI (`visor_haptics.dll`) consumida por `VisorNexusEngine` (P/Invoke)
//! y utilizable desde cualquier host nativo sin GC.

use crate::dsp::{preset_config, HapticsConfig, HapticsEngine, PACKET_BYTES};
use crate::quantizer::BLOCK_48K;
use std::slice;

pub const ABI_VERSION: u32 = 3;

#[no_mangle]
pub extern "C" fn visor_haptics_abi_version() -> u32 {
    ABI_VERSION
}

#[no_mangle]
pub extern "C" fn visor_haptics_default_config() -> HapticsConfig {
    HapticsConfig::default()
}

/// Devuelve un preset afinado (`0` = Equilibrado, `1` = Acción/Shooter, `2` = Carreras, `3` = Cinematográfico).
#[no_mangle]
pub extern "C" fn visor_haptics_preset_config(preset_id: u32) -> HapticsConfig {
    preset_config(preset_id)
}

#[no_mangle]
pub unsafe extern "C" fn visor_haptics_create(cfg: *const HapticsConfig) -> *mut HapticsEngine {
    let config = if cfg.is_null() {
        HapticsConfig::default()
    } else {
        *cfg
    };
    Box::into_raw(Box::new(HapticsEngine::new(config)))
}

#[no_mangle]
pub unsafe extern "C" fn visor_haptics_destroy(engine: *mut HapticsEngine) {
    if !engine.is_null() {
        drop(Box::from_raw(engine));
    }
}

#[no_mangle]
pub unsafe extern "C" fn visor_haptics_reset(engine: *mut HapticsEngine) {
    if let Some(e) = engine.as_mut() {
        e.reset();
    }
}

#[no_mangle]
pub unsafe extern "C" fn visor_haptics_update_config(
    engine: *mut HapticsEngine,
    cfg: *const HapticsConfig,
) {
    if let (Some(e), Some(c)) = (engine.as_mut(), cfg.as_ref()) {
        e.update_config(*c);
    }
}

#[no_mangle]
pub unsafe extern "C" fn visor_haptics_set_rumble(
    engine: *mut HapticsEngine,
    heavy: u8,
    light: u8,
) {
    if let Some(e) = engine.as_mut() {
        e.set_rumble(heavy, light);
    }
}

/// Procesa exactamente 512 frames @ 48 kHz (`in_l`, `in_r`, `in_lfe` opcional) y escribe
/// 64 bytes (`32` frames estéreo `i8` @ 3 kHz) en `out_packet_64`.
/// Devuelve `DtxAction` (`0` = Idle, `1` = SendAudio, `2` = SendZeroFlush), o `-1` si hay error.
#[no_mangle]
pub unsafe extern "C" fn visor_haptics_process_block_48k(
    engine: *mut HapticsEngine,
    in_l: *const f32,
    in_r: *const f32,
    in_lfe: *const f32,
    out_packet_64: *mut i8,
) -> i32 {
    let Some(e) = engine.as_mut() else {
        return -1;
    };
    if in_l.is_null() || in_r.is_null() || out_packet_64.is_null() {
        return -1;
    }
    let l_arr: &[f32; BLOCK_48K] = &*(in_l as *const [f32; BLOCK_48K]);
    let r_arr: &[f32; BLOCK_48K] = &*(in_r as *const [f32; BLOCK_48K]);
    let lfe_opt = if in_lfe.is_null() {
        None
    } else {
        Some(&*(in_lfe as *const [f32; BLOCK_48K]))
    };
    let out_arr: &mut [i8; PACKET_BYTES] = &mut *(out_packet_64 as *mut [i8; PACKET_BYTES]);
    e.process_block_48k(l_arr, r_arr, lfe_opt, out_arr) as i32
}

/// Alimenta `frame_count` frames estéreo intercalados (`in_lr`, longitud `frame_count * 2`) a `sample_rate` Hz.
/// Escribe hasta `max_out_packets` paquetes de 64 bytes en `out_packets` y sus acciones DTX en `out_actions`.
/// Devuelve el número de paquetes escritos, o `-1` si algún puntero obligatorio es nulo.
#[no_mangle]
pub unsafe extern "C" fn visor_haptics_push_stereo(
    engine: *mut HapticsEngine,
    sample_rate: u32,
    in_lr: *const f32,
    frame_count: u32,
    out_packets: *mut i8,
    out_actions: *mut i32,
    max_out_packets: u32,
) -> i32 {
    let Some(e) = engine.as_mut() else {
        return -1;
    };
    if in_lr.is_null() || out_packets.is_null() || out_actions.is_null() {
        return -1;
    }
    if frame_count == 0 || max_out_packets == 0 {
        return 0;
    }
    let in_slice = slice::from_raw_parts(in_lr, (frame_count as usize) * 2);
    let out_pkts = slice::from_raw_parts_mut(out_packets, (max_out_packets as usize) * PACKET_BYTES);
    let out_acts = slice::from_raw_parts_mut(out_actions, max_out_packets as usize);
    e.push_stereo_interleaved(sample_rate, in_slice, out_pkts, out_acts) as i32
}
