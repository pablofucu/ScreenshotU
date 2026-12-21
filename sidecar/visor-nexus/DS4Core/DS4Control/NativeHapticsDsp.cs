using System;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;

namespace DS4Windows
{
    /// <summary>
    /// Wrapper P/Invoke sin asignaciones para el motor DSP nativo en Rust (`visor_haptics.dll`).
    /// Si la DLL no está presente, `TryCreate` devuelve `null` y `AudioHapticsService` usa el
    /// procesador C# de respaldo (`AudioHapticsProcessor`).
    /// </summary>
    internal sealed class NativeHapticsDsp : IDisposable
    {
        internal const int PacketBytes = 64; // 32 frames estéreo i8 @ 3 kHz
        internal const int ActionIdle = 0;
        internal const int ActionSendAudio = 1;
        internal const int ActionSendZeroFlush = 2;

        private const string LibraryName = "visor_haptics";
        private const uint ExpectedAbiVersion = 3;

        private static readonly object LoadLock = new();
        private static bool loadChecked;
        private static bool libraryAvailable;

        private IntPtr handle;

        [StructLayout(LayoutKind.Sequential)]
        private struct NativeHapticsConfig
        {
            public float master_gain;
            public float left_gain;
            public float right_gain;
            public byte agc_enabled;
            public float agc_target_rms;
            public float agc_max_gain;
            public float branch_a_weight;
            public float lfe_weight;
            public float branch_a_low_hz;
            public float branch_a_high_hz;
            public float pcen_alpha;
            public float subharmonic_weight;
            public float branch_b_weight;
            public float branch_b_threshold_log;
            public float branch_b_refractory_ms;
            public float branch_b_pitch_min_hz;
            public float branch_b_pitch_max_hz;
            public float branch_b_pitch_drop_ratio;
            public float branch_b_decay_t60_ms;
            public float branch_c_weight;
            public byte anti_fatigue_enabled;
            public float fatigue_comfort_rms;
            public float anti_music_aggressiveness;
            public float anti_voice_aggressiveness;
            public float rumble_mix;
            public float vca_notch_hz;
            public float vca_notch_db;
            public float vca_presence_hz;
            public float vca_presence_db;
            public float post_clip_lpf_hz;
            public byte noise_shaping_enabled;
            public byte dtx_enabled;
            public float dtx_wake_threshold;
            public float dtx_sleep_threshold;
            public uint dtx_hold_blocks;
        }

        static NativeHapticsDsp()
        {
            NativeLibrary.SetDllImportResolver(typeof(NativeHapticsDsp).Assembly, ResolveLibrary);
        }

        private static IntPtr ResolveLibrary(string libraryName, Assembly assembly, DllImportSearchPath? searchPath)
        {
            if (!string.Equals(libraryName, LibraryName, StringComparison.Ordinal))
            {
                return IntPtr.Zero;
            }

            string baseDir = AppContext.BaseDirectory;
            string[] candidates =
            {
                Path.Combine(baseDir, "visor_haptics.dll"),
                Path.Combine(baseDir, "win-x64", "visor_haptics.dll"),
            };
            foreach (string path in candidates)
            {
                if (File.Exists(path) && NativeLibrary.TryLoad(path, out IntPtr lib))
                {
                    return lib;
                }
            }

            return NativeLibrary.TryLoad(libraryName, assembly, searchPath, out IntPtr fallback)
                ? fallback
                : IntPtr.Zero;
        }

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern uint visor_haptics_abi_version();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern NativeHapticsConfig visor_haptics_default_config();

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern NativeHapticsConfig visor_haptics_preset_config(uint presetId);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern IntPtr visor_haptics_create(ref NativeHapticsConfig cfg);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern void visor_haptics_destroy(IntPtr engine);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern void visor_haptics_reset(IntPtr engine);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern void visor_haptics_update_config(IntPtr engine, ref NativeHapticsConfig cfg);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern void visor_haptics_set_rumble(IntPtr engine, byte heavy, byte light);

        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]
        private static extern int visor_haptics_push_stereo(
            IntPtr engine,
            uint sampleRate,
            [In] float[] inLr,
            uint frameCount,
            [Out] byte[] outPackets,
            [Out] int[] outActions,
            uint maxOutPackets);

        private NativeHapticsDsp(IntPtr handle)
        {
            this.handle = handle;
        }

