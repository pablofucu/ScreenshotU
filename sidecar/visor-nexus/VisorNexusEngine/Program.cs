// VisorNexusEngine entry point — headless .NET 10 controller engine sidecar.
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using VisorNexusEngine.Ipc;

namespace VisorNexusEngine
{
    public static class Program
    {
        [STAThread]
        public static int Main(string[] args)
        {
            if (args.Length > 0 && string.Equals(args[0], "--test-lightbar", StringComparison.OrdinalIgnoreCase))
            {
                return LightbarEffectsSelfTest.RunAll();
            }

            // DS4Windows Nexus launches a dedicated child helper process of the same executable
            // to pace unified Bluetooth DualSense output reports (lightbar, adaptive triggers,
            // rumble, speaker, and Audio Haptics). Must be handled before normal sidecar startup.
            if (DS4Windows.InputDevices.DualSenseBluetoothAudioPacer.TryRunHelper(args))
            {
                return 0;
            }

            string pipeName = $"visor-nexus-{Environment.ProcessId}";
            string dataDir = "";
            string resumeExe = "";
            int parentPid = 0;
            bool autoStart = false;

            for (int i = 0; i < args.Length; i++)
            {
                switch (args[i])
                {
                    case "--pipe" when i + 1 < args.Length:
                        pipeName = args[++i];
                        break;
                    case "--data-dir" when i + 1 < args.Length:
                        dataDir = args[++i];
                        break;
                    case "--resume-exe" when i + 1 < args.Length:
                        resumeExe = args[++i];
                        break;
                    case "--parent-pid" when i + 1 < args.Length:
                        int.TryParse(args[++i], out parentPid);
                        break;
                    case "--autostart":
                        autoStart = true;
                        break;
                }
            }

            if (!string.IsNullOrWhiteSpace(resumeExe))
            {
                DS4Windows.Alia5SetupResume.ResumeExecutablePath = resumeExe;
            }

            using var shutdownSignal = new ManualResetEventSlim(false);
            PipeIpcServer server = null;
            using var host = new NexusEngineHost((evt, data) => server?.EmitEvent(evt, data));

            try
            {
                host.Initialize(dataDir);
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine($"VisorNexusEngine init failed: {ex}");
                return 2;
            }

            server = new PipeIpcServer(pipeName, (req, ct) => DispatchAsync(host, req, ct,
                (evt, data) => server?.EmitEvent(evt, data),
                () =>
                {
                    server?.RequestStop();
                    shutdownSignal.Set();
                }));

            Console.CancelKeyPress += (_, e) =>
            {
                e.Cancel = true;
                server.RequestStop();
                shutdownSignal.Set();
            };

            if (parentPid > 0)
            {
                StartParentWatchdog(parentPid, () =>
                {
                    server.RequestStop();
                    shutdownSignal.Set();
                });
            }

            server.Start();

            if (autoStart)
            {
                try { host.StartEngine(); }
                catch (Exception ex)
                {
                    Console.Error.WriteLine($"VisorNexusEngine autostart error: {ex.Message}");
                }
            }

            // Emit readiness line on stdout so the Rust supervisor knows the pipes are listening.
            Console.Out.WriteLine(JsonSerializer.Serialize(new
            {
                ready = true,
                pipe = pipeName,
                pid = Environment.ProcessId,
                version = "1.0.2"
            }, IpcJson.Options));
            Console.Out.Flush();

            shutdownSignal.Wait();
            server.Dispose();
            return 0;
        }

