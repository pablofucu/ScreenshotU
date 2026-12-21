//! Motor DSP Fase 1 para Audio-a-Háptica HD Bluetooth en DualSense:
//! - Guarda FTZ/DAZ (x86_64) para seguridad en tiempo real sin denormales.
//! - Preprocesado: HPF LR4 30 Hz + AGC lento (4 s).
//! - Rama A: Subgraves LR4 (35–140 Hz) + LFE opcional + PCEN adaptativo + Subarmónico.
//! - Sintetizador de rumble clásico `(heavy, light)` mezclado antes del limitador.
//! - Etapa maestra en orden estricto: EQ VCA (-4.5 dB @ 68 Hz, +2 dB @ 175 Hz)
//!   -> Limitador estéreo (T=0.75) -> Soft Clipper C1 (T=0.80, C=0.952) -> LPF LR4 260 Hz.
//! - Etapa Bluetooth: Decimador Hann 32-tap (16:1) -> TPDF + Noise Shaper 2.º orden -> DTX.

use crate::biquad::{one_pole_alpha, Biquad, Lr4};
use crate::branches::{centroid_to_haptic_hz, BranchBChannel, BranchCChannel};
use crate::fft512::FastFft512;
use crate::quantizer::{Decimator16, DtxAction, DtxMachine, NoiseShaper2, BLOCK_3K, BLOCK_48K};
use crate::sidechain::{Sidechain16k, SidechainControl};
use std::f64::consts::TAU;

pub const INTERNAL_FS: f64 = 48_000.0;
pub const PACKET_BYTES: usize = BLOCK_3K * 2; // 32 frames estéreo i8 = 64 bytes

/// Guarda RAII para activar FTZ (Flush-To-Zero) y DAZ (Denormals-Are-Zero) en MXCSR en x86_64.
#[cfg(target_arch = "x86_64")]
struct FtzDazGuard {
    prev_mxcsr: u32,
}

#[cfg(target_arch = "x86_64")]
impl FtzDazGuard {
    #[inline]
    fn enter() -> Self {
        let mut prev: u32 = 0;
        unsafe {
            core::arch::asm!("stmxcsr [{}]", in(reg) &mut prev, options(nostack, preserves_flags));
            let next = prev | 0x8040; // Bit 15 = FTZ, Bit 6 = DAZ
            core::arch::asm!("ldmxcsr [{}]", in(reg) &next, options(nostack, preserves_flags));
        }
        Self { prev_mxcsr: prev }
    }
}

#[cfg(target_arch = "x86_64")]
impl Drop for FtzDazGuard {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            core::arch::asm!("ldmxcsr [{}]", in(reg) &self.prev_mxcsr, options(nostack, preserves_flags));
        }
    }
}

#[cfg(not(target_arch = "x86_64"))]
struct FtzDazGuard;
#[cfg(not(target_arch = "x86_64"))]
impl FtzDazGuard {
    #[inline]
    fn enter() -> Self {
        Self
    }
}

/// Configuración plana compatible con C ABI (`#[repr(C)]`) para actualizaciones sin bloqueo.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct HapticsConfig {
    pub master_gain: f32,
    pub left_gain: f32,
    pub right_gain: f32,
    pub agc_enabled: u8,
    pub agc_target_rms: f32,
    pub agc_max_gain: f32,
    pub branch_a_weight: f32,
    pub lfe_weight: f32,
    pub branch_a_low_hz: f32,
    pub branch_a_high_hz: f32,
    pub pcen_alpha: f32,
    pub subharmonic_weight: f32,
    /// Rama B (Impactos / transitorios con resonador modal)
    pub branch_b_weight: f32,
    pub branch_b_threshold_log: f32,
    pub branch_b_refractory_ms: f32,
    pub branch_b_pitch_min_hz: f32,
    pub branch_b_pitch_max_hz: f32,
    pub branch_b_pitch_drop_ratio: f32,
    pub branch_b_decay_t60_ms: f32,
    /// Rama C (Texturas 1-6 kHz con vocoder de ruido rosa)
    pub branch_c_weight: f32,
    /// Control anti-fatiga por RMS largo (4 s) sobre ramas continuas A+C
    pub anti_fatigue_enabled: u8,
    pub fatigue_comfort_rms: f32,
    /// Sidechain 16 kHz: HPSS anti-música (`0..0.95`) y ducking vocal condicional (`0..0.95`)
    pub anti_music_aggressiveness: f32,
    pub anti_voice_aggressiveness: f32,
    /// Mezcla de rumble clásico sintetizado (`0.0` = solo audio, `1.0` = mezcla completa).
    pub rumble_mix: f32,
    pub vca_notch_hz: f32,
    pub vca_notch_db: f32,
    pub vca_presence_hz: f32,
    pub vca_presence_db: f32,
    pub post_clip_lpf_hz: f32,
    pub noise_shaping_enabled: u8,
    pub dtx_enabled: u8,
    pub dtx_wake_threshold: f32,
    pub dtx_sleep_threshold: f32,
    pub dtx_hold_blocks: u32,
}

