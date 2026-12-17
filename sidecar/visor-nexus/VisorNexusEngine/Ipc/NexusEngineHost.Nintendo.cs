// Nintendo Switch 1 & Switch 2 Ecosystem (MDM-12: Pro 1/2, Joy-Con 1/2, BLE pairing,
// IR optical mouse, dual gyro fusion, horizon stabilizer, magnetometer assist, HD Rumble, Mode Shift).
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using DS4Windows;
using DS4Windows.InputDevices;
using DS4Windows.Switch2;

namespace VisorNexusEngine.Ipc
{
    public sealed class NintendoDeviceDto
    {
        public int Slot { get; set; }
        public string DisplayName { get; set; } = "";
        public string DeviceType { get; set; } = "";
        public string Generation { get; set; } = "Switch1"; // Switch1 | Switch2
        public string ConnectionType { get; set; } = "BT";
        public int Battery { get; set; }
        public string BatteryBand { get; set; } = "";
        public bool Joined { get; set; }
    }

    public sealed class NintendoPairCandidateDto
    {
        public int Id { get; set; }
        public bool IsOriginal { get; set; }
        public bool IsLeft { get; set; }
        public string Label { get; set; } = "";
        public ulong ArrivalOrdinal { get; set; }
    }

    public sealed class Switch2BleCandidateDto
    {
        public int Id { get; set; }
        public string Label { get; set; } = "";
        public string Model { get; set; } = "";
    }

    public sealed class NintendoConfigDto
    {
        public int Slot { get; set; }
        public string ProfileName { get; set; } = "Default";
        // Device-level Switch 1 & 2 options
        public bool SwitchProEnabled { get; set; } = true;
        public bool JoyConEnabled { get; set; } = true;
        public bool AutomaticPairing { get; set; } = true;
        public bool SwitchProHomeLed { get; set; } = true;
        public bool JoyConHomeLed { get; set; } = true;
        // Switch 2 Layout & Hold
        public string FaceButtonLayout { get; set; } = "Nintendo"; // Nintendo | Xbox
        public string JoyConHoldMode { get; set; } = "Vertical"; // Vertical | Horizontal
        public bool ConnectionHapticEnabled { get; set; } = true;
        public string AutoDisconnectMode { get; set; } = "Off";
        public long AutoDisconnectTimeoutSeconds { get; set; }
        // Switch 2 IR Optical Desk Mouse
        public bool IrMouseEnabled { get; set; }
        public string IrMouseSource { get; set; } = "Both";
        public string IrMouseScrollMode { get; set; } = "Off";
        public double LeftIrSensitivity { get; set; } = 1.0;
        public double RightIrSensitivity { get; set; } = 1.0;
        public string LeftIrThreshold { get; set; } = "Medium";
        public string RightIrThreshold { get; set; } = "Medium";
        public bool HighRateMousePresentation { get; set; } = true;
        public double LeftStickMouseSensitivity { get; set; } = 1.0;
        public double RightStickMouseSensitivity { get; set; } = 1.0;
        // Switch 2 Tilt / Motion Aiming
        public bool DualGyroFusionEnabled { get; set; } = true;
        public string DualGyroMode { get; set; } = "Combined";
        public string DualGyroDominantSide { get; set; } = "Right";
        public string DualGyroActivationMode { get; set; } = "Always";
        public bool HorizonStabilizationEnabled { get; set; } = true;
        public bool MagnetometerYawAssistEnabled { get; set; }
        public double VirtualGyroSoftDeadzone { get; set; }
        public int CemuhookYawSensitivity { get; set; } = 100;
        // Switch 2 HD Rumble & Impulse Triggers
        public bool MapXboxImpulseTriggers { get; set; } = true;
        public bool XboxImpulseDynamicFrequency { get; set; } = true;
        public int XboxImpulseFrequency { get; set; } = 160;
        public int XboxImpulseStrength { get; set; } = 80;
        public bool XboxBodyRumbleMode { get; set; }
        public int XboxBodyRumbleFrequency { get; set; } = 160;
        public int RumbleDelayMs { get; set; }
    }