        private static async Task<object> DispatchAsync(NexusEngineHost host, RpcRequest req, CancellationToken ct, Action<string, object> emitEvent, Action requestShutdown)
        {
            switch (req.Method)
            {
                case "ping":
                    var st = host.GetStatus();
                    return new
                    {
                        pong = true,
                        engineVersion = st.EngineVersion,
                        pid = st.Pid,
                        running = st.Running,
                        uptimeMs = st.UptimeMs
                    };

                case "engine.status":
                    return host.GetStatus();

                case "engine.start":
                    return host.StartEngine();

                case "engine.stop":
                    bool immediate = GetBool(req.Params, "immediateUnplug", false);
                    return host.StopEngine(immediate);

                case "engine.restart":
                    return host.RestartEngine();

                case "engine.shutdown":
                    _ = Task.Run(async () =>
                    {
                        await Task.Delay(50).ConfigureAwait(false);
                        requestShutdown();
                    });
                    return new { shuttingDown = true };

                case "controllers.list":
                    host.RescanIfRunning();
                    return host.ListControllers();

                case "controllers.disconnectBt":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    return new { ok = host.DisconnectBluetooth(slot), slot };
                }

                case "controllers.linkProfile":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string profile = GetString(req.Params, "profile", "");
                    return new { ok = host.LinkProfile(slot, profile), slot, profile };
                }

                case "slots.list":
                    return host.ListOutputSlots();

                case "slots.configure":
                {
                    int index = GetInt(req.Params, "index", 0);
                    string reserveStatus = GetString(req.Params, "reserveStatus", "");
                    string permanentType = GetString(req.Params, "permanentType", "");
                    string action = GetString(req.Params, "action", "");
                    return host.ConfigureOutputSlot(index, reserveStatus, permanentType, action);
                }

                case "devices.options.get":
                    return host.GetDeviceOptions();

                case "devices.options.set":
                {
                    var dto = req.Params.HasValue
                        ? JsonSerializer.Deserialize<DeviceFamilyOptionsDto>(req.Params.Value.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SetDeviceOptions(dto);
                }

                case "profiles.list":
                    return host.ListProfiles();

                case "profiles.create":
                {
                    string name = GetString(req.Params, "name", "");
                    string preset = GetString(req.Params, "preset", "gamepad");
                    return host.CreateProfile(name, preset);
                }

                case "profiles.duplicate":
                {
                    string source = GetString(req.Params, "source", "");
                    string target = GetString(req.Params, "target", "");
                    return host.DuplicateProfile(source, target);
                }

                case "profiles.rename":
                {
                    string oldName = GetString(req.Params, "oldName", "");
                    string newName = GetString(req.Params, "newName", "");
                    return host.RenameProfile(oldName, newName);
                }

                case "profiles.delete":
                {
                    string name = GetString(req.Params, "name", "");
                    return host.DeleteProfile(name);
                }

                case "profiles.apply":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string profile = GetString(req.Params, "profile", "");
                    bool applied = host.ApplyProfile(slot, profile);
                    return new { applied, slot, profile };
                }

                case "pad.rumble":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    byte heavy = (byte)Math.Clamp(GetInt(req.Params, "heavy", 160), 0, 255);
                    byte light = (byte)Math.Clamp(GetInt(req.Params, "light", 120), 0, 255);
                    int durationMs = GetInt(req.Params, "durationMs", 220);
                    bool ok = host.Rumble(slot, heavy, light, durationMs);
                    return new { ok };
                }

