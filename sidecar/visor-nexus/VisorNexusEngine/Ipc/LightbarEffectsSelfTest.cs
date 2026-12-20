// Self-contained unit test suite for LightbarColorMath and LightbarEffectsEngine (Fase 1).
// Run via: VisorNexusEngine.exe --test-lightbar
// SPDX-License-Identifier: GPL-3.0-or-later

#nullable enable

using System;
using System.Collections.Generic;
using System.Text.Json;

namespace VisorNexusEngine.Ipc
{
    internal static class LightbarEffectsSelfTest
    {
        public static int RunAll()
        {
            var tests = new (string Name, Action Fn)[]
            {
                ("FlashPulseWave_StartsEndsZero_AndExactCrests", TestFlashPulseWave),
                ("ColorMath_OklabRoundTrip_AndGamutClamp", TestColorMath),
                ("ColorMath_PerceptualBrightness_Monotonic", TestPerceptualBrightness),
                ("Wcag_SanitizeFlashTiming_BaseAndPhotosensitive", TestWcagSanitization),
                ("Engine_CustomRgbIsolatedFromSetAtmos", TestCustomVsAtmosIsolation),
                ("Engine_ResetConfig_RestoresMacroStepsAndDefaults", TestResetConfig),
                ("Engine_PerSlotFlashQueue_CoalescingAndPreemption", TestPerSlotFlashQueue),
                ("Engine_DndBlocksNormalAllowsIdentify", TestDndFilter),
                ("Dto_EmptyJsonDeserialize_MatchesUnifiedDefaults", TestEmptyJsonDefaults),
            };

            int failed = 0;
            foreach (var (name, fn) in tests)
            {
                try
                {
                    fn();
                    Console.WriteLine($"[PASS] {name}");
                }
                catch (Exception ex)
                {
                    failed++;
                    Console.Error.WriteLine($"[FAIL] {name}: {ex.Message}");
                }
            }

            Console.WriteLine($"Lightbar self-tests: {tests.Length - failed}/{tests.Length} passed.");
            return failed == 0 ? 0 : 1;
        }

        private static void Assert(bool cond, string msg)
        {
            if (!cond) throw new Exception(msg);
        }

        private static void TestFlashPulseWave()
        {
            for (int pulses = 1; pulses <= 5; pulses++)
            {
                double start = LightbarColorMath.FlashPulseWave(0.0, pulses);
                double end = LightbarColorMath.FlashPulseWave(1.0, pulses);
                Assert(Math.Abs(start) < 1e-9, $"pulses={pulses}: expected 0 at frac=0, got {start}");
                Assert(Math.Abs(end) < 1e-9, $"pulses={pulses}: expected 0 at frac=1, got {end}");

                for (int k = 0; k < pulses; k++)
                {
                    double crestFrac = (2.0 * k + 1.0) / (2.0 * pulses);
                    double crest = LightbarColorMath.FlashPulseWave(crestFrac, pulses);
                    Assert(Math.Abs(crest - 1.0) < 1e-9, $"pulses={pulses} crest {k}: expected 1.0, got {crest}");
                }

                // Count local maxima on dense grid.
                const int N = 2000;
                int peaks = 0;
                double prev = LightbarColorMath.FlashPulseWave(0.0, pulses);
                double curr = LightbarColorMath.FlashPulseWave(1.0 / N, pulses);
                for (int i = 2; i <= N; i++)
                {
                    double next = LightbarColorMath.FlashPulseWave(i / (double)N, pulses);
                    if (curr > prev && curr >= next && curr > 0.99) peaks++;
                    prev = curr;
                    curr = next;
                }
                Assert(peaks == pulses, $"pulses={pulses}: expected {pulses} peaks, counted {peaks}");
            }
        }

