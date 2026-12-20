//! Primitivas DSP en doble precisión (`f64`): biquads DF2T, filtros Linkwitz-Riley de 4.º orden (LR4)
//! y coeficientes de envolvente de un polo.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

/// Biquad Direct Form II Transposed con estado y coeficientes en `f64`
/// (evita ruido de cuantización y deriva numérica en frecuencias bajas < 500 Hz).
#[derive(Clone, Copy, Debug)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    pub const fn bypass() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn from_raw(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        let inv = 1.0 / a0;
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn lpf(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0.clamp(1.0, fs * 0.49) / fs;
        let c = w0.cos();
        let s = w0.sin();
        let alpha = s / (2.0 * q.max(0.05));
        let b0 = (1.0 - c) * 0.5;
        let b1 = 1.0 - c;
        let b2 = b0;
        Self::from_raw(b0, b1, b2, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    pub fn hpf(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0.clamp(1.0, fs * 0.49) / fs;
        let c = w0.cos();
        let s = w0.sin();
        let alpha = s / (2.0 * q.max(0.05));
        let b0 = (1.0 + c) * 0.5;
        let b1 = -(1.0 + c);
        let b2 = b0;
        Self::from_raw(b0, b1, b2, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    /// Paso banda con ganancia de pico 0 dB.
    pub fn bpf(fs: f64, f0: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * f0.clamp(1.0, fs * 0.49) / fs;
        let c = w0.cos();
        let s = w0.sin();
        let alpha = s / (2.0 * q.max(0.05));
        Self::from_raw(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    /// Peaking EQ (ganancia en dB).
    pub fn peaking(fs: f64, f0: f64, q: f64, gain_db: f64) -> Self {
        let w0 = 2.0 * PI * f0.clamp(1.0, fs * 0.49) / fs;
        let c = w0.cos();
        let s = w0.sin();
        let alpha = s / (2.0 * q.max(0.05));
        let a = 10.0_f64.powf(gain_db / 40.0);
        Self::from_raw(
            1.0 + alpha * a,
            -2.0 * c,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * c,
            1.0 - alpha / a,
        )
    }

    /// Actualiza solo los coeficientes manteniendo el estado `z1, z2` para evitar clics en cambios en caliente.
    pub fn set_coeffs_from(&mut self, other: &Biquad) {
        self.b0 = other.b0;
        self.b1 = other.b1;
        self.b2 = other.b2;
        self.a1 = other.a1;
        self.a2 = other.a2;
    }

    #[inline(always)]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// Filtro Linkwitz-Riley de 4.º orden (dos biquads Butterworth `Q = 1/sqrt(2)` en serie).
#[derive(Clone, Copy, Debug)]
pub struct Lr4 {
    s1: Biquad,
    s2: Biquad,
}

impl Lr4 {
    pub fn lpf(fs: f64, f0: f64) -> Self {
        let b = Biquad::lpf(fs, f0, FRAC_1_SQRT_2);
        Self { s1: b, s2: b }
    }

    pub fn hpf(fs: f64, f0: f64) -> Self {
        let b = Biquad::hpf(fs, f0, FRAC_1_SQRT_2);
        Self { s1: b, s2: b }
    }

    pub fn set_coeffs_from(&mut self, other: &Lr4) {
        self.s1.set_coeffs_from(&other.s1);
        self.s2.set_coeffs_from(&other.s2);
    }

    #[inline(always)]
    pub fn process(&mut self, x: f64) -> f64 {
        self.s2.process(self.s1.process(x))
    }

    pub fn reset(&mut self) {
        self.s1.reset();
        self.s2.reset();
    }
}

/// Coeficiente de suavizado exponencial de un polo: `1 - exp(-1 / (tau_s * fs))`.
#[inline]
pub fn one_pole_alpha(tau_s: f64, fs: f64) -> f64 {
    if tau_s <= 0.0 {
        1.0
    } else {
        1.0 - (-1.0 / (tau_s * fs)).exp()
    }
}