impl Default for HapticsConfig {
    fn default() -> Self {
        Self {
            master_gain: 1.35,
            left_gain: 1.0,
            right_gain: 1.0,
            agc_enabled: 1,
            agc_target_rms: 0.22,
            agc_max_gain: 5.0,
            branch_a_weight: 1.20,
            lfe_weight: 1.0,
            branch_a_low_hz: 35.0,
            branch_a_high_hz: 140.0,
            pcen_alpha: 0.75,
            subharmonic_weight: 0.25,
            branch_b_weight: 1.65,
            branch_b_threshold_log: 0.40,
            branch_b_refractory_ms: 15.0,
            branch_b_pitch_min_hz: 65.0,
            branch_b_pitch_max_hz: 235.0,
            branch_b_pitch_drop_ratio: 1.55,
            branch_b_decay_t60_ms: 34.0,
            branch_c_weight: 0.30,
            anti_fatigue_enabled: 1,
            fatigue_comfort_rms: 0.35,
            anti_music_aggressiveness: 0.65,
            anti_voice_aggressiveness: 0.70,
            rumble_mix: 1.15,
            vca_notch_hz: 68.0,
            vca_notch_db: -4.5,
            vca_presence_hz: 175.0,
            vca_presence_db: 2.0,
            post_clip_lpf_hz: 260.0,
            noise_shaping_enabled: 1,
            dtx_enabled: 1,
            dtx_wake_threshold: 0.014,
            dtx_sleep_threshold: 0.008,
            dtx_hold_blocks: 6,
        }
    }
}

/// Presets afinados para DualSense Bluetooth:
/// 0 = Equilibrado, 1 = Acción / Shooter, 2 = Carreras, 3 = Cinematográfico / Suave.
pub fn preset_config(preset_id: u32) -> HapticsConfig {
    let mut cfg = HapticsConfig::default();
    match preset_id {
        1 => {
            // Acción / Shooter: impactos secos muy nítidos y subgraves firmes
            cfg.branch_a_weight = 1.10;
            cfg.branch_b_weight = 1.95;
            cfg.branch_b_threshold_log = 0.35;
            cfg.branch_b_decay_t60_ms = 28.0;
            cfg.branch_c_weight = 0.32;
            cfg.fatigue_comfort_rms = 0.36;
        }
        2 => {
            // Carreras: cuerpo motor/asfalto continuo con texturas y anti-fatiga suave
            cfg.branch_a_weight = 1.30;
            cfg.branch_a_high_hz = 160.0;
            cfg.subharmonic_weight = 0.32;
            cfg.branch_b_weight = 1.35;
            cfg.branch_c_weight = 0.48;
            cfg.fatigue_comfort_rms = 0.38;
        }
        3 => {
            // Cinematográfico / Suave: subgraves profundos, impactos contenidos y menor fatiga
            cfg.master_gain = 1.15;
            cfg.branch_a_weight = 1.15;
            cfg.branch_a_high_hz = 120.0;
            cfg.branch_b_weight = 1.25;
            cfg.branch_b_decay_t60_ms = 42.0;
            cfg.branch_c_weight = 0.20;
            cfg.fatigue_comfort_rms = 0.28;
        }
        _ => {}
    }
    cfg
}

/// Estado por canal de la Rama A (LR4 paso-banda + PCEN + divisor subarmónico).
#[derive(Clone, Debug)]
struct BranchAChannel {
    hpf: Lr4,
    lpf: Lr4,
    env_fast: f64,
    env_bg: f64,
    mb_bpf: Biquad,
    mb_env: f64,
    prev_mb: f64,
    oct_sign: f64,
    sub_bpf: Biquad,
}

impl BranchAChannel {
    fn new(low_hz: f64, high_hz: f64) -> Self {
        Self {
            hpf: Lr4::hpf(INTERNAL_FS, low_hz),
            lpf: Lr4::lpf(INTERNAL_FS, high_hz),
            env_fast: 0.0,
            env_bg: 0.0,
            // 100-200 Hz -> f0 = 141.42 Hz, Q = 1.414
            mb_bpf: Biquad::bpf(INTERNAL_FS, 141.421356, 1.41421356),
            mb_env: 0.0,
            prev_mb: 0.0,
            oct_sign: 1.0,
            // 42-105 Hz -> f0 = 66.41 Hz, Q = 1.054
            sub_bpf: Biquad::bpf(INTERNAL_FS, 66.40783, 1.05409),
        }
    }

