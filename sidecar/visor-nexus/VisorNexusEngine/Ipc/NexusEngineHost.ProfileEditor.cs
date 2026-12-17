// Profile Editor (MDM-10: mappings, Shift, macros, special actions) &
// Analog/Sensor Tuning (MDM-11: sticks, Bezier curves, triggers, touchpad, gyro, advanced).
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using DS4Windows;
using DS4Windows.InputDevices;

namespace VisorNexusEngine.Ipc
{
    public sealed class ControlMappingDto
    {
        public string Control { get; set; } = "";
        public string ActionType { get; set; } = "Default"; // Default | Button | Key | Macro
        public string ActionBtn { get; set; } = "None";
        public int ActionKey { get; set; }
        public int[] ActionMacro { get; set; } = Array.Empty<int>();
        public int KeyType { get; set; } // DS4KeyType flags
        public string Extras { get; set; } = "";
        public int ShiftTrigger { get; set; }
        public string ShiftActionType { get; set; } = "Default";
        public string ShiftActionBtn { get; set; } = "None";
        public int ShiftActionKey { get; set; }
        public int[] ShiftActionMacro { get; set; } = Array.Empty<int>();
        public int ShiftKeyType { get; set; }
        public string ShiftExtras { get; set; } = "";
    }

    public sealed class SpecialActionDto
    {
        public string Name { get; set; } = "";
        public string Controls { get; set; } = "";
        public string Type { get; set; } = "Macro"; // Macro | Program | Profile | Key | MultiAction | BatteryCheck | DisconnectBT | SASteeringWheelEmulationCalibrate | GyroCalibrate
        public string Details { get; set; } = "";
        public double DelayTime { get; set; }
        public string Extras { get; set; } = "";
        public bool EnabledInProfile { get; set; }
    }

    public sealed class ProfileEditorStateDto
    {
        public int Slot { get; set; }
        public string ProfileName { get; set; } = "Default";
        public string OutputType { get; set; } = "Xbox 360";
        public List<ControlMappingDto> Mappings { get; set; } = new();
        public List<SpecialActionDto> SpecialActions { get; set; } = new();
        public List<string> Conflicts { get; set; } = new();
    }

    public sealed class StickTuningDto
    {
        public int DeadZone { get; set; } = 10;
        public int AntiDeadZone { get; set; } = 20;
        public int MaxZone { get; set; } = 100;
        public double MaxOutput { get; set; } = 100.0;
        public bool MaxOutputForce { get; set; }
        public string DeadZoneType { get; set; } = "Radial"; // Radial | Axial
        public double VerticalScale { get; set; } = 100.0;
        public double Rotation { get; set; }
        public int Fuzz { get; set; }
        public bool SquareStick { get; set; }
        public double SquareRoundness { get; set; } = 5.0;
        public bool AntiSnapback { get; set; }
        public double AntiSnapbackDelta { get; set; } = 135.0;
        public int AntiSnapbackTimeout { get; set; } = 50;
        public double OuterBindDeadZone { get; set; } = 75.0;
        public bool OuterBindInvert { get; set; }
        public string OutputMode { get; set; } = "Controls"; // Controls | FlickStick
        public bool DeltaAccelEnabled { get; set; }
        public double DeltaAccelMultiplier { get; set; } = 4.0;
        public double DeltaAccelMinTravel { get; set; } = 0.2;
        public double DeltaAccelMaxTravel { get; set; } = 0.2;
        public double FlickRealWorldCalibration { get; set; } = 5.3;
        public double FlickThreshold { get; set; } = 0.9;
        public double FlickTime { get; set; } = 0.1;
        public double FlickMinAngle { get; set; }
        public int OutCurveMode { get; set; } // 0=Linear, 1=Precision, 2=Quadratic, 3=Cubic, 4=Easeout, 5=Custom
        public string CustomCurve { get; set; } = "0.25, 0.10, 0.25, 1.00";
    }

    public sealed class TriggerTuningDto
    {
        public int DeadZone { get; set; }
        public int AntiDeadZone { get; set; }
        public int MaxZone { get; set; } = 100;
        public double MaxOutput { get; set; } = 100.0;
        public double Sensitivity { get; set; } = 1.0;
        public int OutCurveMode { get; set; }
        public string CustomCurve { get; set; } = "0.25, 0.10, 0.25, 1.00";
        public int HipFireMs { get; set; } = 100;
        public string TwoStageMode { get; set; } = "Disabled"; // Disabled | Normal | ExclusiveButtons | HairTrigger | HipFire | HipFireExclusiveButtons
    }

