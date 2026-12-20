//! Etapa Bluetooth de alta definición (48 kHz f64 -> 3 kHz i8):
//! - Decimador lineal 16:1 mediante FIR con ventana Hann de 32 taps (retardo de grupo 0.32 ms).
//! - Cuantizador `i8` con TPDF Dither + Error-Feedback Noise Shaper de 2.º orden `(1 - 0.85 z^-1)^2`.
//! - Máquina de estados DTX (Activo / Hold / Zero-Flush de 2 paquetes / Idle).

use std::f64::consts::PI;

pub const BLOCK_48K: usize = 512;
pub const BLOCK_3K: usize = 32;
pub const DECIM_FACTOR: usize = 16;
pub const FIR_TAPS: usize = 32;

/// Generador rápido `xoshiro128+` sin asignaciones para dither TPDF independiente por canal.
#[derive(Clone, Debug)]
pub struct Xoshiro128Plus {
    s: [u32; 4],
}

impl Xoshiro128Plus {
    pub fn new(seed: u64) -> Self {
        // SplitMix64 para poblar el estado inicial sin ceros.
        let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut next32 = || {
            x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            (z ^ (z >> 31)) as u32
        };
        let mut s = [next32(), next32(), next32(), next32()];
        if s == [0, 0, 0, 0] {
            s[0] = 1;
        }
        Self { s }
    }

    #[inline(always)]
    fn next_u32(&mut self) -> u32 {
        let res = self.s[0].wrapping_add(self.s[3]);
        let t = self.s[1] << 9;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(11);
        res
    }

    /// Uniforme en `[0.0, 1.0)`.
    #[inline(always)]
    fn next_uniform(&mut self) -> f64 {
        (self.next_u32() >> 8) as f64 * (1.0 / 16_777_216.0)
    }

    /// Dither triangular (TPDF) en `(-1.0, +1.0)` de 2 LSB pico a pico.
    #[inline(always)]
    pub fn next_tpdf(&mut self) -> f64 {
        self.next_uniform() - self.next_uniform()
    }
}

/// Decimador 16:1 (512 muestras @ 48 kHz -> 32 muestras @ 3 kHz) con ventana Hann normalizada de 32 taps.
#[derive(Clone, Debug)]
pub struct Decimator16 {
    weights: [f64; FIR_TAPS],
    hist_l: [f64; DECIM_FACTOR],
    hist_r: [f64; DECIM_FACTOR],
}

impl Decimator16 {
    pub fn new() -> Self {
        let mut w = [0.0_f64; FIR_TAPS];
        let mut sum = 0.0_f64;
        for (m, slot) in w.iter_mut().enumerate() {
            let val = 0.5 * (1.0 - (2.0 * PI * (m as f64 + 0.5) / FIR_TAPS as f64).cos());
            *slot = val;
            sum += val;
        }
        for slot in &mut w {
            *slot /= sum;
        }
        Self {
            weights: w,
            hist_l: [0.0; DECIM_FACTOR],
            hist_r: [0.0; DECIM_FACTOR],
        }
    }

    pub fn reset(&mut self) {
        self.hist_l = [0.0; DECIM_FACTOR];
        self.hist_r = [0.0; DECIM_FACTOR];
    }

    /// Decima un bloque exacto de 512 muestras estéreo a 32 muestras estéreo.
    pub fn process_block(
        &mut self,
        in_l: &[f64; BLOCK_48K],
        in_r: &[f64; BLOCK_48K],
        out_l: &mut [f64; BLOCK_3K],
        out_r: &mut [f64; BLOCK_3K],
    ) {
        for k in 0..BLOCK_3K {
            let base = k * DECIM_FACTOR;
            let mut acc_l = 0.0_f64;
            let mut acc_r = 0.0_f64;
            for m in 0..FIR_TAPS {
                let idx = base + m;
                let (sl, sr) = if idx < DECIM_FACTOR {
                    (self.hist_l[idx], self.hist_r[idx])
                } else {
                    let cur = idx - DECIM_FACTOR;
                    (in_l[cur], in_r[cur])
                };
                let wm = self.weights[m];
                acc_l += wm * sl;
                acc_r += wm * sr;
            }
            out_l[k] = acc_l;
            out_r[k] = acc_r;
        }
        // Guardar las últimas 16 muestras como solapamiento para el siguiente bloque.
        self.hist_l.copy_from_slice(&in_l[BLOCK_48K - DECIM_FACTOR..]);
        self.hist_r.copy_from_slice(&in_r[BLOCK_48K - DECIM_FACTOR..]);
    }
}