    fn update_band(&mut self, low_hz: f64, high_hz: f64) {
        self.hpf.set_coeffs_from(&Lr4::hpf(INTERNAL_FS, low_hz));
        self.lpf.set_coeffs_from(&Lr4::lpf(INTERNAL_FS, high_hz));
    }

    fn reset(&mut self) {
        self.hpf.reset();
        self.lpf.reset();
        self.env_fast = 0.0;
        self.env_bg = 0.0;
        self.mb_bpf.reset();
        self.mb_env = 0.0;
        self.prev_mb = 0.0;
        self.oct_sign = 1.0;
        self.sub_bpf.reset();
    }

    #[inline(always)]
    fn process(
        &mut self,
        x: f64,
        lfe_filt: f64,
        lfe_weight: f64,
        pcen_alpha: f64,
        sub_weight: f64,
    ) -> f64 {
        let s_a = self.lpf.process(self.hpf.process(x)) + lfe_weight * lfe_filt;

        // PCEN adaptativo (tau_atk = 5 ms, tau_rel = 45 ms, tau_bg = 450 ms)
        let abs_a = s_a.abs();
        let atk = one_pole_alpha(0.005, INTERNAL_FS);
        let rel = one_pole_alpha(0.045, INTERNAL_FS);
        let bg_a = one_pole_alpha(0.450, INTERNAL_FS);

        let rate = if abs_a > self.env_fast { atk } else { rel };
        self.env_fast += (abs_a - self.env_fast) * rate;
        self.env_bg += (self.env_fast - self.env_bg) * bg_a;

        let denom = (1e-4 + self.env_bg).powf(pcen_alpha);
        let e_pcen = (self.env_fast / denom + 2.0).sqrt() - std::f64::consts::SQRT_2;
        let g_pcen = (e_pcen / (self.env_fast + 1e-5)).clamp(0.0, 2.0);

        // Subarmónico por cruce ascendente por cero sobre 100-200 Hz
        let mb = self.mb_bpf.process(x);
        let abs_mb = mb.abs();
        let mb_rate = if abs_mb > self.mb_env {
            one_pole_alpha(0.005, INTERNAL_FS)
        } else {
            one_pole_alpha(0.040, INTERNAL_FS)
        };
        self.mb_env += (abs_mb - self.mb_env) * mb_rate;
        if self.prev_mb <= 0.0 && mb > 0.0 {
            self.oct_sign = -self.oct_sign;
        }
        self.prev_mb = mb;
        let s_sub = self.sub_bpf.process(self.oct_sign * self.mb_env);

        g_pcen * s_a + sub_weight * s_sub
    }
}

/// Sintetizador de rumble clásico `(heavy, light)` a 48 kHz para mezclar sin activar bits `0x31`.
#[derive(Clone, Debug)]
struct RumbleSynth {
    heavy_target: f64,
    light_target: f64,
    heavy_env: f64,
    light_env: f64,
    phase_heavy: f64,
    phase_light: f64,
}

impl RumbleSynth {
    const HEAVY_HZ: f64 = 58.0;
    const LIGHT_HZ: f64 = 148.0;

    fn new() -> Self {
        Self {
            heavy_target: 0.0,
            light_target: 0.0,
            heavy_env: 0.0,
            light_env: 0.0,
            phase_heavy: 0.0,
            phase_light: 0.0,
        }
    }

    fn reset(&mut self) {
        self.heavy_target = 0.0;
        self.light_target = 0.0;
        self.heavy_env = 0.0;
        self.light_env = 0.0;
        self.phase_heavy = 0.0;
        self.phase_light = 0.0;
    }

    fn set_targets(&mut self, heavy: u8, light: u8) {
        self.heavy_target = heavy as f64 / 255.0;
        self.light_target = light as f64 / 255.0;
    }

    #[inline(always)]
    fn next_stereo(&mut self, mix: f64) -> (f64, f64) {
        let smooth = one_pole_alpha(0.006, INTERNAL_FS);
        self.heavy_env += (self.heavy_target - self.heavy_env) * smooth;
        self.light_env += (self.light_target - self.light_env) * smooth;

        if mix <= 1e-5 || (self.heavy_env < 1e-5 && self.light_env < 1e-5) {
            return (0.0, 0.0);
        }

        let d_heavy = TAU * Self::HEAVY_HZ / INTERNAL_FS;
        let d_light = TAU * Self::LIGHT_HZ / INTERNAL_FS;
        self.phase_heavy = (self.phase_heavy + d_heavy) % TAU;
        self.phase_light = (self.phase_light + d_light) % TAU;

        // Heavy: senoide 58 Hz + toque de 2.º armónico para cuerpo en VCA.
        let h_wave = self.heavy_env * (0.88 * self.phase_heavy.sin() + 0.12 * (2.0 * self.phase_heavy).sin());
        // Light: senoide 148 Hz con ligero desfase L/R para textura nítida.
        let l_wave_l = self.light_env * self.phase_light.sin();
        let l_wave_r = self.light_env * (self.phase_light + 1.04719755).sin();

        let scale = mix * 0.88;
        (scale * (h_wave + 0.65 * l_wave_l), scale * (h_wave + 0.65 * l_wave_r))
    }
}