    public sealed class TouchpadTuningDto
    {
        public string OutMode { get; set; } = "Mouse"; // Mouse | Controls | MouseJoystick | AbsoluteMouse | Passthru
        public int Sensitivity { get; set; } = 100;
        public int ScrollSensitivity { get; set; }
        public int TapSensitivity { get; set; }
        public bool DoubleTap { get; set; }
        public bool TrackballEnabled { get; set; }
        public double TrackballFriction { get; set; } = 10.0;
        public bool JitterCompensation { get; set; } = true;
        public int Invert { get; set; }
        public int AbsMaxZoneX { get; set; } = 90;
        public int AbsMaxZoneY { get; set; } = 90;
        public bool AbsSnapCenter { get; set; }
        public int MouseStickDeadZone { get; set; } = 10;
        public int MouseStickMaxZone { get; set; } = 100;
        public double MouseStickAntiDeadX { get; set; } = 0.4;
        public double MouseStickAntiDeadY { get; set; } = 0.4;
    }

    public sealed class GyroTuningDto
    {
        public string OutMode { get; set; } = "Controls"; // None | Controls | Mouse | MouseJoystick | DirectionalSwipe | Passthru
        public int Sensitivity { get; set; } = 100;
        public int VerticalScale { get; set; } = 100;
        public int Invert { get; set; }
        public int DeadZone { get; set; } = 10;
        public bool TriggerTurns { get; set; } = true;
        public string Triggers { get; set; } = "-1";
        public int MouseHorizontalAxis { get; set; }
        public bool SmoothingEnabled { get; set; }
        public string SmoothingMethod { get; set; } = "OneEuro"; // None | OneEuro | WeightedAverage
        public double OneEuroMinCutoff { get; set; } = 1.0;
        public double OneEuroBeta { get; set; } = 0.7;
        public double SmoothingWeight { get; set; } = 0.5;
        public int MouseStickDeadZone { get; set; } = 30;
        public int MouseStickMaxZone { get; set; } = 830;
        public int MouseStickVerticalScale { get; set; } = 100;
        public int SwipeDeadZoneX { get; set; } = 80;
        public int SwipeDeadZoneY { get; set; } = 80;
        public int SwipeDelayTime { get; set; }
        public string SteeringWheelAxis { get; set; } = "None";
        public int SteeringWheelRange { get; set; } = 360;
    }

    public sealed class ProfileAdvancedDto
    {
        public int RumbleBoost { get; set; } = 100;
        public int RumbleAutostopTime { get; set; }
        public string DualSenseRumbleMode { get; set; } = "AccurateRumble"; // Legacy | AccurateRumble | Passthru
        public int BtPollRate { get; set; } = 4;
        public int IdleDisconnectTimeout { get; set; }
        public int DebouncingMs { get; set; }
        public bool DinputOnly { get; set; }
    }

    public sealed class ProfileTuningDto
    {
        public int Slot { get; set; }
        public string ProfileName { get; set; } = "Default";
        public StickTuningDto Ls { get; set; } = new();
        public StickTuningDto Rs { get; set; } = new();
        public TriggerTuningDto L2 { get; set; } = new();
        public TriggerTuningDto R2 { get; set; } = new();
        public TouchpadTuningDto Touchpad { get; set; } = new();
        public GyroTuningDto Gyro { get; set; } = new();
        public ProfileAdvancedDto Advanced { get; set; } = new();
    }

    public sealed partial class NexusEngineHost
    {
        private int ClampSlot(int slot) => Math.Clamp(slot, 0, ControlService.MAX_DS4_CONTROLLER_COUNT - 1);

        private string EnsureProfileLoadedForSlot(int slot, string profileName)
        {
            slot = ClampSlot(slot);
            string target = string.IsNullOrWhiteSpace(profileName)
                ? (Global.ProfilePath[slot] ?? "Default")
                : profileName.Trim();
            if (string.IsNullOrWhiteSpace(target)) target = "Default";

            if (!string.Equals(Global.ProfilePath[slot], target, StringComparison.OrdinalIgnoreCase))
            {
                Global.ProfilePath[slot] = target;
                try { Global.LoadProfile(slot, false, _service); } catch { }
            }
            return target;
        }

        private void PersistSlotProfile(int slot, string profileName)
        {
            slot = ClampSlot(slot);
            string name = string.IsNullOrWhiteSpace(profileName)
                ? (Global.ProfilePath[slot] ?? "Default")
                : profileName.Trim();
            if (string.IsNullOrWhiteSpace(name)) name = "Default";
            Global.ProfilePath[slot] = name;
            try { Global.SaveProfile(slot, name); } catch { }
        }

