//! Protocolo Bluetooth HID del Sony DualSense / DualSense Edge en Windows (byte a byte):
//! - CRC-32 IEEE 802.3 con semilla virtual `0xA2` (no escrita en el buffer).
//! - Reporte `0x31` (78 bytes lógicos + padding a `547` bytes para `WriteFile`) de armado previo.
//! - Reporte `0x32` (142 bytes lógicos + padding a `547` bytes) de streaming háptico `3 kHz i8`.
//! - Aritmética entera exacta de 128 bits para el pacer QPC de `10.666667 ms` (`32 / 3000 s`) sin deriva.

use crate::dsp::PACKET_BYTES;

pub const DUALSENSE_VID: u16 = 0x054C;
pub const DUALSENSE_PID: u16 = 0x0CE6;
pub const DUALSENSE_EDGE_PID: u16 = 0x0DF2;

pub const REPORT_31_LOGICAL_LEN: usize = 78;
pub const REPORT_32_LOGICAL_LEN: usize = 142;
pub const WIN_BT_OUTPUT_REPORT_LEN: usize = 547;

/// Semilla virtual BT HIDP `DATA | OUTPUT` (nunca se escribe en el buffer).
const BT_CRC_SEED: u8 = 0xA2;

/// Calcula CRC-32 IEEE 802.3 (polinomio reflejado `0xEDB88320`) precedido por la semilla `0xA2`.
pub fn dualsense_bt_crc32(report_without_crc: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    crc = crc32_byte(crc, BT_CRC_SEED);
    for &b in report_without_crc {
        crc = crc32_byte(crc, b);
    }
    !crc
}

#[inline(always)]
fn crc32_byte(mut crc: u32, byte: u8) -> u32 {
    crc ^= byte as u32;
    for _ in 0..8 {
        let mask = (crc & 1).wrapping_neg();
        crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
    }
    crc
}

/// Firma un reporte Bluetooth DualSense escribiendo el CRC-32 little-endian en `logical_len - 4..logical_len`.
pub fn sign_bt_report(buf: &mut [u8], logical_len: usize) {
    assert!(logical_len >= 5 && buf.len() >= logical_len);
    let crc = dualsense_bt_crc32(&buf[..logical_len - 4]);
    let off = logical_len - 4;
    buf[off..off + 4].copy_from_slice(&crc.to_le_bytes());
}

/// Construye el Reporte `0x31` de armado previo (78 bytes lógicos + ceros hasta `out.len()`).
/// - `valid_flag0 = 0x00`: no activa rumble clásico ni mutea.
/// - `valid_flag1 = 0x62`: Power Save (0x02) | Haptics LPF (0x20) | Motor Power Level (0x40).
/// - `power_save_control = 0x00`, `reduce_motor_power = 0x00`, `valid_flag2 = 0x00`, `haptics_flags = 0x00`.
pub fn build_arm_report_31(out: &mut [u8], seq4: u8) {
    assert!(out.len() >= REPORT_31_LOGICAL_LEN);
    out.fill(0);
    out[0] = 0x31;
    out[1] = (seq4 & 0x0F) << 4;
    out[2] = 0x10;
    out[3] = 0x00; // valid_flag0
    out[4] = 0x62; // valid_flag1: PowerSave | HapticsLPF | MotorPowerLevel
    out[12] = 0x00; // power_save_control
    out[39] = 0x00; // reduce_motor_power (100% potencia)
    out[41] = 0x00; // valid_flag2
    out[42] = 0x00; // haptics_flags (LPF interno habilitado)
    sign_bt_report(out, REPORT_31_LOGICAL_LEN);
}

/// Construye el Reporte `0x32` de streaming háptico (142 bytes lógicos + ceros hasta `out.len()`).
/// - `queue_depth`: profundidad interna del mando (`0x10` = 16 frames = 5.33 ms .. `0x40` = 64 frames = 21.33 ms).
/// - `pcm_64`: 32 frames estéreo `i8` (`[L0, R0, ..., L31, R31]`) @ 3 kHz.
pub fn build_haptics_report_32(
    out: &mut [u8],
    seq4: u8,
    pkt_counter: u8,
    queue_depth: u8,
    pcm_64: &[i8; PACKET_BYTES],
) {
    assert!(out.len() >= REPORT_32_LOGICAL_LEN);
    out.fill(0);
    let q = queue_depth.clamp(0x10, 0x40);
    out[0] = 0x32;
    out[1] = (seq4 & 0x0F) << 4;
    // TLV #1: Audio Stream Sync (0x11 | 0x80 = 0x91), len = 7
    out[2] = 0x91;
    out[3] = 0x07;
    out[4] = 0xFE;
    out[5..10].fill(q);
    out[10] = pkt_counter;
    // TLV #2: Haptics PCM Payload (0x12 | 0x80 = 0x92), len = 64 (0x40)
    out[11] = 0x92;
    out[12] = PACKET_BYTES as u8;
    for (i, &s) in pcm_64.iter().enumerate() {
        out[13 + i] = s as u8;
    }
    sign_bt_report(out, REPORT_32_LOGICAL_LEN);
}

/// Calcula el instante exacto en ticks QPC para el paquete `packet_index` a razón exacta de `32 / 3000 s`
/// (`10.666667 ms`) usando aritmética entera de 128 bits sin deriva acumulada.
#[inline]
pub fn pacer_target_ticks(t0: i64, packet_index: u64, qpc_freq: i64) -> i64 {
    let delta = ((packet_index as u128) * 32u128 * (qpc_freq as u128)) / 3000u128;
    t0.wrapping_add(delta as i64)
}
