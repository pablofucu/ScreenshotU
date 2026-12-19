// Lightbar effects engine (live modes + crossfade + transient event flashes + DualSense LEDs)
// synchronized with Visor atmos.ts.
// Writes into Global.LightbarSettingsInfo so DS4LightBar + NexusLightbarReportComposer preserve
// BT + Audio Haptics composition rules automatically.
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading;
using DS4Windows;
using DS4Windows.InputDevices;

namespace VisorNexusEngine.Ipc
{
    public sealed class LightbarEffectsEngine : IDisposable
    {
        private const int CrossfadeDurationMs = 450;
        // Sony DualSense 5-LED distinct profile patterns (center, inner pair, 3-alt, 4-outer).
        private static readonly byte[] ProfileLedMasks = { 0x04, 0x0A, 0x15, 0x1B };

        private readonly object _lock = new();
        private readonly Func<ControlService> _serviceProvider;
        private readonly Func<int, int> _profileIndexProvider;
        private readonly Stopwatch _clock = Stopwatch.StartNew();
        private readonly long[] _lastSlotPushMs = new long[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly (byte r, byte g, byte b)[] _slotCurrentRgb = new (byte, byte, byte)[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly (byte r, byte g, byte b)[] _slotXfadeFrom = new (byte, byte, byte)[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly long[] _slotXfadeStartMs = new long[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly bool[] _slotXfadeActive = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly bool[] _slotHasColor = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly double[] _slotReactiveEnv = new double[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly long[] _slotReactiveLastMs = new long[Global.MAX_DS4_CONTROLLER_COUNT];
        private Timer _timer;
        private bool _disposed;

        private LightbarConfigDto _config = new()
        {
            Mode = "harmony",
            Context = "home",
            R = 0,
            G = 168,
            B = 255,
            Speed = 1.0,
            Brightness = 100,
            HarmonySpread = "balanced",
            MacroSmooth = true,
            PlayerLedMode = "profile",
            MuteLedMode = "visor",
            VisorWindowOpen = true,
            Flashes = new LightbarFlashFilterDto(),
            MacroSteps = new List<LightbarMacroStepDto>
            {
                new() { R = 0, G = 180, B = 255, DurationMs = 900 },
                new() { R = 168, G = 85, B = 247, DurationMs = 900 },
                new() { R = 250, G = 204, B = 21, DurationMs = 900 },
            }
        };

        private bool _flashActive;
        private long _flashStartMs;
        private int _flashDurationMs;
        private int _flashPulses;
        private byte _flashR;
        private byte _flashG;
        private byte _flashB;
        private int _flashSlot = -1;

        public LightbarEffectsEngine(Func<ControlService> serviceProvider, Func<int, int> profileIndexProvider = null)
        {
            _serviceProvider = serviceProvider ?? throw new ArgumentNullException(nameof(serviceProvider));
            _profileIndexProvider = profileIndexProvider;
            _timer = new Timer(OnTick, null, Timeout.Infinite, Timeout.Infinite);
        }

        public LightbarConfigDto GetConfig()
        {
            lock (_lock)
            {
                return CloneConfig(_config);
            }
        }

        public string GetMuteLedMode()
        {
            lock (_lock)
            {
                return _config.MuteLedMode ?? "visor";
            }
        }

        public void SetVisorWindowOpen(bool open)
        {
            lock (_lock)
            {
                _config.VisorWindowOpen = open;
                ApplyDualSenseExtrasAllSlotsLocked();
            }
        }

        public void SyncDualSenseExtras()
        {
            lock (_lock)
            {
                ApplyDualSenseExtrasAllSlotsLocked();
            }
        }

        public void RefreshNow(bool initialDelay = false)
        {
            lock (_lock)
            {
                ApplyDualSenseExtrasAllSlotsLocked();
                ApplyStaticOrArmTimerLocked(initialDelay ? 1500 : 0);
            }
        }

        public LightbarConfigDto SetConfig(LightbarConfigDto next)
        {
            lock (_lock)
            {
                if (next != null)
                {
                    bool colorOrModeChanged =
                        !string.Equals(_config.Mode, next.Mode?.Trim(), StringComparison.OrdinalIgnoreCase) ||
                        !string.Equals(_config.Context, next.Context?.Trim(), StringComparison.OrdinalIgnoreCase) ||
                        _config.R != next.R || _config.G != next.G || _config.B != next.B;

                    if (!string.IsNullOrWhiteSpace(next.Mode)) _config.Mode = next.Mode.Trim().ToLowerInvariant();
                    if (!string.IsNullOrWhiteSpace(next.Context)) _config.Context = next.Context.Trim().ToLowerInvariant();
                    _config.R = next.R;
                    _config.G = next.G;
                    _config.B = next.B;
                    _config.Speed = Math.Clamp(next.Speed > 0 ? next.Speed : 1.0, 0.2, 4.0);
                    _config.Brightness = Math.Clamp(next.Brightness > 0 ? next.Brightness : 100, 10, 100);
                    if (!string.IsNullOrWhiteSpace(next.HarmonySpread))
                    {
                        string sp = next.HarmonySpread.Trim().ToLowerInvariant();
                        _config.HarmonySpread = (sp == "subtle" || sp == "wide") ? sp : "balanced";
                    }
                    _config.MacroSmooth = next.MacroSmooth;
                    if (!string.IsNullOrWhiteSpace(next.PlayerLedMode))
                    {
                        string pm = next.PlayerLedMode.Trim().ToLowerInvariant();
                        _config.PlayerLedMode = (pm == "slot" || pm == "off") ? pm : "profile";
                    }
                    if (!string.IsNullOrWhiteSpace(next.MuteLedMode))
                    {
                        string mm = next.MuteLedMode.Trim().ToLowerInvariant();
                        _config.MuteLedMode = (mm == "native" || mm == "always_off") ? mm : "visor";
                    }
                    _config.VisorWindowOpen = next.VisorWindowOpen;
                    if (next.Flashes != null)
                    {
                        _config.Flashes = new LightbarFlashFilterDto
                        {
                            Captures = next.Flashes.Captures,
                            Achievements = next.Flashes.Achievements,
                            Battery = next.Flashes.Battery,
                            System = next.Flashes.System,
                            AllowOverPassthru = next.Flashes.AllowOverPassthru
                        };
                    }
                    if (next.MacroSteps != null && next.MacroSteps.Count > 0)
                    {
                        _config.MacroSteps = new List<LightbarMacroStepDto>(next.MacroSteps);
                    }

                    if (colorOrModeChanged && _config.Mode != "passthru")
                    {
                        StartCrossfadeAllSlotsLocked(_clock.ElapsedMilliseconds);
                    }
                }
                ApplyDualSenseExtrasAllSlotsLocked();
                ApplyStaticOrArmTimerLocked();
                return CloneConfig(_config);
            }
        }

        public bool TriggerFlash(string kind, byte? r, byte? g, byte? b, int durationMs, int pulses, int slot = -1, bool bypassFilter = false)
        {
            lock (_lock)
            {
                if (!bypassFilter && !IsFlashAllowedLocked(kind))
                {
                    return false;
                }

                (byte fr, byte fg, byte fb, int defDur, int defPulses) = ResolveFlashPreset(kind);
                _flashR = r ?? fr;
                _flashG = g ?? fg;
                _flashB = b ?? fb;
                _flashDurationMs = Math.Clamp(durationMs > 0 ? durationMs : defDur, 250, 3000);
                _flashPulses = Math.Clamp(pulses > 0 ? pulses : defPulses, 1, 5);
                _flashSlot = slot;
                _flashStartMs = _clock.ElapsedMilliseconds;
                _flashActive = true;
                EnsureTimerRunningLocked(0);
                ApplySingleFrameLocked(_flashStartMs, force: true);
                return true;
            }
        }

        private bool IsFlashAllowedLocked(string kind)
        {
            var f = _config.Flashes ?? new LightbarFlashFilterDto();
            if (_config.Mode == "passthru" && !f.AllowOverPassthru)
            {
                return false;
            }

            string k = (kind ?? "").Trim().ToLowerInvariant();
            if (k == "capture") return f.Captures;
            if (k.StartsWith("achievement", StringComparison.Ordinal)) return f.Achievements;
            if (k.StartsWith("battery", StringComparison.Ordinal) || k == "charging") return f.Battery;
            if (k == "profile" || k == "connected" || k == "game_launch") return f.System;
            return true;
        }

        private static (byte r, byte g, byte b, int durMs, int pulses) ResolveFlashPreset(string kind)
        {
            return (kind ?? "").Trim().ToLowerInvariant() switch
            {
                "capture" => (200, 248, 255, 800, 2),
                "achievement_common" => (59, 130, 246, 1100, 2),
                "achievement_uncommon" => (34, 197, 94, 1100, 2),
                "achievement_rare" => (249, 115, 22, 1200, 2),
                "achievement_epic" => (239, 68, 68, 1300, 3),
                "achievement_legendary" => (168, 85, 247, 1400, 3),
                "achievement_platinum" => (250, 204, 21, 1500, 3),
                "profile" => (56, 189, 248, 600, 1),
                "connected" => (0, 180, 255, 650, 1),
                "game_launch" => (168, 85, 247, 800, 1),
                "battery_full" => (34, 210, 110, 1000, 1),
                "battery_low" => (239, 68, 68, 1200, 2),
                "charging" => (34, 197, 94, 900, 1),
                _ => (255, 255, 255, 800, 2)
            };
        }

        private void StartCrossfadeAllSlotsLocked(long nowMs)
        {
            for (int i = 0; i < _slotXfadeActive.Length; i++)
            {
                if (_slotHasColor[i])
                {
                    _slotXfadeFrom[i] = _slotCurrentRgb[i];
                    _slotXfadeStartMs[i] = nowMs;
                    _slotXfadeActive[i] = true;
                }
            }
        }

        private bool AnyXfadeActiveLocked()
        {
            for (int i = 0; i < _slotXfadeActive.Length; i++)
            {
                if (_slotXfadeActive[i]) return true;
            }
            return false;
        }

        private bool IsContinuousModeLocked()
        {
            return _config.Mode switch
            {
                "harmony" => true,
                "rainbow" => true,
                "breathing" => true,
                "reactive" => true,
                "macro" => true,
                "battery" => true,
                "auto" => _config.Context == "home",
                _ => false
            };
        }

        private bool NeedsAnimationLocked()
        {
            return _flashActive || AnyXfadeActiveLocked() || IsContinuousModeLocked();
        }

        private void ApplyStaticOrArmTimerLocked(int initialDelayMs = 0)
        {
            if (_disposed) return;
            if (NeedsAnimationLocked())
            {
                EnsureTimerRunningLocked(initialDelayMs);
            }
            else
            {
                _timer?.Change(Timeout.Infinite, Timeout.Infinite);
                if (initialDelayMs <= 0)
                {
                    ApplySingleFrameLocked(_clock.ElapsedMilliseconds, force: true);
                }
                else
                {
                    _timer?.Change(initialDelayMs, Timeout.Infinite);
                }
            }
        }

        private void EnsureTimerRunningLocked(int initialDelayMs = 0)
        {
            if (_disposed) return;
            // 16 ms (~60 Hz) tick when animating or crossfading; timer stops completely in static modes (0 CPU).
            _timer?.Change(Math.Max(0, initialDelayMs), 16);
        }

        private void ApplyDualSenseExtrasAllSlotsLocked()
        {
            var svc = _serviceProvider();
            if (svc == null || !svc.running) return;
            var ctrls = svc.DS4Controllers;
            if (ctrls == null) return;

            for (int slot = 0; slot < ctrls.Length; slot++)
            {
                if (ctrls[slot] is DualSenseDevice ds && !ds.IsRemoving && !ds.IsRemoved)
                {
                    ApplyDualSenseExtrasLocked(ds, slot);
                }
            }
        }

        private void ApplyDualSenseExtrasLocked(DualSenseDevice ds, int slot)
        {
            string muteMode = _config.MuteLedMode ?? "visor";
            if (muteMode == "visor")
            {
                ds.SetProfileMuteLedState(true, _config.VisorWindowOpen);
            }
            else if (muteMode == "always_off")
            {
                ds.SetProfileMuteLedState(true, false);
            }
            else
            {
                ds.SetProfileMuteLedState(false, false);
            }

            string playerMode = _config.PlayerLedMode ?? "profile";
            if (playerMode == "off")
            {
                ds.SetCustomPlayerLedMaskOverride(0x00);
            }
            else if (playerMode == "slot")
            {
                ds.SetCustomPlayerLedMaskOverride(null);
            }
            else
            {
                int idx = _profileIndexProvider != null ? _profileIndexProvider(slot) : 0;
                int safeIdx = ((idx % ProfileLedMasks.Length) + ProfileLedMasks.Length) % ProfileLedMasks.Length;
                ds.SetCustomPlayerLedMaskOverride(ProfileLedMasks[safeIdx]);
            }
        }

        private void OnTick(object _)
        {
            lock (_lock)
            {
                if (_disposed) return;
                long now = _clock.ElapsedMilliseconds;
                bool flashJustEnded = false;
                if (_flashActive && now - _flashStartMs >= _flashDurationMs)
                {
                    _flashActive = false;
                    flashJustEnded = true;
                    if (_config.Mode != "passthru")
                    {
                        StartCrossfadeAllSlotsLocked(now);
                    }
                }

                ApplySingleFrameLocked(now, force: flashJustEnded || !NeedsAnimationLocked());

                // Stop timer completely once static mode converges (0 CPU at rest).
                if (!NeedsAnimationLocked())
                {
                    _timer?.Change(Timeout.Infinite, Timeout.Infinite);
                }
            }
        }

        private void ApplySingleFrameLocked(long nowMs, bool force = false)
        {
            var svc = _serviceProvider();
            if (svc == null || !svc.running) return;
            var ctrls = svc.DS4Controllers;
            if (ctrls == null) return;

            double tSec = nowMs / 1000.0;
            double scale = _config.Brightness / 100.0;

            for (int slot = 0; slot < ctrls.Length && slot < Global.LightbarSettingsInfo.Length; slot++)
            {
                var dev = ctrls[slot];
                if (dev == null || dev.IsRemoving || dev.IsRemoved)
                {
                    _slotXfadeActive[slot] = false;
                    continue;
                }

                bool isBt = dev.getConnectionType() == ConnectionType.BT;
                long elapsed = nowMs - _lastSlotPushMs[slot];
                int minIntervalMs = isBt ? 33 : 16;

                if (!force && elapsed < minIntervalMs)
                {
                    continue;
                }

                var info = Global.LightbarSettingsInfo[slot];

                if (_flashActive && (_flashSlot < 0 || _flashSlot == slot))
                {
                    double frac = Math.Clamp((nowMs - _flashStartMs) / (double)_flashDurationMs, 0.0, 1.0);
                    double pulse = 0.5 + 0.5 * Math.Cos(frac * _flashPulses * Math.PI * 2.0);
                    (byte vr, byte vg, byte vb) = ToVividLed(_flashR, _flashG, _flashB, boostPeak: true);
                    byte fr = (byte)Math.Clamp((int)Math.Round(vr * pulse), 0, 255);
                    byte fg = (byte)Math.Clamp((int)Math.Round(vg * pulse), 0, 255);
                    byte fb = (byte)Math.Clamp((int)Math.Round(vb * pulse), 0, 255);
                    var nextFlash = new DS4Color(fr, fg, fb);
                    _slotCurrentRgb[slot] = (fr, fg, fb);
                    _slotHasColor[slot] = true;
                    if (force || info.mode != LightbarMode.DS4Win || !info.ds4winSettings.useCustomLed || !info.ds4winSettings.m_CustomLed.Equals(nextFlash))
                    {
                        info.mode = LightbarMode.DS4Win;
                        info.ds4winSettings.m_CustomLed = nextFlash;
                        info.ds4winSettings.useCustomLed = true;
                        info.ds4winSettings.chargingType = 0;
                        info.ds4winSettings.flashAt = 0;
                        _lastSlotPushMs[slot] = nowMs;
                        DS4LightBar.updateLightBar(dev, slot);
                    }
                    continue;
                }

                if (_config.Mode == "passthru")
                {
                    _slotXfadeActive[slot] = false;
                    if (force || info.mode != LightbarMode.Passthru || info.ds4winSettings.useCustomLed)
                    {
                        info.ds4winSettings.useCustomLed = false;
                        info.mode = LightbarMode.Passthru;
                        _lastSlotPushMs[slot] = nowMs;
                        DS4LightBar.updateLightBar(dev, slot);
                    }
                    continue;
                }

                (byte r, byte g, byte b) = ComputeModeColor(dev, slot, nowMs, tSec);
                byte sr = (byte)Math.Clamp((int)Math.Round(r * scale), 0, 255);
                byte sg = (byte)Math.Clamp((int)Math.Round(g * scale), 0, 255);
                byte sb = (byte)Math.Clamp((int)Math.Round(b * scale), 0, 255);

                // Perceptual floor in breathing at low brightness (10-20%) to prevent 8-bit hue drift/quantization.
                if (_config.Mode == "breathing")
                {
                    byte maxOrig = Math.Max(r, Math.Max(g, b));
                    byte maxScaled = Math.Max(sr, Math.Max(sg, sb));
                    if (maxOrig > 0 && maxScaled < 2)
                    {
                        double k = 2.0 / maxOrig;
                        sr = (byte)Math.Clamp((int)Math.Round(r * k), 0, 255);
                        sg = (byte)Math.Clamp((int)Math.Round(g * k), 0, 255);
                        sb = (byte)Math.Clamp((int)Math.Round(b * k), 0, 255);
                    }
                }

                if (_slotXfadeActive[slot])
                {
                    double p = Math.Clamp((nowMs - _slotXfadeStartMs[slot]) / (double)CrossfadeDurationMs, 0.0, 1.0);
                    if (p >= 1.0)
                    {
                        _slotXfadeActive[slot] = false;
                    }
                    else
                    {
                        double eased = 1.0 - Math.Pow(1.0 - p, 3.0);
                        var from = _slotXfadeFrom[slot];
                        sr = (byte)Math.Clamp((int)Math.Round(from.r + (sr - from.r) * eased), 0, 255);
                        sg = (byte)Math.Clamp((int)Math.Round(from.g + (sg - from.g) * eased), 0, 255);
                        sb = (byte)Math.Clamp((int)Math.Round(from.b + (sb - from.b) * eased), 0, 255);
                    }
                }

                _slotCurrentRgb[slot] = (sr, sg, sb);
                _slotHasColor[slot] = true;

                var nextColor = new DS4Color(sr, sg, sb);
                if (force || info.mode != LightbarMode.DS4Win || !info.ds4winSettings.useCustomLed || !info.ds4winSettings.m_CustomLed.Equals(nextColor))
                {
                    info.mode = LightbarMode.DS4Win;
                    info.ds4winSettings.m_CustomLed = nextColor;
                    info.ds4winSettings.useCustomLed = true;
                    info.ds4winSettings.chargingType = 0;
                    info.ds4winSettings.flashAt = 0;
                    _lastSlotPushMs[slot] = nowMs;
                    DS4LightBar.updateLightBar(dev, slot);
                }
            }
        }

        private (byte r, byte g, byte b) ComputeModeColor(DS4Device dev, int slot, long nowMs, double tSec)
        {
            switch (_config.Mode)
            {
                case "harmony":
                {
                    (double h0, double s0, double v0) = RgbToHsv(_config.R, _config.G, _config.B);
                    if (s0 < 0.15)
                    {
                        // Low-saturation / monochrome fallback: oscillate white temperature gently.
                        double w = Math.Sin(tSec * 1.15 * _config.Speed);
                        (byte wr, byte wg, byte wb) = w < 0
                            ? LerpRgb((255, 255, 255), (215, 235, 255), -w)
                            : LerpRgb((255, 255, 255), (255, 230, 195), w);
                        double lum = 1.0 + 0.12 * Math.Sin(tSec * 0.7 * _config.Speed);
                        return ApplyLedGamma(
                            (byte)Math.Clamp((int)Math.Round(wr * lum), 0, 255),
                            (byte)Math.Clamp((int)Math.Round(wg * lum), 0, 255),
                            (byte)Math.Clamp((int)Math.Round(wb * lum), 0, 255),
                            gamma: 2.0);
                    }
                    double spread = _config.HarmonySpread switch
                    {
                        "subtle" => 20.0,
                        "wide" => 75.0,
                        _ => 40.0
                    };
                    double h = (h0 + spread * Math.Sin(tSec * 1.15 * _config.Speed)) % 360.0;
                    if (h < 0) h += 360.0;
                    var (hr, hg, hb) = HsvToRgb(h, Math.Max(0.7, s0), Math.Max(0.85, v0));
                    return ToVividLed(hr, hg, hb, boostPeak: true);
                }

                case "auto":
                    if (_config.Context == "home")
                    {
                        double hue = (tSec * 36.0 * _config.Speed) % 360.0;
                        var (rr, rg, rb) = HsvToRgb(hue, 1.0, 1.0);
                        return ApplyLedGamma(rr, rg, rb, gamma: 2.0);
                    }
                    return ToVividLed(_config.R, _config.G, _config.B, boostPeak: true);

                case "solid":
                    return ToVividLed(_config.R, _config.G, _config.B, boostPeak: true);

                case "rainbow":
                {
                    double hue = (tSec * 52.0 * _config.Speed) % 360.0;
                    var (rr, rg, rb) = HsvToRgb(hue, 1.0, 1.0);
                    return ApplyLedGamma(rr, rg, rb, gamma: 2.0);
                }

                case "breathing":
                {
                    var (vr, vg, vb) = ToVividLed(_config.R, _config.G, _config.B, boostPeak: true);
                    double rawWave = 0.5 + 0.5 * Math.Sin(tSec * 2.2 * _config.Speed);
                    double floorMin = _config.Brightness <= 20 ? 0.22 : 0.10;
                    double wave = floorMin + (1.0 - floorMin) * (rawWave * rawWave);
                    return (
                        (byte)Math.Clamp((int)Math.Round(vr * wave), 0, 255),
                        (byte)Math.Clamp((int)Math.Round(vg * wave), 0, 255),
                        (byte)Math.Clamp((int)Math.Round(vb * wave), 0, 255));
                }

                case "reactive":
                {
                    double rawInput = Math.Max(dev.LeftHeavySlowRumble, dev.RightLightFastRumble) / 255.0;
                    long prevMs = _slotReactiveLastMs[slot];
                    double dt = prevMs > 0 ? Math.Clamp((nowMs - prevMs) / 1000.0, 0.004, 0.25) : 0.016;
                    _slotReactiveLastMs[slot] = nowMs;

                    // Asymmetric attack (~50 ms) / decay (~220 ms) envelope smooths BT & USB pulses.
                    double prevEnv = _slotReactiveEnv[slot];
                    double tau = rawInput > prevEnv ? 0.05 : 0.22;
                    double alpha = 1.0 - Math.Exp(-dt / tau);
                    double env = prevEnv + (rawInput - prevEnv) * alpha;
                    _slotReactiveEnv[slot] = env;

                    var (vr, vg, vb) = ToVividLed(_config.R, _config.G, _config.B, boostPeak: true);
                    double boost = 0.20 + 0.80 * Math.Clamp(env * 1.35, 0.0, 1.0);
                    byte r = (byte)Math.Clamp((int)Math.Round(vr * boost + 255 * env * 0.28), 0, 255);
                    byte g = (byte)Math.Clamp((int)Math.Round(vg * boost + 220 * env * 0.20), 0, 255);
                    byte b = (byte)Math.Clamp((int)Math.Round(vb * boost + 180 * env * 0.15), 0, 255);
                    return (r, g, b);
                }

                case "battery":
                {
                    int bat = Math.Clamp(dev.getBattery(), 0, 100);
                    if (dev.isCharging())
                    {
                        double raw = 0.5 + 0.5 * Math.Sin(tSec * 2.6);
                        double pulse = 0.10 + 0.90 * (raw * raw);
                        return (0, (byte)Math.Clamp((int)Math.Round(255 * pulse), 0, 255), (byte)Math.Clamp((int)Math.Round(36 * pulse), 0, 255));
                    }
                    double hue = bat * 1.2;
                    var (br, bg, bb) = HsvToRgb(hue, 1.0, 1.0);
                    return ApplyLedGamma(br, bg, bb, gamma: 2.0);
                }

                case "macro":
                {
                    var steps = _config.MacroSteps;
                    if (steps == null || steps.Count == 0) return ToVividLed(_config.R, _config.G, _config.B, boostPeak: true);
                    long total = 0;
                    foreach (var st in steps) total += Math.Max(100, st.DurationMs);
                    if (total <= 0) return ToVividLed(_config.R, _config.G, _config.B, boostPeak: true);
                    long pos = (long)(tSec * 1000.0 * _config.Speed) % total;
                    long acc = 0;
                    for (int i = 0; i < steps.Count; i++)
                    {
                        var st = steps[i];
                        int dur = Math.Max(100, st.DurationMs);
                        if (pos < acc + dur)
                        {
                            if (_config.MacroSmooth && steps.Count > 1)
                            {
                                var nextSt = steps[(i + 1) % steps.Count];
                                double frac = (pos - acc) / (double)dur;
                                double smoothFrac = 0.5 - 0.5 * Math.Cos(frac * Math.PI);
                                var (mr, mg, mb) = LerpHsvShort((st.R, st.G, st.B), (nextSt.R, nextSt.G, nextSt.B), smoothFrac);
                                return ToVividLed(mr, mg, mb, boostPeak: true);
                            }
                            return ToVividLed(st.R, st.G, st.B, boostPeak: true);
                        }
                        acc += dur;
                    }
                    var last = steps[^1];
                    return ToVividLed(last.R, last.G, last.B, boostPeak: true);
                }

                default:
                    return ToVividLed(_config.R, _config.G, _config.B, boostPeak: true);
            }
        }

        private static (byte r, byte g, byte b) ToVividLed(byte r, byte g, byte b, bool boostPeak)
        {
            byte max = Math.Max(r, Math.Max(g, b));
            if (max == 0) return (0, 0, 0);

            double nr = r / (double)max;
            double ng = g / (double)max;
            double nb = b / (double)max;

            double lr = Math.Pow(nr, 2.2);
            double lg = Math.Pow(ng, 2.2);
            double lb = Math.Pow(nb, 2.2);

            double peak = boostPeak ? 255.0 : max;
            return (
                (byte)Math.Clamp((int)Math.Round(lr * peak), 0, 255),
                (byte)Math.Clamp((int)Math.Round(lg * peak), 0, 255),
                (byte)Math.Clamp((int)Math.Round(lb * peak), 0, 255));
        }

        private static (byte r, byte g, byte b) ApplyLedGamma(byte r, byte g, byte b, double gamma)
        {
            return (
                (byte)Math.Clamp((int)Math.Round(Math.Pow(r / 255.0, gamma) * 255.0), 0, 255),
                (byte)Math.Clamp((int)Math.Round(Math.Pow(g / 255.0, gamma) * 255.0), 0, 255),
                (byte)Math.Clamp((int)Math.Round(Math.Pow(b / 255.0, gamma) * 255.0), 0, 255));
        }

        private static (double h, double s, double v) RgbToHsv(byte r, byte g, byte b)
        {
            double rf = r / 255.0, gf = g / 255.0, bf = b / 255.0;
            double mx = Math.Max(rf, Math.Max(gf, bf));
            double mn = Math.Min(rf, Math.Min(gf, bf));
            double d = mx - mn;
            double h;
            if (d == 0) h = 0;
            else if (mx == rf) h = (60.0 * ((gf - bf) / d) + 360.0) % 360.0;
            else if (mx == gf) h = (60.0 * ((bf - rf) / d) + 120.0) % 360.0;
            else h = (60.0 * ((rf - gf) / d) + 240.0) % 360.0;
            double s = mx == 0 ? 0 : d / mx;
            return (h, s, mx);
        }

        private static (byte r, byte g, byte b) HsvToRgb(double h, double s, double v)
        {
            h %= 360.0;
            if (h < 0) h += 360.0;
            double c = v * s;
            double x = c * (1.0 - Math.Abs((h / 60.0) % 2.0 - 1.0));
            double m = v - c;
            double r1, g1, b1;
            if (h < 60) { r1 = c; g1 = x; b1 = 0; }
            else if (h < 120) { r1 = x; g1 = c; b1 = 0; }
            else if (h < 180) { r1 = 0; g1 = c; b1 = x; }
            else if (h < 240) { r1 = 0; g1 = x; b1 = c; }
            else if (h < 300) { r1 = x; g1 = 0; b1 = c; }
            else { r1 = c; g1 = 0; b1 = x; }
            return (
                (byte)Math.Clamp((int)Math.Round((r1 + m) * 255), 0, 255),
                (byte)Math.Clamp((int)Math.Round((g1 + m) * 255), 0, 255),
                (byte)Math.Clamp((int)Math.Round((b1 + m) * 255), 0, 255));
        }

        private static (byte r, byte g, byte b) LerpRgb((byte r, byte g, byte b) a, (byte r, byte g, byte b) b, double t)
        {
            return (
                (byte)Math.Clamp((int)Math.Round(a.r + (b.r - a.r) * t), 0, 255),
                (byte)Math.Clamp((int)Math.Round(a.g + (b.g - a.g) * t), 0, 255),
                (byte)Math.Clamp((int)Math.Round(a.b + (b.b - a.b) * t), 0, 255));
        }

        private static (byte r, byte g, byte b) LerpHsvShort((byte r, byte g, byte b) a, (byte r, byte g, byte b) b, double t)
        {
            var (h1, s1, v1) = RgbToHsv(a.r, a.g, a.b);
            var (h2, s2, v2) = RgbToHsv(b.r, b.g, b.b);
            double dh = ((h2 - h1 + 540.0) % 360.0) - 180.0;
            double h = (h1 + dh * t) % 360.0;
            if (h < 0) h += 360.0;
            return HsvToRgb(h, s1 + (s2 - s1) * t, v1 + (v2 - v1) * t);
        }

        private static LightbarConfigDto CloneConfig(LightbarConfigDto c)
        {
            return new LightbarConfigDto
            {
                Mode = c.Mode,
                Context = c.Context,
                R = c.R,
                G = c.G,
                B = c.B,
                Speed = c.Speed,
                Brightness = c.Brightness,
                HarmonySpread = c.HarmonySpread,
                MacroSmooth = c.MacroSmooth,
                PlayerLedMode = c.PlayerLedMode,
                MuteLedMode = c.MuteLedMode,
                VisorWindowOpen = c.VisorWindowOpen,
                Flashes = c.Flashes != null
                    ? new LightbarFlashFilterDto
                    {
                        Captures = c.Flashes.Captures,
                        Achievements = c.Flashes.Achievements,
                        Battery = c.Flashes.Battery,
                        System = c.Flashes.System,
                        AllowOverPassthru = c.Flashes.AllowOverPassthru
                    }
                    : new LightbarFlashFilterDto(),
                MacroSteps = c.MacroSteps != null ? new List<LightbarMacroStepDto>(c.MacroSteps) : new List<LightbarMacroStepDto>()
            };
        }

        public void Dispose()
        {
            lock (_lock)
            {
                if (_disposed) return;
                _disposed = true;
                _timer?.Dispose();
                _timer = null;
            }
        }
    }
}