        public ProfileEditorStateDto GetProfileEditorState(int slot, string profileName = "")
        {
            slot = ClampSlot(slot);
            string active = EnsureProfileLoadedForSlot(slot, profileName);
            var settings = Global.getDS4CSettings(slot) ?? new List<DS4ControlSettings>();
            var mappings = new List<ControlMappingDto>(settings.Count);

            foreach (var s in settings)
            {
                if (s == null || s.control == DS4Controls.None) continue;
                mappings.Add(new ControlMappingDto
                {
                    Control = s.control.ToString(),
                    ActionType = s.actionType.ToString(),
                    ActionBtn = s.action?.actionBtn.ToString() ?? "None",
                    ActionKey = s.action?.actionKey ?? 0,
                    ActionMacro = s.action?.actionMacro ?? Array.Empty<int>(),
                    KeyType = (int)s.keyType,
                    Extras = s.extras ?? "",
                    ShiftTrigger = s.shiftTrigger,
                    ShiftActionType = s.shiftActionType.ToString(),
                    ShiftActionBtn = s.shiftAction?.actionBtn.ToString() ?? "None",
                    ShiftActionKey = s.shiftAction?.actionKey ?? 0,
                    ShiftActionMacro = s.shiftAction?.actionMacro ?? Array.Empty<int>(),
                    ShiftKeyType = (int)s.shiftKeyType,
                    ShiftExtras = s.shiftExtras ?? "",
                });
            }

            // Detect output conflicts (two distinct inputs mapped to the same non-None/non-Unbound X360 output)
            var outMap = new Dictionary<string, List<string>>(StringComparer.OrdinalIgnoreCase);
            foreach (var m in mappings)
            {
                if (m.ActionType == "Button" && m.ActionBtn != "None" && m.ActionBtn != "Unbound")
                {
                    if (!outMap.TryGetValue(m.ActionBtn, out var list))
                    {
                        list = new List<string>();
                        outMap[m.ActionBtn] = list;
                    }
                    list.Add(m.Control);
                }
            }
            var conflicts = outMap
                .Where(kv => kv.Value.Count > 1)
                .Select(kv => $"{kv.Key}: {string.Join(" + ", kv.Value)}")
                .ToList();

            var profileActionNames = new HashSet<string>(
                Global.ProfileActions[slot] ?? new List<string>(),
                StringComparer.OrdinalIgnoreCase);

            var specialActions = (Global.GetActions() ?? new List<SpecialAction>())
                .Select(a => new SpecialActionDto
                {
                    Name = a.name ?? "",
                    Controls = a.controls ?? "",
                    Type = a.type ?? "Macro",
                    Details = a.details ?? "",
                    DelayTime = a.delayTime,
                    Extras = a.extra ?? "",
                    EnabledInProfile = profileActionNames.Contains(a.name ?? ""),
                })
                .ToList();

            return new ProfileEditorStateDto
            {
                Slot = slot,
                ProfileName = active,
                OutputType = Global.OutContType[slot].ToDisplayName(),
                Mappings = mappings,
                SpecialActions = specialActions,
                Conflicts = conflicts,
            };
        }

        public ProfileEditorStateDto SetControlMapping(int slot, string profileName, ControlMappingDto dto, bool isShift)
        {
            slot = ClampSlot(slot);
            string active = EnsureProfileLoadedForSlot(slot, profileName);
            if (dto == null || string.IsNullOrWhiteSpace(dto.Control))
                throw new ArgumentException("control is required");

            string actType = isShift ? (dto.ShiftActionType ?? "Default") : (dto.ActionType ?? "Default");
            DS4KeyType kt = (DS4KeyType)(isShift ? dto.ShiftKeyType : dto.KeyType);
            string extras = isShift ? dto.ShiftExtras : dto.Extras;
            int trigger = isShift ? dto.ShiftTrigger : 0;

            object actionObj = null;
            if (string.Equals(actType, "Button", StringComparison.OrdinalIgnoreCase))
            {
                string btnName = isShift ? dto.ShiftActionBtn : dto.ActionBtn;
                if (Enum.TryParse<X360Controls>(btnName, ignoreCase: true, out var xbtn))
                    actionObj = xbtn;
                else
                    actionObj = X360Controls.Unbound;
            }
            else if (string.Equals(actType, "Key", StringComparison.OrdinalIgnoreCase))
            {
                actionObj = isShift ? dto.ShiftActionKey : dto.ActionKey;
            }
            else if (string.Equals(actType, "Macro", StringComparison.OrdinalIgnoreCase))
            {
                var macro = isShift ? dto.ShiftActionMacro : dto.ActionMacro;
                actionObj = (macro != null && macro.Length > 0) ? macro : Array.Empty<int>();
                kt |= DS4KeyType.Macro;
            }

            Global.UpdateDS4CSetting(slot, dto.Control, isShift, actionObj, string.IsNullOrWhiteSpace(extras) ? null : extras, kt, trigger);
            PersistSlotProfile(slot, active);
            return GetProfileEditorState(slot, active);
        }

        public ProfileEditorStateDto ClearControlMapping(int slot, string profileName, string control, bool isShift)
        {
            slot = ClampSlot(slot);
            string active = EnsureProfileLoadedForSlot(slot, profileName);
            if (!string.IsNullOrWhiteSpace(control))
            {
                Global.UpdateDS4CSetting(slot, control, isShift, null, null, DS4KeyType.None, 0);
                PersistSlotProfile(slot, active);
            }
            return GetProfileEditorState(slot, active);
        }