/// Motor DSP completo de Fase 1 (sin asignaciones en heap durante el procesado).
pub struct HapticsEngine {
    cfg: HapticsConfig,

    // Preprocesado
    hpf30_l: Lr4,
    hpf30_r: Lr4,
    hpf30_lfe: Lr4,
    lfe_lpf: Lr4,
    agc_power: f64,
    agc_gain: f64,

    // Sidechain rápido (FFT 512 alineado 1:1 con bloque BT) y sidechain 16 kHz (HPSS + Voz)
    fft512: FastFft512,
    sidechain_16k: Sidechain16k,
    last_sidechain: SidechainControl,

    // Rama A, B y C
    branch_a_l: BranchAChannel,
    branch_a_r: BranchAChannel,
    branch_b_l: BranchBChannel,
    branch_b_r: BranchBChannel,
    branch_c_l: BranchCChannel,
    branch_c_r: BranchCChannel,

    // Control anti-fatiga (RMS 4 s sobre ramas continuas A+C)
    fatigue_power: f64,
    fatigue_gain: f64,

    // Rumble clásico sintetizado
    rumble: RumbleSynth,

    // EQ inversa VCA Foster Electric
    notch_l: Biquad,
    notch_r: Biquad,
    pres_l: Biquad,
    pres_r: Biquad,

    // Limitador estéreo enlazado
    lim_gain: f64,

    // LPF Post-Clipper obligatorio (LR4 @ 260 Hz)
    post_lpf_l: Lr4,
    post_lpf_r: Lr4,

    // Etapa Bluetooth 16:1 + Noise Shaper + DTX
    decimator: Decimator16,
    shaper_l: NoiseShaper2,
    shaper_r: NoiseShaper2,
    dtx: DtxMachine,

    // Buffers de trabajo preasignados (0 heap alloc en RT)
    work_l: [f64; BLOCK_48K],
    work_r: [f64; BLOCK_48K],
    dec_l: [f64; BLOCK_3K],
    dec_r: [f64; BLOCK_3K],

    // Acumulador + remuestreador lineal de entrada para chunks arbitrarios (`push_stereo`)
    acc_l: [f32; BLOCK_48K],
    acc_r: [f32; BLOCK_48K],
    acc_len: usize,
    resamp_frac: f64,
    prev_in_l: f32,
    prev_in_r: f32,
}

impl HapticsEngine {
    pub fn new(cfg: HapticsConfig) -> Self {
        let low = (cfg.branch_a_low_hz as f64).clamp(20.0, 120.0);
        let high = (cfg.branch_a_high_hz as f64).clamp(low + 20.0, 260.0);
        let notch_hz = cfg.vca_notch_hz.clamp(40.0, 120.0) as f64;
        let pres_hz = cfg.vca_presence_hz.clamp(110.0, 250.0) as f64;
        let post_hz = cfg.post_clip_lpf_hz.clamp(160.0, 320.0) as f64;

        Self {
            cfg,
            hpf30_l: Lr4::hpf(INTERNAL_FS, 30.0),
            hpf30_r: Lr4::hpf(INTERNAL_FS, 30.0),
            hpf30_lfe: Lr4::hpf(INTERNAL_FS, 30.0),
            lfe_lpf: Lr4::lpf(INTERNAL_FS, high),
            agc_power: 0.0,
            agc_gain: 1.0,
            fft512: FastFft512::new(),
            sidechain_16k: Sidechain16k::new(),
            last_sidechain: SidechainControl::default(),
            branch_a_l: BranchAChannel::new(low, high),
            branch_a_r: BranchAChannel::new(low, high),
            branch_b_l: BranchBChannel::new(),
            branch_b_r: BranchBChannel::new(),
            branch_c_l: BranchCChannel::new(0x1122_3344_5566_7788),
            branch_c_r: BranchCChannel::new(0x8877_6655_4433_2211),
            fatigue_power: 0.0,
            fatigue_gain: 1.0,
            rumble: RumbleSynth::new(),
            notch_l: Biquad::peaking(INTERNAL_FS, notch_hz, 2.0, cfg.vca_notch_db as f64),
            notch_r: Biquad::peaking(INTERNAL_FS, notch_hz, 2.0, cfg.vca_notch_db as f64),
            pres_l: Biquad::peaking(INTERNAL_FS, pres_hz, 1.0, cfg.vca_presence_db as f64),
            pres_r: Biquad::peaking(INTERNAL_FS, pres_hz, 1.0, cfg.vca_presence_db as f64),
            lim_gain: 1.0,
            post_lpf_l: Lr4::lpf(INTERNAL_FS, post_hz),
            post_lpf_r: Lr4::lpf(INTERNAL_FS, post_hz),
            decimator: Decimator16::new(),
            shaper_l: NoiseShaper2::new(0xA5A5_1234_5678_9ABC),
            shaper_r: NoiseShaper2::new(0x5A5A_FEDC_BA98_7654),
            dtx: DtxMachine::new(),
            work_l: [0.0; BLOCK_48K],
            work_r: [0.0; BLOCK_48K],
            dec_l: [0.0; BLOCK_3K],
            dec_r: [0.0; BLOCK_3K],
            acc_l: [0.0; BLOCK_48K],
            acc_r: [0.0; BLOCK_48K],
            acc_len: 0,
            resamp_frac: 0.0,
            prev_in_l: 0.0,
            prev_in_r: 0.0,
        }
    }

