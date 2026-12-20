// Headless host wrapping DS4Windows Nexus ControlService, Global BackingStore,
// ProfileList, and event hooks for the IPC dispatcher.
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using DS4Windows;
using DS4Windows.InputDevices;
using DS4WinWPF;
using DS4WinWPF.DS4Control;
using DS4WinWPF.DS4Forms;

namespace VisorNexusEngine.Ipc
{
    public sealed partial class NexusEngineHost : IDisposable
    {
        private readonly object _lifecycleLock = new();
        private readonly Stopwatch _uptime = Stopwatch.StartNew();
        private readonly Action<string, object> _emitEvent;
        private readonly HashSet<string> _subscriptions = new(StringComparer.OrdinalIgnoreCase) { "status", "controllers", "setup", "native", "visor-toggle-window", "mute-poweroff", "profile-switched" };
        private readonly object _subLock = new();
        private readonly object _nativeLock = new();

        private ControlService _service;
        private ProfileList _profiles;
        private LightbarEffectsEngine _lightbar;
        private QuickSwitchConfigDto _quickSwitch = new();
        private string _dataDir = "";
        private string _lastError;
        private bool _initialized;
        private bool _disposed;
        private Timer _pollTimer;
        private int _pollBusy;
        private string _lastHidFingerprint = "";
        private int _hotplugGraceTicks;
        private int _idleHotplugTicks;
        private string _lastControllersJson = "";
        private readonly bool[] _slotSeen = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly bool[] _slotWasCharging = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly bool[] _slotLowBatAlerted = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly bool[] _slotFullBatAlerted = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
        private Timer _muteTimer;
        private readonly long[] _muteDownMs = new long[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly bool[] _muteLongFired = new bool[Global.MAX_DS4_CONTROLLER_COUNT];
        private readonly long[] _lastSwipeMs = new long[Global.MAX_DS4_CONTROLLER_COUNT];
        private bool _visorWindowOpen = true;
        private bool _visorMinimizedMouseActive;
        private readonly Dictionary<int, string> _preMinimizeProfiles = new();
        private NativeRestoreCheckpoint _nativeSession;
        private IDisposable _activeTriggerPreview;
        private IDisposable _activeHapticsPreview;
        private IDisposable _activeRumblePreview;
        private readonly long[] _rumbleGen = new long[Global.MAX_DS4_CONTROLLER_COUNT];

        private sealed class NativeRestoreCheckpoint
        {
            public string GameId { get; set; } = "";
            public string GameName { get; set; } = "";
            public string Mode { get; set; } = "native";
            public string BtPolicy { get; set; } = "nativeOnly";
            public bool HidHideWasActive { get; set; }
            public bool HidHideDisabledGlobally { get; set; }
            public List<string> RemovedBlacklist { get; set; } = new();
            public List<int> ReleasedSlots { get; set; } = new();
            public Dictionary<int, string> PreviousOutTypes { get; set; } = new();
            public Dictionary<int, string> PreviousProfiles { get; set; } = new();
            public Dictionary<int, bool> PreviousTriggersEnabled { get; set; } = new();
            public Dictionary<int, bool> PreviousHapticsEnabled { get; set; } = new();
            public bool StartedDsxServer { get; set; }
            public bool StartedDsuServer { get; set; }
            public string TargetProfileName { get; set; } = "";
            public bool? SessionAudioHapticsEnabled { get; set; }
            public int? SessionAudioHapticsGain { get; set; }
            public bool? SessionTriggersEnabled { get; set; }
            public string SessionAudioEndpointId { get; set; } = "";
            public long TimestampMs { get; set; }
        }

        public NexusEngineHost(Action<string, object> emitEvent)
        {
            _emitEvent = emitEvent ?? ((_, _) => { });
        }

        public bool IsRunning => _service?.running == true;

        public void Initialize(string dataDir)
        {
            lock (_lifecycleLock)
            {
                if (_initialized) return;

                _dataDir = string.IsNullOrWhiteSpace(dataDir)
                    ? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "VisorCapturas", "nexus")
                    : Path.GetFullPath(dataDir);

                Directory.CreateDirectory(_dataDir);
                Directory.CreateDirectory(Path.Combine(_dataDir, "Profiles"));

                // Wire headless UI sinks to IPC events.
                System.Windows.MessageBox.OnHeadlessMessage = (title, msg, icon) =>
                    EmitIfSubscribed("logs", new { level = icon == System.Windows.MessageBoxImage.Error ? "error" : "warn", message = $"{title}: {msg}" });

                NexusMessageWindow.OnNotice = (title, msg, logPath) =>
                    EmitIfSubscribed("logs", new { level = "info", message = $"{title}: {msg}", logPath });

                ViiperSetupProgress.OnProgress = stage =>
                    EmitIfSubscribed("setup", new { stage });

                PortableRepairProgress.OnProgress = stage =>
                    EmitIfSubscribed("setup", new { stage });

                // Direct BackingStore to our isolated Visor data directory (updates appdatapath + m_Config paths).
                Global.SaveWhere(_dataDir);
                ApplyPendingMaintenanceAtStartup();
                string configFile = Path.Combine(_dataDir, "Profiles.xml");

                if (!File.Exists(configFile))
                {
                    Global.DeviceOptions.DualSenseOpts.Enabled = true;
                    Global.DeviceOptions.DS4DeviceOpts.Enabled = true;
                    Global.DeviceOptions.SwitchProDeviceOpts.Enabled = true;
                    Global.DeviceOptions.JoyConDeviceOpts.Enabled = true;
                    Global.Save();
                }
                else
                {
                    Global.Load();
                }

                // Ensure Default + category preset profiles exist.
                string defaultProfile = Path.Combine(Global.appdatapath, "Profiles", "Default.xml");
                if (!File.Exists(defaultProfile))
                {
                    Global.SaveAsNewProfile(0, "Default");
                }
                EnsureBuiltInCategoryProfiles();

                // Ensure every controller slot has a valid default profile assigned.
                // Without this, ControlService.PrepareConnectedInputControllerAtSlot fails LoadProfile("")
                // and skips virtual output, On_Report hooks, lightbar updates, triggers, and Audio Haptics.
                bool profilePathsUpdated = false;
                for (int i = 0; i < Global.MAX_DS4_CONTROLLER_COUNT && i < Global.ProfilePath.Length; i++)
                {
                    if (string.IsNullOrWhiteSpace(Global.ProfilePath[i]))
                    {
                        Global.ProfilePath[i] = "Default";
                        profilePathsUpdated = true;
                    }
                    if (i < Global.OlderProfilePath.Length && string.IsNullOrWhiteSpace(Global.OlderProfilePath[i]))
                    {
                        Global.OlderProfilePath[i] = Global.ProfilePath[i];
                        profilePathsUpdated = true;
                    }
                }
                if (profilePathsUpdated)
                {
                    Global.Save();
                }

                Global.LoadActions();
                Global.LoadLinkedProfiles();

                _profiles = new ProfileList();
                _profiles.Refresh();

                AppLogger.GuiLog += (_, args) =>
                {
                    RecordLogEntry(args.Data ?? "", args.Warning, args.Time);
                    EmitIfSubscribed("logs", new
                    {
                        level = args.Warning ? "warn" : "info",
                        message = args.Data ?? "",
                        time = args.Time.ToString("O")
                    });
                };

                _service = new ControlService(new ArgumentParser());
                App.rootHub = _service;
                DS4Windows.Program.rootHub = _service;
                _lightbar = new LightbarEffectsEngine(() => _service, GetActiveProfileIndex);

                _service.Debug += (_, args) =>
                {
                    RecordLogEntry(args.Data ?? "", args.Warning, args.Time);
                    EmitIfSubscribed("logs", new
                    {
                        level = args.Warning ? "warn" : "info",
                        message = args.Data ?? "",
                        time = args.Time.ToString("O")
                    });
                };

                // Ensure HidHide whitelists both VisorNexusEngine and the host Visor app before scanning HID devices.
                try
                {
                    Global.RefreshHidHideInfo();
                    if (Global.hidHideInstalled)
                    {
                        _service.CheckHidHidePresence();
                        string hostExe = Alia5SetupResume.ResumeExecutablePath;
                        if (!string.IsNullOrWhiteSpace(hostExe) && File.Exists(hostExe))
                        {
                            _service.CheckHidHidePresence(hostExe, "Visor de capturas", AddExe: true);
                        }
                    }
                }
                catch { }

                _service.ServiceStarted += (_, _) =>
                {
                    _lightbar?.RefreshNow(initialDelay: true);
                    EmitIfSubscribed("status", GetStatus());
                    EmitControllersSnapshot(force: true);
                };
                _service.PreServiceStop += (_, _) =>
                {
                    EmitIfSubscribed("status", GetStatus());
                };
                _service.ServiceStopped += (_, _) =>
                {
                    EmitIfSubscribed("status", GetStatus());
                    EmitControllersSnapshot(force: true);
                };
                _service.HotplugController += (_, _, _) =>
                {
                    _hotplugGraceTicks = 0;
                    _idleHotplugTicks = 0;
                    ReapplyActiveSessionOnHotplug();
                    _lightbar?.RefreshNow(initialDelay: true);
                    EmitControllersSnapshot(force: true);
                    EmitIfSubscribed("status", GetStatus());
                };
                _service.RemovedController += (_, _, _) =>
                {
                    // Tras apagarse/desconectarse (p.ej. bateria agotada o cambio BT->USB),
                    // forzamos varios reintentos de hotplug y limpiamos la huella HID para
                    // detectar el mando en cuanto vuelva por USB o Bluetooth.
                    _lastHidFingerprint = "";
                    _idleHotplugTicks = 0;
                    if (_hotplugGraceTicks < 5) _hotplugGraceTicks = 5;
                    EmitControllersSnapshot(force: true);
                    EmitIfSubscribed("status", GetStatus());
                };

                // Discrete 2-second status + headless hotplug check (USB & Bluetooth HID arrivals).
                _pollTimer = new Timer(_ =>
                {
                    if (_disposed || _service?.running != true) return;
                    if (Interlocked.CompareExchange(ref _pollBusy, 1, 0) != 0) return;
                    try
                    {
                        int activeCount = ListControllers().Count;
                        string hidFp = GetHidInterfaceFingerprint();
                        bool hidChanged = !string.Equals(hidFp, _lastHidFingerprint, StringComparison.Ordinal);
                        if (hidChanged && _hotplugGraceTicks < 4)
                        {
                            // Un cambio HID (p.ej. enchufar USB a cargar mientras el viejo BT se apaga
                            // o Windows termina de enumerar el endpoint) merece varios reintentos seguidos.
                            _hotplugGraceTicks = 4;
                        }

                        bool graceRetry = false;
                        bool idleBtPoll = false;
                        if (activeCount == 0)
                        {
                            if (_hotplugGraceTicks > 0)
                            {
                                graceRetry = true;
                                _hotplugGraceTicks--;
                            }
                            else
                            {
                                // Windows mantiene a menudo la interfaz HID Bluetooth presente tras
                                // apagarse el mando, por lo que el fingerprint no cambia al reconectar.
                                // Sondeo de respaldo cada 6 s mientras no haya ningun mando conectado.
                                _idleHotplugTicks++;
                                if (_idleHotplugTicks >= 3)
                                {
                                    _idleHotplugTicks = 0;
                                    idleBtPoll = true;
                                }
                            }
                        }
                        else
                        {
                            _idleHotplugTicks = 0;
                            if (_hotplugGraceTicks > 0)
                            {
                                graceRetry = true;
                                _hotplugGraceTicks--;
                            }
                        }

                        if ((hidChanged || graceRetry || idleBtPoll) && Monitor.TryEnter(_lifecycleLock))
                        {
                            try
                            {
                                _lastHidFingerprint = hidFp;
                                if (!_disposed && _service?.running == true)
                                {
                                    _service.HotPlug();
                                }
                            }
                            catch { }
                            finally
                            {
                                Monitor.Exit(_lifecycleLock);
                            }
                        }
                        EmitControllersSnapshot(force: false);
                        CheckBatteryAndChargingFlashes();
                    }
                    finally
                    {
                        Interlocked.Exchange(ref _pollBusy, 0);
                    }
                }, null, TimeSpan.FromSeconds(2), TimeSpan.FromSeconds(2));

                // 40 ms DualSense Mute button monitor (short press: toggle Visor window; long press >= 1.5s: power off BT controller).
                _muteTimer = new Timer(_ => PollMuteButtonForVisor(), null, TimeSpan.FromMilliseconds(200), TimeSpan.FromMilliseconds(40));

                _initialized = true;
            }
        }

        public EngineStatusDto GetStatus()
        {
            bool viiperReady = false;
            string viiperStatus = "";
            try
            {
                var probe = ViiperSetupManager.GetStatus(tryStartServer: false);
                viiperReady = probe.Ready;
                viiperStatus = probe.DisplayText ?? "";
            }
            catch (Exception ex)
            {
                viiperStatus = ex.Message;
            }

            return new EngineStatusDto
            {
                EngineVersion = "1.0.2",
                Pid = Environment.ProcessId,
                UptimeMs = _uptime.ElapsedMilliseconds,
                Running = IsRunning,
                DataDir = _dataDir,
                ViiperReady = viiperReady,
                ViiperStatus = viiperStatus,
                ControllerCount = ListControllers().Count,
                LastError = _lastError
            };
        }

        public EngineStatusDto StartEngine()
        {
            lock (_lifecycleLock)
            {
                if (_service == null) throw new InvalidOperationException("Engine host not initialized.");
                if (!_service.running)
                {
                    _lastError = null;
                    try
                    {
                        // Ensure VIIPER backend server is running before ControlService plugs virtual slots.
                        try { ViiperSetupManager.GetStatus(tryStartServer: true); } catch { }

                        bool ok = _service.Start(showlog: true);
                        if (!ok && !_service.running)
                        {
                            _lastError = "ControlService.Start returned false.";
                        }
                        else
                        {
                            _lastHidFingerprint = GetHidInterfaceFingerprint();
                            _hotplugGraceTicks = 2;
                        }
                    }
                    catch (Exception ex)
                    {
                        _lastError = ex.Message;
                        throw;
                    }
                }
                var st = GetStatus();
                EmitIfSubscribed("status", st);
                EmitControllersSnapshot(force: true);
                return st;
            }
        }

        public EngineStatusDto StopEngine(bool immediateUnplug = false)
        {
            lock (_lifecycleLock)
            {
                if (_service != null && _service.running)
                {
                    _service.Stop(showlog: true, immediateUnplug: immediateUnplug);
                }
                var st = GetStatus();
                EmitIfSubscribed("status", st);
                EmitControllersSnapshot(force: true);
                return st;
            }
        }

        public EngineStatusDto RestartEngine()
        {
            StopEngine(immediateUnplug: false);
            return StartEngine();
        }

        private long _lastManualRescanMs;