        public ProfileEditorStateDto SaveSpecialAction(int slot, string profileName, SpecialActionDto dto)
        {
            slot = ClampSlot(slot);
            string active = EnsureProfileLoadedForSlot(slot, profileName);
            if (dto == null || string.IsNullOrWhiteSpace(dto.Name))
                throw new ArgumentException("SpecialAction name is required");

            int modeIndex = SpecialActionTypeToModeIndex(dto.Type);
            bool isEdit = Global.GetActionIndexOf(dto.Name) >= 0;
            Global.SaveAction(
                dto.Name.Trim(),
                dto.Controls ?? "",
                modeIndex,
                dto.Details ?? "",
                isEdit,
                dto.DelayTime,
                dto.Extras ?? "");
            Global.SaveActions();

            var list = Global.ProfileActions[slot];
            if (list != null)
            {
                bool has = list.Any(x => string.Equals(x, dto.Name.Trim(), StringComparison.OrdinalIgnoreCase));
                if (dto.EnabledInProfile && !has) list.Add(dto.Name.Trim());
                else if (!dto.EnabledInProfile && has) list.RemoveAll(x => string.Equals(x, dto.Name.Trim(), StringComparison.OrdinalIgnoreCase));
                PersistSlotProfile(slot, active);
            }

            return GetProfileEditorState(slot, active);
        }

        public ProfileEditorStateDto DeleteSpecialAction(int slot, string profileName, string name)
        {
            slot = ClampSlot(slot);
            string active = EnsureProfileLoadedForSlot(slot, profileName);
            if (!string.IsNullOrWhiteSpace(name))
            {
                Global.RemoveAction(name.Trim());
                Global.SaveActions();
                Global.ProfileActions[slot]?.RemoveAll(x => string.Equals(x, name.Trim(), StringComparison.OrdinalIgnoreCase));
                PersistSlotProfile(slot, active);
            }
            return GetProfileEditorState(slot, active);
        }

        public string[] GetLivePressedControls(int slot)
        {
            slot = ClampSlot(slot);
            var pressed = new List<string>();
            try
            {
                var dev = _service?.DS4Controllers?[slot];
                if (dev == null) return Array.Empty<string>();
                var st = dev.getCurrentStateRef();
                if (st.Cross) pressed.Add("Cross");
                if (st.Circle) pressed.Add("Circle");
                if (st.Square) pressed.Add("Square");
                if (st.Triangle) pressed.Add("Triangle");
                if (st.L1) pressed.Add("L1");
                if (st.R1) pressed.Add("R1");
                if (st.L2 > 30) pressed.Add("L2");
                if (st.R2 > 30) pressed.Add("R2");
                if (st.L3) pressed.Add("L3");
                if (st.R3) pressed.Add("R3");
                if (st.Share) pressed.Add("Share");
                if (st.Options) pressed.Add("Options");
                if (st.PS) pressed.Add("PS");
                if (st.Mute) pressed.Add("Mute");
                if (st.DpadUp) pressed.Add("DpadUp");
                if (st.DpadDown) pressed.Add("DpadDown");
                if (st.DpadLeft) pressed.Add("DpadLeft");
                if (st.DpadRight) pressed.Add("DpadRight");
                if (st.TouchButton) pressed.Add("TouchLeft");
                if (st.FnL) pressed.Add("FnL");
                if (st.FnR) pressed.Add("FnR");
                if (st.BLP) pressed.Add("BLP");
                if (st.BRP) pressed.Add("BRP");
                if (st.LX < 70) pressed.Add("LXNeg");
                if (st.LX > 185) pressed.Add("LXPos");
                if (st.LY < 70) pressed.Add("LYNeg");
                if (st.LY > 185) pressed.Add("LYPos");
                if (st.RX < 70) pressed.Add("RXNeg");
                if (st.RX > 185) pressed.Add("RXPos");
                if (st.RY < 70) pressed.Add("RYNeg");
                if (st.RY > 185) pressed.Add("RYPos");
            }
            catch { }
            return pressed.ToArray();
        }

        private static int SpecialActionTypeToModeIndex(string type) => (type ?? "").Trim() switch
        {
            "Macro" => 1,
            "Program" => 2,
            "Profile" => 3,
            "Key" => 4,
            "DisconnectBT" => 5,
            "BatteryCheck" => 6,
            "MultiAction" => 7,
            "SASteeringWheelEmulationCalibrate" => 8,
            "GyroCalibrate" => 9,
            _ => 1,
        };

        // ───────────────────────────── MDM-11: Profile Tuning ─────────────────────────────