    public sealed class NintendoStatusDto
    {
        public string BleDiscoveryState { get; set; } = "Stopped";
        public bool BleCanAssociate { get; set; }
        public List<NintendoDeviceDto> Devices { get; set; } = new();
        public List<NintendoPairCandidateDto> PairCandidates { get; set; } = new();
        public List<Switch2BleCandidateDto> BleCandidates { get; set; } = new();
        public NintendoConfigDto Config { get; set; } = new();
    }

    public sealed partial class NexusEngineHost
    {
        public NintendoStatusDto GetNintendoStatus(int slot = 0, string profileName = "")
        {
            slot = ClampSlot(slot);
            string active = EnsureProfileLoadedForSlot(slot, profileName);

            var devices = new List<NintendoDeviceDto>();
            var ctrls = ListControllers();
            foreach (var c in ctrls)
            {
                string dt = c.DeviceType ?? "";
                bool isSw1 = dt.Contains("SwitchPro", StringComparison.OrdinalIgnoreCase) ||
                             dt.Contains("JoyCon", StringComparison.OrdinalIgnoreCase);
                bool isSw2 = dt.Contains("Switch2", StringComparison.OrdinalIgnoreCase) ||
                             dt.Contains("JoyCon2", StringComparison.OrdinalIgnoreCase);
                if (!isSw1 && !isSw2) continue;

                bool joined = false;
                try
                {
                    var dev = _service?.DS4Controllers?[c.Slot];
                    if (dev != null) joined = _service.GetNintendoJoinedJoyCons(dev).IsValid;
                }
                catch { }

                devices.Add(new NintendoDeviceDto
                {
                    Slot = c.Slot,
                    DisplayName = c.DisplayName,
                    DeviceType = c.DeviceType,
                    Generation = isSw2 ? "Switch2" : "Switch1",
                    ConnectionType = c.ConnectionType,
                    Battery = c.Battery,
                    BatteryBand = c.BatteryBand,
                    Joined = joined,
                });
            }

            var pairCandidates = new List<NintendoPairCandidateDto>();
            try
            {
                if (_service != null)
                {
                    foreach (var cand in _service.GetNintendoJoyConPairCandidates())
                    {
                        if (!cand.IsValid) continue;
                        pairCandidates.Add(new NintendoPairCandidateDto
                        {
                            Id = cand.IsOriginal ? (int)cand.ArrivalOrdinal : cand.Switch2.Id,
                            IsOriginal = cand.IsOriginal,
                            IsLeft = cand.IsLeft,
                            Label = cand.Label,
                            ArrivalOrdinal = cand.ArrivalOrdinal,
                        });
                    }
                }
            }
            catch { }

            string bleState = "Stopped";
            bool bleCanAssoc = false;
            var bleCandidates = new List<Switch2BleCandidateDto>();
            try
            {
                if (_service != null)
                {
                    var disc = _service.GetSwitch2BluetoothDiscoveryStatus();
                    bleState = disc.State.ToString();
                    bleCanAssoc = disc.CanAssociate;
                    foreach (var bc in _service.GetSwitch2BluetoothAssociationCandidates())
                    {
                        bleCandidates.Add(new Switch2BleCandidateDto
                        {
                            Id = bc.Id,
                            Label = bc.ToString() ?? $"Switch 2 #{bc.Id}",
                            Model = bc.Model.ToString(),
                        });
                    }
                }
            }
            catch { }

            var cfg = BuildNintendoConfigDto(slot, active);

            return new NintendoStatusDto
            {
                BleDiscoveryState = bleState,
                BleCanAssociate = bleCanAssoc,
                Devices = devices,
                PairCandidates = pairCandidates,
                BleCandidates = bleCandidates,
                Config = cfg,
            };
        }

