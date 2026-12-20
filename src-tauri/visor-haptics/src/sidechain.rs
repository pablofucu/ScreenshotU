//! Sidechain de alta resolución @ 16 kHz (diezmado 3:1 desde 48 kHz) sin asignaciones en heap:
//! - FFT 1024 @ 16 kHz (15.625 Hz/bin, hop 160 muestras = 10 ms)
//! - HPSS Causal Deslizante (mediana temporal 15 frames vs mediana frecuencial 7 bins) -> anti-música real
//! - Detector vocal ligero @ 16 kHz (energía 300-3400 Hz + tonalidad + modulación silábica 3-8 Hz) -> p_voz [0..1]

use crate::biquad::{one_pole_alpha, Lr4};
use crate::dsp::INTERNAL_FS;
use crate::quantizer::BLOCK_48K;
use std::f64::consts::TAU;

const DECIM_FS: f64 = 16_000.0;
const FFT_N: usize = 1024;
const HALF_N: usize = FFT_N / 2; // 512
const HOP_16K: usize = 160; // 10 ms @ 16 kHz
const HPSS_BINS: usize = 40; // 0..625 Hz (bins 2..=32 cubren 31.25..500 Hz)
const HPSS_TIME_FRAMES: usize = 15;
const HPSS_FREQ_WIN: usize = 7;

#[derive(Clone, Copy, Debug)]
pub struct SidechainControl {
    /// Fracción percusiva en `[0, 1]` (1 = impacto/explosión, 0 = bajo musical sostenido).
    pub percussive_ratio: f64,
    /// Ganancia anti-música aplicada a Rama A en `[1 - beta_mus, 1]`.
    pub anti_music_gain: f64,
    /// Probabilidad estimada de voz en `[0, 1]`.
    pub voice_prob: f64,
}

impl Default for SidechainControl {
    fn default() -> Self {
        Self {
            percussive_ratio: 1.0,
            anti_music_gain: 1.0,
            voice_prob: 0.0,
        }
    }
}

/// Mediana exacta de un slice pequeño sin asignaciones en heap (ordenación por inserción en pila).
#[inline]
fn median_small<const N: usize>(vals: &mut [f64; N]) -> f64 {
    for i in 1..N {
        let key = vals[i];
        let mut j = i;
        while j > 0 && vals[j - 1] > key {
            vals[j] = vals[j - 1];
            j -= 1;
        }
        vals[j] = key;
    }
    vals[N / 2]
}

pub struct Sidechain16k {
    // Antialiasing 6800 Hz + diezmador 3:1
    aa_lpf: Lr4,
    decim_phase: usize,

    // Buffer circular de 1024 muestras @ 16 kHz y contador de hop (160)
    ring_16k: [f64; FFT_N],
    ring_pos: usize,
    hop_acc: usize,

    // Tablas FFT 1024 in-place
    window: [f64; FFT_N],
    cos_tw: [f64; HALF_N],
    sin_tw: [f64; HALF_N],
    re: [f64; FFT_N],
    im: [f64; FFT_N],

    // Historial deslizante HPSS causal (15 frames x 40 bins)
    hist_mag: [[f64; HPSS_BINS]; HPSS_TIME_FRAMES],
    hist_pos: usize,

    // Detector vocal ligero (modulación silábica 3-8 Hz + suavizado)
    voice_env_fast: f64,
    voice_env_slow: f64,
    voice_mod_rms: f64,
    voice_prob_smooth: f64,
    perc_smooth: f64,

    last_ctrl: SidechainControl,
}