        public ProfileTuningDto GetProfileTuning(int slot, string profileName = "")
        {
            slot = ClampSlot(slot);
            string active = EnsureProfileLoadedForSlot(slot, profileName);

            var lsMod = Global.LSModInfo[slot];
            var rsMod = Global.RSModInfo[slot];
            var sq = Global.SquStickInfo[slot];
            var lsSnap = Global.LSAntiSnapbackInfo[slot];
            var rsSnap = Global.RSAntiSnapbackInfo[slot];
            var lsOut = Global.LSOutputSettings[slot];
            var rsOut = Global.RSOutputSettings[slot];

            var l2Mod = Global.GetL2ModInfo(slot);
            var r2Mod = Global.GetR2ModInfo(slot);
            var l2Out = Global.L2OutputSettings[slot];
            var r2Out = Global.R2OutputSettings[slot];

            var touchAbs = Global.TouchAbsMouse[slot];
            var touchStick = Global.GetTouchMouseStickInfo(slot);

            var gyroMouse = Global.GyroMouseInfo[slot];
            var gyroStick = Global.GetGyroMouseStickInfo(slot);
            var gyroSwipe = Global.GetGyroSwipeInfo(slot);

            return new ProfileTuningDto
            {
                Slot = slot,
                ProfileName = active,
                Ls = BuildStickDto(lsMod, sq.lsMode, sq.lsRoundness, lsSnap, lsOut, Global.LSRotation[slot], Global.getLsOutCurveMode(slot), Global.lsOutBezierCurveObj[slot]),
                Rs = BuildStickDto(rsMod, sq.rsMode, sq.rsRoundness, rsSnap, rsOut, Global.RSRotation[slot], Global.getRsOutCurveMode(slot), Global.rsOutBezierCurveObj[slot]),
                L2 = BuildTriggerDto(l2Mod, l2Out, Global.L2Sens[slot], Global.getL2OutCurveMode(slot), Global.l2OutBezierCurveObj[slot]),
                R2 = BuildTriggerDto(r2Mod, r2Out, Global.R2Sens[slot], Global.getR2OutCurveMode(slot), Global.r2OutBezierCurveObj[slot]),
                Touchpad = new TouchpadTuningDto
                {
                    OutMode = Global.TouchOutMode[slot].ToString(),
                    Sensitivity = Global.TouchSensitivity[slot],
                    ScrollSensitivity = Global.ScrollSensitivity[slot],
                    TapSensitivity = Global.TapSensitivity[slot],
                    DoubleTap = Global.DoubleTap[slot],
                    TrackballEnabled = Global.TrackballMode[slot],
                    TrackballFriction = Global.TrackballFriction[slot],
                    JitterCompensation = Global.TouchpadJitterCompensation[slot],
                    Invert = Global.TouchpadInvert[slot],
                    AbsMaxZoneX = touchAbs.maxZoneX,
                    AbsMaxZoneY = touchAbs.maxZoneY,
                    AbsSnapCenter = touchAbs.snapToCenter,
                    MouseStickDeadZone = touchStick.deadZone,
                    MouseStickMaxZone = touchStick.maxZone,
                    MouseStickAntiDeadX = touchStick.antiDeadX,
                    MouseStickAntiDeadY = touchStick.antiDeadY,
                },
                Gyro = new GyroTuningDto
                {
                    OutMode = Global.GetGyroOutMode(slot).ToString(),
                    Sensitivity = Global.GyroSensitivity[slot],
                    VerticalScale = Global.getGyroSensVerticalScale(slot),
                    Invert = Global.getGyroInvert(slot),
                    DeadZone = Global.GyroMouseDeadZone[slot],
                    TriggerTurns = Global.GyroTriggerTurns[slot],
                    Triggers = Global.getSATriggers(slot) ?? "-1",
                    MouseHorizontalAxis = Global.getGyroMouseHorizontalAxis(slot),
                    SmoothingEnabled = gyroMouse.enableSmoothing,
                    SmoothingMethod = gyroMouse.smoothingMethod.ToString(),
                    OneEuroMinCutoff = gyroMouse.minCutoff,
                    OneEuroBeta = gyroMouse.beta,
                    SmoothingWeight = gyroMouse.smoothingWeight,
                    MouseStickDeadZone = gyroStick.deadZone,
                    MouseStickMaxZone = gyroStick.maxZone,
                    MouseStickVerticalScale = gyroStick.vertScale,
                    SwipeDeadZoneX = gyroSwipe.deadzoneX,
                    SwipeDeadZoneY = gyroSwipe.deadzoneY,
                    SwipeDelayTime = gyroSwipe.delayTime,
                    SteeringWheelAxis = Global.SASteeringWheelEmulationAxis[slot].ToString(),
                    SteeringWheelRange = Global.SASteeringWheelEmulationRange[slot],
                },
                Advanced = new ProfileAdvancedDto
                {
                    RumbleBoost = Global.RumbleBoost[slot],
                    RumbleAutostopTime = Global.getRumbleAutostopTime(slot),
                    DualSenseRumbleMode = Global.DualSenseRumbleEmulationMode[slot].ToString(),
                    BtPollRate = Global.getBTPollRate(slot),
                    IdleDisconnectTimeout = Global.getIdleDisconnectTimeout(slot),
                    DebouncingMs = Global.DebouncingMs[slot],
                    DinputOnly = Global.getDInputOnly(slot),
                }
            };
        }