        /// <summary>
        /// Triggers ControlService.HotPlug() if the engine is running, rate-limited to at most once per second.
        /// </summary>
        public void RescanIfRunning()
        {
            if (_disposed || _service?.running != true) return;
            long now = _uptime.ElapsedMilliseconds;
            long prev = Interlocked.Read(ref _lastManualRescanMs);
            if (now - prev < 1000) return;
            if (Interlocked.CompareExchange(ref _lastManualRescanMs, now, prev) != prev) return;
            if (!Monitor.TryEnter(_lifecycleLock)) return;
            try
            {
                if (!_disposed && _service?.running == true)
                {
                    _lastHidFingerprint = GetHidInterfaceFingerprint();
                    _service.HotPlug();
                }
            }
            catch { }
            finally
            {
                Monitor.Exit(_lifecycleLock);
            }
        }

        public List<ControllerInfoDto> ListControllers()
        {
            var list = new List<ControllerInfoDto>();
            var svc = _service;
            if (svc == null) return list;

            var ctrls = svc.DS4Controllers;
            if (ctrls == null) return list;

            for (int i = 0; i < ctrls.Length; i++)
            {
                DS4Device dev = ctrls[i];
                if (dev == null || dev.IsRemoving || dev.IsRemoved) continue;

                string profileName = i < Global.ProfilePath.Length ? (Global.ProfilePath[i] ?? "") : "";
                string outType = i < Global.OutContType.Length ? Global.OutContType[i].ToString() : "";
                string hex = "";
                if (i < Global.LightbarSettingsInfo.Length)
                {
                    var ls = Global.LightbarSettingsInfo[i].ds4winSettings;
                    var c = ls.useCustomLed ? ls.m_CustomLed : ls.m_Led;
                    hex = $"#{c.red:X2}{c.green:X2}{c.blue:X2}";
                }

                string devTypeStr = dev.DeviceType.ToString();
                bool isDualSense = devTypeStr.Contains("DualSense", StringComparison.OrdinalIgnoreCase);
                bool isSwitch2 = devTypeStr.Contains("Switch2", StringComparison.OrdinalIgnoreCase)
                    || devTypeStr.Contains("JoyCon2", StringComparison.OrdinalIgnoreCase);
                bool isDs4 = devTypeStr.Contains("DS4", StringComparison.OrdinalIgnoreCase);

                int bat = Math.Clamp(dev.getBattery(), 0, 100);
                int batSteps = isDualSense ? 9 : isDs4 ? 10 : isSwitch2 ? 3 : 0;
                string batBand = "";
                if (isSwitch2)
                {
                    batBand = bat >= 66 ? "Alto" : bat >= 33 ? "Medio" : "Bajo";
                }

                string mac = dev.getMacAddress() ?? "";
                string linked = "";
                if (!string.IsNullOrWhiteSpace(mac) && Global.containsLinkedProfile(mac))
                {
                    linked = Global.getLinkedProfile(mac) ?? "";
                }

                double lat = Math.Round(dev.Latency, 2);
                double pollHz = lat > 0.05 ? Math.Round(1000.0 / lat, 0) : 0;

                var lanes = new List<string> { "Rumble" };
                if (isDualSense || isDs4) lanes.Add("Lightbar");
                if (isDualSense)
                {
                    lanes.Add("Triggers");
                    lanes.Add("AudioHaptics");
                }

                list.Add(new ControllerInfoDto
                {
                    Slot = i,
                    DisplayName = dev.DisplayName ?? devTypeStr,
                    DeviceType = devTypeStr,
                    Mac = mac,
                    ConnectionType = dev.getConnectionType().ToString(),
                    Battery = bat,
                    BatterySteps = batSteps,
                    BatteryBand = batBand,
                    Charging = dev.isCharging(),
                    BatteryFull = bat >= 100 && !dev.isCharging(),
                    IsExclusive = dev.isExclusive(),
                    IsDualSense = isDualSense,
                    ActiveProfile = profileName,
                    LinkedProfile = linked,
                    OutputType = outType,
                    LightbarHex = hex,
                    LatencyMs = lat,
                    PollRateHz = pollHz,
                    FeedbackLanes = lanes.ToArray()
                });
            }

            // Visual priority: DualSense Edge -> DualSense -> DS4 -> Switch -> others
            list.Sort((a, b) =>
            {
                int pa = ControllerSortPriority(a.DeviceType);
                int pb = ControllerSortPriority(b.DeviceType);
                int c = pa.CompareTo(pb);
                return c != 0 ? c : a.Slot.CompareTo(b.Slot);
            });

            return list;
        }

        private static int ControllerSortPriority(string deviceType)
        {
            if (string.IsNullOrEmpty(deviceType)) return 99;
            if (deviceType.Contains("DualSenseEdge", StringComparison.OrdinalIgnoreCase)) return 0;
            if (deviceType.Contains("DualSense", StringComparison.OrdinalIgnoreCase)) return 1;
            if (deviceType.Contains("DS4", StringComparison.OrdinalIgnoreCase)) return 2;
            if (deviceType.Contains("Switch", StringComparison.OrdinalIgnoreCase) || deviceType.Contains("JoyCon", StringComparison.OrdinalIgnoreCase)) return 3;
            return 10;
        }

        public bool DisconnectBluetooth(int slot)
        {
            if (_service == null || !_service.running) return false;
            if (slot < 0 || slot >= _service.DS4Controllers.Length) return false;
            var dev = _service.DS4Controllers[slot];
            if (dev == null || dev.getConnectionType() != ConnectionType.BT) return false;
            bool ok = dev.DisconnectBT(true);
            EmitControllersSnapshot(force: true);
            return ok;
        }

        public bool LinkProfile(int slot, string profileName)
        {
            if (_service == null) return false;
            if (slot < 0 || slot >= _service.DS4Controllers.Length) return false;
            var dev = _service.DS4Controllers[slot];
            string mac = dev?.getMacAddress() ?? "";
            if (string.IsNullOrWhiteSpace(mac)) return false;

            if (string.IsNullOrWhiteSpace(profileName))
            {
                Global.removeLinkedProfile(mac);
            }
            else
            {
                Global.changeLinkedProfile(mac, profileName.Trim());
            }
            Global.SaveLinkedProfiles();
            EmitControllersSnapshot(force: true);
            return true;
        }

        public List<OutputSlotDto> ListOutputSlots()
        {
            var result = new List<OutputSlotDto>();
            var mgr = _service?.OutputslotMan;
            if (mgr == null || mgr.OutputSlots == null) return result;

            int xinputIdx = 0;
            foreach (var s in mgr.OutputSlots)
            {
                if (s == null) continue;
                bool attached = s.CurrentAttachedStatus == OutSlotDevice.AttachedStatus.Attached;
                string curType = s.CurrentType.ToString();
                int xi = -1;
                if (attached && (curType.Equals("X360", StringComparison.OrdinalIgnoreCase) || curType.Equals("ViiperX360", StringComparison.OrdinalIgnoreCase)))
                {
                    xi = xinputIdx++;
                }
                result.Add(new OutputSlotDto
                {
                    Index = s.Index,
                    Attached = attached,
                    ReserveStatus = s.CurrentReserveStatus.ToString(),
                    PermanentType = s.PermanentType.ToString(),
                    CurrentType = curType,
                    InputBound = s.CurrentInputBound == OutSlotDevice.InputBound.Bound,
                    InputSlot = s.InputIndex,
                    InputDisplayName = s.InputDisplayString ?? "",
                    XInputIndex = xi
                });
            }
            return result;
        }

        public List<OutputSlotDto> ConfigureOutputSlot(int index, string reserveStatus, string permanentType, string action)
        {
            var mgr = _service?.OutputslotMan;
            if (mgr == null || mgr.OutputSlots == null) return ListOutputSlots();
            if (index < 0 || index >= mgr.OutputSlots.Length)
                throw new ArgumentOutOfRangeException(nameof(index));

            var slot = mgr.OutputSlots[index];
            if (!string.IsNullOrWhiteSpace(reserveStatus) &&
                Enum.TryParse<OutSlotDevice.ReserveStatus>(reserveStatus, true, out var res))
            {
                slot.CurrentReserveStatus = res;
            }

            if (!string.IsNullOrWhiteSpace(permanentType) &&
                TryParseOutContType(permanentType, out var pt))
            {
                slot.PermanentType = pt;
                if (index < Global.OutContType.Length)
                {
                    Global.OutContType[index] = pt;
                }
            }

            if (string.Equals(action, "plug", StringComparison.OrdinalIgnoreCase))
            {
                if (slot.CurrentAttachedStatus != OutSlotDevice.AttachedStatus.Attached)
                {
                    var outType = slot.PermanentType != OutContType.None ? slot.PermanentType : OutContType.ViiperX360;
                    var outDev = mgr.AllocateController(outType);
                    if (outDev != null)
                    {
                        mgr.DeferredPlugin(outDev, -1, "Virtual", _service.outputDevices, outType, slot);
                    }
                }
            }
            else if (string.Equals(action, "unplug", StringComparison.OrdinalIgnoreCase))
            {
                if (slot.CurrentAttachedStatus == OutSlotDevice.AttachedStatus.Attached && slot.OutputDevice != null)
                {
                    mgr.DeferredRemoval(slot.OutputDevice, slot.InputIndex, _service.outputDevices, immediate: true);
                }
            }

            Global.Save();
            EmitControllersSnapshot(force: true);
            return ListOutputSlots();
        }

        private static bool TryParseOutContType(string raw, out OutContType outType)
        {
            outType = OutContType.ViiperX360;
            if (string.IsNullOrWhiteSpace(raw)) return false;
            switch (raw.Trim().ToLowerInvariant())
            {
                case "x360":
                case "viiperx360":
                case "xbox360":
                case "xbox":
                    outType = OutContType.ViiperX360;
                    return true;
                case "ds4":
                case "viiperds4":
                case "dualshock4":
                    outType = OutContType.ViiperDS4;
                    return true;
                case "dualsense":
                case "viiperdualsense":
                case "ds":
                    outType = OutContType.ViiperDualSense;
                    return true;
                case "dualsenseedge":
                case "viiperdualsenseedge":
                case "edge":
                    outType = OutContType.ViiperDualSenseEdge;
                    return true;
                default:
                    return Enum.TryParse(raw, true, out outType);
            }
        }

        public DeviceFamilyOptionsDto GetDeviceOptions()
        {
            var opts = Global.DeviceOptions;
            return new DeviceFamilyOptionsDto
            {
                DualSenseEnabled = opts.DualSenseOpts.Enabled,
                Ds4Enabled = opts.DS4DeviceOpts.Enabled,
                SwitchProEnabled = opts.SwitchProDeviceOpts.Enabled,
                JoyConEnabled = opts.JoyConDeviceOpts.Enabled,
                Ds3Enabled = opts.DS3DeviceOpts.Enabled,
                SunshineBridgeEnabled = opts.SunshineControllerBridgeEnabled,
                DisconnectBtAtStop = Global.DCBTatStop,
                QuickCharge = Global.QuickCharge
            };
        }

        public DeviceFamilyOptionsDto SetDeviceOptions(DeviceFamilyOptionsDto dto)
        {
            if (dto == null) return GetDeviceOptions();
            var opts = Global.DeviceOptions;
            opts.DualSenseOpts.Enabled = dto.DualSenseEnabled;
            opts.DS4DeviceOpts.Enabled = dto.Ds4Enabled;
            opts.SwitchProDeviceOpts.Enabled = dto.SwitchProEnabled;
            opts.JoyConDeviceOpts.Enabled = dto.JoyConEnabled;
            opts.DS3DeviceOpts.Enabled = dto.Ds3Enabled;
            opts.SunshineControllerBridgeEnabled = dto.SunshineBridgeEnabled;
            Global.DCBTatStop = dto.DisconnectBtAtStop;
            Global.QuickCharge = dto.QuickCharge;
            Global.Save();
            return GetDeviceOptions();
        }

        public List<ProfileSummaryDto> ListProfiles()
        {
            _profiles?.Refresh();
            var result = new List<ProfileSummaryDto>();
            if (_profiles == null) return result;

            foreach (var p in _profiles.ProfileListCol)
            {
                result.Add(new ProfileSummaryDto
                {
                    Name = p.Name,
                    Path = Path.Combine(Global.appdatapath, "Profiles", $"{p.Name}.xml")
                });
            }
            return result;
        }

        private void EnsureBuiltInCategoryProfiles()
        {
            string profilesDir = Path.Combine(Global.appdatapath, "Profiles");
            Directory.CreateDirectory(profilesDir);
            SanitizeLegacyDualSenseSpeakerOutput(profilesDir);
            string defaultXml = Path.Combine(profilesDir, "Default.xml");
            if (!File.Exists(defaultXml)) return;

            string readingPath = Path.Combine(profilesDir, "Visor-Lectura.xml");
            bool seedReading = !File.Exists(readingPath);
            if (!seedReading)
            {
                try
                {
                    string existing = File.ReadAllText(readingPath);
                    // Upgrade legacy untouched clone of Default.xml (created before PYP-8).
                    if (!existing.Contains("LeftMouse", StringComparison.OrdinalIgnoreCase))
                        seedReading = true;
                }
                catch { }
            }
            if (seedReading)
            {
                try
                {
                    File.Copy(defaultXml, readingPath, overwrite: true);
                    SeedReadingProfile(readingPath);
                }
                catch (Exception ex)
                {
                    AppLogger.LogToGui($"[Profiles] No se pudo inicializar Visor-Lectura.xml: {ex.Message}", true);
                }
            }

            string readingJpPath = Path.Combine(profilesDir, "Visor-Lectura-JP.xml");
            bool seedReadingJp = !File.Exists(readingJpPath);
            if (!seedReadingJp)
            {
                try
                {
                    string existingJp = File.ReadAllText(readingJpPath);
                    if (!existingJp.Contains("LeftMouse", StringComparison.OrdinalIgnoreCase))
                        seedReadingJp = true;
                }
                catch { }
            }
            if (seedReadingJp)
            {
                try
                {
                    File.Copy(defaultXml, readingJpPath, overwrite: true);
                    SeedReadingJpProfile(readingJpPath);
                }
                catch (Exception ex)
                {
                    AppLogger.LogToGui($"[Profiles] No se pudo inicializar Visor-Lectura-JP.xml: {ex.Message}", true);
                }
            }

            string switchPath = Path.Combine(profilesDir, "Visor-Switch-Gyro.xml");
            if (!File.Exists(switchPath))
            {
                try
                {
                    File.Copy(defaultXml, switchPath, overwrite: false);
                    SeedSwitchGyroProfile(switchPath);
                }
                catch (Exception ex)
                {
                    AppLogger.LogToGui($"[Profiles] No se pudo inicializar Visor-Switch-Gyro.xml: {ex.Message}", true);
                }
            }
        }