        private static void TestColorMath()
        {
            (byte R, byte G, byte B)[] samples =
            {
                (0, 0, 0), (255, 255, 255), (255, 0, 0), (0, 255, 0), (0, 0, 255),
                (0, 168, 255), (168, 85, 247), (250, 204, 21), (128, 128, 128),
                (20, 30, 40), (240, 220, 200),
            };

            foreach (var (r, g, b) in samples)
            {
                float lr = LightbarColorMath.SrgbToLinear(r);
                float lg = LightbarColorMath.SrgbToLinear(g);
                float lb = LightbarColorMath.SrgbToLinear(b);
                var lab = LightbarColorMath.LinearRgbToOklab(lr, lg, lb);
                var back = LightbarColorMath.OklabToLinearRgb(lab);
                byte rr = LightbarColorMath.LinearToSrgbByte(back.R);
                byte rg = LightbarColorMath.LinearToSrgbByte(back.G);
                byte rb = LightbarColorMath.LinearToSrgbByte(back.B);
                Assert(Math.Abs(rr - r) <= 1 && Math.Abs(rg - g) <= 1 && Math.Abs(rb - b) <= 1,
                    $"Roundtrip mismatch for ({r},{g},{b}) -> ({rr},{rg},{rb})");
            }

            // OklchToLinearRgbGamutClamped must stay in [0, 1] for aggressive chroma across all hues.
            for (int deg = 0; deg < 360; deg += 15)
            {
                var (R, G, B) = LightbarColorMath.OklchToLinearRgbGamutClamped(0.72f, 0.40f, deg * (MathF.PI / 180f));
                Assert(R >= 0f && R <= 1f && G >= 0f && G <= 1f && B >= 0f && B <= 1f,
                    $"Out of gamut at hue {deg}: ({R},{G},{B})");
            }
        }

        private static void TestPerceptualBrightness()
        {
            float prev = 0f;
            for (int b = 10; b <= 100; b += 10)
            {
                float v = LightbarColorMath.PerceptualBrightnessToLinear(b);
                Assert(v > prev, $"Expected monotonic increase at b={b}: {v} <= {prev}");
                prev = v;
            }
            Assert(MathF.Abs(LightbarColorMath.PerceptualBrightnessToLinear(100) - 1.0f) < 1e-5f,
                "Expected brightness=100 -> 1.0");
        }

        private static void TestWcagSanitization()
        {
            var (durBase, pulsesBase) = LightbarEffectsEngine.SanitizeFlashTiming(250, 5, photosensitiveSafe: false);
            Assert(pulsesBase == 5, $"Expected 5 pulses, got {pulsesBase}");
            double hzBase = pulsesBase / (durBase / 1000.0);
            Assert(hzBase <= 3.0001, $"Expected <= 3.0 Hz, got {hzBase:F2} Hz (dur={durBase}ms)");

            var (durSafe, pulsesSafe) = LightbarEffectsEngine.SanitizeFlashTiming(250, 5, photosensitiveSafe: true);
            Assert(pulsesSafe <= 2, $"Expected <= 2 pulses in safe mode, got {pulsesSafe}");
            double hzSafe = pulsesSafe / (durSafe / 1000.0);
            Assert(hzSafe <= 1.5001, $"Expected <= 1.5 Hz in safe mode, got {hzSafe:F2} Hz (dur={durSafe}ms)");
        }

        private static void TestCustomVsAtmosIsolation()
        {
            using var engine = new LightbarEffectsEngine(() => null!);
            var cfg = engine.GetConfig();
            cfg.Mode = "solid";
            cfg.R = 220;
            cfg.G = 40;
            cfg.B = 80;
            engine.SetConfig(cfg);

            cfg.Mode = "harmony";
            engine.SetConfig(cfg);

            engine.SetAtmos("app", 10, 200, 30);

            var after = engine.GetConfig();
            Assert(after.R == 220 && after.G == 40 && after.B == 80,
                $"SetAtmos mutated custom RGB: got ({after.R},{after.G},{after.B})");
            Assert(after.Context == "app", $"Expected context=app, got {after.Context}");
        }