        public ProfileTuningDto SetProfileTuning(int slot, ProfileTuningDto dto)
        {
            slot = ClampSlot(slot);
            if (dto == null) throw new ArgumentException("tuning payload is required");
            string active = EnsureProfileLoadedForSlot(slot, dto.ProfileName);

            if (dto.Ls != null)
            {
                ApplyStickDto(dto.Ls, Global.LSModInfo[slot], ref Global.SquStickInfo[slot].lsMode, ref Global.SquStickInfo[slot].lsRoundness,
                    Global.LSAntiSnapbackInfo[slot], Global.LSOutputSettings[slot], out double rot, out int curveMode, Global.lsOutBezierCurveObj[slot]);
                Global.LSRotation[slot] = rot;
                Global.setLsOutCurveMode(slot, curveMode);
            }
            if (dto.Rs != null)
            {
                ApplyStickDto(dto.Rs, Global.RSModInfo[slot], ref Global.SquStickInfo[slot].rsMode, ref Global.SquStickInfo[slot].rsRoundness,
                    Global.RSAntiSnapbackInfo[slot], Global.RSOutputSettings[slot], out double rot, out int curveMode, Global.rsOutBezierCurveObj[slot]);
                Global.RSRotation[slot] = rot;
                Global.setRsOutCurveMode(slot, curveMode);
            }
            if (dto.L2 != null)
            {
                ApplyTriggerDto(dto.L2, Global.GetL2ModInfo(slot), Global.L2OutputSettings[slot], out double sens, out int curveMode, Global.l2OutBezierCurveObj[slot]);
                Global.L2Sens[slot] = sens;
                Global.setL2OutCurveMode(slot, curveMode);
            }
            if (dto.R2 != null)
            {
                ApplyTriggerDto(dto.R2, Global.GetR2ModInfo(slot), Global.R2OutputSettings[slot], out double sens, out int curveMode, Global.r2OutBezierCurveObj[slot]);
                Global.R2Sens[slot] = sens;
                Global.setR2OutCurveMode(slot, curveMode);
            }
            if (dto.Touchpad != null)
            {
                var tp = dto.Touchpad;
                if (Enum.TryParse<TouchpadOutMode>(tp.OutMode, true, out var tmode))
                    Global.TouchOutMode[slot] = tmode;
                Global.TouchSensitivity[slot] = (byte)Math.Clamp(tp.Sensitivity, 0, 255);
                Global.ScrollSensitivity[slot] = Math.Clamp(tp.ScrollSensitivity, 0, 100);
                Global.TapSensitivity[slot] = (byte)Math.Clamp(tp.TapSensitivity, 0, 255);
                Global.DoubleTap[slot] = tp.DoubleTap;
                Global.TrackballMode[slot] = tp.TrackballEnabled;
                Global.TrackballFriction[slot] = Math.Clamp(tp.TrackballFriction, 0.0, 100.0);
                Global.TouchpadJitterCompensation[slot] = tp.JitterCompensation;
                Global.TouchpadInvert[slot] = Math.Clamp(tp.Invert, 0, 3);
                Global.TouchAbsMouse[slot].maxZoneX = Math.Clamp(tp.AbsMaxZoneX, 10, 100);
                Global.TouchAbsMouse[slot].maxZoneY = Math.Clamp(tp.AbsMaxZoneY, 10, 100);
                Global.TouchAbsMouse[slot].snapToCenter = tp.AbsSnapCenter;
                var ts = Global.GetTouchMouseStickInfo(slot);
                ts.deadZone = Math.Clamp(tp.MouseStickDeadZone, 0, 100);
                ts.maxZone = Math.Clamp(tp.MouseStickMaxZone, 10, 100);
                ts.antiDeadX = Math.Clamp(tp.MouseStickAntiDeadX, 0.0, 1.0);
                ts.antiDeadY = Math.Clamp(tp.MouseStickAntiDeadY, 0.0, 1.0);
            }
            if (dto.Gyro != null)
            {
                var gy = dto.Gyro;
                if (Enum.TryParse<GyroOutMode>(gy.OutMode, true, out var gmode))
                    Global.GyroOutputMode[slot] = gmode;
                Global.GyroSensitivity[slot] = Math.Clamp(gy.Sensitivity, 1, 1000);
                Global.GyroSensVerticalScale[slot] = Math.Clamp(gy.VerticalScale, 1, 500);
                Global.GyroInvert[slot] = Math.Clamp(gy.Invert, 0, 3);
                Global.SetGyroMouseDeadZone(slot, Math.Clamp(gy.DeadZone, 0, 100), _service);
                Global.GyroTriggerTurns[slot] = gy.TriggerTurns;
                Global.SATriggers[slot] = string.IsNullOrWhiteSpace(gy.Triggers) ? "-1" : gy.Triggers;
                Global.GyroMouseHorizontalAxis[slot] = Math.Clamp(gy.MouseHorizontalAxis, 0, 1);
                var gm = Global.GyroMouseInfo[slot];
                gm.enableSmoothing = gy.SmoothingEnabled;
                if (Enum.TryParse<GyroMouseInfo.SmoothingMethod>(gy.SmoothingMethod, true, out var sm))
                    gm.smoothingMethod = sm;
                gm.MinCutoff = Math.Clamp(gy.OneEuroMinCutoff, 0.01, 20.0);
                gm.Beta = Math.Clamp(gy.OneEuroBeta, 0.0, 10.0);
                gm.smoothingWeight = Math.Clamp(gy.SmoothingWeight, 0.0, 1.0);
                var gs = Global.GetGyroMouseStickInfo(slot);
                gs.deadZone = Math.Clamp(gy.MouseStickDeadZone, 0, 500);
                gs.maxZone = Math.Clamp(gy.MouseStickMaxZone, 50, 2000);
                gs.vertScale = Math.Clamp(gy.MouseStickVerticalScale, 10, 400);
                var sw = Global.GetGyroSwipeInfo(slot);
                sw.deadzoneX = Math.Clamp(gy.SwipeDeadZoneX, 10, 500);
                sw.deadzoneY = Math.Clamp(gy.SwipeDeadZoneY, 10, 500);
                sw.delayTime = Math.Clamp(gy.SwipeDelayTime, 0, 5000);
                if (Enum.TryParse<SASteeringWheelEmulationAxisType>(gy.SteeringWheelAxis, true, out var swAxis))
                    Global.SASteeringWheelEmulationAxis[slot] = swAxis;
                Global.SASteeringWheelEmulationRange[slot] = Math.Clamp(gy.SteeringWheelRange, 90, 1440);
            }
            if (dto.Advanced != null)
            {
                var adv = dto.Advanced;
                Global.RumbleBoost[slot] = (byte)Math.Clamp(adv.RumbleBoost, 0, 255);
                Global.setRumbleAutostopTime(slot, Math.Clamp(adv.RumbleAutostopTime, 0, 60000));
                if (Enum.TryParse<DualSenseDevice.RumbleEmulationMode>(adv.DualSenseRumbleMode, true, out var rmode))
                    Global.DualSenseRumbleEmulationMode[slot] = rmode;
                Global.BTPollRate[slot] = Math.Clamp(adv.BtPollRate, 0, 16);
                Global.IdleDisconnectTimeout[slot] = Math.Clamp(adv.IdleDisconnectTimeout, 0, 3600);
                Global.DebouncingMs[slot] = Math.Clamp(adv.DebouncingMs, 0, 50);
                Global.DinputOnly[slot] = adv.DinputOnly;
            }

            PersistSlotProfile(slot, active);
            return GetProfileTuning(slot, active);
        }