        private static void SanitizeLegacyDualSenseSpeakerOutput(string profilesDir)
        {
            // Earlier builds set DualSense EnableSpeakerOutput=true automatically on first connect.
            // With Alia5 VIIPER, that falls back to DefaultSystemAudio and plays PC music through the pad.
            // Disable it whenever StreamAppAudioToController is false (user did not opt in to speaker audio).
            try
            {
                foreach (string file in Directory.EnumerateFiles(profilesDir, "*.xml"))
                {
                    string content = File.ReadAllText(file);
                    if (content.Contains("<EnableSpeakerOutput>true</EnableSpeakerOutput>", StringComparison.OrdinalIgnoreCase) &&
                        content.Contains("<StreamAppAudioToController>false</StreamAppAudioToController>", StringComparison.OrdinalIgnoreCase))
                    {
                        string updated = content.Replace(
                            "<EnableSpeakerOutput>true</EnableSpeakerOutput>",
                            "<EnableSpeakerOutput>false</EnableSpeakerOutput>",
                            StringComparison.OrdinalIgnoreCase);
                        File.WriteAllText(file, updated);
                    }
                }
            }
            catch (Exception ex)
            {
                AppLogger.LogToGui($"[Profiles] No se pudo limpiar EnableSpeakerOutput heredado: {ex.Message}", true);
            }
        }

        private void SeedReadingProfile(string readingPath)
        {
            int scratch = Global.TEST_PROFILE_INDEX;
            foreach (var dcs in Global.getDS4CSettings(scratch)) dcs.Reset();

            // Left Stick -> cursor suave
            Global.GetDS4CSetting(scratch, DS4Controls.LXNeg).UpdateSettings(false, X360Controls.MouseLeft, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.LXPos).UpdateSettings(false, X360Controls.MouseRight, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.LYNeg).UpdateSettings(false, X360Controls.MouseUp, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.LYPos).UpdateSettings(false, X360Controls.MouseDown, "", DS4KeyType.None);
            // Cruz / R2 -> clic izquierdo; Círculo / L2 -> clic derecho
            Global.GetDS4CSetting(scratch, DS4Controls.Cross).UpdateSettings(false, X360Controls.LeftMouse, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.R2).UpdateSettings(false, X360Controls.LeftMouse, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.Circle).UpdateSettings(false, X360Controls.RightMouse, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.L2).UpdateSettings(false, X360Controls.RightMouse, "", DS4KeyType.None);
            // L1 / R1 -> rueda de scroll (arriba / abajo)
            Global.GetDS4CSetting(scratch, DS4Controls.L1).UpdateSettings(false, X360Controls.WUP, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.R1).UpdateSettings(false, X360Controls.WDOWN, "", DS4KeyType.None);
            // Triángulo -> Espacio (Avance/Auto); Cuadrado -> Ctrl (Skip)
            Global.GetDS4CSetting(scratch, DS4Controls.Triangle).UpdateSettings(false, 0x20, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.Square).UpdateSettings(false, 0x11, "", DS4KeyType.None);

            // Touchpad como ratón con toque para clic y scroll
            Global.TouchOutMode[scratch] = TouchpadOutMode.Mouse;
            Global.TapSensitivity[scratch] = 50;
            Global.DoubleTap[scratch] = true;
            Global.ScrollSensitivity[scratch] = 50;
            Global.TouchpadJitterCompensation[scratch] = true;

            // Gatillos adaptativos y Audio Haptics apagados en modo Lectura
            var tl = (Global.store.triggerLabSettings[scratch] ?? new TriggerLabProfileSettings()).Normalize();
            tl.Enabled = false;
            tl.LeftActive = false;
            tl.RightActive = false;
            tl.LeftGameRumbleVibration = false;
            tl.RightGameRumbleVibration = false;
            tl.Left.ProfileId = "off";
            tl.Right.ProfileId = "off";
            Global.store.triggerLabSettings[scratch] = tl;

            var ah = Global.store.audioHapticsSettings[scratch] ?? new AudioHapticsProfileSettings();
            ah.NexusDefaultsVersion = 1;
            ah.Enabled = false;
            Global.store.audioHapticsSettings[scratch] = ah;

            Global.SaveProfile(scratch, "Visor-Lectura");
        }

        private void SeedReadingJpProfile(string readingJpPath)
        {
            int scratch = Global.TEST_PROFILE_INDEX;
            foreach (var dcs in Global.getDS4CSettings(scratch)) dcs.Reset();

            // Left Stick -> raton libre
            Global.GetDS4CSetting(scratch, DS4Controls.LXNeg).UpdateSettings(false, X360Controls.MouseLeft, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.LXPos).UpdateSettings(false, X360Controls.MouseRight, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.LYNeg).UpdateSettings(false, X360Controls.MouseUp, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.LYPos).UpdateSettings(false, X360Controls.MouseDown, "", DS4KeyType.None);
            // Boton inferior (A / Cruz) y R2 -> clic izquierdo; B / Circulo -> clic derecho
            Global.GetDS4CSetting(scratch, DS4Controls.Cross).UpdateSettings(false, X360Controls.LeftMouse, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.R2).UpdateSettings(false, X360Controls.LeftMouse, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.Circle).UpdateSettings(false, X360Controls.RightMouse, "", DS4KeyType.None);
            // LB / L1 = scroll arriba, LT / L2 = scroll abajo (dejando RB / R1 libre para hover de diccionario)
            Global.GetDS4CSetting(scratch, DS4Controls.L1).UpdateSettings(false, X360Controls.WUP, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.L2).UpdateSettings(false, X360Controls.WDOWN, "", DS4KeyType.None);
            // Triangulo / Y -> Espacio (Avance/Auto); Cuadrado / X -> Ctrl (Skip)
            Global.GetDS4CSetting(scratch, DS4Controls.Triangle).UpdateSettings(false, 0x20, "", DS4KeyType.None);
            Global.GetDS4CSetting(scratch, DS4Controls.Square).UpdateSettings(false, 0x11, "", DS4KeyType.None);

            // Touchpad como raton con toque y scroll
            Global.TouchOutMode[scratch] = TouchpadOutMode.Mouse;
            Global.TapSensitivity[scratch] = 50;
            Global.DoubleTap[scratch] = true;
            Global.ScrollSensitivity[scratch] = 50;
            Global.TouchpadJitterCompensation[scratch] = true;

            // Gatillos adaptativos y Audio Haptics apagados en lectura JP
            var tl = (Global.store.triggerLabSettings[scratch] ?? new TriggerLabProfileSettings()).Normalize();
            tl.Enabled = false;
            tl.LeftActive = false;
            tl.RightActive = false;
            tl.LeftGameRumbleVibration = false;
            tl.RightGameRumbleVibration = false;
            tl.Left.ProfileId = "off";
            tl.Right.ProfileId = "off";
            Global.store.triggerLabSettings[scratch] = tl;

            var ah = Global.store.audioHapticsSettings[scratch] ?? new AudioHapticsProfileSettings();
            ah.NexusDefaultsVersion = 1;
            ah.Enabled = false;
            Global.store.audioHapticsSettings[scratch] = ah;

            Global.SaveProfile(scratch, "Visor-Lectura-JP");
        }

        private void SeedSwitchGyroProfile(string switchPath)
        {
            int scratch = Global.TEST_PROFILE_INDEX;
            foreach (var dcs in Global.getDS4CSettings(scratch)) dcs.Reset();

            Global.TouchOutMode[scratch] = TouchpadOutMode.Mouse;
            Global.TapSensitivity[scratch] = 0;
            Global.DoubleTap[scratch] = false;
            Global.ScrollSensitivity[scratch] = 0;
            Global.DualSenseEnableSpeakerOutput[scratch] = false;
            Global.DualSenseHeadsetOnlyAudio[scratch] = false;

            var tl = (Global.store.triggerLabSettings[scratch] ?? new TriggerLabProfileSettings()).Normalize();
            tl.Enabled = false;
            tl.Left.ProfileId = "off";
            tl.Right.ProfileId = "off";
            Global.store.triggerLabSettings[scratch] = tl;

            var ah = Global.store.audioHapticsSettings[scratch] ?? new AudioHapticsProfileSettings();
            ah.NexusDefaultsVersion = 1;
            ah.Enabled = true;
            ah.Mode = AudioHapticsMode.Mix;
            ah.GainPercent = 45;
            Global.store.audioHapticsSettings[scratch] = ah;

            Global.SaveProfile(scratch, "Visor-Switch-Gyro");
        }

        public List<ProfileSummaryDto> CreateProfile(string name, string preset)
        {
            string clean = SanitizeProfileName(name);
            if (string.IsNullOrWhiteSpace(clean))
                throw new ArgumentException("Profile name is required.");

            string profilesDir = Path.Combine(Global.appdatapath, "Profiles");
            Directory.CreateDirectory(profilesDir);
            string dst = Path.Combine(profilesDir, $"{clean}.xml");
            string src = Path.Combine(profilesDir, "Default.xml");
            if (!File.Exists(src)) Global.SaveAsNewProfile(0, "Default");

            File.Copy(src, dst, overwrite: true);
            _profiles?.Refresh();
            return ListProfiles();
        }

        public List<ProfileSummaryDto> DuplicateProfile(string source, string target)
        {
            string cleanSrc = SanitizeProfileName(source);
            string cleanDst = SanitizeProfileName(target);
            if (string.IsNullOrWhiteSpace(cleanSrc) || string.IsNullOrWhiteSpace(cleanDst))
                throw new ArgumentException("Source and target names are required.");

            string profilesDir = Path.Combine(Global.appdatapath, "Profiles");
            string srcPath = Path.Combine(profilesDir, $"{cleanSrc}.xml");
            string dstPath = Path.Combine(profilesDir, $"{cleanDst}.xml");
            if (!File.Exists(srcPath)) throw new FileNotFoundException("Source profile not found.", srcPath);
            File.Copy(srcPath, dstPath, overwrite: true);
            _profiles?.Refresh();
            return ListProfiles();
        }

        public List<ProfileSummaryDto> RenameProfile(string oldName, string newName)
        {
            string cleanOld = SanitizeProfileName(oldName);
            string cleanNew = SanitizeProfileName(newName);
            if (string.IsNullOrWhiteSpace(cleanOld) || string.IsNullOrWhiteSpace(cleanNew))
                throw new ArgumentException("Old and new names are required.");
            if (string.Equals(cleanOld, "Default", StringComparison.OrdinalIgnoreCase))
                throw new ArgumentException("Cannot rename Default profile.");

            string profilesDir = Path.Combine(Global.appdatapath, "Profiles");
            string oldPath = Path.Combine(profilesDir, $"{cleanOld}.xml");
            string newPath = Path.Combine(profilesDir, $"{cleanNew}.xml");
            if (!File.Exists(oldPath)) throw new FileNotFoundException("Profile not found.", oldPath);
            if (File.Exists(newPath)) File.Delete(newPath);
            File.Move(oldPath, newPath);
            _profiles?.Refresh();
            return ListProfiles();
        }

        public List<ProfileSummaryDto> DeleteProfile(string name)
        {
            string clean = SanitizeProfileName(name);
            if (string.IsNullOrWhiteSpace(clean) || string.Equals(clean, "Default", StringComparison.OrdinalIgnoreCase))
                throw new ArgumentException("Cannot delete Default profile.");

            string path = Path.Combine(Global.appdatapath, "Profiles", $"{clean}.xml");
            if (File.Exists(path)) File.Delete(path);
            _profiles?.Refresh();
            return ListProfiles();
        }

        private static string SanitizeProfileName(string raw)
        {
            if (string.IsNullOrWhiteSpace(raw)) return "";
            var invalid = Path.GetInvalidFileNameChars();
            return new string(raw.Trim().Where(c => !invalid.Contains(c)).ToArray());
        }

        public bool ApplyProfile(int slot, string profileName)
        {
            if (_service == null) return false;
            if (slot < 0 || slot >= ControlService.CURRENT_DS4_CONTROLLER_LIMIT)
                throw new ArgumentOutOfRangeException(nameof(slot));
            if (string.IsNullOrWhiteSpace(profileName))
                throw new ArgumentException("Profile name is required.", nameof(profileName));

            Global.ProfilePath[slot] = profileName;
            if (slot < Global.OlderProfilePath.Length) Global.OlderProfilePath[slot] = profileName;
            bool loaded = Global.LoadProfile(slot, true, _service);
            if (loaded) _lightbar?.RefreshNow();
            EmitControllersSnapshot(force: true);
            return loaded;
        }

        public bool Rumble(int slot, byte heavy, byte light, int durationMs)
        {
            if (_service == null || !_service.running) return false;
            if (slot < 0 || slot >= _service.DS4Controllers.Length) return false;
            if (_service.DS4Controllers[slot] == null) return false;

            long gen = Interlocked.Increment(ref _rumbleGen[slot]);
            if (heavy == 0 && light == 0)
            {
                _service.setRumble(0, 0, slot);
                return true;
            }

            int clampedMs = Math.Clamp(durationMs, 15, 3000);
            _service.setRumble(heavy, light, slot);
            _ = Task.Run(async () =>
            {
                await Task.Delay(clampedMs).ConfigureAwait(false);
                if (Volatile.Read(ref _rumbleGen[slot]) != gen) return;
                try { _service?.setRumble(0, 0, slot); } catch { }
            });
            return true;
        }

        public bool OverrideLightbar(int slot, byte r, byte g, byte b, int ttlMs = 0)
        {
            if (_service == null) return false;
            if (slot < 0 || slot >= Global.LightbarSettingsInfo.Length) return false;

            bool ok = _lightbar != null && _lightbar.SetManualOverride(slot, r, g, b, ttlMs);
            EmitControllersSnapshot(force: true);
            return ok;
        }

        public bool ClearLightbarOverride(int slot)
        {
            if (_service == null) return false;
            if (slot < 0 || slot >= Global.LightbarSettingsInfo.Length) return false;

            bool ok = _lightbar != null && _lightbar.ClearManualOverride(slot);
            EmitControllersSnapshot(force: true);
            return ok;
        }

        public LightbarConfigDto GetLightbarConfig()
            => _lightbar?.GetConfig() ?? LightbarEffectsEngine.CreateDefaultConfig();

        public LightbarConfigDto SetLightbarConfig(LightbarConfigDto cfg)
            => _lightbar?.SetConfig(cfg) ?? LightbarEffectsEngine.CreateDefaultConfig();

        public LightbarConfigDto ResetLightbarConfig()
            => _lightbar?.ResetConfig() ?? LightbarEffectsEngine.CreateDefaultConfig();

        public bool SetLightbarAtmos(string context, byte r, byte g, byte b)
            => _lightbar?.SetAtmos(context, r, g, b) ?? false;

        public bool SetLightbarRuntimeState(LightbarRuntimeStateDto patch)
            => _lightbar?.SetRuntimeState(patch) ?? false;

        public LightbarStatusDto GetLightbarStatus()
            => _lightbar?.GetStatus() ?? new LightbarStatusDto();

        public bool IdentifyController(int slot)
        {
            if (_lightbar == null) return false;
            bool ok = _lightbar.TriggerFlash("identify", null, null, null, 0, 0, slot, bypassFilter: true);
            try { Rumble(slot, 120, 140, 220); } catch { }
            return ok;
        }