    pub fn update_config(&mut self, cfg: HapticsConfig) {
        let low = (cfg.branch_a_low_hz as f64).clamp(20.0, 120.0);
        let high = (cfg.branch_a_high_hz as f64).clamp(low + 20.0, 260.0);
        let notch_hz = cfg.vca_notch_hz.clamp(40.0, 120.0) as f64;
        let pres_hz = cfg.vca_presence_hz.clamp(110.0, 250.0) as f64;
        let post_hz = cfg.post_clip_lpf_hz.clamp(160.0, 320.0) as f64;

        self.lfe_lpf.set_coeffs_from(&Lr4::lpf(INTERNAL_FS, high));
        self.branch_a_l.update_band(low, high);
        self.branch_a_r.update_band(low, high);

        let notch = Biquad::peaking(INTERNAL_FS, notch_hz, 2.0, cfg.vca_notch_db as f64);
        self.notch_l.set_coeffs_from(&notch);
        self.notch_r.set_coeffs_from(&notch);

        let pres = Biquad::peaking(INTERNAL_FS, pres_hz, 1.0, cfg.vca_presence_db as f64);
        self.pres_l.set_coeffs_from(&pres);
        self.pres_r.set_coeffs_from(&pres);

        let post = Lr4::lpf(INTERNAL_FS, post_hz);
        self.post_lpf_l.set_coeffs_from(&post);
        self.post_lpf_r.set_coeffs_from(&post);

        self.cfg = cfg;
    }

    pub fn set_rumble(&mut self, heavy: u8, light: u8) {
        self.rumble.set_targets(heavy, light);
    }

    pub fn reset(&mut self) {
        self.hpf30_l.reset();
        self.hpf30_r.reset();
        self.hpf30_lfe.reset();
        self.lfe_lpf.reset();
        self.agc_power = 0.0;
        self.agc_gain = 1.0;
        self.fft512.reset();
        self.sidechain_16k.reset();
        self.last_sidechain = SidechainControl::default();
        self.branch_a_l.reset();
        self.branch_a_r.reset();
        self.branch_b_l.reset();
        self.branch_b_r.reset();
        self.branch_c_l.reset();
        self.branch_c_r.reset();
        self.fatigue_power = 0.0;
        self.fatigue_gain = 1.0;
        self.rumble.reset();
        self.notch_l.reset();
        self.notch_r.reset();
        self.pres_l.reset();
        self.pres_r.reset();
        self.lim_gain = 1.0;
        self.post_lpf_l.reset();
        self.post_lpf_r.reset();
        self.decimator.reset();
        self.shaper_l.reset();
        self.shaper_r.reset();
        self.dtx.reset();
        self.acc_len = 0;
        self.resamp_frac = 0.0;
        self.prev_in_l = 0.0;
        self.prev_in_r = 0.0;
    }

    /// Soft Clipper C1 con reserva de 6 LSB bajo +/-127 (`T_c = 0.80`, `C_bt = 0.952`).
    #[inline(always)]
    pub fn soft_clip_c1(x: f64) -> f64 {
        const TC: f64 = 0.80;
        const C_BT: f64 = 0.952;
        const SPAN: f64 = C_BT - TC;
        let ax = x.abs();
        if ax <= TC {
            x
        } else {
            x.signum() * (TC + SPAN * ((ax - TC) / SPAN).tanh())
        }
    }