        private static StickTuningDto BuildStickDto(
            StickDeadZoneInfo mod, bool sqMode, double sqRound,
            StickAntiSnapbackInfo snap, StickOutputSetting outSet,
            double rotationRad, int curveMode, BezierCurve curve)
        {
            var da = outSet.outputSettings.controlSettings.deltaAccelSettings;
            var fl = outSet.outputSettings.flickSettings;
            return new StickTuningDto
            {
                DeadZone = mod.deadZone,
                AntiDeadZone = mod.antiDeadZone,
                MaxZone = mod.maxZone,
                MaxOutput = mod.maxOutput,
                MaxOutputForce = mod.maxOutputForce,
                DeadZoneType = mod.deadzoneType.ToString(),
                VerticalScale = mod.verticalScale,
                Rotation = Math.Round(rotationRad * 180.0 / Math.PI, 1),
                Fuzz = mod.fuzz,
                SquareStick = sqMode,
                SquareRoundness = sqRound,
                AntiSnapback = snap.enabled,
                AntiSnapbackDelta = snap.delta,
                AntiSnapbackTimeout = snap.timeout,
                OuterBindDeadZone = mod.outerBindDeadZone,
                OuterBindInvert = mod.outerBindInvert,
                OutputMode = outSet.mode.ToString(),
                DeltaAccelEnabled = da.enabled,
                DeltaAccelMultiplier = da.multiplier,
                DeltaAccelMinTravel = da.minTravel,
                DeltaAccelMaxTravel = da.maxTravel,
                FlickRealWorldCalibration = fl.realWorldCalibration,
                FlickThreshold = fl.flickThreshold,
                FlickTime = fl.flickTime,
                FlickMinAngle = fl.minAngleThreshold,
                OutCurveMode = curveMode,
                CustomCurve = string.IsNullOrWhiteSpace(curve?.CustomDefinition) ? "0.25, 0.10, 0.25, 1.00" : curve.CustomDefinition,
            };
        }