/// Cuantizador `i8 [-127, 127]` con TPDF Dither y Error-Feedback Noise Shaping de 2.º orden amortiguado:
/// `NTF(z) = (1 - 0.85 z^-1)^2 = 1 - 1.70 z^-1 + 0.7225 z^-2`.
#[derive(Clone, Debug)]
pub struct NoiseShaper2 {
    e1: f64,
    e2: f64,
    rng: Xoshiro128Plus,
}

impl NoiseShaper2 {
    const C1: f64 = 1.70;
    const C2: f64 = -0.7225;

    pub fn new(seed: u64) -> Self {
        Self {
            e1: 0.0,
            e2: 0.0,
            rng: Xoshiro128Plus::new(seed),
        }
    }

    pub fn reset(&mut self) {
        self.e1 = 0.0;
        self.e2 = 0.0;
    }

    #[inline(always)]
    pub fn quantize(&mut self, sample_norm: f64, enabled: bool) -> i8 {
        let x_lsb = 127.0 * sample_norm;
        if !enabled {
            return x_lsb.round().clamp(-127.0, 127.0) as i8;
        }
        let v = x_lsb + Self::C1 * self.e1 + Self::C2 * self.e2;
        let d = self.rng.next_tpdf();
        let q = (v + d).round().clamp(-127.0, 127.0) as i8;
        let e_new = (v - q as f64).clamp(-1.5, 1.5);
        self.e2 = self.e1;
        self.e1 = e_new;
        q
    }
}

/// Acción devuelta por la máquina de estados DTX tras procesar un bloque de 32 frames.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DtxAction {
    /// En silencio: no hace falta transmitir paquete `0x32` / `0x36`.
    Idle = 0,
    /// Activo (o en Hold): transmitir las 32 muestras cuantizadas.
    SendAudio = 1,
    /// Zero-Flush: transmitir las 32 muestras de ceros para vaciar la cola interna del mando.
    SendZeroFlush = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DtxState {
    Idle,
    Active,
    Hold { silent_blocks: u32 },
    ZeroFlush { remaining: u32 },
}

/// Máquina de estados DTX (Transmisión Discontinua) de 4 estados con histéresis y zero-flush de 2 paquetes.
#[derive(Clone, Debug)]
pub struct DtxMachine {
    state: DtxState,
}

impl DtxMachine {
    pub fn new() -> Self {
        Self {
            state: DtxState::Idle,
        }
    }

    pub fn reset(&mut self) {
        self.state = DtxState::Idle;
    }

    /// Evalúa la amplitud pico del bloque `a_blk` (antes del dither) y decide si transmitir,
    /// vaciar con ceros o quedarse en silencio.
    pub fn step(
        &mut self,
        a_blk: f64,
        enabled: bool,
        wake_threshold: f64,
        sleep_threshold: f64,
        hold_blocks: u32,
    ) -> DtxAction {
        if !enabled {
            self.state = DtxState::Active;
            return DtxAction::SendAudio;
        }

        let hold_limit = hold_blocks.max(1);

        match self.state {
            DtxState::Idle => {
                if a_blk > wake_threshold {
                    self.state = DtxState::Active;
                    DtxAction::SendAudio
                } else {
                    DtxAction::Idle
                }
            }
            DtxState::Active => {
                if a_blk < sleep_threshold {
                    self.state = DtxState::Hold { silent_blocks: 1 };
                }
                DtxAction::SendAudio
            }
            DtxState::Hold { silent_blocks } => {
                if a_blk > wake_threshold {
                    self.state = DtxState::Active;
                    DtxAction::SendAudio
                } else if silent_blocks >= hold_limit {
                    // Emitir exactamente 2 paquetes de ceros (este es el 1.º).
                    self.state = DtxState::ZeroFlush { remaining: 1 };
                    DtxAction::SendZeroFlush
                } else {
                    self.state = DtxState::Hold {
                        silent_blocks: silent_blocks + 1,
                    };
                    DtxAction::SendAudio
                }
            }
            DtxState::ZeroFlush { remaining } => {
                if a_blk > wake_threshold {
                    self.state = DtxState::Active;
                    DtxAction::SendAudio
                } else if remaining > 0 {
                    self.state = DtxState::ZeroFlush {
                        remaining: remaining - 1,
                    };
                    DtxAction::SendZeroFlush
                } else {
                    self.state = DtxState::Idle;
                    DtxAction::Idle
                }
            }
        }
    }
}