impl Sidechain16k {
    pub fn new() -> Self {
        let mut window = [0.0_f64; FFT_N];
        for (i, w) in window.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (TAU * i as f64 / FFT_N as f64).cos());
        }
        let mut cos_tw = [0.0_f64; HALF_N];
        let mut sin_tw = [0.0_f64; HALF_N];
        for k in 0..HALF_N {
            let ang = -TAU * k as f64 / FFT_N as f64;
            cos_tw[k] = ang.cos();
            sin_tw[k] = ang.sin();
        }
        Self {
            aa_lpf: Lr4::lpf(INTERNAL_FS, 6800.0),
            decim_phase: 0,
            ring_16k: [0.0; FFT_N],
            ring_pos: 0,
            hop_acc: 0,
            window,
            cos_tw,
            sin_tw,
            re: [0.0; FFT_N],
            im: [0.0; FFT_N],
            hist_mag: [[0.0; HPSS_BINS]; HPSS_TIME_FRAMES],
            hist_pos: 0,
            voice_env_fast: 0.0,
            voice_env_slow: 0.0,
            voice_mod_rms: 0.0,
            voice_prob_smooth: 0.0,
            perc_smooth: 1.0,
            last_ctrl: SidechainControl::default(),
        }
    }

    pub fn reset(&mut self) {
        self.aa_lpf.reset();
        self.decim_phase = 0;
        self.ring_16k = [0.0; FFT_N];
        self.ring_pos = 0;
        self.hop_acc = 0;
        self.hist_mag = [[0.0; HPSS_BINS]; HPSS_TIME_FRAMES];
        self.hist_pos = 0;
        self.voice_env_fast = 0.0;
        self.voice_env_slow = 0.0;
        self.voice_mod_rms = 0.0;
        self.voice_prob_smooth = 0.0;
        self.perc_smooth = 1.0;
        self.last_ctrl = SidechainControl::default();
    }

    /// Alimenta un bloque de 512 frames @ 48 kHz y actualiza el estado de control HPSS + Voz.
    pub fn process_block_48k(
        &mut self,
        in_l: &[f32; BLOCK_48K],
        in_r: &[f32; BLOCK_48K],
        anti_music_aggr: f64,
    ) -> SidechainControl {
        for i in 0..BLOCK_48K {
            let mono = 0.5 * (in_l[i] as f64 + in_r[i] as f64);
            let filt = self.aa_lpf.process(mono);
            self.decim_phase += 1;
            if self.decim_phase >= 3 {
                self.decim_phase = 0;
                self.ring_16k[self.ring_pos] = filt;
                self.ring_pos = (self.ring_pos + 1) % FFT_N;
                self.hop_acc += 1;
                if self.hop_acc >= HOP_16K {
                    self.hop_acc = 0;
                    self.analyze_frame_16k(anti_music_aggr);
                }
            }
        }
        self.last_ctrl
    }

    fn analyze_frame_16k(&mut self, anti_music_aggr: f64) {
        // 1. Cargar 1024 muestras ordenadas cronológicamente con ventana Hann
        for i in 0..FFT_N {
            let idx = (self.ring_pos + i) % FFT_N;
            self.re[i] = self.ring_16k[idx] * self.window[i];
            self.im[i] = 0.0;
        }

        // 2. Permutación bit-reversal (log2(1024) = 10)
        let mut j = 0usize;
        for i in 1..FFT_N {
            let mut bit = HALF_N;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            if i < j {
                self.re.swap(i, j);
            }
        }

        // 3. Mariposas Cooley-Tukey radix-2
        let mut len = 2usize;
        while len <= FFT_N {
            let half = len >> 1;
            let step = FFT_N / len;
            let mut i = 0usize;
            while i < FFT_N {
                for k in 0..half {
                    let tw = k * step;
                    let wr = self.cos_tw[tw];
                    let wi = self.sin_tw[tw];
                    let idx_u = i + k;
                    let idx_v = idx_u + half;
                    let vr = self.re[idx_v] * wr - self.im[idx_v] * wi;
                    let vi = self.re[idx_v] * wi + self.im[idx_v] * wr;
                    let ur = self.re[idx_u];
                    let ui = self.im[idx_u];
                    self.re[idx_u] = ur + vr;
                    self.im[idx_u] = ui + vi;
                    self.re[idx_v] = ur - vr;
                    self.im[idx_v] = ui - vi;
                }
                i += len;
            }
            len <<= 1;
        }

        // 4. Magnitudes y actualización del historial HPSS (0..625 Hz)
        let inv_scale = 1.0 / (FFT_N as f64 * 0.5);
        let cur_slot = self.hist_pos;
        for k in 0..HPSS_BINS {
            self.hist_mag[cur_slot][k] =
                (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * inv_scale;
        }
        self.hist_pos = (self.hist_pos + 1) % HPSS_TIME_FRAMES;

        // 5. HPSS Causal sobre bins 2..=32 (31.25..500 Hz)
        let mut perc_energy = 0.0_f64;
        let mut total_low_energy = 0.0_f64;

        for k in 2..=32 {
            let mag = self.hist_mag[cur_slot][k];
            let pwr = mag * mag;
            total_low_energy += pwr;

            // Mediana horizontal (temporal, 15 frames) -> componente armónica H
            let mut t_win = [0.0_f64; HPSS_TIME_FRAMES];
            for t in 0..HPSS_TIME_FRAMES {
                t_win[t] = self.hist_mag[t][k];
            }
            let h = median_small(&mut t_win);

            // Mediana vertical (frecuencial, 7 bins) -> componente percusiva P
            let mut f_win = [0.0_f64; HPSS_FREQ_WIN];
            for d in 0..HPSS_FREQ_WIN {
                let b = (k + d).saturating_sub(HPSS_FREQ_WIN / 2).min(HPSS_BINS - 1);
                f_win[d] = self.hist_mag[cur_slot][b];
            }
            let p = median_small(&mut f_win);

            let m_p = (p * p) / (p * p + h * h + 1e-12);
            perc_energy += m_p * pwr;
        }

        let rho_perc = if total_low_energy > 1e-9 {
            (perc_energy / total_low_energy).clamp(0.0, 1.0)
        } else {
            1.0
        };
        // Ataque rápido ante explosiones/impactos, bajada progresiva ante música sostenida
        let p_rate = if rho_perc > self.perc_smooth { 0.45 } else { 0.18 };
        self.perc_smooth += (rho_perc - self.perc_smooth) * p_rate;

        let beta_mus = anti_music_aggr.clamp(0.0, 0.95);
        let anti_music_gain = (1.0 - beta_mus * (1.0 - self.perc_smooth)).clamp(0.05, 1.0);

        // 6. Detector vocal ligero @ 16 kHz (banda de voz 300..3400 Hz = bins 19..=218)
        let mut e_voice = 0.0_f64;
        let mut e_total = 0.0_f64;
        let mut log_sum = 0.0_f64;
        let mut voice_bins = 0usize;

        for k in 2..=480 {
            let p = (self.re[k] * self.re[k] + self.im[k] * self.im[k]) * (inv_scale * inv_scale);
            e_total += p;
            if (19..=218).contains(&k) {
                e_voice += p;
                log_sum += (p + 1e-12).ln();
                voice_bins += 1;
            }
        }

        let voice_ratio = if e_total > 1e-9 {
            (e_voice / e_total).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // Planitud espectral (SFM) en banda vocal: baja = vocales armónicas, alta = ruido/explosión
        let mean_v = e_voice / voice_bins.max(1) as f64;
        let geom_v = (log_sum / voice_bins.max(1) as f64).exp();
        let sfm = if mean_v > 1e-10 {
            (geom_v / mean_v).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let tonality = (1.0 - sfm).clamp(0.0, 1.0);

        // Modulación silábica (3-8 Hz) sobre la envolvente de la banda vocal (tasa 100 Hz)
        let v_rms = e_voice.sqrt();
        let hop_fs = DECIM_FS / HOP_16K as f64; // 100 Hz
        self.voice_env_fast += (v_rms - self.voice_env_fast) * one_pole_alpha(0.025, hop_fs);
        self.voice_env_slow += (v_rms - self.voice_env_slow) * one_pole_alpha(0.250, hop_fs);
        let mod_diff = (self.voice_env_fast - self.voice_env_slow).abs();
        self.voice_mod_rms += (mod_diff - self.voice_mod_rms) * one_pole_alpha(0.150, hop_fs);
        let mod_index = (self.voice_mod_rms / (self.voice_env_slow + 1e-4)).clamp(0.0, 1.0);

        // Probabilidad combinada de voz (solo cuando hay señal real en banda vocal)
        let raw_voice = if e_voice > 1e-6 && voice_ratio > 0.45 {
            let r_score = ((voice_ratio - 0.45) / 0.40).clamp(0.0, 1.0);
            let t_score = ((tonality - 0.35) / 0.45).clamp(0.0, 1.0);
            let m_score = (mod_index / 0.25).clamp(0.0, 1.0);
            (r_score * (0.65 * t_score + 0.35 * m_score)).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let v_rate = if raw_voice > self.voice_prob_smooth { 0.25 } else { 0.12 };
        self.voice_prob_smooth += (raw_voice - self.voice_prob_smooth) * v_rate;

        self.last_ctrl = SidechainControl {
            percussive_ratio: self.perc_smooth,
            anti_music_gain,
            voice_prob: self.voice_prob_smooth,
        };
    }
}