                case "lightbar.override":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    byte r = (byte)Math.Clamp(GetInt(req.Params, "r", 0), 0, 255);
                    byte g = (byte)Math.Clamp(GetInt(req.Params, "g", 0), 0, 255);
                    byte b = (byte)Math.Clamp(GetInt(req.Params, "b", 0), 0, 255);
                    int ttlMs = GetInt(req.Params, "ttlMs", 0);
                    bool ok = host.OverrideLightbar(slot, r, g, b, ttlMs);
                    return new { ok };
                }

                case "lightbar.clear":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    bool ok = host.ClearLightbarOverride(slot);
                    return new { ok };
                }

                case "lightbar.getConfig":
                    return host.GetLightbarConfig();

                case "lightbar.setConfig":
                {
                    var cfg = req.Params.HasValue
                        ? JsonSerializer.Deserialize<LightbarConfigDto>(req.Params.Value.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SetLightbarConfig(cfg);
                }

                case "lightbar.resetConfig":
                    return host.ResetLightbarConfig();

                case "lightbar.setAtmos":
                {
                    string context = GetString(req.Params, "context", "home");
                    byte r = (byte)Math.Clamp(GetInt(req.Params, "r", 0), 0, 255);
                    byte g = (byte)Math.Clamp(GetInt(req.Params, "g", 168), 0, 255);
                    byte b = (byte)Math.Clamp(GetInt(req.Params, "b", 255), 0, 255);
                    return new { ok = host.SetLightbarAtmos(context, r, g, b) };
                }

                case "lightbar.setRuntimeState":
                {
                    var patch = req.Params.HasValue
                        ? JsonSerializer.Deserialize<LightbarRuntimeStateDto>(req.Params.Value.GetRawText(), IpcJson.Options)
                        : null;
                    return new { ok = host.SetLightbarRuntimeState(patch) };
                }

                case "lightbar.getStatus":
                    return host.GetLightbarStatus();

                case "lightbar.identify":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    return new { ok = host.IdentifyController(slot) };
                }

                case "lightbar.showPlayerLedMeter":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    double level01 = req.Params.HasValue && req.Params.Value.TryGetProperty("level01", out var lv) && lv.TryGetDouble(out var d) ? d : 0.0;
                    int durationMs = GetInt(req.Params, "durationMs", 1500);
                    return new { ok = host.ShowPlayerLedMeter(slot, level01, durationMs) };
                }

                case "lightbar.flash":
                {
                    string kind = GetString(req.Params, "kind", "capture");
                    byte? r = GetNullableByte(req.Params, "r");
                    byte? g = GetNullableByte(req.Params, "g");
                    byte? b = GetNullableByte(req.Params, "b");
                    int durationMs = GetInt(req.Params, "durationMs", 0);
                    int pulses = GetInt(req.Params, "pulses", 0);
                    int slot = GetInt(req.Params, "slot", -1);
                    bool bypassFilter = GetBool(req.Params, "bypassFilter", false);
                    return new { ok = host.FlashLightbar(kind, r, g, b, durationMs, pulses, slot, bypassFilter) };
                }

                case "visor.windowState":
                {
                    bool open = GetBool(req.Params, "open", true);
                    return host.SetVisorWindowState(open);
                }

                case "quickswitch.get":
                    return host.GetQuickSwitchConfig();

                case "quickswitch.set":
                {
                    var dto = req.Params.HasValue
                        ? JsonSerializer.Deserialize<QuickSwitchConfigDto>(req.Params.Value.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SetQuickSwitchConfig(dto);
                }

                case "quickswitch.cycle":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    int dir = GetInt(req.Params, "dir", 1);
                    return host.CycleQuickSwitchProfile(slot, dir);
                }

                case "kbm.injectKey":
                {
                    string key = GetString(req.Params, "key", "");
                    return new { ok = host.InjectSpecialKey(key) };
                }

                case "triggers.get":
                    return host.GetTriggerLab(GetInt(req.Params, "slot", 0));

                case "triggers.set":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    var dto = req.Params.HasValue
                        ? JsonSerializer.Deserialize<TriggerLabDto>(req.Params.Value.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SetTriggerLab(slot, dto);
                }

                case "triggers.preset":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string presetId = GetString(req.Params, "presetId", "off");
                    return host.ApplyTriggerLabPreset(slot, presetId);
                }

                case "triggers.test":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    int durationMs = GetInt(req.Params, "durationMs", 6000);
                    return new { ok = host.TestTriggerLab(slot, durationMs) };
                }

                case "haptics.get":
                    return host.GetAudioHaptics(GetInt(req.Params, "slot", 0));

                case "haptics.set":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    var dto = req.Params.HasValue
                        ? JsonSerializer.Deserialize<AudioHapticsDto>(req.Params.Value.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SetAudioHaptics(slot, dto);
                }

                case "haptics.test":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    int durationMs = GetInt(req.Params, "durationMs", 3000);
                    return new { ok = host.TestAudioHaptics(slot, durationMs) };
                }

                case "haptics.telemetry":
                    return host.GetHapticsTelemetry(GetInt(req.Params, "slot", 0));

                case "setup.status":
                {
                    bool tryStart = GetBool(req.Params, "tryStartServer", false);
                    return host.GetDriverSetupStatus(tryStart);
                }

                case "setup.installCore":
                    return await host.InstallCoreDriversAsync(ct).ConfigureAwait(false);

                case "setup.resume":
                    return await host.ResumeDriverSetupAsync(ct).ConfigureAwait(false);

                case "setup.installOptional":
                {
                    string component = GetString(req.Params, "component", "");
                    return await host.InstallOptionalDriverAsync(component, ct).ConfigureAwait(false);
                }

                case "setup.repairBroker":
                    return await host.RepairViiperBrokerAsync().ConfigureAwait(false);

                case "setup.setHidHide":
                {
                    bool? hidePhys = GetNullableBool(req.Params, "hidePhysical");
                    bool? reclaim = GetNullableBool(req.Params, "reclaimSteamInput");
                    return host.SetHidHideConfig(hidePhys, reclaim);
                }

                case "setup.reclaimSteam":
                    return await host.ReclaimSteamNowAsync(ct).ConfigureAwait(false);

                case "setup.readLog":
                {
                    int maxLines = GetInt(req.Params, "maxLines", 160);
                    return host.ReadSetupLog(maxLines);
                }

                case "setup.restartWindows":
                    return new { restarted = host.RestartWindowsNow() };

                case "native.status":
                    return host.GetNativeStatus();

                case "native.enter":
                {
                    string gameId = GetString(req.Params, "gameId", "");
                    string gameName = GetString(req.Params, "gameName", "");
                    string mode = GetString(req.Params, "mode", "native");
                    string btPolicy = GetString(req.Params, "btPolicy", "nativeOnly");
                    string profileName = GetString(req.Params, "profileName", "");
                    bool? audioHapticsEnabled = req.Params.HasValue && req.Params.Value.TryGetProperty("audioHapticsEnabled", out var ahEl) && (ahEl.ValueKind == JsonValueKind.True || ahEl.ValueKind == JsonValueKind.False)
                        ? ahEl.GetBoolean()
                        : null;
                    bool? triggersEnabled = req.Params.HasValue && req.Params.Value.TryGetProperty("triggersEnabled", out var tlEl) && (tlEl.ValueKind == JsonValueKind.True || tlEl.ValueKind == JsonValueKind.False)
                        ? tlEl.GetBoolean()
                        : null;
                    bool gyroDsuEnabled = GetBool(req.Params, "gyroDsuEnabled", false);
                    int? audioHapticsGain = req.Params.HasValue && req.Params.Value.TryGetProperty("audioHapticsGain", out var ahgEl) && ahgEl.ValueKind == JsonValueKind.Number
                        ? ahgEl.GetInt32()
                        : null;
                    string audioDeviceId = GetString(req.Params, "audioDeviceId", "");
                    return host.EnterGameMode(gameId, gameName, mode, btPolicy, profileName, audioHapticsEnabled, triggersEnabled, gyroDsuEnabled, audioHapticsGain, audioDeviceId);
                }

                case "native.exit":
                {
                    bool force = GetBool(req.Params, "force", false);
                    return host.ExitGameMode(force);
                }

                case "native.recover":
                    return host.RecoverNativeSession();

                case "audio.devices":
                    return host.ListAudioRenderDevices();

                case "ipc.probeEvent":
                {
                    string token = GetString(req.Params, "token", "");
                    emitEvent?.Invoke("ipc-probe", new { token, pid = Environment.ProcessId });
                    return new { emitted = true, token };
                }

                case "telemetry.subscribe":
                {
                    var topics = GetStringList(req.Params, "topics");
                    return new { subscribed = host.Subscribe(topics) };
                }

                case "telemetry.unsubscribe":
                {
                    var topics = GetStringList(req.Params, "topics");
                    return new { subscribed = host.Unsubscribe(topics) };
                }

                // ── MDM-10: Profile Editor (Mappings, Shift, Macros, Special Actions) ──
                case "profile.editor.get":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string profile = GetString(req.Params, "profile", "");
                    return host.GetProfileEditorState(slot, profile);
                }

                case "profile.editor.setMapping":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string profile = GetString(req.Params, "profile", "");
                    bool isShift = GetBool(req.Params, "isShift", false);
                    var dto = req.Params.HasValue && req.Params.Value.TryGetProperty("mapping", out var mEl)
                        ? JsonSerializer.Deserialize<ControlMappingDto>(mEl.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SetControlMapping(slot, profile, dto, isShift);
                }

                case "profile.editor.clearMapping":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string profile = GetString(req.Params, "profile", "");
                    string control = GetString(req.Params, "control", "");
                    bool isShift = GetBool(req.Params, "isShift", false);
                    return host.ClearControlMapping(slot, profile, control, isShift);
                }

                case "profile.editor.saveSpecialAction":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string profile = GetString(req.Params, "profile", "");
                    var dto = req.Params.HasValue && req.Params.Value.TryGetProperty("action", out var aEl)
                        ? JsonSerializer.Deserialize<SpecialActionDto>(aEl.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SaveSpecialAction(slot, profile, dto);
                }

                case "profile.editor.deleteSpecialAction":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string profile = GetString(req.Params, "profile", "");
                    string name = GetString(req.Params, "name", "");
                    return host.DeleteSpecialAction(slot, profile, name);
                }

                case "profile.editor.liveInput":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    return new { pressed = host.GetLivePressedControls(slot) };
                }

                // ── MDM-11: Profile Tuning (Sticks, Bezier, Triggers, Touchpad, Gyro, Advanced) ──
                case "profile.tuning.get":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string profile = GetString(req.Params, "profile", "");
                    return host.GetProfileTuning(slot, profile);
                }

                case "profile.tuning.set":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    var dto = req.Params.HasValue && req.Params.Value.TryGetProperty("tuning", out var tEl)
                        ? JsonSerializer.Deserialize<ProfileTuningDto>(tEl.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SetProfileTuning(slot, dto);
                }

                // ── MDM-12: Nintendo Switch 1 & Switch 2 Ecosystem ──
                case "nintendo.status":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string profile = GetString(req.Params, "profile", "");
                    return host.GetNintendoStatus(slot, profile);
                }

                case "nintendo.setConfig":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    var dto = req.Params.HasValue && req.Params.Value.TryGetProperty("config", out var cEl)
                        ? JsonSerializer.Deserialize<NintendoConfigDto>(cEl.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SetNintendoConfig(slot, dto);
                }

                case "nintendo.joycon.link":
                {
                    int preferredId = GetInt(req.Params, "preferredId", 0);
                    int otherId = GetInt(req.Params, "otherId", 0);
                    bool isOriginal = GetBool(req.Params, "isOriginal", false);
                    return host.LinkNintendoJoyConsAsync(preferredId, otherId, isOriginal).GetAwaiter().GetResult();
                }

                case "nintendo.joycon.unlink":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    return host.UnlinkNintendoJoyConsAsync(slot).GetAwaiter().GetResult();
                }

                case "nintendo.switch2.pairBle":
                {
                    int candidateId = GetInt(req.Params, "candidateId", 0);
                    return host.PairSwitch2BleAsync(candidateId).GetAwaiter().GetResult();
                }

                case "nintendo.calibrate":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string target = GetString(req.Params, "target", "gyro");
                    return host.CalibrateSwitch2(slot, target);
                }

                // ── MDM-13: Network Servers & Integrations (DSU, DSX, Sunshine/Moonlight, OSC, OpenRGB, Game Bar, vJoy) ──
                case "network.status":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    return host.GetNetworkStatus(slot);
                }

                case "network.setConfig":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    var dto = req.Params.HasValue && req.Params.Value.TryGetProperty("config", out var cEl)
                        ? JsonSerializer.Deserialize<NetworkConfigDto>(cEl.GetRawText(), IpcJson.Options)
                        : null;
                    return host.SetNetworkConfig(slot, dto);
                }

                case "network.openGameBar":
                    return host.TriggerGameBar();

                // ── MDM-14: Live Readings, Health, Feedback Wizard, XInput, Backups & Logs ──
                case "diag.readings":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    return host.GetLiveReadings(slot);
                }

                case "diag.health.start":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    return host.StartHealthCapture(slot);
                }

                case "diag.health.stop":
                    return host.StopHealthCapture();

                case "diag.health.status":
                    return host.GetHealthStatus();

                case "diag.feedback.test":
                {
                    int slot = GetInt(req.Params, "slot", 0);
                    string kind = GetString(req.Params, "kind", "rumble");
                    return host.RunFeedbackTest(slot, kind);
                }

                case "diag.xinput":
                    return host.GetXInputSnapshot();

                case "diag.logs.get":
                {
                    string query = GetString(req.Params, "query", "");
                    bool warningsOnly = GetBool(req.Params, "warningsOnly", false);
                    bool showDiag = GetBool(req.Params, "showDiagnostics", false);
                    int maxEntries = GetInt(req.Params, "maxEntries", 200);
                    return host.GetLogs(query, warningsOnly, showDiag, maxEntries);
                }

                case "diag.logs.clear":
                    return host.ClearLogs();

                case "diag.backups.list":
                    return host.ListBackups();

                case "diag.backups.create":
                    return host.CreateBackup();

                case "diag.backups.restore":
                {
                    string fileName = GetString(req.Params, "fileName", "");
                    return host.QueueRestoreBackup(fileName);
                }

                case "diag.reset.queue":
                {
                    string scope = GetString(req.Params, "scope", "appearance");
                    string profile = GetString(req.Params, "profile", "");
                    return host.QueueSelectiveReset(scope, profile);
                }

                case "diag.exportZip":
                    return host.ExportDiagnosticsZip();

                default:
                    throw new KeyNotFoundException($"Unknown method: {req.Method}");
            }
        }

        private static void StartParentWatchdog(int parentPid, Action onParentExited)
        {
            var t = new Thread(() =>
            {
                try
                {
                    using var parent = Process.GetProcessById(parentPid);
                    parent.WaitForExit();
                }
                catch { /* parent already exited */ }
                onParentExited();
            })
            {
                IsBackground = true,
                Name = "ParentWatchdog"
            };
            t.Start();
        }

        private static int GetInt(JsonElement? el, string prop, int fallback)
            => el.HasValue && el.Value.ValueKind == JsonValueKind.Object && el.Value.TryGetProperty(prop, out var v) && v.TryGetInt32(out int i) ? i : fallback;

        private static byte? GetNullableByte(JsonElement? el, string prop)
            => el.HasValue && el.Value.ValueKind == JsonValueKind.Object && el.Value.TryGetProperty(prop, out var v) && v.TryGetInt32(out int i) ? (byte)Math.Clamp(i, 0, 255) : null;

        private static bool GetBool(JsonElement? el, string prop, bool fallback)
            => el.HasValue && el.Value.ValueKind == JsonValueKind.Object && el.Value.TryGetProperty(prop, out var v) && (v.ValueKind == JsonValueKind.True || v.ValueKind == JsonValueKind.False) ? v.GetBoolean() : fallback;

        private static bool? GetNullableBool(JsonElement? el, string prop)
            => el.HasValue && el.Value.ValueKind == JsonValueKind.Object && el.Value.TryGetProperty(prop, out var v) && (v.ValueKind == JsonValueKind.True || v.ValueKind == JsonValueKind.False) ? v.GetBoolean() : null;

        private static string GetString(JsonElement? el, string prop, string fallback)
            => el.HasValue && el.Value.ValueKind == JsonValueKind.Object && el.Value.TryGetProperty(prop, out var v) && v.ValueKind == JsonValueKind.String ? (v.GetString() ?? fallback) : fallback;

        private static List<string> GetStringList(JsonElement? el, string prop)
        {
            var list = new List<string>();
            if (el.HasValue && el.Value.ValueKind == JsonValueKind.Object && el.Value.TryGetProperty(prop, out var v) && v.ValueKind == JsonValueKind.Array)
            {
                foreach (var item in v.EnumerateArray())
                {
                    if (item.ValueKind == JsonValueKind.String)
                    {
                        var s = item.GetString();
                        if (!string.IsNullOrWhiteSpace(s)) list.Add(s);
                    }
                }
            }
            return list;
        }
    }
}
