// Lightbar effects engine (8 modes + transient event flashes) synchronized with Visor atmos.ts.
// Writes into Global.LightbarSettingsInfo so DS4LightBar + NexusLightbarReportComposer preserve
// BT + Audio Haptics composition rules automatically.
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading;
using DS4Windows;

namespace VisorNexusEngine.Ipc
{
    public sealed class LightbarEffectsEngine : IDisposable
    {
        private readonly object _lock = new();
        private readonly Func<ControlService> _serviceProvider;
        private readonly Stopwatch _clock = Stopwatch.StartNew();
        private readonly long[] _lastSlotPushMs = new long[Global.MAX_DS4_CONTROLLER_COUNT];
        private Timer _timer;
        private bool _disposed;

        private LightbarConfigDto _config = new()
        {
            Mode = "auto",
            Context = "home",
            R = 0,
            G = 168,
            B = 255,
            Speed = 1.0,
            Brightness = 100,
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

        public LightbarEffectsEngine(Func<ControlService> serviceProvider)
        {
            _serviceProvider = serviceProvider ?? throw new ArgumentNullException(nameof(serviceProvider));
            _timer = new Timer(OnTick, null, Timeout.Infinite, Timeout.Infinite);
        }

        public LightbarConfigDto GetConfig()
        {
            lock (_lock)
            {
                return CloneConfig(_config);
            }
        }

        public void RefreshNow(bool initialDelay = false)
        {
            lock (_lock)
            {
                ApplyStaticOrArmTimerLocked(initialDelay ? 1500 : 0);
            }
        }

        public LightbarConfigDto SetConfig(LightbarConfigDto next)
        {
            lock (_lock)
            {
                if (next != null)
                {
                    if (!string.IsNullOrWhiteSpace(next.Mode)) _config.Mode = next.Mode.Trim().ToLowerInvariant();
                    if (!string.IsNullOrWhiteSpace(next.Context)) _config.Context = next.Context.Trim().ToLowerInvariant();
                    _config.R = next.R;
                    _config.G = next.G;
                    _config.B = next.B;
                    _config.Speed = Math.Clamp(next.Speed > 0 ? next.Speed : 1.0, 0.2, 4.0);
                    _config.Brightness = Math.Clamp(next.Brightness > 0 ? next.Brightness : 100, 10, 100);
                    if (next.MacroSteps != null && next.MacroSteps.Count > 0)
                    {
                        _config.MacroSteps = new List<LightbarMacroStepDto>(next.MacroSteps);
                    }
                }
                ApplyStaticOrArmTimerLocked();
                return CloneConfig(_config);
            }
        }

        public bool TriggerFlash(string kind, byte? r, byte? g, byte? b, int durationMs, int pulses, int slot = -1)
        {
            lock (_lock)
            {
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
                "battery_low" => (239, 68, 68, 1200, 2),
                "charging" => (34, 197, 94, 900, 1),
                _ => (255, 255, 255, 800, 2)
            };
        }

        private bool NeedsAnimationLocked()
        {
            if (_flashActive) return true;
            return _config.Mode switch
            {
                "rainbow" => true,
                "breathing" => true,
                "reactive" => true,
                "macro" => true,
                "battery" => true,
                "auto" => _config.Context == "home",
                _ => false
            };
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
            // 16 ms (~60 Hz) tick when animating; timer is stopped completely in static modes.
            // DualSenseDevice's physicalOutputStateMailbox + DualSenseBluetoothAudioPacer
            // coalesce and pace BT output reports safely, so 33 ms (~30 FPS) on BT and 16 ms
            // (~60 FPS) on USB give fluid DS4Windows-grade transitions without saturating BT.
            _timer?.Change(Math.Max(0, initialDelayMs), 16);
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
                    if (!NeedsAnimationLocked())
                    {
                        _timer?.Change(Timeout.Infinite, Timeout.Infinite);
                    }
                }
                ApplySingleFrameLocked(now, force: flashJustEnded || !NeedsAnimationLocked());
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
                if (dev == null || dev.IsRemoving || dev.IsRemoved) continue;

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
                    // Smooth cosine starting at peak (1.0) at t=0 and dipping to 0.0 for crisp contrast on BT & USB.
                    double pulse = 0.5 + 0.5 * Math.Cos(frac * _flashPulses * Math.PI * 2.0);
                    (byte vr, byte vg, byte vb) = ToVividLed(_flashR, _flashG, _flashB, boostPeak: true);
                    byte fr = (byte)Math.Clamp((int)Math.Round(vr * pulse), 0, 255);
                    byte fg = (byte)Math.Clamp((int)Math.Round(vg * pulse), 0, 255);
                    byte fb = (byte)Math.Clamp((int)Math.Round(vb * pulse), 0, 255);
                    var nextFlash = new DS4Color(fr, fg, fb);
                    if (info.mode != LightbarMode.DS4Win || !info.ds4winSettings.useCustomLed || !info.ds4winSettings.m_CustomLed.Equals(nextFlash))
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
                    if (info.mode != LightbarMode.Passthru || info.ds4winSettings.useCustomLed)
                    {
                        info.ds4winSettings.useCustomLed = false;
                        info.mode = LightbarMode.Passthru;
                        _lastSlotPushMs[slot] = nowMs;
                        DS4LightBar.updateLightBar(dev, slot);
                    }
                    continue;
                }