        public bool ShowPlayerLedMeter(int slot, double level01, int durationMs = 1500)
            => _lightbar?.ShowPlayerLedMeter(slot, level01, durationMs) ?? false;

        public bool FlashLightbar(string kind, byte? r, byte? g, byte? b, int durationMs, int pulses, int slot = -1, bool bypassFilter = true)
            => _lightbar?.TriggerFlash(kind, r, g, b, durationMs, pulses, slot, bypassFilter) ?? false;

        private int GetActiveProfileIndex(int slot)
        {
            var pool = (_quickSwitch.Whitelist != null && _quickSwitch.Whitelist.Length > 0)
                ? _quickSwitch.Whitelist.ToList()
                : ListProfiles().Select(p => p.Name).ToList();
            if (pool.Count == 0) return 0;
            string current = slot >= 0 && slot < Global.ProfilePath.Length ? (Global.ProfilePath[slot] ?? "Default") : "Default";
            int idx = pool.FindIndex(p => string.Equals(p, current, StringComparison.OrdinalIgnoreCase));
            return idx < 0 ? 0 : idx;
        }

        private void PollMuteButtonForVisor()
        {
            if (_disposed || _service == null || !_service.running) return;

            var ctrls = _service.DS4Controllers;
            if (ctrls == null) return;
            long now = _uptime.ElapsedMilliseconds;

            // 1. Touchpad 2-finger swipe gesture to switch controller mode: always active when SwipeProfiles is enabled.
            if (Global.SwipeProfiles)
            {
                for (int slot = 0; slot < ctrls.Length && slot < _lastSwipeMs.Length; slot++)
                {
                    var dev = ctrls[slot];
                    if (dev == null || dev.IsRemoving || dev.IsRemoved) continue;
                    string slide;
                    try { slide = _service.TouchpadSlide(slot); }
                    catch { continue; }
                    if (slide == "left" || slide == "right")
                    {
                        if (now - _lastSwipeMs[slot] >= 450)
                        {
                            _lastSwipeMs[slot] = now;
                            int dir = slide == "left" ? -1 : 1;
                            try { CycleQuickSwitchProfile(slot, dir); } catch { }
                        }
                    }
                }
            }

            if (_lightbar == null) return;
            bool muteVisorMode = string.Equals(_lightbar.GetMuteLedMode(), "visor", StringComparison.OrdinalIgnoreCase);
            bool muteProfileToggle = _quickSwitch.MuteToggleEnabled;
            if (!muteVisorMode && !muteProfileToggle) return;

            for (int slot = 0; slot < ctrls.Length && slot < _muteDownMs.Length; slot++)
            {
                if (ctrls[slot] is not DualSenseDevice ds || ds.IsRemoving || ds.IsRemoved)
                {
                    _muteDownMs[slot] = 0;
                    _muteLongFired[slot] = false;
                    continue;
                }

                bool pressed = false;
                try { pressed = ds.getCurrentStateRef().Mute; } catch { }

                if (pressed)
                {
                    if (_muteDownMs[slot] == 0)
                    {
                        _muteDownMs[slot] = now;
                        _muteLongFired[slot] = false;
                    }
                    else if (!_muteLongFired[slot] && now - _muteDownMs[slot] >= 1500)
                    {
                        _muteLongFired[slot] = true;
                        try
                        {
                            Rumble(slot, 120, 80, 120);
                            if (ds.getConnectionType() == ConnectionType.BT)
                            {
                                ds.DisconnectBT(true);
                            }
                            EmitIfSubscribed("mute-poweroff", new { slot, connection = ds.getConnectionType().ToString() });
                        }
                        catch { }
                    }
                }
                else if (_muteDownMs[slot] > 0)
                {
                    long heldMs = now - _muteDownMs[slot];
                    bool firedLong = _muteLongFired[slot];
                    _muteDownMs[slot] = 0;
                    _muteLongFired[slot] = false;
                    if (!firedLong && heldMs >= 30)
                    {
                        if (muteProfileToggle)
                        {
                            try { ToggleMuteProfilePair(slot); } catch { }
                        }
                        else if (muteVisorMode)
                        {
                            EmitIfSubscribed("visor-toggle-window", new { slot });
                        }
                    }
                    // Immediately re-assert Visor's Mute LED so controller firmware doesn't drift out of sync.
                    try { _lightbar?.SyncDualSenseExtras(); } catch { }
                }
            }
        }

        private void ToggleMuteProfilePair(int slot)
        {
            EnsureBuiltInCategoryProfiles();
            string profA = string.IsNullOrWhiteSpace(_quickSwitch.MuteProfileA) ? "Default" : _quickSwitch.MuteProfileA.Trim();
            string profB = string.IsNullOrWhiteSpace(_quickSwitch.MuteProfileB) ? "Visor-Lectura" : _quickSwitch.MuteProfileB.Trim();
            string current = slot >= 0 && slot < Global.ProfilePath.Length ? (Global.ProfilePath[slot] ?? "Default") : "Default";
            string nextProfile = string.Equals(current, profB, StringComparison.OrdinalIgnoreCase) ? profA : profB;
            ApplyProfile(slot, nextProfile);
            Rumble(slot, 60, 120, 65);
            FlashLightbar("profile", null, null, null, 550, 1, slot);
            EmitIfSubscribed("profile-switched", new { slot, profile = nextProfile, previous = current });
        }

        public object SetVisorWindowState(bool open)
        {
            lock (_nativeLock)
            {
                _visorWindowOpen = open;
                _lightbar?.SetVisorWindowOpen(open);

                if (_nativeSession == null)
                {
                    if (!open)
                    {
                        ApplyMinimizedMouseModeLocked();
                    }
                    else if (_visorMinimizedMouseActive)
                    {
                        RestoreFromMinimizedMouseModeLocked();
                    }
                }

                _lightbar?.SyncDualSenseExtras();
                return new { open = _visorWindowOpen, mouseMode = _visorMinimizedMouseActive };
            }
        }

        private void ApplyMinimizedMouseModeLocked()
        {
            if (_service == null || !_service.running) return;
            var ctrls = _service.DS4Controllers;
            if (ctrls == null) return;

            EnsureBuiltInCategoryProfiles();
            _visorMinimizedMouseActive = true;
            bool changed = false;

            for (int i = 0; i < ctrls.Length; i++)
            {
                var dev = ctrls[i];
                if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                string cur = i < Global.ProfilePath.Length && !string.IsNullOrWhiteSpace(Global.ProfilePath[i])
                    ? Global.ProfilePath[i]
                    : "Default";
                if (!string.Equals(cur, "Visor-Lectura", StringComparison.OrdinalIgnoreCase))
                {
                    if (!_preMinimizeProfiles.ContainsKey(i))
                        _preMinimizeProfiles[i] = cur;
                    try
                    {
                        Global.ProfilePath[i] = "Visor-Lectura";
                        if (i < Global.OlderProfilePath.Length) Global.OlderProfilePath[i] = "Visor-Lectura";
                        Global.LoadProfile(i, true, _service);
                        changed = true;
                    }
                    catch (Exception ex)
                    {
                        AppLogger.LogToGui($"[Visor] No se pudo activar modo ratón al minimizar (slot {i}): {ex.Message}", true);
                    }
                }
            }

            if (changed)
            {
                _lightbar?.RefreshNow(false);
                EmitControllersSnapshot(force: true);
            }
        }

        private void RestoreFromMinimizedMouseModeLocked()
        {
            _visorMinimizedMouseActive = false;
            if (_service == null || !_service.running)
            {
                _preMinimizeProfiles.Clear();
                return;
            }
            var ctrls = _service.DS4Controllers;
            if (ctrls == null)
            {
                _preMinimizeProfiles.Clear();
                return;
            }

            bool changed = false;
            for (int i = 0; i < ctrls.Length; i++)
            {
                var dev = ctrls[i];
                if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                string target = _preMinimizeProfiles.TryGetValue(i, out string prev) &&
                    !string.IsNullOrWhiteSpace(prev) &&
                    !string.Equals(prev, "Visor-Lectura", StringComparison.OrdinalIgnoreCase)
                    ? prev
                    : "Default";
                string cur = i < Global.ProfilePath.Length ? (Global.ProfilePath[i] ?? "Default") : "Default";
                if (!string.Equals(cur, target, StringComparison.OrdinalIgnoreCase))
                {
                    try
                    {
                        Global.ProfilePath[i] = target;
                        if (i < Global.OlderProfilePath.Length) Global.OlderProfilePath[i] = target;
                        Global.LoadProfile(i, true, _service);
                        changed = true;
                    }
                    catch (Exception ex)
                    {
                        AppLogger.LogToGui($"[Visor] No se pudo restaurar perfil '{target}' al abrir Visor (slot {i}): {ex.Message}", true);
                    }
                }
            }

            _preMinimizeProfiles.Clear();
            if (changed)
            {
                _lightbar?.RefreshNow(false);
                EmitControllersSnapshot(force: true);
            }
        }

        private void CheckBatteryAndChargingFlashes()
        {
            if (_service == null || !_service.running || _lightbar == null) return;
            var ctrls = _service.DS4Controllers;
            if (ctrls == null) return;

            for (int slot = 0; slot < ctrls.Length && slot < _slotSeen.Length; slot++)
            {
                var dev = ctrls[slot];
                if (dev == null || dev.IsRemoving || dev.IsRemoved)
                {
                    if (_slotSeen[slot])
                    {
                        _lightbar.OnSlotDisconnected(slot);
                    }
                    _slotSeen[slot] = false;
                    _slotWasCharging[slot] = false;
                    _slotLowBatAlerted[slot] = false;
                    _slotFullBatAlerted[slot] = false;
                    continue;
                }

                bool charging = dev.isCharging();
                int bat = dev.getBattery();

                if (!_slotSeen[slot])
                {
                    _slotSeen[slot] = true;
                    _slotWasCharging[slot] = charging;
                    _slotLowBatAlerted[slot] = !charging && bat > 0 && bat <= 15;
                    _slotFullBatAlerted[slot] = charging && bat >= 100;
                    lock (_nativeLock)
                    {
                        if (!_visorWindowOpen && _nativeSession == null)
                        {
                            ApplyMinimizedMouseModeLocked();
                        }
                    }
                    _lightbar.RefreshNow(false);
                    _lightbar.TriggerFlash("connected", null, null, null, 650, 1, slot, bypassFilter: false);
                    continue;
                }

                if (charging && !_slotWasCharging[slot])
                {
                    _slotWasCharging[slot] = true;
                    _slotLowBatAlerted[slot] = false;
                    _slotFullBatAlerted[slot] = bat >= 100;
                    _lightbar.TriggerFlash("charging", null, null, null, 900, 1, slot, bypassFilter: false);
                    continue;
                }

                _slotWasCharging[slot] = charging;

                if (charging && bat >= 100 && !_slotFullBatAlerted[slot])
                {
                    _slotFullBatAlerted[slot] = true;
                    _lightbar.TriggerFlash("battery_full", null, null, null, 1000, 1, slot, bypassFilter: false);
                }
                else if (!charging || bat < 95)
                {
                    _slotFullBatAlerted[slot] = false;
                }

                if (!charging && bat > 0 && bat <= 15 && !_slotLowBatAlerted[slot])
                {
                    _slotLowBatAlerted[slot] = true;
                    _lightbar.TriggerFlash("battery_low", null, null, null, 1200, 2, slot, bypassFilter: false);
                }
                else if (charging || bat > 20)
                {
                    _slotLowBatAlerted[slot] = false;
                }
            }
            // Keep DualSense Mute & Player LEDs locked even across reconnects/profile changes (no-op if unchanged).
            _lightbar.SyncDualSenseExtras();
        }

        public QuickSwitchConfigDto GetQuickSwitchConfig()
        {
            _quickSwitch.SwipeProfiles = Global.SwipeProfiles;
            return new QuickSwitchConfigDto
            {
                SwipeProfiles = _quickSwitch.SwipeProfiles,
                Whitelist = _quickSwitch.Whitelist ?? Array.Empty<string>(),
                MuteToggleEnabled = _quickSwitch.MuteToggleEnabled,
                MuteProfileA = _quickSwitch.MuteProfileA,
                MuteProfileB = _quickSwitch.MuteProfileB
            };
        }

        public QuickSwitchConfigDto SetQuickSwitchConfig(QuickSwitchConfigDto dto)
        {
            if (dto != null)
            {
                _quickSwitch.SwipeProfiles = dto.SwipeProfiles;
                _quickSwitch.Whitelist = dto.Whitelist ?? Array.Empty<string>();
                _quickSwitch.MuteToggleEnabled = dto.MuteToggleEnabled;
                if (!string.IsNullOrWhiteSpace(dto.MuteProfileA)) _quickSwitch.MuteProfileA = dto.MuteProfileA.Trim();
                if (!string.IsNullOrWhiteSpace(dto.MuteProfileB)) _quickSwitch.MuteProfileB = dto.MuteProfileB.Trim();
                Global.SwipeProfiles = dto.SwipeProfiles;
                Global.Save();
            }
            return GetQuickSwitchConfig();
        }

        public object CycleQuickSwitchProfile(int slot, int dir)
        {
            EnsureBuiltInCategoryProfiles();
            string current = slot >= 0 && slot < Global.ProfilePath.Length ? (Global.ProfilePath[slot] ?? "Default") : "Default";
            List<string> pool;
            if (_quickSwitch.Whitelist != null && _quickSwitch.Whitelist.Length > 0)
            {
                pool = _quickSwitch.Whitelist.ToList();
            }
            else
            {
                var all = ListProfiles().Select(p => p.Name).ToList();
                // Keep automatic category profiles out of the default 2-finger cycle unless currently active,
                // so a single swipe cleanly toggles Controller (Default) <-> Mouse (Visor-Lectura) (+ user profiles).
                pool = all.Where(p =>
                    (!string.Equals(p, "Visor-Lectura-JP", StringComparison.OrdinalIgnoreCase) &&
                     !string.Equals(p, "Visor-Switch-Gyro", StringComparison.OrdinalIgnoreCase)) ||
                    string.Equals(p, current, StringComparison.OrdinalIgnoreCase))
                    .ToList();
            }
            if (pool.Count == 0) pool.Add("Default");

            int idx = pool.FindIndex(p => string.Equals(p, current, StringComparison.OrdinalIgnoreCase));
            int step = dir < 0 ? -1 : 1;
            int nextIdx = idx < 0 ? 0 : (idx + step + pool.Count) % pool.Count;
            string nextProfile = pool[nextIdx];

            bool applied = ApplyProfile(slot, nextProfile);
            Rumble(slot, 60, 120, 65);
            FlashLightbar("profile", null, null, null, 550, 1, slot);
            EmitIfSubscribed("profile-switched", new { slot, profile = nextProfile, previous = current });
            return new { ok = applied, slot, profile = nextProfile, previous = current };
        }