    /// Procesa exactamente 512 frames @ 48 kHz (L, R y opcionalmente LFE) y produce 32 frames estéreo `i8 @ 3 kHz`
    /// (`out_packet` = `[L0, R0, ..., L31, R31]`, 64 bytes) más la acción DTX.
    pub fn process_block_48k(
        &mut self,
        in_l: &[f32; BLOCK_48K],
        in_r: &[f32; BLOCK_48K],
        in_lfe: Option<&[f32; BLOCK_48K]>,
        out_packet: &mut [i8; PACKET_BYTES],
    ) -> DtxAction {
        let _guard = FtzDazGuard::enter();

        let agc_alpha = one_pole_alpha(4.0, INTERNAL_FS);
        let agc_smooth = one_pole_alpha(0.050, INTERNAL_FS);
        let fat_alpha = one_pole_alpha(4.0, INTERNAL_FS);
        let fat_smooth = one_pole_alpha(0.150, INTERNAL_FS);
        let lim_atk = one_pole_alpha(0.0005, INTERNAL_FS);
        let lim_rel = one_pole_alpha(0.045, INTERNAL_FS);

        // Sidechain rápido FFT 512 + Sidechain 16 kHz (HPSS anti-música + detector vocal)
        let spec = self.fft512.analyze(in_l, in_r);
        let f_hap = centroid_to_haptic_hz(
            spec.centroid_hz,
            self.cfg.branch_b_pitch_min_hz as f64,
            self.cfg.branch_b_pitch_max_hz as f64,
        );
        let anti_mus_aggr = (self.cfg.anti_music_aggressiveness as f64).clamp(0.0, 0.95);
        let anti_vox_aggr = (self.cfg.anti_voice_aggressiveness as f64).clamp(0.0, 0.95);
        let sc = if anti_mus_aggr > 1e-4 || anti_vox_aggr > 1e-4 {
            self.sidechain_16k.process_block_48k(in_l, in_r, anti_mus_aggr)
        } else {
            SidechainControl::default()
        };
        self.last_sidechain = sc;

        // Ducking vocal condicional inhibido ante impactos (Sección 5.5)
        let d_voz = (anti_vox_aggr * sc.voice_prob * (1.0 - 0.85 * spec.flux_norm)).clamp(0.0, 0.92);
        let g_voz = 1.0 - d_voz;
        let g_antimus = sc.anti_music_gain;

        let agc_on = self.cfg.agc_enabled != 0;
        let agc_target = (self.cfg.agc_target_rms as f64).clamp(0.02, 0.5);
        let agc_max = (self.cfg.agc_max_gain as f64).clamp(1.0, 8.0);
        let w_a = (self.cfg.branch_a_weight as f64).clamp(0.0, 2.5);
        let w_lfe = (self.cfg.lfe_weight as f64).clamp(0.0, 2.0);
        let pcen_alpha = (self.cfg.pcen_alpha as f64).clamp(0.0, 1.0);
        let w_sub = (self.cfg.subharmonic_weight as f64).clamp(0.0, 1.0);
        let w_b = (self.cfg.branch_b_weight as f64).clamp(0.0, 2.5);
        let b_thresh = (self.cfg.branch_b_threshold_log as f64).clamp(0.1, 2.5);
        let b_ref = self.cfg.branch_b_refractory_ms as f64;
        let b_drop = self.cfg.branch_b_pitch_drop_ratio as f64;
        let b_t60 = self.cfg.branch_b_decay_t60_ms as f64;
        let w_c = (self.cfg.branch_c_weight as f64).clamp(0.0, 1.5);
        let fat_on = self.cfg.anti_fatigue_enabled != 0;
        let fat_comfort = (self.cfg.fatigue_comfort_rms as f64).clamp(0.08, 0.6);
        let rumble_mix = (self.cfg.rumble_mix as f64).clamp(0.0, 1.5);
        let g_master = (self.cfg.master_gain as f64).clamp(0.0, 2.5);
        let g_l = g_master * (self.cfg.left_gain as f64).clamp(0.0, 2.0);
        let g_r = g_master * (self.cfg.right_gain as f64).clamp(0.0, 2.0);

        for i in 0..BLOCK_48K {
            let xl_raw = (in_l[i] as f64).clamp(-4.0, 4.0);
            let xr_raw = (in_r[i] as f64).clamp(-4.0, 4.0);
            let xlfe_raw = in_lfe.map_or(0.0, |b| (b[i] as f64).clamp(-4.0, 4.0));

            // 1. Preprocesado: HPF LR4 30 Hz + AGC lento (4 s)
            let mut xl = self.hpf30_l.process(xl_raw);
            let mut xr = self.hpf30_r.process(xr_raw);
            let mut xlfe = self.hpf30_lfe.process(xlfe_raw);

            if agc_on {
                let p = 0.5 * (xl * xl + xr * xr);
                self.agc_power += (p - self.agc_power) * agc_alpha;
                let target_g = if self.agc_power > 1e-5 {
                    (agc_target / self.agc_power.sqrt()).clamp(0.5, agc_max)
                } else {
                    1.0
                };
                self.agc_gain += (target_g - self.agc_gain) * agc_smooth;
                xl *= self.agc_gain;
                xr *= self.agc_gain;
                xlfe *= self.agc_gain;
            }

            // 2. Rama A (Subgraves LR4 + LFE + PCEN + Subarmónico)
            let lfe_f = if in_lfe.is_some() {
                self.lfe_lpf.process(xlfe)
            } else {
                0.0
            };
            let ya_l = w_a * self.branch_a_l.process(xl, lfe_f, w_lfe, pcen_alpha, w_sub);
            let ya_r = w_a * self.branch_a_r.process(xr, lfe_f, w_lfe, pcen_alpha, w_sub);

            // 2b. Rama B (Transitorios + Pitch Matching + Resonador Modal)
            let yb_l = if w_b > 1e-5 {
                w_b * self.branch_b_l.process(xl, spec.flux_norm, f_hap, b_thresh, b_ref, b_drop, b_t60)
            } else {
                0.0
            };
            let yb_r = if w_b > 1e-5 {
                w_b * self.branch_b_r.process(xr, spec.flux_norm, f_hap, b_thresh, b_ref, b_drop, b_t60)
            } else {
                0.0
            };

            // 2c. Rama C (Texturas 1-6 kHz Vocoder Ruido Rosa)
            let yc_l = if w_c > 1e-5 { w_c * self.branch_c_l.process(xl) } else { 0.0 };
            let yc_r = if w_c > 1e-5 { w_c * self.branch_c_r.process(xr) } else { 0.0 };

            // 2d. Control Anti-Fatiga (RMS 4 s) + Sidechain anti-música/voz solo sobre ramas continuas A+C
            // (conserva siempre el headroom completo de impactos Rama B)
            let cont_l = g_voz * (g_antimus * ya_l + yc_l);
            let cont_r = g_voz * (g_antimus * ya_r + yc_r);
            if fat_on {
                let pf = 0.5 * (cont_l * cont_l + cont_r * cont_r);
                self.fatigue_power += (pf - self.fatigue_power) * fat_alpha;
                let rms = self.fatigue_power.sqrt();
                let target_f = if rms > fat_comfort {
                    (fat_comfort / rms).clamp(0.45, 1.0)
                } else {
                    1.0
                };
                self.fatigue_gain += (target_f - self.fatigue_gain) * fat_smooth;
            } else {
                self.fatigue_gain = 1.0;
            }

            // 3. Mezcla final de ramas + rumble clásico sintetizado
            let (rum_l, rum_r) = self.rumble.next_stereo(rumble_mix);
            let mix_l = self.fatigue_gain * cont_l + yb_l + rum_l;
            let mix_r = self.fatigue_gain * cont_r + yb_r + rum_r;

            // 4. EQ inversa VCA Foster Electric + ganancia maestra/balance
            let eq_l = g_l * self.pres_l.process(self.notch_l.process(mix_l));
            let eq_r = g_r * self.pres_r.process(self.notch_r.process(mix_r));

            // 5. Limitador estéreo enlazado (T = 0.75)
            let peak = eq_l.abs().max(eq_r.abs());
            let target_lim = if peak > 0.75 { 0.75 / peak } else { 1.0 };
            let lim_rate = if target_lim < self.lim_gain { lim_atk } else { lim_rel };
            self.lim_gain += (target_lim - self.lim_gain) * lim_rate;
            let lim_l = eq_l * self.lim_gain;
            let lim_r = eq_r * self.lim_gain;

            // 6. Soft Clipper C1 (T=0.80, C=0.952) -> LPF Post-Clipper OBLIGATORIO (LR4 260 Hz)
            let clip_l = Self::soft_clip_c1(lim_l);
            let clip_r = Self::soft_clip_c1(lim_r);

            self.work_l[i] = self.post_lpf_l.process(clip_l);
            self.work_r[i] = self.post_lpf_r.process(clip_r);
        }

        // 7. Decimación lineal 16:1 (FIR Hann 32-tap) -> 32 muestras @ 3 kHz
        self.decimator
            .process_block(&self.work_l, &self.work_r, &mut self.dec_l, &mut self.dec_r);

        // 8. Evaluación DTX sobre amplitud pico antes del dither
        let mut a_blk = 0.0_f64;
        for k in 0..BLOCK_3K {
            a_blk = a_blk.max(self.dec_l[k].abs()).max(self.dec_r[k].abs());
        }
        let action = self.dtx.step(
            a_blk,
            self.cfg.dtx_enabled != 0,
            self.cfg.dtx_wake_threshold as f64,
            self.cfg.dtx_sleep_threshold as f64,
            self.cfg.dtx_hold_blocks,
        );

        match action {
            DtxAction::Idle | DtxAction::SendZeroFlush => {
                self.shaper_l.reset();
                self.shaper_r.reset();
                out_packet.fill(0);
            }
            DtxAction::SendAudio => {
                let ns = self.cfg.noise_shaping_enabled != 0;
                for k in 0..BLOCK_3K {
                    // Clampeo de seguridad al techo C_bt=0.952 por si el LPF LR4 tiene ligero overshoot (< 4%).
                    let sl = self.dec_l[k].clamp(-0.952, 0.952);
                    let sr = self.dec_r[k].clamp(-0.952, 0.952);
                    out_packet[k * 2] = self.shaper_l.quantize(sl, ns);
                    out_packet[k * 2 + 1] = self.shaper_r.quantize(sr, ns);
                }
            }
        }

        action
    }

