//! FFT real radix-2 de 512 puntos @ 48 kHz sin asignaciones en heap.
//! Alimenta el sidechain rápido alineado 1:1 con cada bloque Bluetooth (512 muestras = 10.67 ms):
//! - Spectral Flux normalizado `flux_norm` en `[0, 1]`
//! - Centroide espectral `centroid_hz` en `[250, 6000]` Hz

use crate::quantizer::BLOCK_48K;
use std::f64::consts::TAU;

pub const FFT_N: usize = BLOCK_48K; // 512
const HALF_N: usize = FFT_N / 2; // 256
const BIN_HZ: f64 = 48_000.0 / FFT_N as f64; // 93.75 Hz

#[derive(Clone, Copy, Debug)]
pub struct FastSpectralFeatures {
    pub flux_norm: f64,
    pub centroid_hz: f64,
}

/// Analizador FFT 512 in-place con ventana Hann y tablas precalculadas (0 heap allocs).
pub struct FastFft512 {
    window: [f64; FFT_N],
    cos_tw: [f64; HALF_N],
    sin_tw: [f64; HALF_N],
    re: [f64; FFT_N],
    im: [f64; FFT_N],
    prev_mag: [f64; HALF_N + 1],
    flux_env: f64,
}

impl FastFft512 {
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
            window,
            cos_tw,
            sin_tw,
            re: [0.0; FFT_N],
            im: [0.0; FFT_N],
            prev_mag: [0.0; HALF_N + 1],
            flux_env: 0.05,
        }
    }

    pub fn reset(&mut self) {
        self.prev_mag = [0.0; HALF_N + 1];
        self.flux_env = 0.05;
    }

    /// Ejecuta FFT 512 sobre la mezcla mono `(L+R)*0.5` y devuelve Spectral Flux + Centroide.
    pub fn analyze(&mut self, in_l: &[f32; FFT_N], in_r: &[f32; FFT_N]) -> FastSpectralFeatures {
        // 1. Ventana Hann y carga
        for i in 0..FFT_N {
            let mono = 0.5 * (in_l[i] as f64 + in_r[i] as f64);
            self.re[i] = mono * self.window[i];
            self.im[i] = 0.0;
        }

        // 2. Permutación bit-reversal (log2(512) = 9)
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

        // 4. Spectral Flux (banda 200-8000 Hz: bins 2..=85) y Centroide Espectral
        const BIN_LO: usize = 2; // 187.5 Hz
        const BIN_HI: usize = 85; // 7968.75 Hz

        let mut flux = 0.0_f64;
        let mut num_c = 0.0_f64;
        let mut den_c = 0.0_f64;

        for k in BIN_LO..=BIN_HI {
            let mag = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() / (FFT_N as f64 * 0.5);
            let diff = mag - self.prev_mag[k];
            if diff > 0.0 {
                flux += diff;
            }
            self.prev_mag[k] = mag;

            let f = k as f64 * BIN_HZ;
            let p = mag * mag;
            num_c += f * p;
            den_c += p;
        }

        // Normalización adaptativa suave del flux en [0, 1]
        let env_rate = if flux > self.flux_env { 0.25 } else { 0.04 };
        self.flux_env = (self.flux_env + (flux - self.flux_env) * env_rate).max(0.02);
        let flux_norm = (flux / (self.flux_env * 2.5 + 1e-6)).clamp(0.0, 1.0);

        let centroid_hz = if den_c > 1e-12 {
            (num_c / den_c).clamp(250.0, 6000.0)
        } else {
            1000.0
        };

        FastSpectralFeatures {
            flux_norm,
            centroid_hz,
        }
    }
}