        public bool InjectSpecialKey(string keyName)
        {
            var handler = Global.outputKBMHandler;
            if (handler == null || string.IsNullOrWhiteSpace(keyName)) return false;

            uint vk = keyName.Trim().ToLowerInvariant() switch
            {
                "enter" or "return" => 0x0D,
                "backspace" or "bksp" => 0x08,
                "tab" => 0x09,
                "escape" or "esc" => 0x1B,
                "space" => 0x20,
                "left" => 0x25,
                "up" => 0x26,
                "right" => 0x27,
                "down" => 0x28,
                "delete" or "del" => 0x2E,
                _ => 0
            };
            if (vk == 0) return false;
            handler.PerformKeyPress(vk);
            Thread.Sleep(12);
            handler.PerformKeyRelease(vk);
            return true;
        }

        public TriggerLabDto GetTriggerLab(int slot)
        {
            int idx = Math.Clamp(slot, 0, Global.store.triggerLabSettings.Length - 1);
            var st = (Global.store.triggerLabSettings[idx] ?? new TriggerLabProfileSettings()).Normalize();
            bool isEdge = _service?.DS4Controllers != null && idx < _service.DS4Controllers.Length &&
                (_service.DS4Controllers[idx]?.DeviceType.ToString().Contains("DualSenseEdge", StringComparison.OrdinalIgnoreCase) == true);

            return new TriggerLabDto
            {
                Slot = idx,
                Enabled = st.Enabled,
                Linked = st.Linked,
                LeftActive = st.LeftActive,
                RightActive = st.RightActive,
                LeftGameRumble = st.LeftGameRumbleVibration,
                RightGameRumble = st.RightGameRumbleVibration,
                PresetId = string.IsNullOrWhiteSpace(st.Left?.ProfileId)
                    ? (st.Enabled ? "off" : "native")
                    : st.Left.ProfileId,
                Left = new TriggerSideDto
                {
                    Mode = st.Left.Mode.ToString(),
                    StartPercent = st.Left.StartPercent,
                    WallPercent = st.Left.WallPercent,
                    ForcePercent = st.Left.ForcePercent
                },
                Right = new TriggerSideDto
                {
                    Mode = st.Right.Mode.ToString(),
                    StartPercent = st.Right.StartPercent,
                    WallPercent = st.Right.WallPercent,
                    ForcePercent = st.Right.ForcePercent
                },
                IsDualSenseEdge = isEdge
            };
        }

        public TriggerLabDto SetTriggerLab(int slot, TriggerLabDto dto)
        {
            int idx = Math.Clamp(slot, 0, Global.store.triggerLabSettings.Length - 1);
            if (dto == null) return GetTriggerLab(idx);

            var st = Global.store.triggerLabSettings[idx] ?? new TriggerLabProfileSettings();
            st.Enabled = dto.Enabled;
            st.Linked = dto.Linked;
            st.LeftActive = dto.LeftActive;
            st.RightActive = dto.Linked ? dto.LeftActive : dto.RightActive;
            st.LeftGameRumbleVibration = dto.LeftGameRumble;
            st.RightGameRumbleVibration = dto.Linked ? dto.LeftGameRumble : dto.RightGameRumble;

            string presetId = string.IsNullOrWhiteSpace(dto.PresetId) ? "custom" : dto.PresetId.Trim();
            st.Left.ProfileId = presetId;
            st.Right.ProfileId = presetId;

            if (dto.Left != null)
            {
                if (Enum.TryParse<TriggerLabMode>(dto.Left.Mode, true, out var lm)) st.Left.Mode = lm;
                st.Left.StartPercent = dto.Left.StartPercent;
                st.Left.WallPercent = dto.Left.WallPercent;
                st.Left.ForcePercent = dto.Left.ForcePercent;
            }
            if (dto.Linked)
            {
                st.Right = st.Left.Clone();
            }
            else if (dto.Right != null)
            {
                if (Enum.TryParse<TriggerLabMode>(dto.Right.Mode, true, out var rm)) st.Right.Mode = rm;
                st.Right.StartPercent = dto.Right.StartPercent;
                st.Right.WallPercent = dto.Right.WallPercent;
                st.Right.ForcePercent = dto.Right.ForcePercent;
            }
            st.Normalize();
            Global.store.triggerLabSettings[idx] = st;

            ApplyTriggerLabLive(idx, st);
            PersistSlotProfile(idx, null);
            return GetTriggerLab(idx);
        }

        public TriggerLabDto ApplyTriggerLabPreset(int slot, string presetId)
        {
            string p = (presetId ?? "off").Trim().ToLowerInvariant();
            TriggerLabDto dto = p switch
            {
                "native" => new TriggerLabDto { Enabled = false, Linked = true, PresetId = "native" },
                "off" => new TriggerLabDto { Enabled = true, Linked = true, LeftActive = false, RightActive = false, PresetId = "off" },
                "rumble" => new TriggerLabDto
                {
                    Enabled = true, Linked = true, LeftActive = false, RightActive = false,
                    LeftGameRumble = true, RightGameRumble = true, PresetId = "rumble",
                    Left = new TriggerSideDto { Mode = "Vibration", StartPercent = 15, WallPercent = 45, ForcePercent = 70 }
                },
                "shooter_precision" => new TriggerLabDto
                {
                    Enabled = true, Linked = false, LeftActive = true, RightActive = true, PresetId = "shooter_precision",
                    Left = new TriggerSideDto { Mode = "Feedback", StartPercent = 20, WallPercent = 50, ForcePercent = 45 },
                    Right = new TriggerSideDto { Mode = "Weapon", StartPercent = 25, WallPercent = 60, ForcePercent = 85 }
                },
                "shooter_auto" => new TriggerLabDto
                {
                    Enabled = true, Linked = false, LeftActive = true, RightActive = true, PresetId = "shooter_auto",
                    Left = new TriggerSideDto { Mode = "Feedback", StartPercent = 20, WallPercent = 50, ForcePercent = 45 },
                    Right = new TriggerSideDto { Mode = "Vibration", StartPercent = 20, WallPercent = 75, ForcePercent = 80 }
                },
                "racing" => new TriggerLabDto
                {
                    Enabled = true, Linked = false, LeftActive = true, RightActive = true, PresetId = "racing",
                    Left = new TriggerSideDto { Mode = "Feedback", StartPercent = 15, WallPercent = 70, ForcePercent = 80 },
                    Right = new TriggerSideDto { Mode = "Feedback", StartPercent = 10, WallPercent = 65, ForcePercent = 55 }
                },
                "bow" => new TriggerLabDto
                {
                    Enabled = true, Linked = true, LeftActive = true, RightActive = true, PresetId = "bow",
                    Left = new TriggerSideDto { Mode = "Feedback", StartPercent = 25, WallPercent = 85, ForcePercent = 90 }
                },
                "competitive" => new TriggerLabDto
                {
                    Enabled = true, Linked = true, LeftActive = true, RightActive = true, PresetId = "competitive",
                    Left = new TriggerSideDto { Mode = "Weapon", StartPercent = 10, WallPercent = 25, ForcePercent = 40 }
                },
                _ => new TriggerLabDto { Enabled = false, Linked = true, PresetId = "off" }
            };
            return SetTriggerLab(slot, dto);
        }

        public bool TestTriggerLab(int slot, int durationMs)
        {
            if (_service == null || !_service.running) return false;
            if (slot < 0 || slot >= _service.DS4Controllers.Length) return false;
            if (_service.DS4Controllers[slot] is not DualSenseDevice ds) return false;

            var st = (Global.store.triggerLabSettings[slot] ?? new TriggerLabProfileSettings()).Normalize();
            TriggerLabEffectSettings left;
            TriggerLabEffectSettings right;
            if (st.Enabled && (st.LeftActive || st.RightActive))
            {
                left = st.LeftActive ? st.Left : null;
                right = st.RightActive ? st.Right : null;
            }
            else if (st.Enabled && (st.LeftGameRumbleVibration || st.RightGameRumbleVibration))
            {
                left = st.LeftGameRumbleVibration ? st.Left : null;
                right = st.RightGameRumbleVibration ? st.Right : null;
            }
            else
            {
                var demo = new TriggerLabEffectSettings { Mode = TriggerLabMode.Weapon, StartPercent = 25, WallPercent = 60, ForcePercent = 85 };
                left = demo;
                right = demo;
            }

            int ms = Math.Clamp(durationMs, 1000, 10000);
            try { _activeTriggerPreview?.Dispose(); } catch { }
            _activeTriggerPreview = ds.PreviewTriggerLab(left, right, TimeSpan.FromMilliseconds(ms));
            AppLogger.LogToGui($"Trigger Lab preview requested: {ds.DisplayName}, {ds.getMacAddress()}, controller {slot + 1}, {ds.getConnectionType()}, {ms} ms.", false);
            return true;
        }

        private void ApplyTriggerLabLive(int slot, TriggerLabProfileSettings st)
        {
            if (_service == null || slot < 0 || slot >= _service.DS4Controllers.Length) return;
            if (_service.DS4Controllers[slot] is not DualSenseDevice ds) return;
            TriggerLabProfileEffectRestoration.ApplyToDevice(
                ds,
                st.Normalize(),
                Global.L2OutputSettings[slot],
                Global.R2OutputSettings[slot],
                ControlService.NativeTriggerOutput(Global.OutContType[slot]));
        }

        public AudioHapticsDto GetAudioHaptics(int slot)
        {
            int idx = Math.Clamp(slot, 0, Global.store.audioHapticsSettings.Length - 1);
            var ah = Global.store.audioHapticsSettings[idx] ?? new AudioHapticsProfileSettings();
            string runtimeMsg = ah.Enabled ? "Activo (USB/BT)" : "Desactivado";
            if (_service != null && _service.running && idx < _service.DS4Controllers.Length && _service.DS4Controllers[idx] is DualSenseDevice dsLive)
            {
                string ahMsg = _service.GetAudioHapticsStatus(idx).Message;
                string btMsg = dsLive.getConnectionType() == ConnectionType.BT
                    ? $"{dsLive.LastBluetoothHapticsWriteStatus} [writes={dsLive.BluetoothRealtimeWriterCompletedReports}, err={dsLive.BluetoothAudioPacerLastError}]"
                    : "";
                if (!string.IsNullOrWhiteSpace(ahMsg) && !string.IsNullOrWhiteSpace(btMsg))
                    runtimeMsg = $"{ahMsg} · BT: {btMsg}";
                else if (!string.IsNullOrWhiteSpace(ahMsg))
                    runtimeMsg = ahMsg;
                else if (!string.IsNullOrWhiteSpace(btMsg))
                    runtimeMsg = $"BT: {btMsg}";
            }
            return new AudioHapticsDto
            {
                Slot = idx,
                Enabled = ah.Enabled,
                Mode = ah.Mode.ToString(),
                Source = ah.Source.ToString(),
                AutoGameDetection = ah.AutomaticGameDetection,
                ProcessId = ah.ProcessId,
                GainPercent = ah.GainPercent,
                LeftStrengthPercent = ah.LeftStrengthPercent,
                RightStrengthPercent = ah.RightStrengthPercent,
                Balance = ah.Balance,
                BassFocus = ah.BassFocus.ToString(),
                Response = ah.Response.ToString(),
                StreamToSpeaker = ah.StreamAppAudioToController || Global.DualSenseEnableSpeakerOutput[idx],
                HeadsetOnly = ah.StreamAppAudioToHeadsetOnly,
                RuntimeMessage = runtimeMsg
            };
        }

        public AudioHapticsDto SetAudioHaptics(int slot, AudioHapticsDto dto)
        {
            int idx = Math.Clamp(slot, 0, Global.store.audioHapticsSettings.Length - 1);
            if (dto == null) return GetAudioHaptics(idx);

            var ah = Global.store.audioHapticsSettings[idx] ?? new AudioHapticsProfileSettings();
            ah.Enabled = dto.Enabled;
            if (Enum.TryParse<AudioHapticsMode>(dto.Mode, true, out var m)) ah.Mode = m;
            if (Enum.TryParse<AudioHapticsSourceKind>(dto.Source, true, out var s)) ah.Source = s;
            ah.AutomaticGameDetection = dto.AutoGameDetection;
            ah.ProcessId = dto.ProcessId;
            ah.GainPercent = Math.Clamp(dto.GainPercent, 0, 200);
            ah.LeftStrengthPercent = Math.Clamp(dto.LeftStrengthPercent, 0, 100);
            ah.RightStrengthPercent = Math.Clamp(dto.RightStrengthPercent, 0, 100);
            ah.Balance = Math.Clamp(dto.Balance, -100, 100);
            if (Enum.TryParse<AudioHapticsBassFocus>(dto.BassFocus, true, out var bf)) ah.BassFocus = bf;
            if (Enum.TryParse<AudioHapticsResponse>(dto.Response, true, out var resp)) ah.Response = resp;
            ah.StreamAppAudioToController = dto.StreamToSpeaker;
            ah.StreamAppAudioToHeadsetOnly = dto.HeadsetOnly;
            Global.store.audioHapticsSettings[idx] = ah;
            Global.DualSenseEnableSpeakerOutput[idx] = dto.StreamToSpeaker;
            Global.DualSenseHeadsetOnlyAudio[idx] = dto.StreamToSpeaker && dto.HeadsetOnly;

            if (_service != null && _service.running && idx < _service.DS4Controllers.Length && _service.DS4Controllers[idx] != null)
            {
                try { _service.PreviewNexusAudio(idx, _service.DS4Controllers[idx], ah); } catch { }
                try { _service.RefreshDualSenseAudioRouting(idx); } catch { }
            }
            PersistSlotProfile(idx, null);
            return GetAudioHaptics(idx);
        }

        public bool TestAudioHaptics(int slot, int durationMs)
        {
            if (_service == null || !_service.running) return false;
            if (slot < 0 || slot >= _service.DS4Controllers.Length) return false;
            if (_service.DS4Controllers[slot] is DualSenseDevice)
            {
                try { _activeHapticsPreview?.Dispose(); } catch { }
                var lease = _service.TestNexusHaptics(slot, out string hapticsMsg);
                if (lease != null)
                {
                    _activeHapticsPreview = lease;
                    return true;
                }
                if (!string.IsNullOrWhiteSpace(hapticsMsg))
                {
                    AppLogger.LogToGui($"Audio Haptics preview fallback on slot {slot + 1}: {hapticsMsg}", true);
                }
            }
            int ms = Math.Clamp(durationMs, 500, 5000);
            return Rumble(slot, 150, 180, ms);
        }

        public bool TestGripRumble(int slot, out string message)
        {
            message = "No hay mando activo en esa ranura para vibración HID.";
            if (_service == null || !_service.running) return false;
            if (slot < 0 || slot >= _service.DS4Controllers.Length) return false;
            if (_service.DS4Controllers[slot] is DualSenseDevice)
            {
                try { _activeRumblePreview?.Dispose(); } catch { }
                var lease = _service.TestNexusRumble(slot, out string nexusMsg);
                if (lease != null)
                {
                    _activeRumblePreview = lease;
                    message = string.IsNullOrWhiteSpace(nexusMsg) ? "Prueba de vibración HID enviada (3 s)." : nexusMsg;
                    return true;
                }
                if (!string.IsNullOrWhiteSpace(nexusMsg)) message = nexusMsg;
                return false;
            }
            bool ok = Rumble(slot, 185, 145, 3000);
            if (ok) message = "Prueba de vibración HID enviada (3 s).";
            return ok;
        }