        private static bool EnsureLoaded()
        {
            lock (LoadLock)
            {
                if (loadChecked)
                {
                    return libraryAvailable;
                }
                loadChecked = true;
                try
                {
                    libraryAvailable = visor_haptics_abi_version() == ExpectedAbiVersion;
                }
                catch (Exception ex) when (ex is DllNotFoundException or EntryPointNotFoundException or BadImageFormatException)
                {
                    libraryAvailable = false;
                }
                return libraryAvailable;
            }
        }

        public static NativeHapticsDsp TryCreate(AudioHapticsProfileSettings settings)
        {
            if (!EnsureLoaded())
            {
                return null;
            }
            try
            {
                NativeHapticsConfig cfg = BuildConfig(settings);
                IntPtr ptr = visor_haptics_create(ref cfg);
                return ptr != IntPtr.Zero ? new NativeHapticsDsp(ptr) : null;
            }
            catch
            {
                return null;
            }
        }

        public void UpdateSettings(AudioHapticsProfileSettings settings)
        {
            if (handle == IntPtr.Zero) return;
            NativeHapticsConfig cfg = BuildConfig(settings);
            visor_haptics_update_config(handle, ref cfg);
        }

        public void Reset()
        {
            if (handle == IntPtr.Zero) return;
            visor_haptics_reset(handle);
        }

        public void SetRumble(byte heavy, byte light)
        {
            if (handle == IntPtr.Zero) return;
            visor_haptics_set_rumble(handle, heavy, light);
        }

        public int PushStereo(int sampleRate, float[] interleavedLr, int frameCount, byte[] outPackets, int[] outActions)
        {
            if (handle == IntPtr.Zero || frameCount <= 0 || sampleRate <= 0)
            {
                return 0;
            }
            int maxPackets = Math.Min(outPackets.Length / PacketBytes, outActions.Length);
            if (maxPackets <= 0)
            {
                return 0;
            }
            int produced = visor_haptics_push_stereo(
                handle,
                (uint)sampleRate,
                interleavedLr,
                (uint)frameCount,
                outPackets,
                outActions,
                (uint)maxPackets);
            return Math.Max(0, produced);
        }

        public void Dispose()
        {
            IntPtr h = handle;
            handle = IntPtr.Zero;
            if (h != IntPtr.Zero)
            {
                visor_haptics_destroy(h);
            }
        }

        private static NativeHapticsConfig BuildConfig(AudioHapticsProfileSettings settings)
        {
            if (settings == null)
            {
                return visor_haptics_default_config();
            }

            // Mapeo de presets: Deep -> Cinematográfico (3), Punchy -> Acción/Shooter (1),
            // Wide -> Carreras (2), Balanced -> Equilibrado (0)
            uint presetId = settings.BassFocus switch
            {
                AudioHapticsBassFocus.Punchy => 1u,
                AudioHapticsBassFocus.Wide => 2u,
                AudioHapticsBassFocus.Deep => 3u,
                _ => 0u,
            };

            NativeHapticsConfig cfg = visor_haptics_preset_config(presetId);

            float responseGain = settings.Response switch
            {
                AudioHapticsResponse.Subtle => 0.72f,
                AudioHapticsResponse.Strong => 1.30f,
                _ => 1.00f,
            };

            cfg.master_gain = Math.Clamp(cfg.master_gain * (settings.GainPercent / 100.0f) * responseGain, 0.0f, 2.5f);
            cfg.left_gain = Math.Clamp(
                (settings.LeftStrengthPercent / 100.0f) * (1.0f - Math.Max(0, settings.Balance) / 100.0f),
                0.0f,
                2.0f);
            cfg.right_gain = Math.Clamp(
                (settings.RightStrengthPercent / 100.0f) * (1.0f + Math.Min(0, settings.Balance) / 100.0f),
                0.0f,
                2.0f);

            cfg.branch_b_decay_t60_ms = settings.Release switch
            {
                AudioHapticsRelease.Tight => 22.0f,
                AudioHapticsRelease.Smooth => 34.0f,
                AudioHapticsRelease.Long => 48.0f,
                _ => cfg.branch_b_decay_t60_ms,
            };

            cfg.branch_b_threshold_log = settings.Attack switch
            {
                AudioHapticsAttack.Soft => 0.55f,
                AudioHapticsAttack.Fast => 0.36f,
                AudioHapticsAttack.Sharp => 0.28f,
                _ => cfg.branch_b_threshold_log,
            };

            // En modo Mix mezclamos el rumble clásico interceptado del juego con Audio-a-Háptica.
            cfg.rumble_mix = settings.Mode == AudioHapticsMode.Mix ? cfg.rumble_mix : 0.0f;
            cfg.noise_shaping_enabled = 1;
            cfg.dtx_enabled = 1;
            return cfg;
        }
    }
}