        private static void TestResetConfig()
        {
            using var engine = new LightbarEffectsEngine(() => null!);
            var cfg = engine.GetConfig();
            cfg.Mode = "macro";
            cfg.R = 12;
            cfg.G = 34;
            cfg.B = 56;
            cfg.Brightness = 40;
            cfg.MacroSteps = new List<LightbarMacroStepDto>
            {
                new() { R = 255, G = 0, B = 0, DurationMs = 500 },
            };
            engine.SetConfig(cfg);

            var reset = engine.ResetConfig();
            Assert(reset.Mode == "harmony", $"Expected mode=harmony, got {reset.Mode}");
            Assert(reset.R == 0 && reset.G == 168 && reset.B == 255, "Expected default RGB (0,168,255)");
            Assert(reset.Brightness == 100, $"Expected brightness=100, got {reset.Brightness}");
            Assert(reset.MacroSteps.Count == 3, $"Expected 3 default macro steps, got {reset.MacroSteps.Count}");
        }

        private static void TestPerSlotFlashQueue()
        {
            using var engine = new LightbarEffectsEngine(() => null!);
            Assert(engine.TriggerFlash("charging", null, null, null, 0, 0, slot: 0, bypassFilter: false), "slot 0 charging");
            Assert(engine.TriggerFlash("battery_low", null, null, null, 0, 0, slot: 1, bypassFilter: false), "slot 1 battery_low");

            var s0 = engine.GetSlotFlashDebugState(0);
            var s1 = engine.GetSlotFlashDebugState(1);
            Assert(s0.HasActive && s0.ActiveKind == "charging", $"slot 0 expected charging, got {s0.ActiveKind}");
            Assert(s1.HasActive && s1.ActiveKind == "battery_low", $"slot 1 expected battery_low, got {s1.ActiveKind}");

            // High priority (achievement_platinum) preempts Low priority (charging) on slot 0.
            Assert(engine.TriggerFlash("achievement_platinum", null, null, null, 0, 0, slot: 0, bypassFilter: false), "platinum preempt");
            s0 = engine.GetSlotFlashDebugState(0);
            Assert(s0.ActiveKind == "achievement_platinum", $"Expected platinum preemption, got {s0.ActiveKind}");

            // 5 rapid captures coalesce to 1 queued entry on slot 0.
            for (int i = 0; i < 5; i++)
            {
                engine.TriggerFlash("capture", null, null, null, 0, 0, slot: 0, bypassFilter: false);
            }
            s0 = engine.GetSlotFlashDebugState(0);
            Assert(s0.QueueCount == 1, $"Expected coalesced queue count 1, got {s0.QueueCount}");
        }

        private static void TestDndFilter()
        {
            using var engine = new LightbarEffectsEngine(() => null!);
            engine.SetRuntimeState(new LightbarRuntimeStateDto { DndActive = true });
            Assert(!engine.TriggerFlash("capture", null, null, null, 0, 0, slot: 0, bypassFilter: false),
                "Expected DND to block normal capture flash");
            Assert(engine.TriggerFlash("identify", null, null, null, 0, 0, slot: 0, bypassFilter: false),
                "Expected identify to bypass DND");
        }

        private static void TestEmptyJsonDefaults()
        {
            var dto = JsonSerializer.Deserialize<LightbarConfigDto>("{}", IpcJson.Options)!;
            Assert(dto.Mode == "harmony", $"Expected mode=harmony, got {dto.Mode}");
            Assert(dto.Brightness == 100, $"Expected brightness=100, got {dto.Brightness}");
            Assert(Math.Abs(dto.Speed - 1.0) < 1e-9, $"Expected speed=1.0, got {dto.Speed}");
            Assert(dto.R == 0 && dto.G == 168 && dto.B == 255, "Expected default RGB (0,168,255)");
            Assert(dto.MacroSteps.Count == 3, $"Expected 3 macro steps, got {dto.MacroSteps.Count}");
            Assert(dto.Flashes.Recording, "Expected flashes.recording=true");
            Assert(dto.NightMode.MaxBrightness == 25, "Expected nightMode.maxBrightness=25");
        }
    }
}