        public DriverSetupStatusDto GetDriverSetupStatus(bool tryStartServer = false)
        {
            ViiperPrerequisiteStatus probe = null;
            try
            {
                probe = ViiperSetupManager.GetStatus(tryStartServer);
            }
            catch (Exception ex)
            {
                probe = new ViiperPrerequisiteStatus { CheckMessage = ex.Message };
            }

            try { Global.RefreshHidHideInfo(); } catch { }
            try { Global.RefreshFakerInputInfo(); } catch { }

            bool hidInstalled = Global.hidHideInstalled;
            bool hidActive = false;
            bool hidWhitelistReady = false;
            if (hidInstalled)
            {
                try
                {
                    using var hh = new DS4WinWPF.DS4Control.HidHideAPIDevice(writeAccess: false);
                    if (hh.IsOpen())
                    {
                        hidActive = hh.GetActiveState();
                        if (hh.TryGetWhitelist(out var wl) && wl != null)
                        {
                            string exe = Environment.ProcessPath ?? "";
                            string fileName = Path.GetFileName(exe);
                            hidWhitelistReady = wl.Any(entry =>
                                !string.IsNullOrWhiteSpace(entry) &&
                                (entry.EndsWith(fileName, StringComparison.OrdinalIgnoreCase) ||
                                 (!string.IsNullOrEmpty(exe) && entry.Equals(exe, StringComparison.OrdinalIgnoreCase))));
                        }
                    }
                }
                catch { }
            }

            Nexus.Viiper.SetupCheckpoint cp = null;
            try { cp = Alia5SetupResume.ReadAndRefresh(); } catch { }

            bool steamRunning = false;
            try
            {
                steamRunning = Process.GetProcessesByName("steam").Length > 0;
            }
            catch { }

            string fakerVer = Global.fakerInputInstalled && Global.fakerInputVersion != Global.BLANK_FAKERINPUT_VERSION
                ? (Global.fakerInputVersion ?? "")
                : "";

            return new DriverSetupStatusDto
            {
                ViiperInstalled = probe?.ViiperInstalled == true,
                ViiperVerified = probe?.ViiperPackageCurrent == true,
                ViiperVersion = Alia5ViiperBackend.InstalledVersionTag(),
                ViiperRunning = probe?.ServerRunning == true,
                ViiperPath = probe?.ViiperPath ?? Alia5ViiperBackend.Executable,
                ViiperMessage = probe?.ServerProbeMessage ?? "",

                UsbipInstalled = probe?.UsbipInstalled == true,
                UsbipVersion = probe?.UsbipVersion ?? "",
                UsbipReady = probe?.UsbipRuntimeReady == true,
                UsbipRebootRequired = probe?.UsbipRebootOrRepairRequired == true || probe?.RestartRequired == true,
                UsbipMessage = probe?.UsbipProbeMessage ?? "",

                CitrixConflict = probe?.CitrixUsbMonitorConflict == true,
                CitrixMessage = probe?.CitrixUsbMonitorConflictMessage ?? "",

                HidHideInstalled = hidInstalled,
                HidHideActive = hidActive,
                HidHideWhitelistReady = hidWhitelistReady,
                HidePhysicalEnabled = Global.UseExclusiveMode,
                ReclaimSteamInput = Global.ReclaimSteamInput,
                SteamRunning = steamRunning,

                FakerInputInstalled = Global.fakerInputInstalled,
                FakerInputVersion = fakerVer,

                CheckpointPending = Alia5SetupResume.HasPending,
                RestartRequired = probe?.RestartRequired == true || Alia5SetupResume.RestartPending,
                CheckpointComponent = cp?.Components is { Length: > 0 } comps ? string.Join(", ", comps) : "",
                CheckpointStage = cp?.Stage ?? "",

                IsAdmin = Global.IsAdministrator(),
                SetupRunning = ViiperSetupManager.IsSetupRunning,
                Ready = probe?.Ready == true,
                DisplayText = probe?.DisplayText ?? "",
                SetupLogPath = Alia5ViiperBackend.SetupLog
            };
        }

        private void EmitSetupProgress(string stage, int? percent, string operation)
        {
            EmitIfSubscribed("setup", new
            {
                operation,
                stage = stage ?? "",
                percent
            });
        }

        public async Task<SetupActionResultDto> InstallCoreDriversAsync(CancellationToken ct)
        {
            EmitSetupProgress("Iniciando instalación de Alia5 VIIPER y usbip-win2…", 2, "installCore");
            var res = await Alia5ViiperBackend.RunHeadlessInstallAsync(
                (stage, pct) => EmitSetupProgress(stage, pct, "installCore"),
                ct).ConfigureAwait(false);
            var status = GetDriverSetupStatus(tryStartServer: false);
            EmitIfSubscribed("status", GetStatus());
            return new SetupActionResultDto
            {
                Ok = res.Ok,
                Ready = res.Ready,
                RestartRequired = res.RestartRequired,
                Message = res.Message,
                Status = status
            };
        }

        public async Task<SetupActionResultDto> ResumeDriverSetupAsync(CancellationToken ct)
        {
            EmitSetupProgress("Reanudando verificación de drivers…", 10, "resume");
            var res = await Alia5ViiperBackend.RunHeadlessResumeAsync(
                (stage, pct) => EmitSetupProgress(stage, pct, "resume"),
                ct).ConfigureAwait(false);
            var status = GetDriverSetupStatus(tryStartServer: false);
            EmitIfSubscribed("status", GetStatus());
            return new SetupActionResultDto
            {
                Ok = res.Ok,
                Ready = res.Ready,
                RestartRequired = res.RestartRequired,
                Message = res.Message,
                Status = status
            };
        }

        public async Task<SetupActionResultDto> InstallOptionalDriverAsync(string component, CancellationToken ct)
        {
            EmitSetupProgress($"Preparando instalación de {component}…", 2, "installOptional:" + component);
            var res = await Alia5ViiperBackend.RunHeadlessInstallOptionalAsync(
                component,
                (stage, pct) => EmitSetupProgress(stage, pct, "installOptional:" + component),
                ct).ConfigureAwait(false);

            if (string.Equals(component, "HidHide", StringComparison.OrdinalIgnoreCase) && Global.hidHideInstalled)
            {
                try { _service?.CheckHidHidePresence(); } catch { }
            }

            var status = GetDriverSetupStatus(tryStartServer: false);
            EmitIfSubscribed("status", GetStatus());
            return new SetupActionResultDto
            {
                Ok = res.Ok,
                Ready = res.Ready,
                RestartRequired = res.RestartRequired,
                Message = res.Message,
                Status = status
            };
        }

        public Task<SetupActionResultDto> RepairViiperBrokerAsync()
        {
            return Task.Run(() =>
            {
                EmitSetupProgress("Reparando broker Alia5 VIIPER…", 10, "repairBroker");
                var res = Alia5ViiperBackend.RepairBroker((stage, pct) => EmitSetupProgress(stage, pct, "repairBroker"));
                var status = GetDriverSetupStatus(tryStartServer: false);
                EmitIfSubscribed("status", GetStatus());
                return new SetupActionResultDto
                {
                    Ok = res.Ok,
                    Ready = res.Ready,
                    RestartRequired = res.RestartRequired,
                    Message = res.Message,
                    Status = status
                };
            });
        }

        public DriverSetupStatusDto SetHidHideConfig(bool? hidePhysical, bool? reclaimSteamInput)
        {
            if (hidePhysical.HasValue)
            {
                Global.UseExclusiveMode = hidePhysical.Value;
            }
            if (reclaimSteamInput.HasValue)
            {
                Global.ReclaimSteamInput = reclaimSteamInput.Value;
            }
            Global.Save();

            if (Global.hidHideInstalled)
            {
                try
                {
                    _service?.CheckHidHidePresence();
                    if (hidePhysical.HasValue)
                    {
                        using var hh = new DS4WinWPF.DS4Control.HidHideAPIDevice(writeAccess: true);
                        if (hh.IsOpen())
                        {
                            hh.SetActiveState(hidePhysical.Value);
                        }
                    }
                }
                catch (Exception ex)
                {
                    AppLogger.LogToGui($"[HidHide] No se pudo actualizar el estado activo: {ex.Message}", true);
                }
            }

            return GetDriverSetupStatus(tryStartServer: false);
        }

        public async Task<SteamReclaimResultDto> ReclaimSteamNowAsync(CancellationToken ct)
        {
            bool steamRunning = false;
            try { steamRunning = Process.GetProcessesByName("steam").Length > 0; } catch { }

            if (!Global.hidHideInstalled)
            {
                return new SteamReclaimResultDto
                {
                    Ok = false,
                    SteamRunning = steamRunning,
                    Message = "HidHide no está instalado. Instálalo primero para ocultar el mando físico a Steam."
                };
            }

            // Ensure VisorNexusEngine is whitelisted and HidHide is active before restarting HID collections.
            try { _service?.CheckHidHidePresence(); } catch { }

            var instanceIds = new List<string>();
            var svc = _service;
            if (svc?.DS4Controllers != null)
            {
                foreach (var dev in svc.DS4Controllers)
                {
                    if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                    string path = dev.HidDevice?.DevicePath;
                    if (string.IsNullOrWhiteSpace(path)) continue;
                    string id = Global.GetInstanceIdFromDevicePath(path);
                    if (!string.IsNullOrWhiteSpace(id) && !instanceIds.Contains(id, StringComparer.OrdinalIgnoreCase))
                        instanceIds.Add(id);
                }
            }

            if (instanceIds.Count == 0)
            {
                return new SteamReclaimResultDto
                {
                    Ok = true,
                    ReclaimedCount = 0,
                    SteamRunning = steamRunning,
                    Message = "HidHide verificado y Visor en lista blanca. No hay ningún mando físico activo que reiniciar ahora."
                };
            }

            bool isAdmin = Global.IsAdministrator();
            int reclaimed = 0;
            string lastErr = "";
            string pnputil = Path.Combine(Environment.SystemDirectory, "pnputil.exe");

            foreach (string id in instanceIds)
            {
                ct.ThrowIfCancellationRequested();
                try
                {
                    ProcessStartInfo psi;
                    if (isAdmin)
                    {
                        psi = new ProcessStartInfo(pnputil)
                        {
                            UseShellExecute = false,
                            CreateNoWindow = true,
                            RedirectStandardOutput = true,
                            RedirectStandardError = true
                        };
                        psi.ArgumentList.Add("/restart-device");
                        psi.ArgumentList.Add(id);
                    }
                    else
                    {
                        psi = new ProcessStartInfo(pnputil, $"/restart-device \"{id}\"")
                        {
                            UseShellExecute = true,
                            Verb = "runas",
                            WindowStyle = ProcessWindowStyle.Hidden
                        };
                    }

                    using var proc = Process.Start(psi);
                    if (proc == null) continue;
                    using var timeout = CancellationTokenSource.CreateLinkedTokenSource(ct);
                    timeout.CancelAfter(TimeSpan.FromSeconds(15));
                    await proc.WaitForExitAsync(timeout.Token).ConfigureAwait(false);
                    if (proc.ExitCode == 0)
                    {
                        reclaimed++;
                    }
                    else
                    {
                        lastErr = $"pnputil devolvió código {proc.ExitCode}.";
                    }
                }
                catch (System.ComponentModel.Win32Exception ex) when (ex.NativeErrorCode == 1223)
                {
                    return new SteamReclaimResultDto
                    {
                        Ok = false,
                        ReclaimedCount = reclaimed,
                        RequiresAdmin = true,
                        SteamRunning = steamRunning,
                        Message = "Permiso de administrador cancelado (UAC). Se necesita para reiniciar la colección HID."
                    };
                }
                catch (Exception ex)
                {
                    lastErr = ex.Message;
                }
            }

            return new SteamReclaimResultDto
            {
                Ok = reclaimed > 0,
                ReclaimedCount = reclaimed,
                RequiresAdmin = !isAdmin,
                SteamRunning = steamRunning,
                Message = reclaimed > 0
                    ? $"Recuperado {(reclaimed == 1 ? "1 mando" : $"{reclaimed} mandos")} de Steam Input sin cerrar Steam."
                    : $"No se pudo reiniciar la colección HID: {lastErr}"
            };
        }

        public SetupLogDto ReadSetupLog(int maxLines = 160)
        {
            string path = Alia5ViiperBackend.SetupLog;
            bool exists = File.Exists(path);
            return new SetupLogDto
            {
                Path = path,
                Exists = exists,
                Content = exists ? Alia5ViiperBackend.ReadRedactedLog(maxLines) : ""
            };
        }

        public bool RestartWindowsNow()
        {
            Alia5SetupResume.RestartWindows();
            return true;
        }

        private string NativeCheckpointPath => Path.Combine(_dataDir, "nexus-native-restore.json");

        private static bool IsDualSenseDevice(DS4Device dev)
        {
            if (dev == null) return false;
            string dt = dev.DeviceType.ToString();
            string dn = dev.DisplayName ?? "";
            return dt.Contains("DualSense", StringComparison.OrdinalIgnoreCase)
                || dn.Contains("DualSense", StringComparison.OrdinalIgnoreCase);
        }

        private (bool connected, string model, string connType) ProbeDualSenseSummary()
        {
            var ctrls = _service?.DS4Controllers;
            if (ctrls == null) return (false, "", "None");
            for (int i = 0; i < ctrls.Length; i++)
            {
                var dev = ctrls[i];
                if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                if (!IsDualSenseDevice(dev)) continue;
                string conn = dev.getConnectionType() == ConnectionType.BT ? "BT"
                    : dev.getConnectionType() == ConnectionType.USB ? "USB"
                    : dev.getConnectionType().ToString();
                string model = string.IsNullOrWhiteSpace(dev.DisplayName) ? "DualSense" : dev.DisplayName;
                return (true, model, conn);
            }
            return (false, "", "None");
        }

        private (bool installed, bool active) ProbeHidHideState()
        {
            try { Global.RefreshHidHideInfo(); } catch { }
            bool installed = Global.hidHideInstalled;
            bool active = false;
            if (installed)
            {
                try
                {
                    using var hh = new DS4WinWPF.DS4Control.HidHideAPIDevice(writeAccess: false);
                    if (hh.IsOpen()) active = hh.GetActiveState();
                }
                catch { }
            }
            return (installed, active);
        }

        private void SaveNativeCheckpoint(NativeRestoreCheckpoint cp)
        {
            if (string.IsNullOrWhiteSpace(_dataDir)) return;
            string path = NativeCheckpointPath;
            string tmp = path + ".tmp";
            string json = JsonSerializer.Serialize(cp, IpcJson.Options);
            File.WriteAllText(tmp, json);
            File.Move(tmp, path, overwrite: true);
        }

