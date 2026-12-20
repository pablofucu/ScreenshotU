// Lightbar effects engine (live modes + Oklab/OKLCH colorimetry + crossfade + per-slot flash queue + DualSense LEDs)
// synchronized with Visor atmos.ts via dedicated SetAtmos / SetRuntimeState channels.
// Writes into Global.LightbarSettingsInfo so DS4LightBar + NexusLightbarReportComposer preserve
// BT + Audio Haptics composition rules automatically.
// SPDX-License-Identifier: GPL-3.0-or-later

#nullable enable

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
        private const int FlashCooldownMs = 120;
        private const int MaxFlashQueuePerSlot = 3;

        // Sony DualSense 5-LED distinct profile patterns (center, inner pair, 3-alt, 4-outer).
        private static readonly byte[] ProfileLedMasks = { 0x04, 0x0A, 0x15, 0x1B };
        // Progressive 1..5 LED meter masks (left-to-right).
        private static readonly byte[] MeterLedMasks = { 0x01, 0x03, 0x07, 0x0F, 0x1F };

        private static readonly FlashKeyframe[] PlatinumKeyframes =
        {
            new(0.00f, 0.35f, 240, 248, 255), // Diamond white
            new(0.35f, 0.70f, 120, 200, 255), // Platinum blue
            new(0.70f, 1.00f, 255, 210, 45),  // Bright gold
        };

        private enum FlashPriority
        {
            Low = 1,
            Normal = 2,
            High = 3,
        }

        private readonly struct FlashKeyframe
        {
            public readonly float Start;
            public readonly float End;
            public readonly byte R;
            public readonly byte G;
            public readonly byte B;

            public FlashKeyframe(float start, float end, byte r, byte g, byte b)
            {
                Start = start;
                End = end;
                R = r;
                G = g;
                B = b;
            }
        }

        private sealed class PendingFlash
        {
            public string Kind = "";
            public byte R;
            public byte G;
            public byte B;
            public int DurationMs;
            public int Pulses;
            public FlashPriority Priority;
            public FlashKeyframe[]? Keyframes;
        }

        private sealed class ActiveFlash
        {
            public string Kind = "";
            public byte R;
            public byte G;
            public byte B;
            public int DurationMs;
            public int Pulses;
            public FlashPriority Priority;
            public FlashKeyframe[]? Keyframes;
            public long StartMs;
        }

        private sealed class SlotFlashState
        {
            public ActiveFlash? Current;
            public readonly List<PendingFlash> Queue = new(MaxFlashQueuePerSlot);
            public long CooldownUntilMs;

            public void Clear()
            {
                Current = null;
                Queue.Clear();
                CooldownUntilMs = 0;
            }
        }

        private struct ManualOverrideState
        {
            public bool Active;
            public byte R;
            public byte G;
            public byte B;
            public long ExpiresAtMs; // 0 = no expiration
        }

        private struct PlayerLedMeterState
        {
            public bool Active;
            public byte Mask;
            public long ExpiresAtMs;
        }

        private struct FrameDispatch
        {
            public DS4Device? Device;
            public int Slot;
            public bool IsPassthru;
            public DS4Color Color;
        }

        private readonly object _lock = new();
        private readonly Func<ControlService> _serviceProvider;
        private readonly Func<int, int>? _profileIndexProvider;
        private readonly Stopwatch _clock = Stopwatch.StartNew();

        private readonly long[] _lastSlotPushMs = new long[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly (float R, float G, float B)[] _slotCurrentLinear = new (float, float, float)[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly (byte R, byte G, byte B)[] _slotCurrentSrgb = new (byte, byte, byte)[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly (float R, float G, float B)[] _slotXfadeFromLinear = new (float, float, float)[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly long[] _slotXfadeStartMs = new long[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly bool[] _slotXfadeActive = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly bool[] _slotHasColor = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly double[] _slotReactiveEnv = new double[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly long[] _slotReactiveLastMs = new long[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly int[] _slotLastValidBattery = new int[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly float[,] _ditherErr = new float[Global.MAX_DS4_CONTROLLER_COUNT, 3];
        private readonly SlotFlashState[] _slotFlashes = new SlotFlashState[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly ManualOverrideState[] _manualOverrides = new ManualOverrideState[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly PlayerLedMeterState[] _meterOverrides = new PlayerLedMeterState[Global.MAX_DS4_CONTROLLER_COUNT];

        // Phase integrator state (prevents jumps when speed changes).
        private long _lastTickTimestamp;
        private double _animPhase;
        private double _realElapsed;
        private double _macroPosMs;

        // Ephemeral atmospheric & runtime state (strictly separated from persisted user config).
        private string _atmosContext = "home";
        private (byte R, byte G, byte B) _atmosRgb = (0, 168, 255);
        private bool _visorWindowOpen = true;
        private bool _quickMenuOpen;
        private bool _recordingActive;
        private bool _dndActive;
        private string? _activeGameId;
        private LightbarGameOverrideDto? _gameOverride;

        // Cached night mode evaluation (refreshed at most once per second).
        private long _nightModeCacheMs = -10_000;
        private bool _nightModeCachedValue;

        private LightbarConfigDto _config = CreateDefaultConfig();
        private Timer? _timer;
        private int _tickRunning;
        private bool _disposed;

        public LightbarEffectsEngine(Func<ControlService> serviceProvider, Func<int, int>? profileIndexProvider = null)
        {
            _serviceProvider = serviceProvider ?? throw new ArgumentNullException(nameof(serviceProvider));
            _profileIndexProvider = profileIndexProvider;
            _lastTickTimestamp = Stopwatch.GetTimestamp();
            for (int i = 0; i < _slotFlashes.Length; i++)
            {
                _slotFlashes[i] = new SlotFlashState();
            }
            _timer = new Timer(OnTick, null, Timeout.Infinite, Timeout.Infinite);
        }

        public static LightbarConfigDto CreateDefaultConfig()
        {
            return new LightbarConfigDto
            {
                Mode = "harmony",
                Context = "home",
                R = 0,
                G = 168,
                B = 255,
                Speed = 1.0,
                Brightness = 100,
                HarmonySpread = "balanced",
                ReactiveColorSource = "atmos",
                AudioColorSource = "atmos",
                InputAccentRgb = new LightbarRgbDto { R = 255, G = 60, B = 30 },
                MacroSmooth = true,
                MacroSteps = LightbarConfigDto.CreateDefaultMacroSteps(),
                WhiteWarmth = 0,
                PlayerLedMode = "profile",
                PlayerLedBrightness = "auto",
                MuteLedMode = "visor",
                HomeLedMode = "visor",
                MultiPadPolicy = "sync",
                PhotosensitiveSafe = false,
                VisorWindowOpen = true,
                NightMode = new LightbarNightModeDto(),
                Flashes = new LightbarFlashFilterDto(),
                SyncOut = new LightbarSyncOutDto(),
            };
        }

        public static (int DurationMs, int Pulses) SanitizeFlashTiming(int reqDurationMs, int reqPulses, bool photosensitiveSafe)
        {
            int maxPulses = photosensitiveSafe ? 2 : 5;
            int pulses = Math.Clamp(reqPulses, 1, maxPulses);
            int minSafeDurationMs = photosensitiveSafe
                ? pulses * 670 // <= 1.5 Hz
                : (int)Math.Ceiling(pulses * 1000.0 / 3.0); // WCAG 2.3.1: <= 3.0 Hz
            int floor = Math.Max(350, minSafeDurationMs);
            int durationMs = Math.Clamp(reqDurationMs, floor, 3000);
            return (durationMs, pulses);
        }

        public LightbarConfigDto GetConfig()
        {
            lock (_lock)
            {
                var dto = CloneConfig(_config);
                dto.Context = _atmosContext;
                dto.VisorWindowOpen = _visorWindowOpen;
                return dto;
            }
        }

        public LightbarConfigDto ResetConfig()
        {
            lock (_lock)
            {
                _config = CreateDefaultConfig();
                _config.Context = _atmosContext;
                _config.VisorWindowOpen = _visorWindowOpen;
                _nightModeCacheMs = -10_000;
                StartCrossfadeAllSlotsLocked(_clock.ElapsedMilliseconds);
                ApplyDualSenseExtrasAllSlotsLocked();
                ApplyStaticOrArmTimerLocked();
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
                _visorWindowOpen = open;
                _config.VisorWindowOpen = open;
                ApplyDualSenseExtrasAllSlotsLocked();
            }
        }

        public bool SetAtmos(string? context, byte r, byte g, byte b)
        {
            lock (_lock)
            {
                string nextCtx = NormalizeContext(context, _atmosContext);
                bool changed = !string.Equals(_atmosContext, nextCtx, StringComparison.Ordinal)
                    || _atmosRgb.R != r || _atmosRgb.G != g || _atmosRgb.B != b;

                _atmosContext = nextCtx;
                _atmosRgb = (r, g, b);

                if (changed && UsesAtmosLocked() && GetEffectiveModeLocked() != "passthru")
                {
                    StartCrossfadeAllSlotsLocked(_clock.ElapsedMilliseconds);
                    ApplyStaticOrArmTimerLocked();
                }
                return true;
            }
        }

        public bool SetRuntimeState(LightbarRuntimeStateDto? patch)
        {
            if (patch == null) return false;
            lock (_lock)
            {
                bool dualSenseChanged = false;
                bool visualChanged = false;

                if (patch.VisorWindowOpen.HasValue)
                {
                    _visorWindowOpen = patch.VisorWindowOpen.Value;
                    _config.VisorWindowOpen = _visorWindowOpen;
                    dualSenseChanged = true;
                }
                if (patch.QuickMenuOpen.HasValue)
                {
                    _quickMenuOpen = patch.QuickMenuOpen.Value;
                    dualSenseChanged = true;
                }
                if (patch.RecordingActive.HasValue)
                {
                    _recordingActive = patch.RecordingActive.Value;
                    dualSenseChanged = true;
                }
                if (patch.DndActive.HasValue)
                {
                    _dndActive = patch.DndActive.Value;
                }
                if (patch.ClearActiveGame)
                {
                    if (_activeGameId != null || _gameOverride != null) visualChanged = true;
                    _activeGameId = null;
                    _gameOverride = null;
                }
                else
                {
                    if (patch.ActiveGameId != null)
                    {
                        _activeGameId = string.IsNullOrWhiteSpace(patch.ActiveGameId) ? null : patch.ActiveGameId.Trim();
                    }
                    if (patch.GameOverride != null)
                    {
                        _gameOverride = new LightbarGameOverrideDto
                        {
                            Mode = NormalizeMode(patch.GameOverride.Mode, ""),
                            R = patch.GameOverride.R,
                            G = patch.GameOverride.G,
                            B = patch.GameOverride.B,
                            AllowFlashes = patch.GameOverride.AllowFlashes,
                        };
                        visualChanged = true;
                    }
                }

                if (dualSenseChanged)
                {
                    ApplyDualSenseExtrasAllSlotsLocked();
                }
                if (visualChanged)
                {
                    if (GetEffectiveModeLocked() != "passthru")
                    {
                        StartCrossfadeAllSlotsLocked(_clock.ElapsedMilliseconds);
                    }
                    ApplyStaticOrArmTimerLocked();
                }
                return true;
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

        public void OnSlotDisconnected(int slot)
        {
            if (slot < 0 || slot >= Global.MAX_DS4_CONTROLLER_COUNT) return;
            lock (_lock)
            {
                _slotFlashes[slot].Clear();
                _slotCurrentLinear[slot] = (0f, 0f, 0f);
                _slotCurrentSrgb[slot] = (0, 0, 0);
                _slotXfadeFromLinear[slot] = (0f, 0f, 0f);
                _slotXfadeStartMs[slot] = 0;
                _slotXfadeActive[slot] = false;
                _slotHasColor[slot] = false;
                _slotReactiveEnv[slot] = 0.0;
                _slotReactiveLastMs[slot] = 0;
                _slotLastValidBattery[slot] = 0;
                _lastSlotPushMs[slot] = 0;
                _ditherErr[slot, 0] = 0f;
                _ditherErr[slot, 1] = 0f;
                _ditherErr[slot, 2] = 0f;
                _manualOverrides[slot] = default;
                _meterOverrides[slot] = default;
            }
        }

        public bool SetManualOverride(int slot, byte r, byte g, byte b, int ttlMs = 0)
        {
            if (slot < 0 || slot >= Global.MAX_DS4_CONTROLLER_COUNT) return false;
            FrameDispatch[] dispatches;
            int dispatchCount;
            lock (_lock)
            {
                long nowMs = _clock.ElapsedMilliseconds;
                _manualOverrides[slot] = new ManualOverrideState
                {
                    Active = true,
                    R = r,
                    G = g,
                    B = b,
                    ExpiresAtMs = ttlMs > 0 ? nowMs + Math.Clamp(ttlMs, 100, 300_000) : 0,
                };
                _slotXfadeActive[slot] = false;
                _slotCurrentSrgb[slot] = (r, g, b);
                _slotCurrentLinear[slot] = (
                    LightbarColorMath.SrgbToLinear(r),
                    LightbarColorMath.SrgbToLinear(g),
                    LightbarColorMath.SrgbToLinear(b));
                _slotHasColor[slot] = true;

                dispatches = new FrameDispatch[1];
                dispatchCount = BuildManualOverrideDispatchLocked(slot, r, g, b, nowMs, dispatches);
                if (ttlMs > 0)
                {
                    ArmSingleShotTimerLocked(16);
                }
            }
            DispatchFramesOutsideLock(dispatches, dispatchCount);
            return true;
        }

        public bool ClearManualOverride(int slot)
        {
            if (slot < 0 || slot >= Global.MAX_DS4_CONTROLLER_COUNT) return false;
            lock (_lock)
            {
                _manualOverrides[slot] = default;
                if (GetEffectiveModeLocked() != "passthru")
                {
                    if (_slotHasColor[slot])
                    {
                        _slotXfadeFromLinear[slot] = _slotCurrentLinear[slot];
                        _slotXfadeStartMs[slot] = _clock.ElapsedMilliseconds;
                        _slotXfadeActive[slot] = true;
                    }
                }
                else
                {
                    _slotXfadeActive[slot] = false;
                }
                ApplyStaticOrArmTimerLocked();
                return true;
            }
        }

        public bool ShowPlayerLedMeter(int slot, double level01, int durationMs = 1500)
        {
            if (slot < 0 || slot >= Global.MAX_DS4_CONTROLLER_COUNT) return false;
            lock (_lock)
            {
                double clamped = Math.Clamp(level01, 0.0, 1.0);
                int idx = Math.Clamp((int)Math.Ceiling(clamped * MeterLedMasks.Length) - 1, 0, MeterLedMasks.Length - 1);
                byte mask = clamped <= 0.001 ? (byte)0x00 : MeterLedMasks[idx];
                long nowMs = _clock.ElapsedMilliseconds;
                _meterOverrides[slot] = new PlayerLedMeterState
                {
                    Active = true,
                    Mask = mask,
                    ExpiresAtMs = nowMs + Math.Clamp(durationMs > 0 ? durationMs : 1500, 250, 10_000),
                };
                ApplyDualSenseExtrasAllSlotsLocked();
                ArmSingleShotTimerLocked(50);
                return true;
            }
        }

        public LightbarStatusDto GetStatus()
        {
            lock (_lock)
            {
                long nowMs = _clock.ElapsedMilliseconds;
                var status = new LightbarStatusDto
                {
                    DndActive = _dndActive,
                    NightModeActive = IsNightModeActiveLocked(nowMs),
                    ActiveGameId = _activeGameId,
                };

                var svc = _serviceProvider();
                var ctrls = svc?.DS4Controllers;
                if (svc == null || !svc.running || ctrls == null)
                {
                    return status;
                }

                for (int slot = 0; slot < ctrls.Length && slot < Global.LightbarSettingsInfo.Length; slot++)
                {
                    var dev = ctrls[slot];
                    if (dev == null || dev.IsRemoving || dev.IsRemoved) continue;

                    var (deviceType, caps) = ClassifyDevice(dev);
                    string owner = ResolveSlotOwnerLocked(dev, slot);
                    var (r, g, b) = _slotHasColor[slot] ? _slotCurrentSrgb[slot] : ((byte)0, (byte)0, (byte)0);

                    status.Slots.Add(new LightbarSlotStatusDto
                    {
                        Slot = slot,
                        DeviceType = deviceType,
                        Transport = dev.getConnectionType() == ConnectionType.BT ? "bt" : "usb",
                        Battery = Math.Clamp(dev.getBattery(), 0, 100),
                        Charging = dev.isCharging(),
                        Owner = owner,
                        CurrentHex = $"#{r:X2}{g:X2}{b:X2}",
                        Capabilities = caps,
                    });
                }

                return status;
            }
        }

        public LightbarConfigDto SetConfig(LightbarConfigDto? next)
        {
            FrameDispatch[]? dispatches = null;
            int dispatchCount = 0;

            lock (_lock)
            {
                if (next != null)
                {
                    string nextMode = NormalizeMode(next.Mode, _config.Mode);
                    bool colorOrModeChanged =
                        !string.Equals(_config.Mode, nextMode, StringComparison.OrdinalIgnoreCase) ||
                        _config.R != next.R || _config.G != next.G || _config.B != next.B ||
                        !string.Equals(_config.ReactiveColorSource, next.ReactiveColorSource, StringComparison.OrdinalIgnoreCase);

                    _config.Mode = nextMode;
                    // Legacy compatibility: accept context/visorWindowOpen if provided, without overriding SetAtmos RGB.
                    if (!string.IsNullOrWhiteSpace(next.Context))
                    {
                        string nextCtx = NormalizeContext(next.Context, _atmosContext);
                        if (!string.Equals(nextCtx, _atmosContext, StringComparison.Ordinal))
                        {
                            _atmosContext = nextCtx;
                            colorOrModeChanged = true;
                        }
                        _config.Context = _atmosContext;
                    }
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
                    if (!string.IsNullOrWhiteSpace(next.ReactiveColorSource))
                    {
                        string src = next.ReactiveColorSource.Trim().ToLowerInvariant();
                        _config.ReactiveColorSource = src == "custom" ? "custom" : "atmos";
                    }
                    if (!string.IsNullOrWhiteSpace(next.AudioColorSource))
                    {
                        string src = next.AudioColorSource.Trim().ToLowerInvariant();
                        _config.AudioColorSource = src == "custom" ? "custom" : "atmos";
                    }
                    if (next.InputAccentRgb != null)
                    {
                        _config.InputAccentRgb = new LightbarRgbDto
                        {
                            R = next.InputAccentRgb.R,
                            G = next.InputAccentRgb.G,
                            B = next.InputAccentRgb.B,
                        };
                    }

                    _config.MacroSmooth = next.MacroSmooth;
                    if (next.MacroSteps != null && next.MacroSteps.Count > 0)
                    {
                        var steps = new List<LightbarMacroStepDto>(next.MacroSteps.Count);
                        foreach (var st in next.MacroSteps)
                        {
                            steps.Add(new LightbarMacroStepDto
                            {
                                R = st.R,
                                G = st.G,
                                B = st.B,
                                DurationMs = Math.Clamp(st.DurationMs > 0 ? st.DurationMs : 900, 100, 10_000),
                            });
                        }
                        _config.MacroSteps = steps;
                    }

                    _config.WhiteWarmth = Math.Clamp(next.WhiteWarmth, -20, 20);

                    if (!string.IsNullOrWhiteSpace(next.PlayerLedMode))
                    {
                        string pm = next.PlayerLedMode.Trim().ToLowerInvariant();
                        _config.PlayerLedMode = (pm == "slot" || pm == "off") ? pm : "profile";
                    }
                    if (!string.IsNullOrWhiteSpace(next.PlayerLedBrightness))
                    {
                        string pb = next.PlayerLedBrightness.Trim().ToLowerInvariant();
                        _config.PlayerLedBrightness = (pb == "high" || pb == "medium" || pb == "low") ? pb : "auto";
                    }
                    if (!string.IsNullOrWhiteSpace(next.MuteLedMode))
                    {
                        string mm = next.MuteLedMode.Trim().ToLowerInvariant();
                        _config.MuteLedMode = (mm == "mic" || mm == "charging_pulse" || mm == "native" || mm == "always_off") ? mm : "visor";
                    }
                    if (!string.IsNullOrWhiteSpace(next.HomeLedMode))
                    {
                        string hm = next.HomeLedMode.Trim().ToLowerInvariant();
                        _config.HomeLedMode = (hm == "flashes_only" || hm == "breathing" || hm == "off") ? hm : "visor";
                    }
                    if (!string.IsNullOrWhiteSpace(next.MultiPadPolicy))
                    {
                        string mp = next.MultiPadPolicy.Trim().ToLowerInvariant();
                        _config.MultiPadPolicy = (mp == "wave" || mp == "per_player") ? mp : "sync";
                    }

                    _config.PhotosensitiveSafe = next.PhotosensitiveSafe;
                    _config.VisorWindowOpen = _visorWindowOpen;

                    if (next.NightMode != null)
                    {
                        _config.NightMode = new LightbarNightModeDto
                        {
                            Enabled = next.NightMode.Enabled,
                            FollowWindowsNightLight = next.NightMode.FollowWindowsNightLight,
                            StartHour = Math.Clamp(next.NightMode.StartHour, 0, 23),
                            EndHour = Math.Clamp(next.NightMode.EndHour, 0, 23),
                            MaxBrightness = Math.Clamp(next.NightMode.MaxBrightness > 0 ? next.NightMode.MaxBrightness : 25, 10, 100),
                            CapFlashes = next.NightMode.CapFlashes,
                        };
                        _nightModeCacheMs = -10_000;
                    }

                    if (next.Flashes != null)
                    {
                        _config.Flashes = new LightbarFlashFilterDto
                        {
                            Captures = next.Flashes.Captures,
                            Achievements = next.Flashes.Achievements,
                            Battery = next.Flashes.Battery,
                            System = next.Flashes.System,
                            Recording = next.Flashes.Recording,
                            AllowOverPassthru = next.Flashes.AllowOverPassthru,
                        };
                    }

                    if (next.SyncOut != null)
                    {
                        _config.SyncOut = new LightbarSyncOutDto
                        {
                            Enabled = next.SyncOut.Enabled,
                            OpenRgbEnabled = next.SyncOut.OpenRgbEnabled,
                            OpenRgbHost = string.IsNullOrWhiteSpace(next.SyncOut.OpenRgbHost) ? "127.0.0.1" : next.SyncOut.OpenRgbHost.Trim(),
                            OpenRgbPort = Math.Clamp(next.SyncOut.OpenRgbPort > 0 ? next.SyncOut.OpenRgbPort : 6742, 1, 65535),
                            WledEnabled = next.SyncOut.WledEnabled,
                            WledHost = next.SyncOut.WledHost?.Trim() ?? "",
                            WledUdpPort = Math.Clamp(next.SyncOut.WledUdpPort > 0 ? next.SyncOut.WledUdpPort : 21324, 1, 65535),
                            DynamicLightingEnabled = next.SyncOut.DynamicLightingEnabled,
                        };
                    }

                    if (colorOrModeChanged && GetEffectiveModeLocked() != "passthru")
                    {
                        StartCrossfadeAllSlotsLocked(_clock.ElapsedMilliseconds);
                    }
                }

                ApplyDualSenseExtrasAllSlotsLocked();
                dispatches = new FrameDispatch[Global.MAX_DS4_CONTROLLER_COUNT];
                dispatchCount = ApplyStaticOrArmTimerWithImmediateLocked(dispatches);
                var result = CloneConfig(_config);
                result.Context = _atmosContext;
                result.VisorWindowOpen = _visorWindowOpen;
                // Release lock before HID dispatch.
                if (dispatchCount > 0)
                {
                    Monitor.Exit(_lock);
                    try
                    {
                        DispatchFramesOutsideLock(dispatches, dispatchCount);
                    }
                    finally
                    {
                        Monitor.Enter(_lock);
                    }
                }
                return result;
            }
        }

        public bool TriggerFlash(string kind, byte? r, byte? g, byte? b, int durationMs, int pulses, int slot = -1, bool bypassFilter = false)
        {
            FrameDispatch[]? dispatches = null;
            int dispatchCount = 0;

            lock (_lock)
            {
                string normKind = (kind ?? "").Trim().ToLowerInvariant();
                bool effectiveBypass = bypassFilter || normKind == "identify";
                if (!effectiveBypass && !IsFlashAllowedLocked(normKind))
                {
                    return false;
                }

                var preset = ResolveFlashPreset(normKind);
                var (safeDur, safePulses) = SanitizeFlashTiming(
                    durationMs > 0 ? durationMs : preset.DurationMs,
                    pulses > 0 ? pulses : preset.Pulses,
                    _config.PhotosensitiveSafe);

                byte fr = r ?? preset.R;
                byte fg = g ?? preset.G;
                byte fb = b ?? preset.B;
                bool useKeyframes = !r.HasValue && !g.HasValue && !b.HasValue && normKind == "achievement_platinum";

                long nowMs = _clock.ElapsedMilliseconds;
                bool anyQueued = false;

                if (slot >= 0 && slot < _slotFlashes.Length)
                {
                    anyQueued = EnqueueSlotFlashLocked(slot, normKind, fr, fg, fb, safeDur, safePulses, preset.Priority, useKeyframes ? PlatinumKeyframes : null, nowMs);
                }
                else
                {
                    var svc = _serviceProvider();
                    var ctrls = svc?.DS4Controllers;
                    int maxSlots = ctrls != null ? Math.Min(ctrls.Length, _slotFlashes.Length) : _slotFlashes.Length;
                    bool hadConnected = false;
                    for (int s = 0; s < maxSlots; s++)
                    {
                        if (ctrls != null && (ctrls[s] == null || ctrls[s].IsRemoving || ctrls[s].IsRemoved))
                        {
                            continue;
                        }
                        hadConnected = true;
                        anyQueued |= EnqueueSlotFlashLocked(s, normKind, fr, fg, fb, safeDur, safePulses, preset.Priority, useKeyframes ? PlatinumKeyframes : null, nowMs);
                    }
                    if (!hadConnected)
                    {
                        // Still allow slot 0 queue for tests / detached calls.
                        anyQueued = EnqueueSlotFlashLocked(0, normKind, fr, fg, fb, safeDur, safePulses, preset.Priority, useKeyframes ? PlatinumKeyframes : null, nowMs);
                    }
                }

                if (!anyQueued) return false;

                dispatches = new FrameDispatch[Global.MAX_DS4_CONTROLLER_COUNT];
                AdvanceClockLocked();
                dispatchCount = PrepareFrameLocked(nowMs, force: true, dispatches);
                ArmSingleShotTimerLocked(16);
            }

            if (dispatches != null && dispatchCount > 0)
            {
                DispatchFramesOutsideLock(dispatches, dispatchCount);
            }
            return true;
        }

        private bool EnqueueSlotFlashLocked(
            int slot,
            string kind,
            byte r,
            byte g,
            byte b,
            int durationMs,
            int pulses,
            FlashPriority priority,
            FlashKeyframe[]? keyframes,
            long nowMs)
        {
            var st = _slotFlashes[slot];
            var pending = new PendingFlash
            {
                Kind = kind,
                R = r,
                G = g,
                B = b,
                DurationMs = durationMs,
                Pulses = pulses,
                Priority = priority,
                Keyframes = keyframes,
            };

            if (st.Current == null && nowMs >= st.CooldownUntilMs)
            {
                st.Current = ActivateFlash(pending, nowMs);
                return true;
            }

            // Smart preemption: High priority interrupts Low priority immediately.
            if (st.Current != null && priority == FlashPriority.High && st.Current.Priority == FlashPriority.Low)
            {
                st.Current = ActivateFlash(pending, nowMs);
                return true;
            }

            // Coalescing: if same Kind is already queued, replace in place instead of stacking duplicates.
            for (int i = 0; i < st.Queue.Count; i++)
            {
                if (string.Equals(st.Queue[i].Kind, kind, StringComparison.Ordinal))
                {
                    st.Queue[i] = pending;
                    return true;
                }
            }

            // Insert ordered by priority (descending).
            int insertIdx = st.Queue.Count;
            for (int i = 0; i < st.Queue.Count; i++)
            {
                if (priority > st.Queue[i].Priority)
                {
                    insertIdx = i;
                    break;
                }
            }
            st.Queue.Insert(insertIdx, pending);

            // Enforce capacity 3 by dropping lowest-priority tail.
            if (st.Queue.Count > MaxFlashQueuePerSlot)
            {
                st.Queue.RemoveAt(st.Queue.Count - 1);
            }
            return true;
        }

        private static ActiveFlash ActivateFlash(PendingFlash p, long nowMs) => new()
        {
            Kind = p.Kind,
            R = p.R,
            G = p.G,
            B = p.B,
            DurationMs = p.DurationMs,
            Pulses = p.Pulses,
            Priority = p.Priority,
            Keyframes = p.Keyframes,
            StartMs = nowMs,
        };

        private bool IsFlashAllowedLocked(string normKind)
        {
            if (_dndActive) return false;
            if (_gameOverride?.AllowFlashes == false) return false;

            var f = _config.Flashes ?? new LightbarFlashFilterDto();
            if (GetEffectiveModeLocked() == "passthru" && !f.AllowOverPassthru)
            {
                return false;
            }

            if (normKind == "capture" || normKind == "capture_error") return f.Captures;
            if (normKind.StartsWith("achievement", StringComparison.Ordinal)) return f.Achievements;
            if (normKind.StartsWith("battery", StringComparison.Ordinal) || normKind == "charging") return f.Battery;
            if (normKind == "video_record_start" || normKind == "video_record_stop" || normKind == "clip_saved") return f.Recording;
            if (normKind == "profile" || normKind == "connected" || normKind == "game_launch") return f.System;
            return true;
        }

        private static (byte R, byte G, byte B, int DurationMs, int Pulses, FlashPriority Priority) ResolveFlashPreset(string normKind)
        {
            return normKind switch
            {
                "identify" => (220, 245, 255, 1100, 3, FlashPriority.High),
                "achievement_platinum" => (250, 204, 21, 1650, 3, FlashPriority.High),
                "achievement_legendary" => (168, 85, 247, 1400, 3, FlashPriority.High),
                "achievement_epic" => (239, 68, 68, 1300, 3, FlashPriority.High),
                "achievement_rare" => (249, 115, 22, 1200, 2, FlashPriority.Normal),
                "achievement_uncommon" => (34, 197, 94, 1100, 2, FlashPriority.Normal),
                "achievement_common" => (59, 130, 246, 1100, 2, FlashPriority.Normal),
                "capture" => (200, 248, 255, 800, 2, FlashPriority.Normal),
                "capture_error" => (245, 158, 11, 900, 2, FlashPriority.Normal),
                "video_record_start" => (239, 68, 68, 550, 1, FlashPriority.Normal),
                "video_record_stop" => (148, 163, 184, 500, 1, FlashPriority.Normal),
                "clip_saved" => (56, 189, 248, 900, 2, FlashPriority.Normal),
                "game_launch" => (168, 85, 247, 800, 1, FlashPriority.Normal),
                "profile" => (56, 189, 248, 600, 1, FlashPriority.Normal),
                "connected" => (0, 180, 255, 650, 1, FlashPriority.Low),
                "charging" => (34, 197, 94, 900, 1, FlashPriority.Low),
                "battery_full" => (34, 210, 110, 1000, 1, FlashPriority.Low),
                "battery_low" => (239, 68, 68, 1200, 2, FlashPriority.Low),
                _ => (255, 255, 255, 800, 2, FlashPriority.Normal),
            };
        }

        private string GetEffectiveModeLocked()
        {
            if (_gameOverride != null && !string.IsNullOrWhiteSpace(_gameOverride.Mode))
            {
                return _gameOverride.Mode;
            }
            return _config.Mode;
        }

        private (byte R, byte G, byte B) GetEffectiveCustomRgbLocked()
        {
            if (_gameOverride != null && _gameOverride.R.HasValue && _gameOverride.G.HasValue && _gameOverride.B.HasValue)
            {
                return (_gameOverride.R.Value, _gameOverride.G.Value, _gameOverride.B.Value);
            }
            return (_config.R, _config.G, _config.B);
        }

        private bool UsesAtmosLocked()
        {
            string mode = GetEffectiveModeLocked();
            if (mode == "harmony" || mode == "auto") return true;
            if (mode == "reactive" && _config.ReactiveColorSource == "atmos") return true;
            if (mode == "audio" && _config.AudioColorSource == "atmos") return true;
            return false;
        }

        private double GetEffectiveSpeedLocked()
        {
            double speed = Math.Clamp(_config.Speed > 0 ? _config.Speed : 1.0, 0.2, 4.0);
            if (_config.PhotosensitiveSafe)
            {
                speed = Math.Min(speed, 1.0);
            }
            return speed;
        }

        private int GetEffectiveBrightnessLocked(long nowMs, bool forFlash)
        {
            bool night = IsNightModeActiveLocked(nowMs);
            int maxNight = Math.Clamp(_config.NightMode?.MaxBrightness ?? 25, 10, 100);
            if (forFlash)
            {
                if (night && (_config.NightMode?.CapFlashes ?? true))
                {
                    return Math.Min(Math.Clamp(_config.Brightness, 10, 100), maxNight);
                }
                return Math.Clamp((int)Math.Round(_config.Brightness * 1.25), 25, 100);
            }

            int baseBright = Math.Clamp(_config.Brightness, 10, 100);
            return night ? Math.Min(baseBright, maxNight) : baseBright;
        }

        private bool IsNightModeActiveLocked(long nowMs)
        {
            var nm = _config.NightMode;
            if (nm == null || !nm.Enabled) return false;
            if (nowMs - _nightModeCacheMs < 1000) return _nightModeCachedValue;

            _nightModeCacheMs = nowMs;
            int hour = DateTime.Now.Hour;
            int start = Math.Clamp(nm.StartHour, 0, 23);
            int end = Math.Clamp(nm.EndHour, 0, 23);
            _nightModeCachedValue = start == end
                ? true
                : (start < end ? (hour >= start && hour < end) : (hour >= start || hour < end));
            return _nightModeCachedValue;
        }

        private void StartCrossfadeAllSlotsLocked(long nowMs)
        {
            for (int i = 0; i < _slotXfadeActive.Length; i++)
            {
                if (_slotHasColor[i] && !_manualOverrides[i].Active)
                {
                    _slotXfadeFromLinear[i] = _slotCurrentLinear[i];
                    _slotXfadeStartMs[i] = nowMs;
                    _slotXfadeActive[i] = true;
                }
            }
        }

        private bool AnyFlashOrCooldownActiveLocked()
        {
            for (int i = 0; i < _slotFlashes.Length; i++)
            {
                if (_slotFlashes[i].Current != null || _slotFlashes[i].Queue.Count > 0)
                {
                    return true;
                }
            }
            return false;
        }

        private bool AnyXfadeActiveLocked()
        {
            for (int i = 0; i < _slotXfadeActive.Length; i++)
            {
                if (_slotXfadeActive[i]) return true;
            }
            return false;
        }

        private bool AnyTimedOverrideActiveLocked()
        {
            for (int i = 0; i < _manualOverrides.Length; i++)
            {
                if (_manualOverrides[i].Active && _manualOverrides[i].ExpiresAtMs > 0) return true;
                if (_meterOverrides[i].Active) return true;
            }
            return false;
        }

        private bool IsContinuousModeLocked()
        {
            string mode = GetEffectiveModeLocked();
            if (mode == "battery")
            {
                // Battery mode only needs continuous animation if any connected slot is charging and < 100%.
                var svc = _serviceProvider();
                var ctrls = svc?.DS4Controllers;
                if (svc != null && svc.running && ctrls != null)
                {
                    for (int i = 0; i < ctrls.Length; i++)
                    {
                        var dev = ctrls[i];
                        if (dev != null && !dev.IsRemoving && !dev.IsRemoved && dev.isCharging() && dev.getBattery() < 100)
                        {
                            return true;
                        }
                    }
                }
                return false;
            }

            return mode switch
            {
                "harmony" => true,
                "rainbow" => true,
                "breathing" => true,
                "reactive" => true,
                "audio" => true,
                "input" => true,
                "macro" => true,
                "auto" => _atmosContext == "home",
                _ => false,
            };
        }

        private bool NeedsAnimationLocked()
        {
            return AnyFlashOrCooldownActiveLocked()
                || AnyXfadeActiveLocked()
                || AnyTimedOverrideActiveLocked()
                || IsContinuousModeLocked();
        }

        private void ApplyStaticOrArmTimerLocked(int initialDelayMs = 0)
        {
            if (_disposed) return;
            if (NeedsAnimationLocked())
            {
                ArmSingleShotTimerLocked(Math.Max(0, initialDelayMs));
            }
            else if (initialDelayMs > 0)
            {
                ArmSingleShotTimerLocked(initialDelayMs);
            }
            else
            {
                _timer?.Change(Timeout.Infinite, Timeout.Infinite);
                var dispatches = new FrameDispatch[Global.MAX_DS4_CONTROLLER_COUNT];
                AdvanceClockLocked();
                int count = PrepareFrameLocked(_clock.ElapsedMilliseconds, force: true, dispatches);
                if (count > 0)
                {
                    Monitor.Exit(_lock);
                    try
                    {
                        DispatchFramesOutsideLock(dispatches, count);
                    }
                    finally
                    {
                        Monitor.Enter(_lock);
                    }
                }
            }
        }

        private int ApplyStaticOrArmTimerWithImmediateLocked(FrameDispatch[] dispatches)
        {
            if (_disposed) return 0;
            AdvanceClockLocked();
            int count = PrepareFrameLocked(_clock.ElapsedMilliseconds, force: true, dispatches);
            if (NeedsAnimationLocked())
            {
                ArmSingleShotTimerLocked(16);
            }
            else
            {
                _timer?.Change(Timeout.Infinite, Timeout.Infinite);
            }
            return count;
        }

        private void ArmSingleShotTimerLocked(int delayMs)
        {
            if (_disposed) return;
            _timer?.Change(Math.Max(0, delayMs), Timeout.Infinite);
        }

        private void AdvanceClockLocked()
        {
            long nowTs = Stopwatch.GetTimestamp();
            double dt = Math.Clamp((nowTs - _lastTickTimestamp) / (double)Stopwatch.Frequency, 0.001, 0.25);
            _lastTickTimestamp = nowTs;
            double effSpeed = GetEffectiveSpeedLocked();
            _animPhase += dt * effSpeed;
            _realElapsed += dt;
            _macroPosMs += dt * 1000.0 * effSpeed;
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
                ds.SetProfileMuteLedState(true, _visorWindowOpen || _quickMenuOpen || _recordingActive);
            }
            else if (muteMode == "always_off")
            {
                ds.SetProfileMuteLedState(true, false);
            }
            else if (muteMode == "charging_pulse")
            {
                ds.SetProfileMuteLedState(true, ds.isCharging() && ds.getBattery() < 100);
            }
            else
            {
                ds.SetProfileMuteLedState(false, false);
            }

            if (slot >= 0 && slot < _meterOverrides.Length && _meterOverrides[slot].Active)
            {
                ds.SetCustomPlayerLedMaskOverride(_meterOverrides[slot].Mask);
                return;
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

        private void OnTick(object? _)
        {
            if (Interlocked.Exchange(ref _tickRunning, 1) != 0) return;

            FrameDispatch[] dispatches = new FrameDispatch[Global.MAX_DS4_CONTROLLER_COUNT];
            int dispatchCount = 0;
            bool rearm = false;

            try
            {
                lock (_lock)
                {
                    if (_disposed) return;

                    long nowMs = _clock.ElapsedMilliseconds;
                    AdvanceClockLocked();

                    bool anyStateTransition = UpdateTimersAndQueuesLocked(nowMs);
                    dispatchCount = PrepareFrameLocked(nowMs, force: anyStateTransition || !NeedsAnimationLocked(), dispatches);
                    rearm = !_disposed && NeedsAnimationLocked();
                }

                if (dispatchCount > 0)
                {
                    DispatchFramesOutsideLock(dispatches, dispatchCount);
                }
            }
            finally
            {
                Interlocked.Exchange(ref _tickRunning, 0);
                if (rearm)
                {
                    lock (_lock)
                    {
                        if (!_disposed && NeedsAnimationLocked())
                        {
                            ArmSingleShotTimerLocked(16);
                        }
                    }
                }
            }
        }

        private bool UpdateTimersAndQueuesLocked(long nowMs)
        {
            bool transition = false;
            bool dualSenseExpired = false;
            string effectiveMode = GetEffectiveModeLocked();

            for (int slot = 0; slot < _slotFlashes.Length; slot++)
            {
                // Expire manual override TTL.
                if (_manualOverrides[slot].Active && _manualOverrides[slot].ExpiresAtMs > 0 && nowMs >= _manualOverrides[slot].ExpiresAtMs)
                {
                    _manualOverrides[slot] = default;
                    if (effectiveMode != "passthru" && _slotHasColor[slot])
                    {
                        _slotXfadeFromLinear[slot] = _slotCurrentLinear[slot];
                        _slotXfadeStartMs[slot] = nowMs;
                        _slotXfadeActive[slot] = true;
                    }
                    transition = true;
                }

                // Expire player LED meter override.
                if (_meterOverrides[slot].Active && nowMs >= _meterOverrides[slot].ExpiresAtMs)
                {
                    _meterOverrides[slot] = default;
                    dualSenseExpired = true;
                }

                var st = _slotFlashes[slot];
                if (st.Current != null && nowMs - st.Current.StartMs >= st.Current.DurationMs)
                {
                    st.Current = null;
                    st.CooldownUntilMs = nowMs + FlashCooldownMs;
                    transition = true;

                    if (st.Queue.Count == 0 && effectiveMode != "passthru" && _slotHasColor[slot])
                    {
                        _slotXfadeFromLinear[slot] = _slotCurrentLinear[slot];
                        _slotXfadeStartMs[slot] = nowMs;
                        _slotXfadeActive[slot] = true;
                    }
                }

                if (st.Current == null && st.Queue.Count > 0 && nowMs >= st.CooldownUntilMs)
                {
                    var next = st.Queue[0];
                    st.Queue.RemoveAt(0);
                    st.Current = ActivateFlash(next, nowMs);
                    transition = true;
                }
            }

            if (dualSenseExpired)
            {
                ApplyDualSenseExtrasAllSlotsLocked();
            }

            return transition;
        }

        private int BuildManualOverrideDispatchLocked(int slot, byte r, byte g, byte b, long nowMs, FrameDispatch[] dispatches)
        {
            var svc = _serviceProvider();
            if (svc == null || !svc.running) return 0;
            var ctrls = svc.DS4Controllers;
            if (ctrls == null || slot < 0 || slot >= ctrls.Length || slot >= Global.LightbarSettingsInfo.Length) return 0;
            var dev = ctrls[slot];
            if (dev == null || dev.IsRemoving || dev.IsRemoved) return 0;

            var info = Global.LightbarSettingsInfo[slot];
            var nextColor = new DS4Color(r, g, b);
            info.mode = LightbarMode.DS4Win;
            info.ds4winSettings.m_CustomLed = nextColor;
            info.ds4winSettings.useCustomLed = true;
            info.ds4winSettings.chargingType = 0;
            info.ds4winSettings.flashAt = 0;
            _lastSlotPushMs[slot] = nowMs;
            dispatches[0] = new FrameDispatch { Device = dev, Slot = slot, IsPassthru = false, Color = nextColor };
            return 1;
        }

        private int PrepareFrameLocked(long nowMs, bool force, FrameDispatch[] dispatches)
        {
            var svc = _serviceProvider();
            if (svc == null || !svc.running) return 0;
            var ctrls = svc.DS4Controllers;
            if (ctrls == null) return 0;

            int dispatchCount = 0;
            string effectiveMode = GetEffectiveModeLocked();
            int baseBrightness = GetEffectiveBrightnessLocked(nowMs, forFlash: false);
            int flashBrightness = GetEffectiveBrightnessLocked(nowMs, forFlash: true);
            float baseScale = LightbarColorMath.PerceptualBrightnessToLinear(baseBrightness);
            float flashScale = LightbarColorMath.PerceptualBrightnessToLinear(flashBrightness);

            for (int slot = 0; slot < ctrls.Length && slot < Global.LightbarSettingsInfo.Length; slot++)
            {
                var dev = ctrls[slot];
                if (dev == null || dev.IsRemoving || dev.IsRemoved)
                {
                    _slotXfadeActive[slot] = false;
                    continue;
                }

                // Skip RGB computation if an external controller (OpenRGB / DSX) owns this slot.
                string owner = ResolveSlotOwnerLocked(dev, slot);
                if (owner == "openrgb" || owner == "dsx")
                {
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
                var activeFlash = _slotFlashes[slot].Current;

                // 1. Active flash on this slot (always takes priority; cleanly restores passthru afterwards).
                if (activeFlash != null)
                {
                    double frac = Math.Clamp((nowMs - activeFlash.StartMs) / (double)activeFlash.DurationMs, 0.0, 1.0);
                    double pulse = LightbarColorMath.FlashPulseWave(frac, activeFlash.Pulses);

                    (byte rawFr, byte rawFg, byte rawFb) = EvaluateFlashColor(activeFlash, (float)frac);
                    var flashLin = LightbarColorMath.ToLinearLed(rawFr, rawFg, rawFb, boostPeak: true);
                    flashLin = LightbarColorMath.ApplyWhiteWarmth(flashLin.R, flashLin.G, flashLin.B, _config.WhiteWarmth);
                    flashLin = (flashLin.R * flashScale, flashLin.G * flashScale, flashLin.B * flashScale);

                    // Blend over current slot base color in Oklab to avoid harsh blackouts between pulses.
                    var baseLin = effectiveMode == "passthru"
                        ? (0f, 0f, 0f)
                        : ScaleAndCalibrateBaseLocked(ComputeModeLinearColorLocked(dev, slot, nowMs), baseScale);

                    var blendedLin = LightbarColorMath.LerpLinearViaOklab(baseLin, flashLin, (float)pulse);
                    (byte sr, byte sg, byte sb) = QuantizeSlotColorLocked(slot, blendedLin, isBt, flashBrightness, allowFloor: false);

                    _slotCurrentLinear[slot] = blendedLin;
                    _slotCurrentSrgb[slot] = (sr, sg, sb);
                    _slotHasColor[slot] = true;

                    var nextFlash = new DS4Color(sr, sg, sb);
                    if (force || info.mode != LightbarMode.DS4Win || !info.ds4winSettings.useCustomLed || !info.ds4winSettings.m_CustomLed.Equals(nextFlash))
                    {
                        info.mode = LightbarMode.DS4Win;
                        info.ds4winSettings.m_CustomLed = nextFlash;
                        info.ds4winSettings.useCustomLed = true;
                        info.ds4winSettings.chargingType = 0;
                        info.ds4winSettings.flashAt = 0;
                        _lastSlotPushMs[slot] = nowMs;
                        dispatches[dispatchCount++] = new FrameDispatch { Device = dev, Slot = slot, IsPassthru = false, Color = nextFlash };
                    }
                    continue;
                }

                // 2. Manual override active on this slot.
                if (_manualOverrides[slot].Active)
                {
                    var ov = _manualOverrides[slot];
                    var nextOv = new DS4Color(ov.R, ov.G, ov.B);
                    if (force || info.mode != LightbarMode.DS4Win || !info.ds4winSettings.useCustomLed || !info.ds4winSettings.m_CustomLed.Equals(nextOv))
                    {
                        info.mode = LightbarMode.DS4Win;
                        info.ds4winSettings.m_CustomLed = nextOv;
                        info.ds4winSettings.useCustomLed = true;
                        info.ds4winSettings.chargingType = 0;
                        info.ds4winSettings.flashAt = 0;
                        _lastSlotPushMs[slot] = nowMs;
                        dispatches[dispatchCount++] = new FrameDispatch { Device = dev, Slot = slot, IsPassthru = false, Color = nextOv };
                    }
                    continue;
                }

                // 3. Passthru mode: restore immediately without crossfade.
                if (effectiveMode == "passthru")
                {
                    _slotXfadeActive[slot] = false;
                    if (force || info.mode != LightbarMode.Passthru || info.ds4winSettings.useCustomLed)
                    {
                        info.ds4winSettings.useCustomLed = false;
                        info.mode = LightbarMode.Passthru;
                        _lastSlotPushMs[slot] = nowMs;
                        dispatches[dispatchCount++] = new FrameDispatch { Device = dev, Slot = slot, IsPassthru = true };
                    }
                    continue;
                }

                // 4. Normal effect mode.
                var rawLin = ComputeModeLinearColorLocked(dev, slot, nowMs);
                var scaledLin = ScaleAndCalibrateBaseLocked(rawLin, baseScale);

                if (_slotXfadeActive[slot])
                {
                    double p = Math.Clamp((nowMs - _slotXfadeStartMs[slot]) / (double)CrossfadeDurationMs, 0.0, 1.0);
                    if (p >= 1.0)
                    {
                        _slotXfadeActive[slot] = false;
                    }
                    else
                    {
                        float eased = (float)(1.0 - Math.Pow(1.0 - p, 3.0));
                        scaledLin = LightbarColorMath.LerpLinearViaOklab(_slotXfadeFromLinear[slot], scaledLin, eased);
                    }
                }

                bool allowFloor = effectiveMode == "breathing" || (scaledLin.R + scaledLin.G + scaledLin.B > 0.0001f);
                (byte fr, byte fg, byte fb) = QuantizeSlotColorLocked(slot, scaledLin, isBt, baseBrightness, allowFloor);

                _slotCurrentLinear[slot] = scaledLin;
                _slotCurrentSrgb[slot] = (fr, fg, fb);
                _slotHasColor[slot] = true;

                var nextColor = new DS4Color(fr, fg, fb);
                if (force || info.mode != LightbarMode.DS4Win || !info.ds4winSettings.useCustomLed || !info.ds4winSettings.m_CustomLed.Equals(nextColor))
                {
                    info.mode = LightbarMode.DS4Win;
                    info.ds4winSettings.m_CustomLed = nextColor;
                    info.ds4winSettings.useCustomLed = true;
                    info.ds4winSettings.chargingType = 0;
                    info.ds4winSettings.flashAt = 0;
                    _lastSlotPushMs[slot] = nowMs;
                    dispatches[dispatchCount++] = new FrameDispatch { Device = dev, Slot = slot, IsPassthru = false, Color = nextColor };
                }
            }

            return dispatchCount;
        }

        private static void DispatchFramesOutsideLock(FrameDispatch[] dispatches, int count)
        {
            for (int i = 0; i < count; i++)
            {
                var d = dispatches[i];
                if (d.Device == null || d.Device.IsRemoving || d.Device.IsRemoved) continue;
                try
                {
                    DS4LightBar.updateLightBar(d.Device, d.Slot);
                }
                catch
                {
                    // Ignore transient disconnect races during HID write.
                }
            }
        }

        private (float R, float G, float B) ScaleAndCalibrateBaseLocked((float R, float G, float B) rawLin, float scale)
        {
            var warm = LightbarColorMath.ApplyWhiteWarmth(rawLin.R, rawLin.G, rawLin.B, _config.WhiteWarmth);
            return (
                Math.Clamp(warm.R * scale, 0f, 1f),
                Math.Clamp(warm.G * scale, 0f, 1f),
                Math.Clamp(warm.B * scale, 0f, 1f));
        }

        private (byte R, byte G, byte B) QuantizeSlotColorLocked(
            int slot,
            (float R, float G, float B) lin,
            bool isBt,
            int effectiveBrightness,
            bool allowFloor)
        {
            float r = lin.R, g = lin.G, b = lin.B;

            // Anti-hue-drift floor for very dark non-black colors in 8-bit PWM.
            float maxCh = MathF.Max(r, MathF.Max(g, b));
            if (allowFloor && maxCh > 0.0001f)
            {
                const float minFloor = 2.0f / 255.0f;
                if (maxCh < minFloor)
                {
                    float k = minFloor / maxCh;
                    r = Math.Clamp(r * k, 0f, 1f);
                    g = Math.Clamp(g * k, 0f, 1f);
                    b = Math.Clamp(b * k, 0f, 1f);
                }
            }

            // First-order temporal error-diffusion dithering on USB at low brightness (<= 30%) only.
            // Disabled on BT so packet deduplication stays intact.
            if (!isBt && effectiveBrightness <= 30)
            {
                byte qr = DitherChannel(slot, 0, r * 255f);
                byte qg = DitherChannel(slot, 1, g * 255f);
                byte qb = DitherChannel(slot, 2, b * 255f);
                return (qr, qg, qb);
            }

            _ditherErr[slot, 0] = 0f;
            _ditherErr[slot, 1] = 0f;
            _ditherErr[slot, 2] = 0f;
            return (
                (byte)Math.Clamp((int)MathF.Round(r * 255f), 0, 255),
                (byte)Math.Clamp((int)MathF.Round(g * 255f), 0, 255),
                (byte)Math.Clamp((int)MathF.Round(b * 255f), 0, 255));
        }

        private byte DitherChannel(int slot, int ch, float exact255)
        {
            float val = exact255 + _ditherErr[slot, ch];
            int q = Math.Clamp((int)MathF.Round(val), 0, 255);
            _ditherErr[slot, ch] = Math.Clamp(val - q, -0.5f, 0.5f);
            return (byte)q;
        }

        private static (byte R, byte G, byte B) EvaluateFlashColor(ActiveFlash flash, float frac)
        {
            if (flash.Keyframes == null || flash.Keyframes.Length == 0)
            {
                return (flash.R, flash.G, flash.B);
            }

            var kfs = flash.Keyframes;
            for (int i = 0; i < kfs.Length; i++)
            {
                var kf = kfs[i];
                if (frac <= kf.End || i == kfs.Length - 1)
                {
                    if (i + 1 < kfs.Length)
                    {
                        var next = kfs[i + 1];
                        float span = MathF.Max(0.001f, kf.End - kf.Start);
                        float localT = Math.Clamp((frac - kf.Start) / span, 0f, 1f);
                        return LightbarColorMath.LerpSrgbViaOklab((kf.R, kf.G, kf.B), (next.R, next.G, next.B), localT);
                    }
                    return (kf.R, kf.G, kf.B);
                }
            }
            var last = kfs[^1];
            return (last.R, last.G, last.B);
        }

        private (float R, float G, float B) ComputeModeLinearColorLocked(DS4Device dev, int slot, long nowMs)
        {
            string mode = GetEffectiveModeLocked();
            var customRgb = GetEffectiveCustomRgbLocked();
            double phaseOffset = _config.MultiPadPolicy == "wave" ? slot * 0.45 : 0.0;

            switch (mode)
            {
                case "harmony":
                {
                    var (L, C, h0) = LightbarColorMath.SrgbToOklch(_atmosRgb.R, _atmosRgb.G, _atmosRgb.B);
                    if (C < 0.03f)
                    {
                        // Monochrome fallback: gently oscillate cool white <-> warm white in Oklab.
                        float t = (float)(0.5 + 0.5 * Math.Sin((_animPhase + phaseOffset) * 1.15));
                        var cool = LightbarColorMath.ToLinearLed(215, 235, 255, boostPeak: true);
                        var warm = LightbarColorMath.ToLinearLed(255, 230, 195, boostPeak: true);
                        return LightbarColorMath.LerpLinearViaOklab(cool, warm, t);
                    }

                    float spreadRad = (_config.HarmonySpread switch
                    {
                        "subtle" => 20f,
                        "wide" => 75f,
                        _ => 40f,
                    }) * (MathF.PI / 180f);

                    float h = h0 + spreadRad * (float)Math.Sin((_animPhase + phaseOffset) * 1.15);
                    float targetL = Math.Clamp(L, 0.62f, 0.78f);
                    float targetC = MathF.Max(C, 0.18f);
                    return LightbarColorMath.OklchToLinearRgbGamutClamped(targetL, targetC, h);
                }

                case "auto":
                {
                    if (_atmosContext == "home")
                    {
                        float hueRad = (float)((((_animPhase * 36.0) + (slot * (_config.MultiPadPolicy == "wave" ? 45.0 : 0.0))) % 360.0) * (Math.PI / 180.0));
                        return LightbarColorMath.OklchToLinearRgbGamutClamped(0.72f, 0.22f, hueRad);
                    }
                    return LightbarColorMath.ToLinearLed(_atmosRgb.R, _atmosRgb.G, _atmosRgb.B, boostPeak: true);
                }

                case "solid":
                    return LightbarColorMath.ToLinearLed(customRgb.R, customRgb.G, customRgb.B, boostPeak: false);

                case "rainbow":
                {
                    float hueRad = (float)((((_animPhase * 52.0) + (slot * (_config.MultiPadPolicy == "wave" ? 45.0 : 0.0))) % 360.0) * (Math.PI / 180.0));
                    return LightbarColorMath.OklchToLinearRgbGamutClamped(0.72f, 0.22f, hueRad);
                }

                case "breathing":
                {
                    var baseLin = LightbarColorMath.ToLinearLed(customRgb.R, customRgb.G, customRgb.B, boostPeak: false);
                    double rawWave = 0.5 + 0.5 * Math.Sin((_animPhase + phaseOffset) * 2.2);
                    double floorMin = _config.Brightness <= 20 ? 0.22 : 0.10;
                    float wave = (float)(floorMin + (1.0 - floorMin) * (rawWave * rawWave));
                    return (baseLin.R * wave, baseLin.G * wave, baseLin.B * wave);
                }

                case "reactive":
                {
                    double rawInput = Math.Max(dev.LeftHeavySlowRumble, dev.RightLightFastRumble) / 255.0;
                    long prevMs = _slotReactiveLastMs[slot];
                    double dt = prevMs > 0 ? Math.Clamp((nowMs - prevMs) / 1000.0, 0.004, 0.25) : 0.016;
                    _slotReactiveLastMs[slot] = nowMs;

                    double prevEnv = _slotReactiveEnv[slot];
                    double tauAttack = _config.PhotosensitiveSafe ? 0.14 : 0.05;
                    double tau = rawInput > prevEnv ? tauAttack : 0.22;
                    double alpha = 1.0 - Math.Exp(-dt / tau);
                    double env = prevEnv + (rawInput - prevEnv) * alpha;
                    _slotReactiveEnv[slot] = env;

                    bool useAtmos = _config.ReactiveColorSource != "custom";
                    var srcRgb = useAtmos ? _atmosRgb : customRgb;
                    var baseLin = LightbarColorMath.ToLinearLed(srcRgb.R, srcRgb.G, srcRgb.B, boostPeak: useAtmos);
                    var lab = LightbarColorMath.LinearRgbToOklab(baseLin.R, baseLin.G, baseLin.B);

                    float envClamped = (float)Math.Clamp(env * 1.35, 0.0, 1.0);
                    float minL = 0.28f * lab.L;
                    float maxL = MathF.Min(1.0f, lab.L * 1.18f);
                    float targetL = minL + (maxL - minL) * envClamped;
                    var modLin = LightbarColorMath.OklabToLinearRgb(new Oklab(targetL, lab.A, lab.B));
                    modLin = (Math.Clamp(modLin.R, 0f, 1f), Math.Clamp(modLin.G, 0f, 1f), Math.Clamp(modLin.B, 0f, 1f));

                    if (env > 0.72)
                    {
                        float warmMix = (float)((env - 0.72) / 0.28 * 0.25);
                        var warmWhite = (1.0f, 0.90f, 0.78f);
                        modLin = LightbarColorMath.LerpLinearViaOklab(modLin, warmWhite, warmMix);
                    }
                    return modLin;
                }

                case "battery":
                {
                    int rawBat = dev.getBattery();
                    bool charging = dev.isCharging();
                    if (rawBat > 0)
                    {
                        _slotLastValidBattery[slot] = Math.Clamp(rawBat, 1, 100);
                    }

                    int bat = _slotLastValidBattery[slot];
                    if (bat <= 0)
                    {
                        // Uninitialized battery reading: show neutral blue instead of red 0 deg.
                        return LightbarColorMath.ToLinearLed(0, 168, 255, boostPeak: true);
                    }

                    if (charging && bat >= 100)
                    {
                        // Fully charged: solid green (allows timer to stop).
                        return LightbarColorMath.ToLinearLed(0, 255, 70, boostPeak: true);
                    }

                    if (charging)
                    {
                        // Charging < 100%: pulse smoothly over actual charge-level hue (35 deg amber -> 60 deg yellow -> 120 deg green).
                        float chargeHueDeg = 35f + (bat / 100f) * 85f;
                        var chargeLin = LightbarColorMath.OklchToLinearRgbGamutClamped(0.72f, 0.20f, chargeHueDeg * (MathF.PI / 180f));
                        double raw = 0.5 + 0.5 * Math.Sin(_realElapsed * 2.6);
                        float pulse = (float)(0.18 + 0.82 * (raw * raw));
                        return (chargeLin.R * pulse, chargeLin.G * pulse, chargeLin.B * pulse);
                    }

                    float hueRad = (bat * 1.2f) * (MathF.PI / 180f);
                    return LightbarColorMath.OklchToLinearRgbGamutClamped(0.72f, 0.21f, hueRad);
                }

                case "macro":
                {
                    var steps = _config.MacroSteps;
                    if (steps == null || steps.Count == 0)
                    {
                        return LightbarColorMath.ToLinearLed(customRgb.R, customRgb.G, customRgb.B, boostPeak: false);
                    }

                    long total = 0;
                    foreach (var st in steps) total += Math.Max(100, st.DurationMs);
                    if (total <= 0)
                    {
                        return LightbarColorMath.ToLinearLed(customRgb.R, customRgb.G, customRgb.B, boostPeak: false);
                    }

                    double pos = (_macroPosMs + (phaseOffset * 400.0)) % total;
                    if (pos < 0) pos += total;

                    long acc = 0;
                    bool smooth = _config.MacroSmooth || _config.PhotosensitiveSafe;
                    for (int i = 0; i < steps.Count; i++)
                    {
                        var st = steps[i];
                        int dur = Math.Max(100, st.DurationMs);
                        if (pos < acc + dur)
                        {
                            var linA = LightbarColorMath.ToLinearLed(st.R, st.G, st.B, boostPeak: false);
                            if (smooth && steps.Count > 1)
                            {
                                var nextSt = steps[(i + 1) % steps.Count];
                                var linB = LightbarColorMath.ToLinearLed(nextSt.R, nextSt.G, nextSt.B, boostPeak: false);
                                double frac = (pos - acc) / dur;
                                float smoothFrac = (float)(0.5 - 0.5 * Math.Cos(frac * Math.PI));
                                return LightbarColorMath.LerpLinearViaOklab(linA, linB, smoothFrac);
                            }
                            return linA;
                        }
                        acc += dur;
                    }

                    var last = steps[^1];
                    return LightbarColorMath.ToLinearLed(last.R, last.G, last.B, boostPeak: false);
                }

                default:
                    return LightbarColorMath.ToLinearLed(customRgb.R, customRgb.G, customRgb.B, boostPeak: false);
            }
        }

        private string ResolveSlotOwnerLocked(DS4Device dev, int slot)
        {
            if (Global.openRGBSyncEnabled) return "openrgb";
            if (_manualOverrides[slot].Active) return "override";
            if (GetEffectiveModeLocked() == "passthru") return "passthru";
            if (slot >= 0 && slot < Global.LightbarSettingsInfo.Length
                && Global.LightbarSettingsInfo[slot].mode == LightbarMode.Passthru)
            {
                return "passthru";
            }
            return "visor";
        }

        private static (string DeviceType, LightbarSlotCapabilitiesDto Caps) ClassifyDevice(DS4Device dev)
        {
            if (dev is DualSenseDevice ds)
            {
                bool isEdge = (ds.DisplayName ?? "").Contains("Edge", StringComparison.OrdinalIgnoreCase);
                return (
                    isEdge ? "dualsense_edge" : "dualsense",
                    new LightbarSlotCapabilitiesDto
                    {
                        Rgb = true,
                        PlayerLeds = true,
                        PlayerLedBrightness = true,
                        MuteLed = true,
                        HomeLed = false,
                    });
            }
            if (dev is SwitchProDevice)
            {
                return (
                    "switch_pro",
                    new LightbarSlotCapabilitiesDto
                    {
                        Rgb = false,
                        PlayerLeds = true,
                        PlayerLedBrightness = false,
                        MuteLed = false,
                        HomeLed = true,
                    });
            }
            if (dev is JoyConDevice jc)
            {
                bool isRight = jc.SideType == JoyConDevice.JoyConSide.Right;
                return (
                    isRight ? "joycon_r" : "joycon_l",
                    new LightbarSlotCapabilitiesDto
                    {
                        Rgb = false,
                        PlayerLeds = true,
                        PlayerLedBrightness = false,
                        MuteLed = false,
                        HomeLed = isRight,
                    });
            }
            string typeName = dev.DeviceType.ToString().ToLowerInvariant();
            if (typeName.Contains("ds4"))
            {
                return ("ds4", new LightbarSlotCapabilitiesDto { Rgb = true });
            }
            if (typeName.Contains("ds3"))
            {
                return ("ds3", new LightbarSlotCapabilitiesDto { PlayerLeds = true });
            }
            if (typeName.Contains("switch2"))
            {
                return ("switch2", new LightbarSlotCapabilitiesDto { PlayerLeds = true });
            }
            return ("other", new LightbarSlotCapabilitiesDto());
        }

        private static string NormalizeMode(string? mode, string fallback)
        {
            if (string.IsNullOrWhiteSpace(mode)) return fallback;
            string m = mode.Trim().ToLowerInvariant();
            return m switch
            {
                "harmony" or "auto" or "solid" or "breathing" or "rainbow" or "reactive"
                    or "audio" or "input" or "battery" or "macro" or "passthru" => m,
                _ => fallback,
            };
        }

        private static string NormalizeContext(string? context, string fallback)
        {
            if (string.IsNullOrWhiteSpace(context)) return fallback;
            string c = context.Trim().ToLowerInvariant();
            return (c == "app" || c == "home") ? c : fallback;
        }

        private static LightbarConfigDto CloneConfig(LightbarConfigDto c)
        {
            var steps = new List<LightbarMacroStepDto>();
            if (c.MacroSteps != null && c.MacroSteps.Count > 0)
            {
                foreach (var st in c.MacroSteps)
                {
                    steps.Add(new LightbarMacroStepDto { R = st.R, G = st.G, B = st.B, DurationMs = st.DurationMs });
                }
            }
            else
            {
                steps = LightbarConfigDto.CreateDefaultMacroSteps();
            }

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
                ReactiveColorSource = c.ReactiveColorSource,
                AudioColorSource = c.AudioColorSource,
                InputAccentRgb = c.InputAccentRgb != null
                    ? new LightbarRgbDto { R = c.InputAccentRgb.R, G = c.InputAccentRgb.G, B = c.InputAccentRgb.B }
                    : new LightbarRgbDto { R = 255, G = 60, B = 30 },
                MacroSmooth = c.MacroSmooth,
                MacroSteps = steps,
                WhiteWarmth = c.WhiteWarmth,
                PlayerLedMode = c.PlayerLedMode,
                PlayerLedBrightness = c.PlayerLedBrightness,
                MuteLedMode = c.MuteLedMode,
                HomeLedMode = c.HomeLedMode,
                MultiPadPolicy = c.MultiPadPolicy,
                PhotosensitiveSafe = c.PhotosensitiveSafe,
                VisorWindowOpen = c.VisorWindowOpen,
                NightMode = c.NightMode != null
                    ? new LightbarNightModeDto
                    {
                        Enabled = c.NightMode.Enabled,
                        FollowWindowsNightLight = c.NightMode.FollowWindowsNightLight,
                        StartHour = c.NightMode.StartHour,
                        EndHour = c.NightMode.EndHour,
                        MaxBrightness = c.NightMode.MaxBrightness,
                        CapFlashes = c.NightMode.CapFlashes,
                    }
                    : new LightbarNightModeDto(),
                Flashes = c.Flashes != null
                    ? new LightbarFlashFilterDto
                    {
                        Captures = c.Flashes.Captures,
                        Achievements = c.Flashes.Achievements,
                        Battery = c.Flashes.Battery,
                        System = c.Flashes.System,
                        Recording = c.Flashes.Recording,
                        AllowOverPassthru = c.Flashes.AllowOverPassthru,
                    }
                    : new LightbarFlashFilterDto(),
                SyncOut = c.SyncOut != null
                    ? new LightbarSyncOutDto
                    {
                        Enabled = c.SyncOut.Enabled,
                        OpenRgbEnabled = c.SyncOut.OpenRgbEnabled,
                        OpenRgbHost = c.SyncOut.OpenRgbHost,
                        OpenRgbPort = c.SyncOut.OpenRgbPort,
                        WledEnabled = c.SyncOut.WledEnabled,
                        WledHost = c.SyncOut.WledHost,
                        WledUdpPort = c.SyncOut.WledUdpPort,
                        DynamicLightingEnabled = c.SyncOut.DynamicLightingEnabled,
                    }
                    : new LightbarSyncOutDto(),
            };
        }

        internal (bool HasActive, string? ActiveKind, int QueueCount) GetSlotFlashDebugState(int slot)
        {
            lock (_lock)
            {
                var st = _slotFlashes[slot];
                return (st.Current != null, st.Current?.Kind, st.Queue.Count);
            }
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