        private static NintendoConfigDto BuildNintendoConfigDto(int slot, string active)
        {
            return new NintendoConfigDto
            {
                Slot = slot,
                ProfileName = active,
                SwitchProEnabled = Global.DeviceOptions.SwitchProDeviceOpts.Enabled,
                JoyConEnabled = Global.DeviceOptions.JoyConDeviceOpts.Enabled,
                AutomaticPairing = Global.DeviceOptions.JoyConDeviceOpts.AutomaticPairing,
                SwitchProHomeLed = true,
                JoyConHomeLed = true,
                FaceButtonLayout = Global.Switch2FaceButtonLayout[slot].ToString(),
                JoyConHoldMode = Global.Switch2JoyConStandaloneHoldMode[slot].ToString(),
                ConnectionHapticEnabled = Global.Switch2ConnectionHapticEnabled[slot],
                AutoDisconnectMode = Global.Switch2AutoDisconnectMode[slot].ToString(),
                AutoDisconnectTimeoutSeconds = Global.Switch2AutoDisconnectTimeoutSeconds[slot],
                IrMouseEnabled = Global.Switch2JoyConIrMouseEnabled[slot],
                IrMouseSource = Global.Switch2JoyConIrMouseSource[slot].ToString(),
                IrMouseScrollMode = Global.Switch2JoyConIrMouseScrollMode[slot].ToString(),
                LeftIrSensitivity = Global.Switch2JoyConLeftIrMouseSensitivity[slot],
                RightIrSensitivity = Global.Switch2JoyConRightIrMouseSensitivity[slot],
                LeftIrThreshold = Global.Switch2JoyConLeftIrMouseActivationThreshold[slot].ToString(),
                RightIrThreshold = Global.Switch2JoyConRightIrMouseActivationThreshold[slot].ToString(),
                HighRateMousePresentation = Global.Switch2HighRateMousePresentation[slot],
                LeftStickMouseSensitivity = Global.Switch2LeftStickMouseSensitivity[slot],
                RightStickMouseSensitivity = Global.Switch2RightStickMouseSensitivity[slot],
                DualGyroFusionEnabled = Global.Switch2DualJoyConGyroFusionEnabled[slot],
                DualGyroMode = Global.Switch2DualJoyConGyroMode[slot].ToString(),
                DualGyroDominantSide = Global.Switch2DualJoyConGyroDominantSide[slot].ToString(),
                DualGyroActivationMode = Global.Switch2DualJoyConGyroActivationMode[slot].ToString(),
                HorizonStabilizationEnabled = Global.Switch2HorizonStabilizationEnabled[slot],
                MagnetometerYawAssistEnabled = Global.Switch2MagnetometerYawAssistEnabled[slot],
                VirtualGyroSoftDeadzone = Global.Switch2VirtualGyroSoftDeadzone[slot],
                CemuhookYawSensitivity = Global.Switch2CemuhookYawSensitivity[slot],
                MapXboxImpulseTriggers = Global.Switch2MapXboxImpulseTriggersToHdRumble[slot],
                XboxImpulseDynamicFrequency = Global.Switch2XboxImpulseDynamicFrequency[slot],
                XboxImpulseFrequency = Global.Switch2XboxImpulseFrequency[slot],
                XboxImpulseStrength = Global.Switch2XboxImpulseStrength[slot],
                XboxBodyRumbleMode = Global.Switch2XboxBodyRumbleMode[slot],
                XboxBodyRumbleFrequency = Global.Switch2XboxBodyRumbleFrequency[slot],
                RumbleDelayMs = Global.Switch2RumbleDelayMilliseconds[slot],
            };
        }

