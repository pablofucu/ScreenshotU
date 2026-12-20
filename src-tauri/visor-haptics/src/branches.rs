//! Ramas B (Impactos / Transitorios con Pitch Matching + Resonador Modal)
//! y C (Texturas 1–6 kHz con Vocoder de Ruido Rosa Paul Kellet).

use crate::biquad::{one_pole_alpha, Biquad};
use crate::dsp::INTERNAL_FS;
use crate::quantizer::Xoshiro128Plus;
use std::f64::consts::TAU;

/// Mapea el centroide espectral `[250, 6000] Hz` a frecuencia háptica `[f_min, f_max] Hz` en escala logarítmica.
#[inline]
pub fn centroid_to_haptic_hz(centroid_hz: f64, pitch_min_hz: f64, pitch_max_hz: f64) -> f64 {
    let f_min = pitch_min_hz.clamp(45.0, 200.0);
    let f_max = pitch_max_hz.clamp(f_min + 20.0, 260.0);
    let c = centroid_hz.clamp(250.0, 6000.0);
    let u_c = ((c / 250.0).log2() / (6000.0_f64 / 250.0).log2()).clamp(0.0, 1.0);
    f_min * (f_max / f_min).powf(u_c)
}

/// Rama B por canal: detector de transitorios + resonador modal acoplado con *pitch-drop*.
#[derive(Clone, Debug)]
pub struct BranchBChannel {
    hpf: Biquad,
    lpf: Biquad,
    env_fast: f64,
    env_slow: f64,
    refractory_samples: u32,
    // Estado del resonador modal 2D acoplado (arranca suavemente en 0)
    u_r: f64,
    u_i: f64,
    freq_hz: f64,
    freq_end_hz: f64,
}

impl BranchBChannel {
    pub fn new() -> Self {
        Self {
            hpf: Biquad::hpf(INTERNAL_FS, 450.0, std::f64::consts::FRAC_1_SQRT_2),
            lpf: Biquad::lpf(INTERNAL_FS, 6000.0, std::f64::consts::FRAC_1_SQRT_2),
            env_fast: 0.0,
            env_slow: 0.0,
            refractory_samples: 0,
            u_r: 0.0,
            u_i: 0.0,
            freq_hz: 120.0,
            freq_end_hz: 90.0,
        }
    }