        private NativeRestoreCheckpoint LoadNativeCheckpoint()
        {
            try
            {
                string path = NativeCheckpointPath;
                if (!File.Exists(path)) return null;
                string json = File.ReadAllText(path);
                return JsonSerializer.Deserialize<NativeRestoreCheckpoint>(json, IpcJson.Options);
            }
            catch
            {
                return null;
            }
        }

        private void DeleteNativeCheckpoint()
        {
            try
            {
                string path = NativeCheckpointPath;
                if (File.Exists(path)) File.Delete(path);
            }
            catch { }
        }

        public NativeSessionStatusDto GetNativeStatus(bool recoveredPending = false, string message = "")
        {
            lock (_nativeLock)
            {
                var (dsConn, dsModel, connType) = ProbeDualSenseSummary();
                var (hhInst, hhAct) = ProbeHidHideState();
                var cp = _nativeSession;
                return new NativeSessionStatusDto
                {
                    Active = cp != null,
                    Mode = cp?.Mode ?? "idle",
                    GameId = cp?.GameId ?? "",
                    GameName = cp?.GameName ?? "",
                    BtPolicy = cp?.BtPolicy ?? "nativeOnly",
                    ReleasedSlots = cp?.ReleasedSlots?.ToArray() ?? Array.Empty<int>(),
                    HidHideInstalled = hhInst,
                    HidHideActive = hhAct,
                    HidHideWasActive = cp?.HidHideWasActive ?? hhAct,
                    DualSenseConnected = dsConn,
                    DualSenseModel = dsModel,
                    ConnectionType = connType,
                    RecoveredPending = recoveredPending,
                    Message = message ?? ""
                };
            }
        }

        private void ReapplyActiveSessionOnHotplug()
        {
            NativeRestoreCheckpoint cp;
            lock (_nativeLock) { cp = _nativeSession; }
            if (cp == null || cp.Mode == "native") return;
            var svc = _service;
            var ctrls = svc?.DS4Controllers;
            if (svc?.running != true || ctrls == null) return;

            OutContType target = cp.Mode == "playstation" ? OutContType.ViiperDualSense : OutContType.ViiperX360;
            for (int i = 0; i < ctrls.Length; i++)
            {
                var dev = ctrls[i];
                if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                try
                {
                    if (!string.IsNullOrWhiteSpace(cp.TargetProfileName) &&
                        !string.Equals(Global.ProfilePath[i], cp.TargetProfileName, StringComparison.OrdinalIgnoreCase))
                    {
                        Global.ProfilePath[i] = cp.TargetProfileName;
                        if (i < Global.OlderProfilePath.Length) Global.OlderProfilePath[i] = cp.TargetProfileName;
                        Global.LoadProfile(i, true, svc);
                    }
                    if (i < Global.OutContType.Length && Global.OutContType[i].Normalize() != target)
                    {
                        svc.UnplugOutDev(i, dev, immediate: true, force: true);
                        Global.OutContType[i] = target;
                        svc.PluginOutDev(i, dev, target);
                    }
                    bool? effTriggers = cp.Mode == "reading" ? false : cp.SessionTriggersEnabled;
                    bool? effHaptics = cp.Mode == "reading" ? false : cp.SessionAudioHapticsEnabled;
                    if (effTriggers.HasValue || effHaptics.HasValue || cp.SessionAudioHapticsGain.HasValue || !string.IsNullOrWhiteSpace(cp.SessionAudioEndpointId))
                    {
                        ApplySessionFeedbackOverride(i, dev, effTriggers, effHaptics, cp.SessionAudioHapticsGain, cp.SessionAudioEndpointId);
                    }
                }
                catch (Exception ex)
                {
                    AppLogger.LogToGui($"[Session] Error re-aplicando sesión tras reconexión slot {i}: {ex.Message}", true);
                }
            }
        }

        public List<object> ListAudioRenderDevices()
        {
            var result = new List<object>();
            try
            {
                using var enumerator = new NAudio.CoreAudioApi.MMDeviceEnumerator();
                string defaultId = null;
                try
                {
                    using var def = enumerator.GetDefaultAudioEndpoint(NAudio.CoreAudioApi.DataFlow.Render, NAudio.CoreAudioApi.Role.Multimedia);
                    defaultId = def?.ID;
                }
                catch { }
                foreach (var ep in enumerator.EnumerateAudioEndPoints(NAudio.CoreAudioApi.DataFlow.Render, NAudio.CoreAudioApi.DeviceState.Active))
                {
                    try
                    {
                        bool isCtrl = DualSenseAudioPassthrough.IsControllerAudioEndpoint(ep);
                        result.Add(new
                        {
                            id = ep.ID,
                            name = ep.FriendlyName,
                            isDefault = string.Equals(ep.ID, defaultId, StringComparison.Ordinal),
                            isControllerAudio = isCtrl
                        });
                    }
                    catch { }
                    finally { ep.Dispose(); }
                }
            }
            catch (Exception ex)
            {
                AppLogger.LogToGui($"[Audio] Error enumerando salidas de audio: {ex.Message}", true);
            }
            return result;
        }

        private void ApplySessionFeedbackOverride(
            int slot,
            DS4Device dev,
            bool? triggersEnabled,
            bool? hapticsEnabled,
            int? hapticsGain = null,
            string preferredAudioEndpointId = null)
        {
            if (triggersEnabled.HasValue && slot >= 0 && slot < Global.store.triggerLabSettings.Length)
            {
                var st = (Global.store.triggerLabSettings[slot] ?? new TriggerLabProfileSettings()).Normalize();
                st.Enabled = triggersEnabled.Value;
                Global.store.triggerLabSettings[slot] = st;
                ApplyTriggerLabLive(slot, st);
            }

            bool applyHaptics = hapticsEnabled.HasValue || hapticsGain.HasValue || preferredAudioEndpointId != null;
            if (applyHaptics && slot >= 0 && slot < Global.store.audioHapticsSettings.Length)
            {
                bool prevEnabled = Global.store.audioHapticsSettings[slot]?.Enabled == true;
                var ah = (Global.store.audioHapticsSettings[slot] ?? new AudioHapticsProfileSettings()).Clone();
                if (hapticsEnabled.HasValue) ah.Enabled = hapticsEnabled.Value;
                if (hapticsGain.HasValue) ah.GainPercent = Math.Clamp(hapticsGain.Value, AudioHapticsProfileSettings.MinimumGainPercent, AudioHapticsProfileSettings.MaximumGainPercent);
                if (preferredAudioEndpointId != null) ah.PreferredAudioEndpointId = preferredAudioEndpointId.Trim();
                ah.Normalize();
                Global.store.audioHapticsSettings[slot] = ah;
                bool speakerChanged = false;
                if (!ah.StreamAppAudioToController && slot < Global.DualSenseEnableSpeakerOutput.Length && Global.DualSenseEnableSpeakerOutput[slot])
                {
                    Global.DualSenseEnableSpeakerOutput[slot] = false;
                    speakerChanged = true;
                }
                if (_service != null && _service.running && dev != null)
                {
                    try { _service.PreviewNexusAudio(slot, dev, ah); }
                    catch (Exception ex)
                    {
                        AppLogger.LogToGui($"[AudioHaptics] Error aplicando override en slot {slot}: {ex.Message}", true);
                    }
                    if (speakerChanged || ah.Enabled != prevEnabled)
                    {
                        try { _service.RefreshDualSenseAudioRouting(slot); } catch { }
                    }
                }
            }
        }

        public NativeSessionStatusDto EnterGameMode(
            string gameId,
            string gameName,
            string mode,
            string btPolicy,
            string profileName = "",
            bool? audioHapticsEnabled = null,
            bool? triggersEnabled = null,
            bool gyroDsuEnabled = false,
            int? audioHapticsGain = null,
            string audioDeviceId = "")
        {
            string normMode = (mode ?? "immersive").Trim().ToLowerInvariant();
            if (normMode is "lectura" or "mouse")
                normMode = "reading";
            if (normMode is not ("native" or "immersive" or "playstation" or "reading"))
                normMode = "immersive";
            string normBt = string.Equals(btPolicy, "audioHapticsBt", StringComparison.OrdinalIgnoreCase)
                ? "audioHapticsBt"
                : "nativeOnly";

            lock (_nativeLock)
            {
                if (_nativeSession != null)
                {
                    RestoreFromCheckpointLocked(_nativeSession);
                    _nativeSession = null;
                    DeleteNativeCheckpoint();
                }

                var (hhInst, hhAct) = ProbeHidHideState();
                var cp = new NativeRestoreCheckpoint
                {
                    GameId = gameId ?? "",
                    GameName = gameName ?? "",
                    Mode = normMode,
                    BtPolicy = normBt,
                    HidHideWasActive = hhAct,
                    TimestampMs = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds()
                };

                var svc = _service;
                var ctrls = svc?.DS4Controllers;
                string msg;

                // Snapshot current profile / Trigger Lab / Audio Haptics on connected slots so ExitGameMode always restores cleanly.
                if (ctrls != null && svc?.running == true)
                {
                    for (int i = 0; i < ctrls.Length; i++)
                    {
                        var dev = ctrls[i];
                        if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                        if (_visorMinimizedMouseActive && _preMinimizeProfiles.TryGetValue(i, out string preMin) && !string.IsNullOrWhiteSpace(preMin))
                            cp.PreviousProfiles[i] = preMin;
                        else if (i < Global.ProfilePath.Length && !string.IsNullOrWhiteSpace(Global.ProfilePath[i]))
                            cp.PreviousProfiles[i] = Global.ProfilePath[i];
                        if (i < Global.store.triggerLabSettings.Length && Global.store.triggerLabSettings[i] != null)
                            cp.PreviousTriggersEnabled[i] = Global.store.triggerLabSettings[i].Enabled;
                        if (i < Global.store.audioHapticsSettings.Length && Global.store.audioHapticsSettings[i] != null)
                            cp.PreviousHapticsEnabled[i] = Global.store.audioHapticsSettings[i].Enabled;
                    }
                }
                _visorMinimizedMouseActive = false;
                _preMinimizeProfiles.Clear();

                if (normMode == "native")
                {
                    var dsInstances = new List<string>();
                    if (ctrls != null && svc?.running == true)
                    {
                        for (int i = 0; i < ctrls.Length; i++)
                        {
                            var dev = ctrls[i];
                            if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                            if (!IsDualSenseDevice(dev)) continue;

                            cp.ReleasedSlots.Add(i);
                            if (i < Global.OutContType.Length)
                                cp.PreviousOutTypes[i] = Global.OutContType[i].ToString();

                            string path = dev.HidDevice?.DevicePath;
                            if (!string.IsNullOrWhiteSpace(path))
                            {
                                string inst = Global.GetInstanceIdFromDevicePath(path);
                                if (!string.IsNullOrWhiteSpace(inst) && !dsInstances.Contains(inst, StringComparer.OrdinalIgnoreCase))
                                    dsInstances.Add(inst);
                            }
                        }
                    }

                    // Persist checkpoint BEFORE mutating HidHide or virtual slots.
                    if (hhInst && hhAct)
                    {
                        try
                        {
                            using var hh = new DS4WinWPF.DS4Control.HidHideAPIDevice(writeAccess: false);
                            if (hh.IsOpen() && hh.TryGetBlacklist(out var bl) && bl != null)
                            {
                                foreach (string inst in dsInstances)
                                {
                                    if (bl.Any(x => string.Equals(x, inst, StringComparison.OrdinalIgnoreCase)))
                                        cp.RemovedBlacklist.Add(inst);
                                }
                            }
                        }
                        catch { }
                        if (cp.RemovedBlacklist.Count == 0)
                            cp.HidHideDisabledGlobally = true;
                    }

                    _nativeSession = cp;
                    SaveNativeCheckpoint(cp);

                    // 1. Disable Trigger Lab and (unless BT + audioHapticsBt) Audio Haptics so the game owns native DualSense feedback.
                    if (ctrls != null && svc?.running == true)
                    {
                        foreach (int slot in cp.ReleasedSlots)
                        {
                            try
                            {
                                var dev = ctrls[slot];
                                if (dev == null) continue;
                                bool keepBtAudioHaptics = dev.getConnectionType() == ConnectionType.BT && normBt == "audioHapticsBt";
                                ApplySessionFeedbackOverride(slot, dev, triggersEnabled: false, hapticsEnabled: keepBtAudioHaptics);
                            }
                            catch (Exception ex)
                            {
                                AppLogger.LogToGui($"[Native] No se pudo pausar sensaciones slot {slot}: {ex.Message}", true);
                            }
                        }
                    }

                    // 2. Unplug virtual VIIPER outputs on DualSense slots (zero double input).
                    if (ctrls != null && svc?.running == true)
                    {
                        foreach (int slot in cp.ReleasedSlots)
                        {
                            try
                            {
                                var dev = ctrls[slot];
                                if (dev != null)
                                    svc.UnplugOutDev(slot, dev, immediate: true, force: true);
                            }
                            catch (Exception ex)
                            {
                                AppLogger.LogToGui($"[Native] No se pudo desenchufar salida virtual slot {slot}: {ex.Message}", true);
                            }
                        }
                    }

                    // 3. Release physical DualSense from HidHide so the game sees it directly.
                    if (hhInst && hhAct)
                    {
                        try
                        {
                            using var hh = new DS4WinWPF.DS4Control.HidHideAPIDevice(writeAccess: true);
                            if (hh.IsOpen())
                            {
                                if (cp.RemovedBlacklist.Count > 0 && hh.TryGetBlacklist(out var bl) && bl != null)
                                {
                                    var next = bl.Where(x => !cp.RemovedBlacklist.Contains(x, StringComparer.OrdinalIgnoreCase)).ToList();
                                    hh.SetBlacklist(next);
                                }
                                else
                                {
                                    hh.SetActiveState(false);
                                }
                            }
                        }
                        catch (Exception ex)
                        {
                            AppLogger.LogToGui($"[Native] No se pudo liberar HidHide temporalmente: {ex.Message}", true);
                        }
                    }

                    msg = cp.ReleasedSlots.Count > 0
                        ? $"Modo nativo directo activado para {cp.GameName} ({cp.ReleasedSlots.Count} DualSense liberado)."
                        : $"Modo nativo directo preparado para {cp.GameName}.";
                }
                else
                {
                    OutContType target = normMode == "playstation" ? OutContType.ViiperDualSense : OutContType.ViiperX360;
                    string targetProfile = !string.IsNullOrWhiteSpace(profileName)
                        ? profileName.Trim()
                        : (normMode == "reading" ? "Visor-Lectura" : "");

                    if (normMode == "reading")
                        EnsureBuiltInCategoryProfiles();

                    if (ctrls != null && svc?.running == true)
                    {
                        for (int i = 0; i < ctrls.Length; i++)
                        {
                            var dev = ctrls[i];
                            if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                            if (i < Global.OutContType.Length && Global.OutContType[i].Normalize() != target)
                            {
                                cp.PreviousOutTypes[i] = Global.OutContType[i].ToString();
                                cp.ReleasedSlots.Add(i);
                            }
                        }
                    }

                    // Temporarily start DSX UDP (6969) in PlayStation mode or DSU UDP (26760) for Switch/Emulators if not already running.
                    if (svc?.running == true)
                    {
                        if (normMode == "playstation" && !svc.DSXUDPServerRunning)
                        {
                            try
                            {
                                Global.SetUsingDSXUDPServer(true);
                                svc.ChangeDSXUDPStatus(true);
                                if (svc.DSXUDPServerRunning) cp.StartedDsxServer = true;
                            }
                            catch (Exception ex)
                            {
                                AppLogger.LogToGui($"[Mode] No se pudo iniciar servidor DSX UDP: {ex.Message}", true);
                            }
                        }

                        if (gyroDsuEnabled && !Global.isUsingUDPServer())
                        {
                            try
                            {
                                Global.setUsingUDPServer(true);
                                svc.ChangeUDPStatus(true);
                                cp.StartedDsuServer = true;
                            }
                            catch (Exception ex)
                            {
                                AppLogger.LogToGui($"[Mode] No se pudo iniciar servidor DSU UDP: {ex.Message}", true);
                            }
                        }
                    }

                    _nativeSession = cp;
                    cp.TargetProfileName = targetProfile;
                    cp.SessionAudioHapticsEnabled = audioHapticsEnabled;
                    cp.SessionAudioHapticsGain = audioHapticsGain;
                    cp.SessionTriggersEnabled = triggersEnabled;
                    cp.SessionAudioEndpointId = audioDeviceId ?? "";
                    if (cp.PreviousOutTypes.Count > 0 || cp.PreviousProfiles.Count > 0 || cp.StartedDsxServer || cp.StartedDsuServer)
                        SaveNativeCheckpoint(cp);

                    if (ctrls != null && svc?.running == true)
                    {
                        // 1. Apply profile first if needed (e.g. Visor-Lectura or Visor-Switch-Gyro).
                        if (!string.IsNullOrWhiteSpace(targetProfile))
                        {
                            for (int i = 0; i < ctrls.Length; i++)
                            {
                                var dev = ctrls[i];
                                if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                                if (!string.Equals(Global.ProfilePath[i], targetProfile, StringComparison.OrdinalIgnoreCase))
                                {
                                    try
                                    {
                                        Global.ProfilePath[i] = targetProfile;
                                        if (i < Global.OlderProfilePath.Length) Global.OlderProfilePath[i] = targetProfile;
                                        Global.LoadProfile(i, true, svc);
                                    }
                                    catch (Exception ex)
                                    {
                                        AppLogger.LogToGui($"[Mode] No se pudo aplicar perfil '{targetProfile}' slot {i}: {ex.Message}", true);
                                    }
                                }
                            }
                        }

                        // 2. Switch virtual output device if needed.
                        foreach (int slot in cp.ReleasedSlots)
                        {
                            try
                            {
                                var dev = ctrls[slot];
                                if (dev == null) continue;
                                svc.UnplugOutDev(slot, dev, immediate: true, force: true);
                                Global.OutContType[slot] = target;
                                svc.PluginOutDev(slot, dev, target);
                            }
                            catch (Exception ex)
                            {
                                AppLogger.LogToGui($"[Mode] Error cambiando salida virtual slot {slot} a {target}: {ex.Message}", true);
                            }
                        }

                        // 3. Apply session Trigger Lab / Audio Haptics overrides (reading always forces both off).
                        bool? effTriggers = normMode == "reading" ? false : triggersEnabled;
                        bool? effHaptics = normMode == "reading" ? false : audioHapticsEnabled;
                        int? effGain = normMode == "reading" ? null : audioHapticsGain;
                        string effEndpoint = normMode == "reading" ? "" : (audioDeviceId ?? "");
                        if (effTriggers.HasValue || effHaptics.HasValue || effGain.HasValue || !string.IsNullOrWhiteSpace(effEndpoint))
                        {
                            for (int i = 0; i < ctrls.Length; i++)
                            {
                                var dev = ctrls[i];
                                if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                                try { ApplySessionFeedbackOverride(i, dev, effTriggers, effHaptics, effGain, effEndpoint); }
                                catch (Exception ex) { AppLogger.LogToGui($"[Mode] Error aplicando feedback slot {i}: {ex.Message}", true); }
                            }
                        }
                    }

                    msg = normMode switch
                    {
                        "playstation" => $"Salida PlayStation / DSX aplicada para {cp.GameName}.",
                        "reading" => $"Modo Ratón / Lectura ({(string.IsNullOrWhiteSpace(targetProfile) ? "Visor-Lectura" : targetProfile)}) aplicado para {cp.GameName}.",
                        _ => $"Modo Inmersivo (Xbox 360 + Nexus) aplicado para {cp.GameName}."
                    };
                }

                var st = GetNativeStatus(recoveredPending: false, message: msg);
                _lightbar?.RefreshNow(false);
                EmitIfSubscribed("native", st);
                EmitControllersSnapshot(force: true);
                return st;
            }
        }