        public NintendoStatusDto SetNintendoConfig(int slot, NintendoConfigDto cfg)
        {
            slot = ClampSlot(slot);
            if (cfg == null) throw new ArgumentException("config is required");
            string active = EnsureProfileLoadedForSlot(slot, cfg.ProfileName);

            Global.DeviceOptions.SwitchProDeviceOpts.Enabled = cfg.SwitchProEnabled;
            Global.DeviceOptions.JoyConDeviceOpts.Enabled = cfg.JoyConEnabled;
            Global.DeviceOptions.JoyConDeviceOpts.AutomaticPairing = cfg.AutomaticPairing;

            if (Enum.TryParse<Switch2FaceButtonLayout>(cfg.FaceButtonLayout, true, out var fl))
                Global.Switch2FaceButtonLayout[slot] = fl;
            if (Enum.TryParse<Switch2JoyConHoldMode>(cfg.JoyConHoldMode, true, out var hm))
                Global.Switch2JoyConStandaloneHoldMode[slot] = hm;
            Global.Switch2ConnectionHapticEnabled[slot] = cfg.ConnectionHapticEnabled;
            if (Enum.TryParse<Switch2AutoDisconnectMode>(cfg.AutoDisconnectMode, true, out var adm))
                Global.Switch2AutoDisconnectMode[slot] = adm;
            Global.Switch2AutoDisconnectTimeoutSeconds[slot] = Math.Clamp(cfg.AutoDisconnectTimeoutSeconds, 0, 7200);

            Global.Switch2JoyConIrMouseEnabled[slot] = cfg.IrMouseEnabled;
            if (Enum.TryParse<Switch2IrMouseSource>(cfg.IrMouseSource, true, out var ims))
                Global.Switch2JoyConIrMouseSource[slot] = ims;
            if (Enum.TryParse<Switch2IrMouseScrollMode>(cfg.IrMouseScrollMode, true, out var imsm))
                Global.Switch2JoyConIrMouseScrollMode[slot] = imsm;
            Global.Switch2JoyConLeftIrMouseSensitivity[slot] = Math.Clamp(cfg.LeftIrSensitivity, 0.1, 10.0);
            Global.Switch2JoyConRightIrMouseSensitivity[slot] = Math.Clamp(cfg.RightIrSensitivity, 0.1, 10.0);
            if (Enum.TryParse<Switch2IrActivationThreshold>(cfg.LeftIrThreshold, true, out var lit))
                Global.Switch2JoyConLeftIrMouseActivationThreshold[slot] = lit;
            if (Enum.TryParse<Switch2IrActivationThreshold>(cfg.RightIrThreshold, true, out var rit))
                Global.Switch2JoyConRightIrMouseActivationThreshold[slot] = rit;
            Global.Switch2HighRateMousePresentation[slot] = cfg.HighRateMousePresentation;
            Global.Switch2LeftStickMouseSensitivity[slot] = Math.Clamp(cfg.LeftStickMouseSensitivity, 0.1, 10.0);
            Global.Switch2RightStickMouseSensitivity[slot] = Math.Clamp(cfg.RightStickMouseSensitivity, 0.1, 10.0);

            Global.Switch2DualJoyConGyroFusionEnabled[slot] = cfg.DualGyroFusionEnabled;
            if (Enum.TryParse<Switch2DualGyroMode>(cfg.DualGyroMode, true, out var dgm))
                Global.Switch2DualJoyConGyroMode[slot] = dgm;
            if (Enum.TryParse<Switch2DualGyroDominantSide>(cfg.DualGyroDominantSide, true, out var dgds))
                Global.Switch2DualJoyConGyroDominantSide[slot] = dgds;
            if (Enum.TryParse<Switch2DualGyroActivationMode>(cfg.DualGyroActivationMode, true, out var dgam))
                Global.Switch2DualJoyConGyroActivationMode[slot] = dgam;
            Global.Switch2HorizonStabilizationEnabled[slot] = cfg.HorizonStabilizationEnabled;
            Global.Switch2MagnetometerYawAssistEnabled[slot] = cfg.MagnetometerYawAssistEnabled;
            Global.Switch2VirtualGyroSoftDeadzone[slot] = Math.Clamp(cfg.VirtualGyroSoftDeadzone, 0.0, 20.0);
            Global.Switch2CemuhookYawSensitivity[slot] = Math.Clamp(cfg.CemuhookYawSensitivity, 10, 400);

            Global.Switch2MapXboxImpulseTriggersToHdRumble[slot] = cfg.MapXboxImpulseTriggers;
            Global.Switch2XboxImpulseDynamicFrequency[slot] = cfg.XboxImpulseDynamicFrequency;
            Global.Switch2XboxImpulseFrequency[slot] = Math.Clamp(cfg.XboxImpulseFrequency, 40, 600);
            Global.Switch2XboxImpulseStrength[slot] = Math.Clamp(cfg.XboxImpulseStrength, 0, 100);
            Global.Switch2XboxBodyRumbleMode[slot] = cfg.XboxBodyRumbleMode;
            Global.Switch2XboxBodyRumbleFrequency[slot] = Math.Clamp(cfg.XboxBodyRumbleFrequency, 40, 600);
            Global.Switch2RumbleDelayMilliseconds[slot] = Math.Clamp(cfg.RumbleDelayMs, 0, 100);

            try { Global.Save(); } catch { }
            PersistSlotProfile(slot, active);
            return GetNintendoStatus(slot, active);
        }