    pub fn reset(&mut self) {
        self.hpf.reset();
        self.lpf.reset();
        self.env_fast = 0.0;
        self.env_slow = 0.0;
        self.refractory_samples = 0;
        self.u_r = 0.0;
        self.u_i = 0.0;
        self.freq_hz = 120.0;
        self.freq_end_hz = 90.0;
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    pub fn process(
        &mut self,
        x: f64,
        flux_norm: f64,
        f_hap: f64,
        threshold_log: f64,
        refractory_ms: f64,
        pitch_drop_ratio: f64,
        decay_t60_ms: f64,
    ) -> f64 {
        // 1. Banda de transitorios 450-6000 Hz
        let xb = self.lpf.process(self.hpf.process(x));
        let ax = xb.abs();

        // Envolvente rápida (1.5 ms / 18 ms) y lenta (35 ms / 120 ms)
        let fast_a = if ax > self.env_fast {
            one_pole_alpha(0.0015, INTERNAL_FS)
        } else {
            one_pole_alpha(0.018, INTERNAL_FS)
        };
        let slow_a = if ax > self.env_slow {
            one_pole_alpha(0.035, INTERNAL_FS)
        } else {
            one_pole_alpha(0.120, INTERNAL_FS)
        };
        self.env_fast += (ax - self.env_fast) * fast_a;
        self.env_slow += (ax - self.env_slow) * slow_a;

        // 2. Novedad logarítmica + fusión con Spectral Flux
        let ratio = (self.env_fast + 1e-5) / (self.env_slow + 1e-5);
        let delta_td = (ratio.ln() - threshold_log).max(0.0);

        let mut impulse = 0.0_f64;
        if self.refractory_samples > 0 {
            self.refractory_samples -= 1;
        } else if delta_td > 0.0 && self.env_fast > 0.012 {
            let fused = self.env_fast * (0.65 * delta_td + 0.35 * flux_norm);
            if fused > 0.004 {
                impulse = (fused * 2.2).clamp(0.0, 1.2);
                self.refractory_samples =
                    ((refractory_ms.clamp(4.0, 80.0) * 0.001) * INTERNAL_FS).round() as u32;
                // Pitch-drop rápido (snap de 8 ms) hacia el cuerpo modal en f_hap
                let drop = pitch_drop_ratio.clamp(1.0, 2.0);
                self.freq_hz = (drop * f_hap).clamp(55.0, 260.0);
                self.freq_end_hz = (0.85 * f_hap).clamp(55.0, 240.0);
            }
        }

        // 3. Decaimiento exponencial de frecuencia (tau_f = 8 ms)
        let f_alpha = one_pole_alpha(0.008, INTERNAL_FS);
        self.freq_hz += (self.freq_end_hz - self.freq_hz) * f_alpha;

        // 4. Oscilador modal acoplado 2D con T60 configurable
        let t60_s = decay_t60_ms.clamp(10.0, 150.0) * 0.001;
        let r = (-6.907755 / (t60_s * INTERNAL_FS)).exp();
        let w = TAU * self.freq_hz / INTERNAL_FS;
        let cw = w.cos();
        let sw = w.sin();

        let next_r = r * (cw * self.u_r - sw * self.u_i);
        let next_i = r * (sw * self.u_r + cw * self.u_i) + impulse;
        self.u_r = next_r;
        self.u_i = next_i;

        // Arranca suavemente en 0 en el instante del impulso (sin escalón/clic)
        -self.u_r
    }
}

/// Rama C por canal: vocoder de texturas (1-2.5 kHz y 2.5-6 kHz) sobre ruido rosa de Paul Kellet.
#[derive(Clone, Debug)]
pub struct BranchCChannel {
    rng: Xoshiro128Plus,
    // Estado filtro rosa Paul Kellet
    b0: f64,
    b1: f64,
    b2: f64,
    b3: f64,
    b4: f64,
    b5: f64,
    b6: f64,
    // Portadoras filtradas sobre ruido rosa
    car1: Biquad, // 130-195 Hz
    car2: Biquad, // 190-255 Hz
    // Subbandas de entrada
    sub1: Biquad, // 1.0-2.5 kHz
    sub2: Biquad, // 2.5-6.0 kHz
    env1: f64,
    env2: f64,
}

impl BranchCChannel {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Xoshiro128Plus::new(seed),
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            b3: 0.0,
            b4: 0.0,
            b5: 0.0,
            b6: 0.0,
            // 130-195 Hz -> f0 = 159.2 Hz, Q = 2.45
            car1: Biquad::bpf(INTERNAL_FS, 159.2168, 2.45),
            // 190-255 Hz -> f0 = 220.1 Hz, Q = 3.38
            car2: Biquad::bpf(INTERNAL_FS, 220.1136, 3.38),
            // 1000-2500 Hz -> f0 = 1581.1 Hz, Q = 1.05
            sub1: Biquad::bpf(INTERNAL_FS, 1581.1388, 1.054),
            // 2500-6000 Hz -> f0 = 3873.0 Hz, Q = 1.11
            sub2: Biquad::bpf(INTERNAL_FS, 3872.9833, 1.106),
            env1: 0.0,
            env2: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.b0 = 0.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.b3 = 0.0;
        self.b4 = 0.0;
        self.b5 = 0.0;
        self.b6 = 0.0;
        self.car1.reset();
        self.car2.reset();
        self.sub1.reset();
        self.sub2.reset();
        self.env1 = 0.0;
        self.env2 = 0.0;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f64) -> f64 {
        // Ruido blanco uniforme en [-1, 1] -> Paul Kellet pink noise
        let w = self.rng.next_tpdf(); // media 0, rango [-1, 1]
        self.b0 = 0.99886 * self.b0 + w * 0.0555179;
        self.b1 = 0.99332 * self.b1 + w * 0.0750759;
        self.b2 = 0.96900 * self.b2 + w * 0.1538520;
        self.b3 = 0.86650 * self.b3 + w * 0.3104856;
        self.b4 = 0.55000 * self.b4 + w * 0.5329522;
        self.b5 = -0.76160 * self.b5 - w * 0.0168980;
        let pink = (self.b0 + self.b1 + self.b2 + self.b3 + self.b4 + self.b5 + self.b6 + w * 0.5362) * 0.11;
        self.b6 = w * 0.115926;

        let n1 = self.car1.process(pink);
        let n2 = self.car2.process(pink);

        let a1 = self.sub1.process(x).abs();
        let a2 = self.sub2.process(x).abs();
        let atk = one_pole_alpha(0.004, INTERNAL_FS);
        let rel = one_pole_alpha(0.035, INTERNAL_FS);

        self.env1 += (a1 - self.env1) * if a1 > self.env1 { atk } else { rel };
        self.env2 += (a2 - self.env2) * if a2 > self.env2 { atk } else { rel };

        // Puerta suave para evitar soplido de textura en silencio
        let e1 = (self.env1 - 0.006).max(0.0);
        let e2 = (self.env2 - 0.006).max(0.0);

        12.0 * (0.6 * e1 * n1 + 0.4 * e2 * n2)
    }
}