                (byte r, byte g, byte b) = ComputeModeColor(dev, tSec);
                var nextColor = new DS4Color(
                    (byte)Math.Clamp((int)Math.Round(r * scale), 0, 255),
                    (byte)Math.Clamp((int)Math.Round(g * scale), 0, 255),
                    (byte)Math.Clamp((int)Math.Round(b * scale), 0, 255));
                if (info.mode != LightbarMode.DS4Win || !info.ds4winSettings.useCustomLed || !info.ds4winSettings.m_CustomLed.Equals(nextColor))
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

        private (byte r, byte g, byte b) ComputeModeColor(DS4Device dev, double tSec)
        {
            switch (_config.Mode)
            {
                case "auto":
                    if (_config.Context == "home")
                    {
                        // Original DS4Windows full-saturation rainbow (HuetoRGB sat=255) with LED gamma.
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
                    // Perceptual LED breathing curve (squared) so fade-in/out feels linear and deep.
                    double wave = 0.04 + 0.96 * (rawWave * rawWave);
                    return (
                        (byte)Math.Clamp((int)Math.Round(vr * wave), 0, 255),
                        (byte)Math.Clamp((int)Math.Round(vg * wave), 0, 255),
                        (byte)Math.Clamp((int)Math.Round(vb * wave), 0, 255));
                }

                case "reactive":
                {
                    var (vr, vg, vb) = ToVividLed(_config.R, _config.G, _config.B, boostPeak: true);
                    double rumble = Math.Max(dev.LeftHeavySlowRumble, dev.RightLightFastRumble) / 255.0;
                    double boost = 0.18 + 0.82 * Math.Clamp(rumble * 1.4, 0.0, 1.0);
                    byte r = (byte)Math.Clamp((int)Math.Round(vr * boost + 255 * rumble * 0.25), 0, 255);
                    byte g = (byte)Math.Clamp((int)Math.Round(vg * boost + 255 * rumble * 0.25), 0, 255);
                    byte b = (byte)Math.Clamp((int)Math.Round(vb * boost + 255 * rumble * 0.25), 0, 255);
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
                    double hue = bat * 1.2; // 0=red, 60=yellow, 120=green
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
                    foreach (var st in steps)
                    {
                        int dur = Math.Max(100, st.DurationMs);
                        if (pos < acc + dur) return ToVividLed(st.R, st.G, st.B, boostPeak: true);
                        acc += dur;
                    }
                    var last = steps[^1];
                    return ToVividLed(last.R, last.G, last.B, boostPeak: true);
                }

                default:
                    return ToVividLed(_config.R, _config.G, _config.B, boostPeak: true);
            }
        }

        /// <summary>
        /// Converts an sRGB UI color into a vivid, full-brightness linear PWM color for DualSense/DS4 RGB LEDs.
        /// Physical RGB LEDs wash out to pastel white whenever minor channels are non-zero in linear PWM;
        /// applying gamma 2.2 + peak normalization produces deep, bright, jewel-tone LED output.
        /// </summary>
        private static (byte r, byte g, byte b) ToVividLed(byte r, byte g, byte b, bool boostPeak)
        {
            byte max = Math.Max(r, Math.Max(g, b));
            if (max == 0) return (0, 0, 0);

            double nr = r / (double)max;
            double ng = g / (double)max;
            double nb = b / (double)max;

            // sRGB -> linear LED gamma (2.2) eliminates pastel white-wash on physical RGB LEDs.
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

        private static (byte r, byte g, byte b) HsvToRgb(double h, double s, double v)
        {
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
                (byte)Math.Clamp((int)((r1 + m) * 255), 0, 255),
                (byte)Math.Clamp((int)((g1 + m) * 255), 0, 255),
                (byte)Math.Clamp((int)((b1 + m) * 255), 0, 255));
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
