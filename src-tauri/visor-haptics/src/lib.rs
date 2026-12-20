//! Motor DSP Audio-a-Háptica HD para DualSense por Bluetooth (`visor-haptics`).

pub mod biquad;
pub mod branches;
pub mod bt_protocol;
pub mod dsp;
pub mod ffi;
pub mod fft512;
pub mod quantizer;
pub mod sidechain;

pub use dsp::{preset_config, HapticsConfig, HapticsEngine, INTERNAL_FS, PACKET_BYTES};
pub use quantizer::{DtxAction, NoiseShaper2, BLOCK_3K, BLOCK_48K};
pub use sidechain::SidechainControl;

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    /// Calcula la potencia espectral por bin (DFT con ventana Hann) para verificar SNR exacta en banda.
    fn hann_dft_power(samples: &[f64]) -> Vec<f64> {
        let n = samples.len();
        let half = n / 2;
        let mut windowed = vec![0.0_f64; n];
        for (i, &x) in samples.iter().enumerate() {
            let w = 0.5 * (1.0 - (TAU * i as f64 / n as f64).cos());
            windowed[i] = x * w;
        }
        let mut power = vec![0.0_f64; half + 1];
        for k in 0..=half {
            let mut re = 0.0_f64;
            let mut im = 0.0_f64;
            let step = TAU * k as f64 / n as f64;
            for (i, &xw) in windowed.iter().enumerate() {
                let ang = step * i as f64;
                re += xw * ang.cos();
                im -= xw * ang.sin();
            }
            power[k] = re * re + im * im;
        }
        power
    }

    fn snr_in_band_db(samples: &[f64], fs: f64, sig_hz: f64, band_lo: f64, band_hi: f64) -> f64 {
        let n = samples.len();
        let power = hann_dft_power(samples);
        let bin_hz = fs / n as f64;
        let sig_bin = (sig_hz / bin_hz).round() as usize;
        let lo_bin = (band_lo / bin_hz).ceil() as usize;
        let hi_bin = (band_hi / bin_hz).floor() as usize;

        let mut sig_p = 0.0_f64;
        let mut noise_p = 0.0_f64;
        for k in lo_bin..=hi_bin {
            if k.abs_diff(sig_bin) <= 2 {
                sig_p += power[k];
            } else {
                noise_p += power[k];
            }
        }
        10.0 * (sig_p / (noise_p + 1e-20)).log10()
    }

    /// Test de aceptación #1 (Sección 8):
    /// Senoide 120 Hz @ -24 dBFS (`amp = 0.063`) cuantizada a `i8 @ 3 kHz`:
    /// TPDF + Noise Shaper 2.º orden `(1 - 0.85 z^-1)^2` debe mejorar la SNR en `[30, 260] Hz`
    /// en al menos +14 dB respecto al redondeo bruto, y jamás desbordar `[-127, 127]` a 0 dBFS.
    #[test]
    fn noise_shaper_improves_inband_snr_by_at_least_14db() {
        let fs = 3000.0;
        let warmup = 128;
        let n = 2048;
        // Bin primo 83 -> ~121.58 Hz (coherente con FFT 2048 y coprimo con 2048 para evitar artefactos de submultiplo exacto)
        let freq = 83.0 * fs / n as f64;
        let amp = 0.063; // -24 dBFS

        let mut dither_only_rng = quantizer::Xoshiro128Plus::new(12345);
        let mut hd_shaper = NoiseShaper2::new(12345);

        let mut unshaped_out = Vec::with_capacity(n);
        let mut hd_out = Vec::with_capacity(n);

        for i in 0..(warmup + n) {
            let x = amp * (TAU * freq * i as f64 / fs).sin();
            let u = ((127.0 * x + dither_only_rng.next_tpdf())
                .round()
                .clamp(-127.0, 127.0) as i8) as f64
                / 127.0;
            let h = hd_shaper.quantize(x, true) as f64 / 127.0;
            if i >= warmup {
                unshaped_out.push(u);
                hd_out.push(h);
            }
        }

        let snr_unshaped = snr_in_band_db(&unshaped_out, fs, freq, 30.0, 260.0);
        let snr_hd = snr_in_band_db(&hd_out, fs, freq, 30.0, 260.0);
        let gain_db = snr_hd - snr_unshaped;

        assert!(
            gain_db >= 14.0 && snr_hd >= 44.0,
            "Mejora de SNR insuficiente: unshaped={snr_unshaped:.2} dB, hd={snr_hd:.2} dB, delta={gain_db:.2} dB"
        );

        // Estabilidad a 0 dBFS (con techo reservado C_bt = 0.952)
        let mut full_shaper = NoiseShaper2::new(999);
        for i in 0..3000 {
            let x = 0.952 * (TAU * 120.0 * i as f64 / fs).sin();
            let q = full_shaper.quantize(x, true);
            assert!(q >= -127);
        }
    }

    /// Test de aceptación #2 (Sección 8):
    /// DTX + Zero-Flush: 200 ms de señal seguidos de 500 ms de silencio.
    /// Tras `dtx_hold_blocks`, debe emitir exactamente 2 paquetes `SendZeroFlush` todo ceros
    /// y luego `Idle` durante el resto del silencio.
    #[test]
    fn dtx_emits_exact_two_zero_flush_packets_then_idle() {
        let mut cfg = HapticsConfig::default();
        cfg.dtx_enabled = 1;
        cfg.dtx_hold_blocks = 6;
        cfg.rumble_mix = 0.0;
        let mut engine = HapticsEngine::new(cfg);

        let mut pkt = [0i8; PACKET_BYTES];
        let mut active_count = 0usize;

        // 20 bloques (~213 ms) de senoide 80 Hz
        let mut phase = 0.0_f64;
        for _ in 0..20 {
            let mut l = [0.0_f32; BLOCK_48K];
            let mut r = [0.0_f32; BLOCK_48K];
            for i in 0..BLOCK_48K {
                let s = (0.4 * phase.sin()) as f32;
                l[i] = s;
                r[i] = s;
                phase += TAU * 80.0 / INTERNAL_FS;
            }
            let act = engine.process_block_48k(&l, &r, None, &mut pkt);
            if act == DtxAction::SendAudio {
                active_count += 1;
            }
        }
        assert!(active_count >= 15, "Debería estar activo durante la señal");

        // 60 bloques (~640 ms) de silencio absoluto
        let zeros = [0.0_f32; BLOCK_48K];
        let mut zero_flush_count = 0usize;
        let mut idle_count = 0usize;
        let mut saw_idle = false;

        for _ in 0..60 {
            let act = engine.process_block_48k(&zeros, &zeros, None, &mut pkt);
            match act {
                DtxAction::SendAudio => {
                    assert!(!saw_idle, "No debe reactivarse en silencio absoluto");
                }
                DtxAction::SendZeroFlush => {
                    assert!(!saw_idle, "No debe emitir ZeroFlush tras entrar en Idle");
                    assert!(
                        pkt.iter().all(|&b| b == 0),
                        "El paquete ZeroFlush debe ser todo ceros"
                    );
                    zero_flush_count += 1;
                }
                DtxAction::Idle => {
                    assert!(pkt.iter().all(|&b| b == 0));
                    saw_idle = true;
                    idle_count += 1;
                }
            }
        }

        assert_eq!(
            zero_flush_count, 2,
            "Deben emitirse exactamente 2 paquetes ZeroFlush"
        );
        assert!(idle_count >= 30, "Debe permanecer en Idle durante el silencio");
    }

    /// Verifica que el orden Soft Clipper -> LPF 260 Hz atenúa los armónicos > 350 Hz.
    #[test]
    fn post_clipper_lpf_suppresses_high_harmonics() {
        let mut cfg = HapticsConfig::default();
        cfg.agc_enabled = 0;
        cfg.master_gain = 2.0; // fuerza saturación en el soft clipper
        cfg.rumble_mix = 0.0;
        cfg.dtx_enabled = 0;
        let mut engine = HapticsEngine::new(cfg);

        let mut pkt = [0i8; PACKET_BYTES];
        let mut phase = 0.0_f64;
        // Estabilizar filtros 10 bloques con 110 Hz fuerte
        for _ in 0..10 {
            let mut l = [0.0_f32; BLOCK_48K];
            let mut r = [0.0_f32; BLOCK_48K];
            for i in 0..BLOCK_48K {
                let s = (0.9 * phase.sin()) as f32;
                l[i] = s;
                r[i] = s;
                phase += TAU * 110.0 / INTERNAL_FS;
            }
            engine.process_block_48k(&l, &r, None, &mut pkt);
        }

        // Medir energía en 110 Hz vs armónicos > 550 Hz en `work_l` @ 48 kHz
        let work = engine.last_work_l();
        let power = hann_dft_power(work);
        let bin_hz = INTERNAL_FS / BLOCK_48K as f64; // 93.75 Hz
        let fund_p = power[1] + power[2]; // ~94-187 Hz
        let high_start = (550.0 / bin_hz).ceil() as usize;
        let high_p: f64 = power[high_start..].iter().sum();
        let ratio_db = 10.0 * (fund_p / (high_p + 1e-20)).log10();

        assert!(
            ratio_db > 30.0,
            "El LPF post-clipper debería rechazar armónicos > 550 Hz (ratio={ratio_db:.1} dB)"
        );
    }

    /// Verifica el sintetizador de rumble clásico `(heavy, light)` y el C ABI `push_stereo`.
    #[test]
    fn rumble_synth_and_c_abi_push_stereo() {
        unsafe {
            let mut cfg = ffi::visor_haptics_default_config();
            cfg.rumble_mix = 1.0;
            cfg.dtx_enabled = 1;
            let engine = ffi::visor_haptics_create(&cfg);
            assert!(!engine.is_null());

            ffi::visor_haptics_set_rumble(engine, 220, 0);

            // Alimentar silencio de audio @ 44.1 kHz (prueba remuestreo + rumble puro)
            let silence_44k = vec![0.0_f32; 4410 * 2]; // 100 ms
            let mut out_pkts = vec![0i8; 16 * PACKET_BYTES];
            let mut out_acts = vec![0i32; 16];

            let produced = ffi::visor_haptics_push_stereo(
                engine,
                44_100,
                silence_44k.as_ptr(),
                4410,
                out_pkts.as_mut_ptr(),
                out_acts.as_mut_ptr(),
                16,
            );
            assert!(produced >= 8, "100 ms deberían producir ~9 paquetes, got {produced}");
            assert!(
                out_acts[..produced as usize]
                    .iter()
                    .any(|&a| a == DtxAction::SendAudio as i32),
                "El rumble heavy debe activar salida háptica aunque el audio esté en silencio"
            );
            let peak = out_pkts[..(produced as usize) * PACKET_BYTES]
                .iter()
                .map(|&v| v.unsigned_abs())
                .max()
                .unwrap_or(0);
            assert!(peak > 20, "Amplitud de rumble demasiado baja: peak={peak}");

            ffi::visor_haptics_destroy(engine);
        }
        // Evitar aviso por import PI si no se usa en algún target
        let _ = PI;
    }

    /// Test de aceptación Fase 2 (Sección 8):
    /// Diferenciación frecuencial >= 80 Hz entre un impacto grave (500 Hz) y un impacto agudo (4500 Hz)
    /// ya cuantizados en `i8 @ 3 kHz`.
    #[test]
    fn branch_b_differentiates_low_and_high_impacts_by_at_least_80hz() {
        fn peak_haptic_hz_for_burst(burst_hz: f64) -> f64 {
            let mut cfg = HapticsConfig::default();
            cfg.agc_enabled = 0;
            cfg.branch_a_weight = 0.0;
            cfg.branch_b_weight = 1.4;
            cfg.branch_c_weight = 0.0;
            cfg.rumble_mix = 0.0;
            cfg.dtx_enabled = 0;
            cfg.anti_fatigue_enabled = 0;
            cfg.vca_notch_db = 0.0;
            cfg.vca_presence_db = 0.0;
            let mut engine = HapticsEngine::new(cfg);

            // 2 bloques de silencio inicial para asentar envolvente lenta
            let zeros = [0.0_f32; BLOCK_48K];
            let mut pkt = [0i8; PACKET_BYTES];
            for _ in 0..2 {
                engine.process_block_48k(&zeros, &zeros, None, &mut pkt);
            }

            // Capturar 8 bloques (~85 ms @ 3 kHz = 256 muestras) con un golpe de 15 ms al inicio
            let mut out_3k = Vec::with_capacity(8 * BLOCK_3K);
            let mut phase = 0.0_f64;
            for blk in 0..8 {
                let mut l = [0.0_f32; BLOCK_48K];
                let mut r = [0.0_f32; BLOCK_48K];
                if blk == 0 || blk == 1 {
                    for i in 0..BLOCK_48K {
                        let t = (blk * BLOCK_48K + i) as f64 / INTERNAL_FS;
                        let env = if t < 0.015 { (-t / 0.008).exp() } else { 0.0 };
                        let s = (0.85 * env * phase.sin()) as f32;
                        l[i] = s;
                        r[i] = s;
                        phase += TAU * burst_hz / INTERNAL_FS;
                    }
                }
                engine.process_block_48k(&l, &r, None, &mut pkt);
                for k in 0..BLOCK_3K {
                    out_3k.push(pkt[k * 2] as f64 / 127.0);
                }
            }

            let power = hann_dft_power(&out_3k);
            let bin_hz = 3000.0 / out_3k.len() as f64;
            let lo = (40.0 / bin_hz).ceil() as usize;
            let hi = (260.0 / bin_hz).floor() as usize;
            let mut best_k = lo;
            let mut best_p = 0.0;
            for k in lo..=hi {
                if power[k] > best_p {
                    best_p = power[k];
                    best_k = k;
                }
            }
            assert!(best_p > 1e-4, "No hubo respuesta háptica para impacto {burst_hz} Hz");
            best_k as f64 * bin_hz
        }

        let f_low = peak_haptic_hz_for_burst(500.0);
        let f_high = peak_haptic_hz_for_burst(4500.0);
        assert!(
            f_high - f_low >= 80.0,
            "Diferenciación modal insuficiente: f_low={f_low:.1} Hz, f_high={f_high:.1} Hz"
        );
    }

    /// Verifica Rama C (textura 2 kHz -> salida háptica) y control anti-fatiga tras señal continua larga.
    #[test]
    fn branch_c_textures_and_anti_fatigue_work() {
        // 1. Textura 2 kHz -> produce energía háptica con Rama A y B apagadas
        let mut cfg = HapticsConfig::default();
        cfg.agc_enabled = 0;
        cfg.branch_a_weight = 0.0;
        cfg.branch_b_weight = 0.0;
        cfg.branch_c_weight = 0.6;
        cfg.rumble_mix = 0.0;
        cfg.dtx_enabled = 0;
        let mut engine = HapticsEngine::new(cfg);

        let mut pkt = [0i8; PACKET_BYTES];
        let mut phase = 0.0_f64;
        let mut peak = 0u8;
        for _ in 0..10 {
            let mut l = [0.0_f32; BLOCK_48K];
            let mut r = [0.0_f32; BLOCK_48K];
            for i in 0..BLOCK_48K {
                let s = (0.5 * phase.sin()) as f32;
                l[i] = s;
                r[i] = s;
                phase += TAU * 2000.0 / INTERNAL_FS;
            }
            engine.process_block_48k(&l, &r, None, &mut pkt);
            for &b in &pkt {
                peak = peak.max(b.unsigned_abs());
            }
        }
        assert!(peak >= 8, "Rama C no generó textura audible/táctil (peak={peak})");

        // 2. Anti-fatiga: 6 segundos de grave continuo fuerte debe reducir fatigue_gain < 0.80
        let mut cfg_fat = HapticsConfig::default();
        cfg_fat.agc_enabled = 0;
        cfg_fat.branch_a_weight = 1.2;
        cfg_fat.branch_b_weight = 0.0;
        cfg_fat.branch_c_weight = 0.0;
        cfg_fat.rumble_mix = 0.0;
        cfg_fat.anti_music_aggressiveness = 0.0;
        cfg_fat.anti_voice_aggressiveness = 0.0;
        cfg_fat.anti_fatigue_enabled = 1;
        cfg_fat.fatigue_comfort_rms = 0.20;
        let mut eng_fat = HapticsEngine::new(cfg_fat);

        let mut ph = 0.0_f64;
        // 560 bloques ~= 6.0 s
        for _ in 0..560 {
            let mut l = [0.0_f32; BLOCK_48K];
            let mut r = [0.0_f32; BLOCK_48K];
            for i in 0..BLOCK_48K {
                let s = (0.85 * ph.sin()) as f32;
                l[i] = s;
                r[i] = s;
                ph += TAU * 85.0 / INTERNAL_FS;
            }
            eng_fat.process_block_48k(&l, &r, None, &mut pkt);
        }
        assert!(
            eng_fat.fatigue_gain() < 0.80,
            "Anti-fatiga no alivió tras 6 s continuos: gain={:.3}",
            eng_fat.fatigue_gain()
        );
    }

    /// Test de aceptación Fase 3: HPSS anti-música (bajo sostenido vs explosión percusiva)
    /// y detector vocal (formantes modulados 300-3000 Hz -> voice_prob > 0.6).
    #[test]
    fn sidechain_hpss_and_voice_detector() {
        // 1. Bajo musical sostenido (80 Hz puro durante 350 ms) -> HPSS debe atenuar
        let mut cfg = HapticsConfig::default();
        cfg.anti_music_aggressiveness = 0.75;
        cfg.anti_voice_aggressiveness = 0.70;
        let mut eng = HapticsEngine::new(cfg);
        let mut pkt = [0i8; PACKET_BYTES];
        let mut ph = 0.0_f64;

        for _ in 0..35 {
            let mut l = [0.0_f32; BLOCK_48K];
            let mut r = [0.0_f32; BLOCK_48K];
            for i in 0..BLOCK_48K {
                let s = (0.5 * ph.sin()) as f32;
                l[i] = s;
                r[i] = s;
                ph += TAU * 80.0 / INTERNAL_FS;
            }
            eng.process_block_48k(&l, &r, None, &mut pkt);
        }
        let sc_music = eng.sidechain_control();
        assert!(
            sc_music.anti_music_gain < 0.55,
            "HPSS no atenuó bajo musical sostenido: perc={:.3}, gain={:.3}",
            sc_music.percussive_ratio,
            sc_music.anti_music_gain
        );

        // 2. Señal tipo voz (armónicos 350/700/1400/2100 Hz con modulación silábica 5 Hz)
        eng.reset();
        let mut t = 0.0_f64;
        for _ in 0..45 {
            let mut l = [0.0_f32; BLOCK_48K];
            let mut r = [0.0_f32; BLOCK_48K];
            for i in 0..BLOCK_48K {
                let env = 0.55 + 0.45 * (TAU * 5.0 * t).sin();
                let vox = env
                    * (0.40 * (TAU * 350.0 * t).sin()
                        + 0.30 * (TAU * 700.0 * t).sin()
                        + 0.20 * (TAU * 1400.0 * t).sin()
                        + 0.10 * (TAU * 2100.0 * t).sin());
                l[i] = vox as f32;
                r[i] = vox as f32;
                t += 1.0 / INTERNAL_FS;
            }
            eng.process_block_48k(&l, &r, None, &mut pkt);
        }
        let sc_vox = eng.sidechain_control();
        assert!(
            sc_vox.voice_prob > 0.60,
            "Detector vocal no detectó voz armónica modulada: p_voz={:.3}",
            sc_vox.voice_prob
        );
    }

    /// Test byte-a-byte del protocolo DualSense Bluetooth `0x31` y `0x32` + CRC-32 `0xA2` + pacer QPC 128-bit.
    #[test]
    fn bt_protocol_reports_crc32_and_pacer_exactness() {
        use bt_protocol::*;

        // 1. Report 0x31 de armado
        let mut r31 = [0xAAu8; WIN_BT_OUTPUT_REPORT_LEN];
        build_arm_report_31(&mut r31, 5);
        assert_eq!(r31[0], 0x31);
        assert_eq!(r31[1], 0x50);
        assert_eq!(r31[2], 0x10);
        assert_eq!(r31[3], 0x00); // valid_flag0 = 0
        assert_eq!(r31[4], 0x62); // valid_flag1 = 0x62
        assert_eq!(r31[39], 0x00); // reduce_motor_power = 0
        let expected_crc31 = dualsense_bt_crc32(&r31[..REPORT_31_LOGICAL_LEN - 4]);
        assert_eq!(
            u32::from_le_bytes(r31[74..78].try_into().unwrap()),
            expected_crc31
        );
        assert!(r31[REPORT_31_LOGICAL_LEN..].iter().all(|&b| b == 0));

        // 2. Report 0x32 de streaming háptico
        let mut pcm = [0i8; PACKET_BYTES];
        for (i, slot) in pcm.iter_mut().enumerate() {
            *slot = (i as i8).wrapping_sub(32);
        }
        let mut r32 = [0xFFu8; WIN_BT_OUTPUT_REPORT_LEN];
        build_haptics_report_32(&mut r32, 3, 42, 0x10, &pcm);
        assert_eq!(r32[0], 0x32);
        assert_eq!(r32[1], 0x30);
        assert_eq!(r32[2], 0x91);
        assert_eq!(r32[3], 0x07);
        assert_eq!(r32[4], 0xFE);
        assert_eq!(&r32[5..10], &[0x10, 0x10, 0x10, 0x10, 0x10]);
        assert_eq!(r32[10], 42);
        assert_eq!(r32[11], 0x92);
        assert_eq!(r32[12], 0x40);
        for (i, &s) in pcm.iter().enumerate() {
            assert_eq!(r32[13 + i], s as u8);
        }
        let expected_crc32 = dualsense_bt_crc32(&r32[..REPORT_32_LOGICAL_LEN - 4]);
        assert_eq!(
            u32::from_le_bytes(r32[138..142].try_into().unwrap()),
            expected_crc32
        );
        assert!(r32[REPORT_32_LOGICAL_LEN..].iter().all(|&b| b == 0));

        // 3. Pacer QPC sin deriva: 5625 paquetes * (32 / 3000 s) = 60.000000 s exactos
        let freq = 10_000_000i64; // 10 MHz QPC típico Windows
        let t0 = 1_000_000i64;
        let t_60s = pacer_target_ticks(t0, 5625, freq);
        assert_eq!(t_60s - t0, 60 * freq);
    }
}