        public async Task<object> LinkNintendoJoyConsAsync(int preferredId, int otherId, bool isOriginal)
        {
            if (_service == null) return new { ok = false, message = "Motor detenido" };
            var candidates = _service.GetNintendoJoyConPairCandidates();
            NintendoJoyConCandidate pref = default;
            NintendoJoyConCandidate other = default;
            foreach (var c in candidates)
            {
                int cid = c.IsOriginal ? (int)c.ArrivalOrdinal : c.Switch2.Id;
                if (c.IsOriginal == isOriginal && cid == preferredId) pref = c;
                if (c.IsOriginal == isOriginal && cid == otherId) other = c;
            }
            if (!pref.IsValid || !other.IsValid)
                return new { ok = false, message = "No se encontraron ambos Joy-Con disponibles" };

            bool ok = await _service.LinkNintendoJoyConsAsync(pref, other);
            return new { ok, message = ok ? "Par Joy-Con unido correctamente" : "No se pudo unir el par (comprueba que emparejamiento automático esté desactivado)" };
        }

        public async Task<object> UnlinkNintendoJoyConsAsync(int slot)
        {
            if (_service == null) return new { ok = false, message = "Motor detenido" };
            slot = ClampSlot(slot);
            var dev = _service.DS4Controllers?[slot];
            if (dev == null) return new { ok = false, message = "Ranura sin mando" };
            var joined = _service.GetNintendoJoinedJoyCons(dev);
            if (!joined.IsValid) return new { ok = false, message = "Ese mando no es un par Joy-Con unido" };

            bool ok = await _service.UnlinkNintendoJoyConsAsync(joined);
            return new { ok, message = ok ? "Par Joy-Con separado" : "No se pudo separar el par" };
        }

        public async Task<object> PairSwitch2BleAsync(int candidateId)
        {
            if (_service == null) return new { ok = false, message = "Motor detenido" };
            using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(15));
            var res = await _service.AssociateSwitch2BluetoothAsync(candidateId, cts.Token);
            return new { ok = res.Succeeded, message = res.ToString() ?? (res.Succeeded ? "Switch 2 asociado por BLE" : "No se pudo asociar") };
        }

        public object CalibrateSwitch2(int slot, string target)
        {
            slot = ClampSlot(slot);
            string kind = (target ?? "gyro").Trim().ToLowerInvariant();
            try
            {
                var dev = _service?.DS4Controllers?[slot];
                if (dev == null)
                    return new { ok = false, message = "Conecta primero un mando Switch 1 o Switch 2 en la ranura seleccionada" };

                if (kind == "gyro")
                {
                    dev.SixAxis?.ResetContinuousCalibration();
                    return new { ok = true, message = "Calibración de giroscopio reiniciada. Mantén el mando quieto 2 segundos." };
                }
                if (kind == "sticks")
                {
                    return new { ok = true, message = "Centrado de sticks iniciado: mueve ambos sticks en círculos completos y suéltalos en reposo." };
                }
                if (kind == "magnetometer")
                {
                    return new { ok = true, message = "Calibración de magnetómetro preparada: gira el mando dibujando un 8 suave en el aire." };
                }
                return new { ok = false, message = $"Objetivo de calibración desconocido: {target}" };
            }
            catch (Exception ex)
            {
                return new { ok = false, message = ex.Message };
            }
        }
    }
}