        private void RestoreFromCheckpointLocked(NativeRestoreCheckpoint cp)
        {
            if (cp == null) return;

            // 1. Restore HidHide state first so physical controller is hidden again before replugging virtual output.
            if (Global.hidHideInstalled && cp.HidHideWasActive)
            {
                try
                {
                    using var hh = new DS4WinWPF.DS4Control.HidHideAPIDevice(writeAccess: true);
                    if (hh.IsOpen())
                    {
                        if (cp.RemovedBlacklist.Count > 0 && hh.TryGetBlacklist(out var bl) && bl != null)
                        {
                            var restored = new List<string>(bl);
                            foreach (string inst in cp.RemovedBlacklist)
                            {
                                if (!restored.Contains(inst, StringComparer.OrdinalIgnoreCase))
                                    restored.Add(inst);
                            }
                            hh.SetBlacklist(restored);
                        }
                        if (cp.HidHideDisabledGlobally)
                        {
                            hh.SetActiveState(true);
                        }
                    }
                }
                catch (Exception ex)
                {
                    AppLogger.LogToGui($"[Native] No se pudo restaurar HidHide: {ex.Message}", true);
                }
            }

            // 2. Restore temporary network servers (DSX / DSU) if started for the game session.
            var svc = _service;
            if (svc?.running == true)
            {
                if (cp.StartedDsxServer)
                {
                    try
                    {
                        Global.SetUsingDSXUDPServer(false);
                        svc.ChangeDSXUDPStatus(false);
                    }
                    catch { }
                }
                if (cp.StartedDsuServer)
                {
                    try
                    {
                        Global.setUsingUDPServer(false);
                        svc.ChangeUDPStatus(false);
                    }
                    catch { }
                }
            }

            // 3. Replug virtual outputs or restore previous OutContType on slots still connected.
            var ctrls = svc?.DS4Controllers;
            if (ctrls != null && svc?.running == true)
            {
                foreach (int slot in cp.ReleasedSlots)
                {
                    if (slot < 0 || slot >= ctrls.Length) continue;
                    var dev = ctrls[slot];
                    if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                    try
                    {
                        OutContType prev = OutContType.None;
                        if (cp.PreviousOutTypes.TryGetValue(slot, out string prevStr) && Enum.TryParse(prevStr, out OutContType parsed))
                            prev = parsed;

                        if (cp.Mode != "native")
                            svc.UnplugOutDev(slot, dev, immediate: true, force: true);

                        if (prev != OutContType.None && slot < Global.OutContType.Length)
                            Global.OutContType[slot] = prev;

                        svc.PluginOutDev(slot, dev, prev);
                    }
                    catch (Exception ex)
                    {
                        AppLogger.LogToGui($"[Native] No se pudo reconectar salida virtual slot {slot}: {ex.Message}", true);
                    }
                }

                // 4. Restore previous profile on slots where a game/category profile was loaded.
                if (cp.PreviousProfiles != null)
                {
                    foreach (var kv in cp.PreviousProfiles)
                    {
                        int slot = kv.Key;
                        string prevProfile = kv.Value;
                        if (slot < 0 || slot >= ctrls.Length || string.IsNullOrWhiteSpace(prevProfile)) continue;
                        var dev = ctrls[slot];
                        if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                        if (!string.Equals(Global.ProfilePath[slot], prevProfile, StringComparison.OrdinalIgnoreCase))
                        {
                            try
                            {
                                Global.ProfilePath[slot] = prevProfile;
                                if (slot < Global.OlderProfilePath.Length) Global.OlderProfilePath[slot] = prevProfile;
                                Global.LoadProfile(slot, true, svc);
                            }
                            catch (Exception ex)
                            {
                                AppLogger.LogToGui($"[Mode] No se pudo restaurar perfil '{prevProfile}' slot {slot}: {ex.Message}", true);
                            }
                        }
                    }
                }

                // 5. Restore Trigger Lab & Audio Haptics enabled flags on slots still connected.
                for (int i = 0; i < ctrls.Length; i++)
                {
                    var dev = ctrls[i];
                    if (dev == null || dev.IsRemoved || dev.IsRemoving) continue;
                    bool? prevTl = cp.PreviousTriggersEnabled != null && cp.PreviousTriggersEnabled.TryGetValue(i, out bool tlVal) ? tlVal : null;
                    bool? prevAh = cp.PreviousHapticsEnabled != null && cp.PreviousHapticsEnabled.TryGetValue(i, out bool ahVal) ? ahVal : null;
                    if (prevTl.HasValue || prevAh.HasValue)
                    {
                        try { ApplySessionFeedbackOverride(i, dev, prevTl, prevAh); }
                        catch { }
                    }
                }
            }
        }

        public NativeSessionStatusDto ExitGameMode(bool force = false)
        {
            lock (_nativeLock)
            {
                var cp = _nativeSession ?? LoadNativeCheckpoint();
                bool had = cp != null;
                if (cp != null)
                {
                    RestoreFromCheckpointLocked(cp);
                    _nativeSession = null;
                    DeleteNativeCheckpoint();
                }
                else if (force)
                {
                    DeleteNativeCheckpoint();
                }
                if (!_visorWindowOpen)
                {
                    ApplyMinimizedMouseModeLocked();
                }
                _lightbar?.RefreshNow(false);
                string msg = had
                    ? "DualSense restaurado al motor Nexus."
                    : "No había sesión de modo nativo activa.";
                var st = GetNativeStatus(recoveredPending: false, message: msg);
                _lightbar?.RefreshNow(false);
                EmitIfSubscribed("native", st);
                EmitControllersSnapshot(force: true);
                return st;
            }
        }

        public NativeSessionStatusDto RecoverNativeSession()
        {
            lock (_nativeLock)
            {
                var cp = LoadNativeCheckpoint();
                if (cp == null)
                {
                    return GetNativeStatus(recoveredPending: false, message: "");
                }
                RestoreFromCheckpointLocked(cp);
                _nativeSession = null;
                DeleteNativeCheckpoint();
                string msg = string.IsNullOrWhiteSpace(cp.GameName)
                    ? "Se restauró HidHide tras una partida nativa interrumpida."
                    : $"Se restauró HidHide tras cerrarse «{cp.GameName}» de forma inesperada.";
                var st = GetNativeStatus(recoveredPending: true, message: msg);
                EmitIfSubscribed("native", st);
                EmitControllersSnapshot(force: true);
                return st;
            }
        }

        public string[] Subscribe(IEnumerable<string> topics)
        {
            lock (_subLock)
            {
                foreach (var t in topics ?? Array.Empty<string>())
                {
                    if (!string.IsNullOrWhiteSpace(t)) _subscriptions.Add(t.Trim());
                }
                return _subscriptions.ToArray();
            }
        }

        public string[] Unsubscribe(IEnumerable<string> topics)
        {
            lock (_subLock)
            {
                foreach (var t in topics ?? Array.Empty<string>())
                {
                    if (!string.IsNullOrWhiteSpace(t)) _subscriptions.Remove(t.Trim());
                }
                return _subscriptions.ToArray();
            }
        }

        private void EmitControllersSnapshot(bool force)
        {
            if (!IsSubscribed("controllers")) return;
            var list = ListControllers();
            string json = JsonSerializer.Serialize(list, IpcJson.Options);
            if (!force && string.Equals(json, _lastControllersJson, StringComparison.Ordinal))
                return;
            _lastControllersJson = json;
            _emitEvent("controllers", list);
        }

        private bool IsSubscribed(string topic)
        {
            lock (_subLock) return _subscriptions.Contains(topic);
        }

        private void EmitIfSubscribed(string topic, object payload)
        {
            if (IsSubscribed(topic))
            {
                _emitEvent(topic, payload);
            }
        }

        private const uint CM_GET_DEVICE_INTERFACE_LIST_PRESENT = 0x00000000;
        private const uint CR_SUCCESS = 0x00000000;

        [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
        private static extern uint CM_Get_Device_Interface_List_SizeW(
            out uint pulLen,
            ref Guid interfaceClassGuid,
            string pDeviceID,
            uint ulFlags);

        [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode)]
        private static extern uint CM_Get_Device_Interface_ListW(
            ref Guid interfaceClassGuid,
            string pDeviceID,
            [Out] char[] buffer,
            uint bufferLen,
            uint ulFlags);

        /// <summary>
        /// Fast, handle-free fingerprint of all currently present HID device interfaces (USB + Bluetooth)
        /// so headless hotplug triggers ControlService.HotPlug() immediately on arrival/removal.
        /// </summary>
        private static string GetHidInterfaceFingerprint()
        {
            try
            {
                Guid hidGuid = HidDevices.HidClassGuid;
                if (CM_Get_Device_Interface_List_SizeW(out uint len, ref hidGuid, null, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS || len < 2)
                {
                    return "";
                }
                char[] buf = new char[len];
                if (CM_Get_Device_Interface_ListW(ref hidGuid, null, buf, len, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS)
                {
                    return "";
                }
                var paths = new string(buf)
                    .Split('\0', StringSplitOptions.RemoveEmptyEntries);
                Array.Sort(paths, StringComparer.OrdinalIgnoreCase);
                return string.Join("|", paths);
            }
            catch
            {
                return "";
            }
        }

        public void Dispose()
        {
            lock (_lifecycleLock)
            {
                if (_disposed) return;
                _disposed = true;
                _pollTimer?.Dispose();
                _pollTimer = null;
                _muteTimer?.Dispose();
                _muteTimer = null;
                StopHealthTimerInternal();
                try { _activeTriggerPreview?.Dispose(); } catch { }
                _activeTriggerPreview = null;
                try { _activeHapticsPreview?.Dispose(); } catch { }
                _activeHapticsPreview = null;
                try { _activeRumblePreview?.Dispose(); } catch { }
                _activeRumblePreview = null;
                _lightbar?.Dispose();
                _lightbar = null;

                try
                {
                    if (_nativeSession != null)
                    {
                        RestoreFromCheckpointLocked(_nativeSession);
                        _nativeSession = null;
                        DeleteNativeCheckpoint();
                    }
                }
                catch { }

                try
                {
                    if (_service != null)
                    {
                        _service.StopAndShutDown(immediateUnplug: true);
                    }
                }
                catch { }
            }
        }
    }
}