        private static void ApplyStickDto(
            StickTuningDto dto, StickDeadZoneInfo mod, ref bool sqMode, ref double sqRound,
            StickAntiSnapbackInfo snap, StickOutputSetting outSet,
            out double rotationRad, out int curveMode, BezierCurve curve)
        {
            mod.deadZone = Math.Clamp(dto.DeadZone, 0, 127);
            mod.antiDeadZone = Math.Clamp(dto.AntiDeadZone, 0, 100);
            mod.maxZone = Math.Clamp(dto.MaxZone, 10, 100);
            mod.maxOutput = Math.Clamp(dto.MaxOutput, 10.0, 100.0);
            mod.maxOutputForce = dto.MaxOutputForce;
            if (Enum.TryParse<StickDeadZoneInfo.DeadZoneType>(dto.DeadZoneType, true, out var dzt))
                mod.deadzoneType = dzt;
            mod.verticalScale = Math.Clamp(dto.VerticalScale, 10.0, 200.0);
            rotationRad = Math.Clamp(dto.Rotation, -180.0, 180.0) * Math.PI / 180.0;
            mod.fuzz = Math.Clamp(dto.Fuzz, 0, 100);
            sqMode = dto.SquareStick;
            sqRound = Math.Clamp(dto.SquareRoundness, 1.0, 100.0);
            snap.enabled = dto.AntiSnapback;
            snap.delta = Math.Clamp(dto.AntiSnapbackDelta, 20.0, 255.0);
            snap.timeout = Math.Clamp(dto.AntiSnapbackTimeout, 5, 250);
            mod.outerBindDeadZone = Math.Clamp(dto.OuterBindDeadZone, 5.0, 100.0);
            mod.outerBindInvert = dto.OuterBindInvert;
            if (Enum.TryParse<StickMode>(dto.OutputMode, true, out var sm))
                outSet.mode = sm;
            var da = outSet.outputSettings.controlSettings.deltaAccelSettings;
            da.enabled = dto.DeltaAccelEnabled;
            da.multiplier = Math.Clamp(dto.DeltaAccelMultiplier, 0.1, 20.0);
            da.minTravel = Math.Clamp(dto.DeltaAccelMinTravel, 0.0, 1.0);
            da.maxTravel = Math.Clamp(dto.DeltaAccelMaxTravel, 0.0, 1.0);
            var fl = outSet.outputSettings.flickSettings;
            fl.realWorldCalibration = Math.Clamp(dto.FlickRealWorldCalibration, 0.1, 50.0);
            fl.flickThreshold = Math.Clamp(dto.FlickThreshold, 0.1, 1.0);
            fl.flickTime = Math.Clamp(dto.FlickTime, 0.01, 1.0);
            fl.minAngleThreshold = Math.Clamp(dto.FlickMinAngle, 0.0, 45.0);
            curveMode = Math.Clamp(dto.OutCurveMode, 0, 5);
            if (!string.IsNullOrWhiteSpace(dto.CustomCurve) && curve != null)
            {
                curve.CustomDefinition = dto.CustomCurve.Trim();
                curve.InitBezierCurve(curve.CustomDefinition, BezierCurve.AxisType.LSRS);
            }
        }

        private static TriggerTuningDto BuildTriggerDto(
            TriggerDeadZoneZInfo mod, TriggerOutputSettings outSet,
            double sens, int curveMode, BezierCurve curve)
        {
            return new TriggerTuningDto
            {
                DeadZone = mod.deadZone,
                AntiDeadZone = mod.antiDeadZone,
                MaxZone = mod.maxZone,
                MaxOutput = mod.maxOutput,
                Sensitivity = sens,
                OutCurveMode = curveMode,
                CustomCurve = string.IsNullOrWhiteSpace(curve?.CustomDefinition) ? "0.25, 0.10, 0.25, 1.00" : curve.CustomDefinition,
                HipFireMs = outSet.hipFireMS,
                TwoStageMode = outSet.twoStageMode.ToString(),
            };
        }

        private static void ApplyTriggerDto(
            TriggerTuningDto dto, TriggerDeadZoneZInfo mod, TriggerOutputSettings outSet,
            out double sens, out int curveMode, BezierCurve curve)
        {
            mod.DeadZone = (byte)Math.Clamp(dto.DeadZone, 0, 255);
            mod.antiDeadZone = Math.Clamp(dto.AntiDeadZone, 0, 100);
            mod.MaxZone = Math.Clamp(dto.MaxZone, 10, 100);
            mod.MaxOutput = Math.Clamp(dto.MaxOutput, 10.0, 100.0);
            sens = Math.Clamp(dto.Sensitivity, 0.1, 10.0);
            curveMode = Math.Clamp(dto.OutCurveMode, 0, 5);
            if (!string.IsNullOrWhiteSpace(dto.CustomCurve) && curve != null)
            {
                curve.CustomDefinition = dto.CustomCurve.Trim();
                curve.InitBezierCurve(curve.CustomDefinition, BezierCurve.AxisType.L2R2);
            }
            outSet.hipFireMS = Math.Clamp(dto.HipFireMs, 10, 1000);
            if (Enum.TryParse<TwoStageTriggerMode>(dto.TwoStageMode, true, out var tsm))
                outSet.TwoStageMode = tsm;
        }
    }
}
