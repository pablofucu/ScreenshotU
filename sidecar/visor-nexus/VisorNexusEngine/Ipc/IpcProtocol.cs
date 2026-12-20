// JSON-RPC 2.0 + Event Push protocol types for VisorNexusEngine Named Pipe IPC.
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace VisorNexusEngine.Ipc
{
    public static class IpcJson
    {
        public static readonly JsonSerializerOptions Options = new()
        {
            PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
            DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
            WriteIndented = false
        };
    }

    public sealed class RpcRequest
    {
        [JsonPropertyName("id")]
        public JsonElement? Id { get; set; }

        [JsonPropertyName("method")]
        public string Method { get; set; } = "";

        [JsonPropertyName("params")]
        public JsonElement? Params { get; set; }
    }

    public sealed class RpcResponse
    {
        [JsonPropertyName("id")]
        public JsonElement? Id { get; set; }

        [JsonPropertyName("result")]
        public object Result { get; set; }

        [JsonPropertyName("error")]
        public RpcError Error { get; set; }
    }

    public sealed class RpcError
    {
        [JsonPropertyName("code")]
        public int Code { get; set; }

        [JsonPropertyName("message")]
        public string Message { get; set; } = "";
    }

    public sealed class EventEnvelope
    {
        [JsonPropertyName("event")]
        public string Event { get; set; } = "";

        [JsonPropertyName("ts")]
        public long Ts { get; set; }

        [JsonPropertyName("data")]
        public object Data { get; set; }
    }

    public sealed class EngineStatusDto
    {
        public string EngineVersion { get; set; } = "1.0.2";
        public int Pid { get; set; }
        public long UptimeMs { get; set; }
        public bool Running { get; set; }
        public string DataDir { get; set; } = "";
        public bool ViiperReady { get; set; }
        public string ViiperStatus { get; set; } = "";
        public int ControllerCount { get; set; }
        public string LastError { get; set; }
    }

    public sealed class ControllerInfoDto
    {
        public int Slot { get; set; }
        public string DisplayName { get; set; } = "";
        public string DeviceType { get; set; } = "";
        public string Mac { get; set; } = "";
        public string ConnectionType { get; set; } = "";
        public int Battery { get; set; }
        public int BatterySteps { get; set; }
        public string BatteryBand { get; set; } = "";
        public bool Charging { get; set; }
        public bool BatteryFull { get; set; }
        public bool IsExclusive { get; set; }
        public bool IsDualSense { get; set; }
        public string ActiveProfile { get; set; } = "";
        public string LinkedProfile { get; set; } = "";
        public string OutputType { get; set; } = "";
        public string LightbarHex { get; set; } = "";
        public double LatencyMs { get; set; }
        public double PollRateHz { get; set; }
        public string[] FeedbackLanes { get; set; } = Array.Empty<string>();
    }

    public sealed class OutputSlotDto
    {
        public int Index { get; set; }
        public bool Attached { get; set; }
        public string ReserveStatus { get; set; } = "Dynamic";
        public string PermanentType { get; set; } = "X360";
        public string CurrentType { get; set; } = "None";
        public bool InputBound { get; set; }
        public int InputSlot { get; set; } = -1;
        public string InputDisplayName { get; set; } = "";
        public int XInputIndex { get; set; } = -1;
    }

    public sealed class DeviceFamilyOptionsDto
    {
        public bool DualSenseEnabled { get; set; } = true;
        public bool Ds4Enabled { get; set; } = true;
        public bool SwitchProEnabled { get; set; } = true;
        public bool JoyConEnabled { get; set; } = true;
        public bool Ds3Enabled { get; set; } = false;
        public bool SunshineBridgeEnabled { get; set; } = false;
        public bool DisconnectBtAtStop { get; set; } = false;
        public bool QuickCharge { get; set; } = false;
    }

    public sealed class LightbarRgbDto
    {
        public byte R { get; set; }
        public byte G { get; set; }
        public byte B { get; set; }
    }

    public sealed class LightbarMacroStepDto
    {
        public byte R { get; set; }
        public byte G { get; set; }
        public byte B { get; set; }
        public int DurationMs { get; set; } = 900;
    }

    public sealed class LightbarNightModeDto
    {
        public bool Enabled { get; set; } = false;
        public bool FollowWindowsNightLight { get; set; } = false;
        public int StartHour { get; set; } = 22;
        public int EndHour { get; set; } = 8;
        public int MaxBrightness { get; set; } = 25;
        public bool CapFlashes { get; set; } = true;
    }

    public sealed class LightbarSyncOutDto
    {
        public bool Enabled { get; set; } = false;
        public bool OpenRgbEnabled { get; set; } = false;
        public string OpenRgbHost { get; set; } = "127.0.0.1";
        public int OpenRgbPort { get; set; } = 6742;
        public bool WledEnabled { get; set; } = false;
        public string WledHost { get; set; } = "";
        public int WledUdpPort { get; set; } = 21324;
        public bool DynamicLightingEnabled { get; set; } = false;
    }

    public sealed class LightbarFlashFilterDto
    {
        public bool Captures { get; set; } = true;
        public bool Achievements { get; set; } = true;
        public bool Battery { get; set; } = true;
        public bool System { get; set; } = true;
        public bool Recording { get; set; } = true;
        public bool AllowOverPassthru { get; set; } = true;
    }

    public sealed class LightbarGameOverrideDto
    {
        public string Mode { get; set; } = "";
        public byte? R { get; set; }
        public byte? G { get; set; }
        public byte? B { get; set; }
        public bool? AllowFlashes { get; set; }
    }

    public sealed class LightbarRuntimeStateDto
    {
        public bool? VisorWindowOpen { get; set; }
        public bool? QuickMenuOpen { get; set; }
        public bool? RecordingActive { get; set; }
        public bool? DndActive { get; set; }
        public string ActiveGameId { get; set; }
        public bool ClearActiveGame { get; set; }
        public LightbarGameOverrideDto GameOverride { get; set; }
    }

    public sealed class LightbarSlotCapabilitiesDto
    {
        public bool Rgb { get; set; }
        public bool PlayerLeds { get; set; }
        public bool PlayerLedBrightness { get; set; }
        public bool MuteLed { get; set; }
        public bool HomeLed { get; set; }
    }

    public sealed class LightbarSlotStatusDto
    {
        public int Slot { get; set; }
        public string DeviceType { get; set; } = "other";
        public string Transport { get; set; } = "usb";
        public int Battery { get; set; }
        public bool Charging { get; set; }
        public string Owner { get; set; } = "visor";
        public string CurrentHex { get; set; } = "#000000";
        public LightbarSlotCapabilitiesDto Capabilities { get; set; } = new();
    }

    public sealed class LightbarStatusDto
    {
        public bool DndActive { get; set; }
        public bool NightModeActive { get; set; }
        public string ActiveGameId { get; set; }
        public List<LightbarSlotStatusDto> Slots { get; set; } = new();
    }

    public sealed class LightbarConfigDto
    {
        public string Mode { get; set; } = "harmony";
        public string Context { get; set; } = "home";
        public byte R { get; set; } = 0;
        public byte G { get; set; } = 168;
        public byte B { get; set; } = 255;
        public double Speed { get; set; } = 1.0;
        public int Brightness { get; set; } = 100;
        public string HarmonySpread { get; set; } = "balanced";
        public string ReactiveColorSource { get; set; } = "atmos";
        public string AudioColorSource { get; set; } = "atmos";
        public LightbarRgbDto InputAccentRgb { get; set; } = new() { R = 255, G = 60, B = 30 };
        public bool MacroSmooth { get; set; } = true;
        public List<LightbarMacroStepDto> MacroSteps { get; set; } = CreateDefaultMacroSteps();
        public int WhiteWarmth { get; set; } = 0;
        public string PlayerLedMode { get; set; } = "profile";
        public string PlayerLedBrightness { get; set; } = "auto";
        public string MuteLedMode { get; set; } = "visor";
        public string HomeLedMode { get; set; } = "visor";
        public string MultiPadPolicy { get; set; } = "sync";
        public bool PhotosensitiveSafe { get; set; } = false;
        public bool VisorWindowOpen { get; set; } = true;
        public LightbarNightModeDto NightMode { get; set; } = new();
        public LightbarFlashFilterDto Flashes { get; set; } = new();
        public LightbarSyncOutDto SyncOut { get; set; } = new();

        public static List<LightbarMacroStepDto> CreateDefaultMacroSteps() => new()
        {
            new() { R = 0, G = 180, B = 255, DurationMs = 900 },
            new() { R = 168, G = 85, B = 247, DurationMs = 900 },
            new() { R = 250, G = 204, B = 21, DurationMs = 900 },
        };
    }

    public sealed class QuickSwitchConfigDto
    {
        public bool SwipeProfiles { get; set; } = true;
        public string[] Whitelist { get; set; } = Array.Empty<string>();
        public bool MuteToggleEnabled { get; set; }
        public string MuteProfileA { get; set; } = "Default";
        public string MuteProfileB { get; set; } = "Visor-Lectura";
    }

    public sealed class TriggerSideDto
    {
        public string Mode { get; set; } = "Weapon";
        public int StartPercent { get; set; } = 20;
        public int WallPercent { get; set; } = 60;
        public int ForcePercent { get; set; } = 85;
    }

    public sealed class TriggerLabDto
    {
        public int Slot { get; set; }
        public bool Enabled { get; set; }
        public bool Linked { get; set; } = true;
        public bool LeftActive { get; set; }
        public bool RightActive { get; set; }
        public bool LeftGameRumble { get; set; }
        public bool RightGameRumble { get; set; }
        public string PresetId { get; set; } = "off";
        public TriggerSideDto Left { get; set; } = new();
        public TriggerSideDto Right { get; set; } = new();
        public bool IsDualSenseEdge { get; set; }
    }

    public sealed class AudioHapticsDto
    {
        public int Slot { get; set; }
        public bool Enabled { get; set; }
        public string Mode { get; set; } = "Mix";
        public string Source { get; set; } = "SystemAudio";
        public bool AutoGameDetection { get; set; } = true;
        public int ProcessId { get; set; }
        public int GainPercent { get; set; } = 100;
        public int LeftStrengthPercent { get; set; } = 100;
        public int RightStrengthPercent { get; set; } = 100;
        public int Balance { get; set; }
        public string BassFocus { get; set; } = "Balanced";
        public string Response { get; set; } = "Balanced";
        public bool StreamToSpeaker { get; set; }
        public bool HeadsetOnly { get; set; }
        public string RuntimeMessage { get; set; } = "";
    }

    public sealed class ProfileSummaryDto
    {
        public string Name { get; set; } = "";
        public string Path { get; set; } = "";
    }

    public sealed class DriverSetupStatusDto
    {
        public bool ViiperInstalled { get; set; }
        public bool ViiperVerified { get; set; }
        public string ViiperVersion { get; set; } = "";
        public bool ViiperRunning { get; set; }
        public string ViiperPath { get; set; } = "";
        public string ViiperMessage { get; set; } = "";

        public bool UsbipInstalled { get; set; }
        public string UsbipVersion { get; set; } = "";
        public bool UsbipReady { get; set; }
        public bool UsbipRebootRequired { get; set; }
        public string UsbipMessage { get; set; } = "";

        public bool CitrixConflict { get; set; }
        public string CitrixMessage { get; set; } = "";

        public bool HidHideInstalled { get; set; }
        public bool HidHideActive { get; set; }
        public bool HidHideWhitelistReady { get; set; }
        public bool HidePhysicalEnabled { get; set; }
        public bool ReclaimSteamInput { get; set; }
        public bool SteamRunning { get; set; }

        public bool FakerInputInstalled { get; set; }
        public string FakerInputVersion { get; set; } = "";

        public bool CheckpointPending { get; set; }
        public bool RestartRequired { get; set; }
        public string CheckpointComponent { get; set; } = "";
        public string CheckpointStage { get; set; } = "";

        public bool IsAdmin { get; set; }
        public bool SetupRunning { get; set; }
        public bool Ready { get; set; }
        public string DisplayText { get; set; } = "";
        public string SetupLogPath { get; set; } = "";
    }

    public sealed class SetupActionResultDto
    {
        public bool Ok { get; set; }
        public bool Ready { get; set; }
        public bool RestartRequired { get; set; }
        public string Message { get; set; } = "";
        public DriverSetupStatusDto Status { get; set; }
    }

    public sealed class SteamReclaimResultDto
    {
        public bool Ok { get; set; }
        public int ReclaimedCount { get; set; }
        public bool RequiresAdmin { get; set; }
        public bool SteamRunning { get; set; }
        public string Message { get; set; } = "";
    }

    public sealed class SetupLogDto
    {
        public string Path { get; set; } = "";
        public bool Exists { get; set; }
        public string Content { get; set; } = "";
    }

    public sealed class NativeSessionStatusDto
    {
        public bool Active { get; set; }
        public string Mode { get; set; } = "idle";
        public string GameId { get; set; } = "";
        public string GameName { get; set; } = "";
        public string BtPolicy { get; set; } = "nativeOnly";
        public int[] ReleasedSlots { get; set; } = Array.Empty<int>();
        public bool HidHideInstalled { get; set; }
        public bool HidHideActive { get; set; }
        public bool HidHideWasActive { get; set; }
        public bool DualSenseConnected { get; set; }
        public string DualSenseModel { get; set; } = "";
        public string ConnectionType { get; set; } = "None";
        public bool RecoveredPending { get; set; }
        public string Message { get; set; } = "";
    }
}