    /// Devuelve la señal intermedia `work_l` @ 48 kHz del último bloque procesado (útil para tests espectrales).
    #[cfg(test)]
    pub(crate) fn last_work_l(&self) -> &[f64; BLOCK_48K] {
        &self.work_l
    }

    /// Ganancia actual del control anti-fatiga (1.0 = sin alivio, 0.45 = alivio máximo).
    pub fn fatigue_gain(&self) -> f64 {
        self.fatigue_gain
    }

    /// Último control emitido por el sidechain 16 kHz (HPSS anti-música y probabilidad vocal).
    pub fn sidechain_control(&self) -> SidechainControl {
        self.last_sidechain
    }

    /// Alimenta un bloque arbitrario estéreo intercalado `[L0, R0, ...]` a `sample_rate` Hz.
    /// Remuestrea a 48 kHz internamente si `sample_rate != 48000`, acumula en bloques de 512 frames
    /// y escribe cada paquete de 64 bytes (`i8`) generado en `out_packets` (con su `DtxAction` en `out_actions`).
    /// Devuelve el número de paquetes escritos (hasta `max_packets`).
    pub fn push_stereo_interleaved(
        &mut self,
        sample_rate: u32,
        in_lr: &[f32],
        out_packets: &mut [i8],
        out_actions: &mut [i32],
    ) -> usize {
        let frames = in_lr.len() / 2;
        if frames == 0 || sample_rate == 0 {
            return 0;
        }
        let max_packets = (out_packets.len() / PACKET_BYTES).min(out_actions.len());
        if max_packets == 0 {
            return 0;
        }

        let mut produced = 0usize;

        if sample_rate == 48_000 {
            let mut idx = 0usize;
            while idx < frames && produced < max_packets {
                let need = BLOCK_48K - self.acc_len;
                let take = need.min(frames - idx);
                for j in 0..take {
                    let base = (idx + j) * 2;
                    self.acc_l[self.acc_len + j] = in_lr[base];
                    self.acc_r[self.acc_len + j] = in_lr[base + 1];
                }
                self.acc_len += take;
                idx += take;

                if self.acc_len == BLOCK_48K {
                    let mut pkt = [0i8; PACKET_BYTES];
                    let in_l = self.acc_l;
                    let in_r = self.acc_r;
                    let action = self.process_block_48k(&in_l, &in_r, None, &mut pkt);
                    let off = produced * PACKET_BYTES;
                    out_packets[off..off + PACKET_BYTES].copy_from_slice(&pkt);
                    out_actions[produced] = action as i32;
                    produced += 1;
                    self.acc_len = 0;
                }
            }
            return produced;
        }

        // Remuestreo lineal rápido `sample_rate -> 48000 Hz` sin asignaciones.
        let step = sample_rate as f64 / INTERNAL_FS;
        let mut pos = self.resamp_frac;
        let frames_f = frames as f64;
        while pos < frames_f && produced < max_packets {
            let i0 = pos.floor() as isize;
            let frac = (pos - i0 as f64) as f32;
            let (l0, r0) = if i0 < 0 {
                (self.prev_in_l, self.prev_in_r)
            } else {
                let u = i0 as usize;
                (in_lr[u * 2], in_lr[u * 2 + 1])
            };
            let i1 = (i0 + 1).min(frames as isize - 1).max(0) as usize;
            let (l1, r1) = (in_lr[i1 * 2], in_lr[i1 * 2 + 1]);

            self.acc_l[self.acc_len] = l0 + (l1 - l0) * frac;
            self.acc_r[self.acc_len] = r0 + (r1 - r0) * frac;
            self.acc_len += 1;
            pos += step;

            if self.acc_len == BLOCK_48K {
                let mut pkt = [0i8; PACKET_BYTES];
                let in_l = self.acc_l;
                let in_r = self.acc_r;
                let action = self.process_block_48k(&in_l, &in_r, None, &mut pkt);
                let off = produced * PACKET_BYTES;
                out_packets[off..off + PACKET_BYTES].copy_from_slice(&pkt);
                out_actions[produced] = action as i32;
                produced += 1;
                self.acc_len = 0;
            }
        }

        self.resamp_frac = pos - frames_f;
        self.prev_in_l = in_lr[(frames - 1) * 2];
        self.prev_in_r = in_lr[(frames - 1) * 2 + 1];
        produced
    }
}
