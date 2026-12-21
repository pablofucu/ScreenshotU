// Live Readings, Controller Health, Feedback Test Wizard, XInput Checker,
// Backups/Queued Restore/Selective Reset, Filterable Logs & Redacted Diagnostics ZIP (MDM-14).
// SPDX-License-Identifier: GPL-3.0-or-later

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;
using DS4Windows;

namespace VisorNexusEngine.Ipc
{
    public sealed class LiveReadingsDto
    {
        public int Slot { get; set; }
        public bool Connected { get; set; }
        public string DeviceName { get; set; } = "";
        public string ConnectionType { get; set; } = "";
        public int Battery { get; set; }
        public double LatencyMs { get; set; }
        public double ReportRateHz { get; set; }
        public byte Lx { get; set; } = 128;
        public byte Ly { get; set; } = 128;
        public byte Rx { get; set; } = 128;
        public byte Ry { get; set; } = 128;
        public double LeftOffsetPct { get; set; }
        public double RightOffsetPct { get; set; }
        public byte L2 { get; set; }
        public byte R2 { get; set; }
        public int GyroYaw { get; set; }
        public int GyroPitch { get; set; }
        public int GyroRoll { get; set; }
        public int AccelX { get; set; }
        public int AccelY { get; set; }
        public int AccelZ { get; set; }
        public bool Touch1Active { get; set; }
        public int Touch1X { get; set; }
        public int Touch1Y { get; set; }
        public bool Touch2Active { get; set; }
        public int Touch2X { get; set; }
        public int Touch2Y { get; set; }
        public List<string> PressedButtons { get; set; } = new();
    }

    public sealed class HapticsTelemetryDto
    {
        public int Slot { get; set; }
        public bool EngineRunning { get; set; }
        public bool Connected { get; set; }
        public string DeviceName { get; set; } = "";
        public string ConnectionType { get; set; } = "";
        public bool Enabled { get; set; }
        public bool RuntimeOpen { get; set; }
        public bool Active { get; set; }
        public string StatusMessage { get; set; } = "";
        public string Mode { get; set; } = "";
        public string Source { get; set; } = "";
        public string SourceDisplayName { get; set; } = "";
        public string BassFocus { get; set; } = "";
        public string Response { get; set; } = "";
        public int GainPercent { get; set; }
        public int LeftStrengthPercent { get; set; }
        public int RightStrengthPercent { get; set; }
        public bool StreamToSpeaker { get; set; }
        public int CaptureSampleRate { get; set; }
        public int CaptureChannels { get; set; }
        public float InputPeak { get; set; }
        public float OutputPeak { get; set; }
        public int LastFrameMagnitude { get; set; }
        public int MaxCapturedMagnitude { get; set; }
        public string DspEngine { get; set; } = "None";
        public bool NativeDspLoaded { get; set; }
        public byte RumbleHeavy { get; set; }
        public byte RumbleLight { get; set; }
        public long CapturedPackets { get; set; }
        public long CapturedNonSilentPackets { get; set; }
        public int QueuedFrames { get; set; }
        public long Underruns { get; set; }
        public long DtxIdleBlocks { get; set; }
        public long DtxAudioBlocks { get; set; }
        public long DtxZeroFlushBlocks { get; set; }
        public long StandaloneWrites { get; set; }
        public long StandaloneWriteFailures { get; set; }
        public long CarrierDeferrals { get; set; }
        public long GameCarrierMixes { get; set; }
        public long GameCarrierMisses { get; set; }
        public bool BluetoothTransportReady { get; set; }
        public bool BtBackpressured { get; set; }
        public bool BtSpeakerClockActive { get; set; }
        public bool BtPacerActive { get; set; }
        public long PacerRealtimePending { get; set; }
        public long PacerRealtimePresented { get; set; }
        public long PacerPresentedReports { get; set; }
        public long PacerRejectedReports { get; set; }
        public long BtWriterCompletedReports { get; set; }
        public long BtWriterDroppedReports { get; set; }
        public string LastBtStatus { get; set; } = "";
        public string PacerLastError { get; set; } = "";
        public bool SignalPreviewActive { get; set; }
        public long UsbFramesQueued { get; set; }
        public string LastTestResult { get; set; } = "";
    }

    public sealed class HealthButtonDto
    {
        public string Name { get; set; } = "";
        public bool Seen { get; set; }
    }

    public sealed class HealthReportDto
    {
        public bool Running { get; set; }
        public int Slot { get; set; }
        public int Samples { get; set; }
        public double LeftMean { get; set; }
        public double LeftPeak { get; set; }
        public double RightMean { get; set; }
        public double RightPeak { get; set; }
        public double MeanIntervalMs { get; set; }
        public double PeakIntervalMs { get; set; }
        public double EstimatedHz { get; set; }
        public int[] AxisMin { get; set; } = new int[6];
        public int[] AxisMax { get; set; } = new int[6];
        public List<HealthButtonDto> Buttons { get; set; } = new();
        public string IdleSummary { get; set; } = "";
    }

    public sealed class XInputSlotDto
    {
        public int Index { get; set; }
        public bool Connected { get; set; }
        public uint PacketNumber { get; set; }
        public ushort Buttons { get; set; }
        public string ButtonsText { get; set; } = "None";
        public byte LeftTrigger { get; set; }
        public byte RightTrigger { get; set; }
        public short LeftX { get; set; }
        public short LeftY { get; set; }
        public short RightX { get; set; }
        public short RightY { get; set; }
    }

    public sealed class NexusLogEntryDto
    {
        public long TimestampMs { get; set; }
        public string Time { get; set; } = "";
        public string Level { get; set; } = "info";
        public bool Warning { get; set; }
        public string Message { get; set; } = "";
    }

    public sealed class BackupEntryDto
    {
        public string FileName { get; set; } = "";
        public string Path { get; set; } = "";
        public long SizeBytes { get; set; }
        public long ModifiedMs { get; set; }
    }

    public sealed class BackupListDto
    {
        public string BackupsDir { get; set; } = "";
        public bool PendingRestore { get; set; }
        public bool PendingReset { get; set; }
        public List<BackupEntryDto> Items { get; set; } = new();
    }

    public sealed partial class NexusEngineHost
    {
        private readonly object _logBufferLock = new();
        private readonly LinkedList<NexusLogEntryDto> _logBuffer = new();
        private const int MaxLogBufferEntries = 500;

        private readonly object _healthLock = new();
        private NexusHealthCapture _healthCapture;
        private Timer _healthTimer;
        private int _healthSlot;

        private void RecordLogEntry(string message, bool warning, DateTime time)
        {
            var entry = new NexusLogEntryDto
            {
                TimestampMs = new DateTimeOffset(time.Kind == DateTimeKind.Unspecified ? DateTime.SpecifyKind(time, DateTimeKind.Local) : time).ToUnixTimeMilliseconds(),
                Time = time.ToString("HH:mm:ss"),
                Level = warning ? "warn" : "info",
                Warning = warning,
                Message = message ?? "",
            };
            lock (_logBufferLock)
            {
                _logBuffer.AddLast(entry);
                while (_logBuffer.Count > MaxLogBufferEntries)
                {
                    _logBuffer.RemoveFirst();
                }
            }
        }

        private void StopHealthTimerInternal()
        {
            lock (_healthLock)
            {
                _healthTimer?.Dispose();
                _healthTimer = null;
            }
        }

        private void ApplyPendingMaintenanceAtStartup()
        {
            try
            {
                NexusMaintenance.ApplyRestore(_dataDir);
            }
            catch (Exception ex)
            {
                _lastError = $"Pending restore error: {ex.Message}";
            }

            try
            {
                NexusMaintenance.ApplyPending(_dataDir);
            }
            catch (Exception ex)
            {
                _lastError = $"Pending reset error: {ex.Message}";
            }
        }

        public HapticsTelemetryDto GetHapticsTelemetry(int slot = 0)
        {
            slot = ClampSlot(slot);
            var dto = new HapticsTelemetryDto
            {
                Slot = slot,
                EngineRunning = _service != null && _service.running,
            };

            if (slot < Global.store.audioHapticsSettings.Length)
            {
                var ah = Global.store.audioHapticsSettings[slot] ?? new AudioHapticsProfileSettings();
                dto.Enabled = ah.Enabled;
                dto.Mode = ah.Mode.ToString();
                dto.Source = ah.Source.ToString();
                dto.BassFocus = ah.BassFocus.ToString();
                dto.Response = ah.Response.ToString();
                dto.GainPercent = ah.GainPercent;
                dto.LeftStrengthPercent = ah.LeftStrengthPercent;
                dto.RightStrengthPercent = ah.RightStrengthPercent;
                dto.StreamToSpeaker = ah.StreamAppAudioToController || Global.DualSenseEnableSpeakerOutput[slot];
            }

            if (_service == null || !_service.running)
            {
                dto.StatusMessage = "Motor detenido.";
                return dto;
            }

            var dev = _service.DS4Controllers != null && slot < _service.DS4Controllers.Length
                ? _service.DS4Controllers[slot]
                : null;
            if (dev != null)
            {
                dto.Connected = true;
                dto.DeviceName = dev.DisplayName ?? dev.DeviceType.ToString();
                dto.ConnectionType = dev.getConnectionType().ToString();
            }

            AudioHapticsTelemetry t = _service.GetAudioHapticsTelemetry(slot);
            dto.RuntimeOpen = t.RuntimeOpen;
            dto.Active = t.Active;
            dto.StatusMessage = t.StatusMessage;
            dto.SourceDisplayName = t.SourceDisplayName;
            dto.CaptureSampleRate = t.CaptureSampleRate;
            dto.CaptureChannels = t.CaptureChannels;
            dto.InputPeak = t.InputPeak;
            dto.OutputPeak = t.OutputPeak;
            dto.LastFrameMagnitude = t.LastFrameMagnitude;
            dto.MaxCapturedMagnitude = t.MaxCapturedMagnitude;
            dto.DspEngine = t.DspEngine;
            dto.NativeDspLoaded = t.NativeDspLoaded;
            dto.CapturedPackets = t.CapturedPackets;
            dto.CapturedNonSilentPackets = t.CapturedNonSilentPackets;
            dto.QueuedFrames = t.QueuedFrames;
            dto.Underruns = t.Underruns;
            dto.DtxIdleBlocks = t.DtxIdleBlocks;
            dto.DtxAudioBlocks = t.DtxAudioBlocks;
            dto.DtxZeroFlushBlocks = t.DtxZeroFlushBlocks;
            dto.StandaloneWrites = t.StandaloneWrites;
            dto.StandaloneWriteFailures = t.StandaloneWriteFailures;
            dto.CarrierDeferrals = t.CarrierDeferrals;
            dto.GameCarrierMixes = t.GameCarrierMixes;
            dto.GameCarrierMisses = t.GameCarrierMisses;
            dto.BluetoothTransportReady = t.BluetoothTransportReady;
            dto.SignalPreviewActive = t.SignalPreviewActive;
            dto.UsbFramesQueued = t.UsbFramesQueued;
            dto.LastTestResult = t.LastTestResult;

            if (dev is DS4Windows.InputDevices.DualSenseDevice ds)
            {
                dto.RumbleHeavy = ds.LeftHeavySlowRumble;
                dto.RumbleLight = ds.RightLightFastRumble;
                dto.BtBackpressured = ds.IsStandaloneBluetoothHapticsBackpressured;
                dto.BtSpeakerClockActive = ds.BluetoothSpeakerClockActive;
                dto.BtPacerActive = ds.BluetoothAudioPacerActive;
                dto.PacerRealtimePending = ds.BluetoothAudioPacerRealtimeHapticsQueueDepth;
                dto.PacerRealtimePresented = ds.BluetoothAudioPacerRealtimeHapticsPresentedCount;
                dto.PacerPresentedReports = ds.BluetoothAudioPacerPresentedReports;
                dto.PacerRejectedReports = ds.BluetoothAudioPacerRejectedReports;
                dto.BtWriterCompletedReports = ds.BluetoothRealtimeWriterCompletedReports;
                dto.BtWriterDroppedReports = ds.BluetoothRealtimeWriterDroppedReports;
                dto.LastBtStatus = ds.LastBluetoothHapticsWriteStatus ?? "";
                dto.PacerLastError = ds.BluetoothAudioPacerLastError ?? "";
            }

            return dto;
        }

        public LiveReadingsDto GetLiveReadings(int slot = 0)
        {
            slot = ClampSlot(slot);
            var dto = new LiveReadingsDto { Slot = slot };
            var dev = _service?.DS4Controllers != null && slot < _service.DS4Controllers.Length
                ? _service.DS4Controllers[slot]
                : null;

            if (dev == null)
            {
                return dto;
            }

            var st = dev.getCurrentStateRef();
            if (st == null) return dto;

            double latency = dev.Latency;
            dto.Connected = true;
            dto.DeviceName = dev.DisplayName ?? dev.DeviceType.ToString();
            dto.ConnectionType = dev.getConnectionType().ToString();
            dto.Battery = dev.getBattery();
            dto.LatencyMs = double.IsFinite(latency) ? Math.Round(latency, 2) : 0;
            dto.ReportRateHz = (double.IsFinite(latency) && latency > 0.05) ? Math.Round(1000.0 / latency, 1) : 0;

            dto.Lx = st.LX;
            dto.Ly = st.LY;
            dto.Rx = st.RX;
            dto.Ry = st.RY;
            dto.LeftOffsetPct = Math.Round(NexusHealthCapture.Offset(st.LX, st.LY), 1);
            dto.RightOffsetPct = Math.Round(NexusHealthCapture.Offset(st.RX, st.RY), 1);
            dto.L2 = st.L2;
            dto.R2 = st.R2;

            if (st.Motion != null)
            {
                dto.GyroYaw = st.Motion.gyroYaw;
                dto.GyroPitch = st.Motion.gyroPitch;
                dto.GyroRoll = st.Motion.gyroRoll;
                dto.AccelX = st.Motion.accelX;
                dto.AccelY = st.Motion.accelY;
                dto.AccelZ = st.Motion.accelZ;
            }

            dto.Touch1Active = st.TrackPadTouch0.IsActive;
            dto.Touch1X = st.TrackPadTouch0.X;
            dto.Touch1Y = st.TrackPadTouch0.Y;
            dto.Touch2Active = st.TrackPadTouch1.IsActive;
            dto.Touch2X = st.TrackPadTouch1.X;
            dto.Touch2Y = st.TrackPadTouch1.Y;

            dto.PressedButtons = CollectPressedButtonNames(st);
            return dto;
        }

        private static uint BuildHealthButtonMask(DS4State st)
        {
            uint m = 0;
            if (st.Cross) m |= 1u << 0;
            if (st.Circle) m |= 1u << 1;
            if (st.Square) m |= 1u << 2;
            if (st.Triangle) m |= 1u << 3;
            if (st.DpadUp) m |= 1u << 4;
            if (st.DpadDown) m |= 1u << 5;
            if (st.DpadLeft) m |= 1u << 6;
            if (st.DpadRight) m |= 1u << 7;
            if (st.L1) m |= 1u << 8;
            if (st.R1) m |= 1u << 9;
            if (st.L3) m |= 1u << 10;
            if (st.R3) m |= 1u << 11;
            if (st.Share) m |= 1u << 12;
            if (st.Options) m |= 1u << 13;
            if (st.PS) m |= 1u << 14;
            if (st.TouchButton) m |= 1u << 15;
            return m;
        }

        private static List<string> CollectPressedButtonNames(DS4State st)
        {
            var list = new List<string>();
            if (st.Cross) list.Add("Cruz / A");
            if (st.Circle) list.Add("Círculo / B");
            if (st.Square) list.Add("Cuadrado / X");
            if (st.Triangle) list.Add("Triángulo / Y");
            if (st.DpadUp) list.Add("D-Pad ↑");
            if (st.DpadDown) list.Add("D-Pad ↓");
            if (st.DpadLeft) list.Add("D-Pad ←");
            if (st.DpadRight) list.Add("D-Pad →");
            if (st.L1) list.Add("L1 / LB");
            if (st.R1) list.Add("R1 / RB");
            if (st.L2Btn || st.L2 > 24) list.Add("L2 / LT");
            if (st.R2Btn || st.R2 > 24) list.Add("R2 / RT");
            if (st.L3) list.Add("L3");
            if (st.R3) list.Add("R3");
            if (st.Share) list.Add("Create / Share");
            if (st.Options) list.Add("Options / Start");
            if (st.PS) list.Add("PS / Home");
            if (st.TouchButton) list.Add("Touchpad");
            if (st.Mute) list.Add("Mute");
            return list;
        }

        public HealthReportDto StartHealthCapture(int slot = 0)
        {
            slot = ClampSlot(slot);
            lock (_healthLock)
            {
                _healthTimer?.Dispose();
                _healthSlot = slot;
                _healthCapture = new NexusHealthCapture();
                _healthTimer = new Timer(_ => SampleHealthTick(), null, TimeSpan.FromMilliseconds(16), TimeSpan.FromMilliseconds(16));
            }
            return GetHealthStatus();
        }

        public HealthReportDto StopHealthCapture()
        {
            lock (_healthLock)
            {
                _healthTimer?.Dispose();
                _healthTimer = null;
            }
            return GetHealthStatus();
        }

        private void SampleHealthTick()
        {
            lock (_healthLock)
            {
                if (_disposed || _healthCapture == null || _healthTimer == null) return;
                var dev = _service?.DS4Controllers != null && _healthSlot < _service.DS4Controllers.Length
                    ? _service.DS4Controllers[_healthSlot]
                    : null;
                if (dev == null) return;

                var st = dev.getCurrentStateRef();
                if (st == null) return;

                double intervalMs = st.elapsedTime > 0 ? st.elapsedTime * 1000.0 : dev.Latency;
                _healthCapture.Add(
                    st.PacketCounter,
                    st.LX,
                    st.LY,
                    st.RX,
                    st.RY,
                    st.L2,
                    st.R2,
                    BuildHealthButtonMask(st),
                    intervalMs);
            }
        }

        public HealthReportDto GetHealthStatus()
        {
            lock (_healthLock)
            {
                var cap = _healthCapture ?? new NexusHealthCapture();
                double meanMs = double.IsFinite(cap.MeanInterval) ? Math.Round(cap.MeanInterval, 2) : 0;
                double peakMs = double.IsFinite(cap.PeakInterval) ? Math.Round(cap.PeakInterval, 2) : 0;
                double estHz = meanMs > 0.05 ? Math.Round(1000.0 / meanMs, 1) : 0;

                var buttons = new List<HealthButtonDto>(NexusHealthCapture.ButtonNames.Length);
                for (int i = 0; i < NexusHealthCapture.ButtonNames.Length; i++)
                {
                    buttons.Add(new HealthButtonDto
                    {
                        Name = NexusHealthCapture.ButtonNames[i],
                        Seen = (cap.ButtonsSeen & (1u << i)) != 0,
                    });
                }

                return new HealthReportDto
                {
                    Running = _healthTimer != null,
                    Slot = _healthSlot,
                    Samples = cap.Samples,
                    LeftMean = Math.Round(cap.LeftMean, 2),
                    LeftPeak = Math.Round(cap.LeftPeak, 2),
                    RightMean = Math.Round(cap.RightMean, 2),
                    RightPeak = Math.Round(cap.RightPeak, 2),
                    MeanIntervalMs = meanMs,
                    PeakIntervalMs = peakMs,
                    EstimatedHz = estHz,
                    AxisMin = cap.Minimum.Select(b => (int)b).ToArray(),
                    AxisMax = cap.Maximum.Select(b => (int)b).ToArray(),
                    Buttons = buttons,
                    IdleSummary = cap.IdleSummary,
                };
            }
        }

        public object RunFeedbackTest(int slot, string kind)
        {
            slot = ClampSlot(slot);
            string k = (kind ?? "").Trim().ToLowerInvariant();
            bool ok;
            string message;

            switch (k)
            {
                case "rumble":
                    ok = TestGripRumble(slot, out message);
                    break;
                case "audiohaptics":
                    ok = TestAudioHaptics(slot, 3000);
                    message = ok ? "Prueba de Audio Haptics iniciada (3 s)." : "No se pudo lanzar la prueba de Audio Haptics.";
                    break;
                case "triggers":
                    ok = TestTriggerLab(slot, 6000);
                    message = ok ? "Prueba física de gatillos adaptativos iniciada (6 s)." : "No hay DualSense activo para probar gatillos.";
                    break;
                case "lightbar":
                    ok = FlashLightbar("custom", 70, 220, 255, 1500, 3, slot);
                    message = ok ? "Destello de prueba enviado a la barra de luz (1,5 s)." : "No se pudo enviar el destello a la barra de luz.";
                    break;
                default:
                    throw new ArgumentException($"Tipo de prueba desconocido: {kind}");
            }

            return new { ok, kind = k, slot, message };
        }

        public List<XInputSlotDto> GetXInputSnapshot()
        {
            var result = new List<XInputSlotDto>(4);
            for (uint i = 0; i < 4; i++)
            {
                try
                {
                    uint rc = NexusXInput.GetState(i, out NexusXInputState state);
                    if (rc == NexusXInput.Success)
                    {
                        result.Add(new XInputSlotDto
                        {
                            Index = (int)i,
                            Connected = true,
                            PacketNumber = state.PacketNumber,
                            Buttons = state.Gamepad.Buttons,
                            ButtonsText = NexusXInput.Buttons(state.Gamepad.Buttons),
                            LeftTrigger = state.Gamepad.LeftTrigger,
                            RightTrigger = state.Gamepad.RightTrigger,
                            LeftX = state.Gamepad.LeftX,
                            LeftY = state.Gamepad.LeftY,
                            RightX = state.Gamepad.RightX,
                            RightY = state.Gamepad.RightY,
                        });
                    }
                    else
                    {
                        result.Add(new XInputSlotDto { Index = (int)i, Connected = false, ButtonsText = "Sin conectar" });
                    }
                }
                catch
                {
                    result.Add(new XInputSlotDto { Index = (int)i, Connected = false, ButtonsText = "XInput no disponible" });
                }
            }
            return result;
        }

        public List<NexusLogEntryDto> GetLogs(string query = "", bool warningsOnly = false, bool showDiagnostics = false, int maxEntries = 200)
        {
            maxEntries = Math.Clamp(maxEntries <= 0 ? 200 : maxEntries, 10, MaxLogBufferEntries);
            lock (_logBufferLock)
            {
                return _logBuffer
                    .Where(e => NexusLogFilter.Matches(e.Message, e.Warning, query, warningsOnly, showDiagnostics))
                    .TakeLast(maxEntries)
                    .ToList();
            }
        }

        public object ClearLogs()
        {
            lock (_logBufferLock)
            {
                _logBuffer.Clear();
            }
            return new { ok = true };
        }

        public BackupListDto ListBackups()
        {
            string backupsDir = Path.Combine(_dataDir, "Backups");
            Directory.CreateDirectory(backupsDir);

            var items = new List<BackupEntryDto>();
            foreach (var file in Directory.EnumerateFiles(backupsDir, "Nexus-*.zip"))
            {
                try
                {
                    var fi = new FileInfo(file);
                    items.Add(new BackupEntryDto
                    {
                        FileName = fi.Name,
                        Path = fi.FullName,
                        SizeBytes = fi.Length,
                        ModifiedMs = new DateTimeOffset(fi.LastWriteTimeUtc).ToUnixTimeMilliseconds(),
                    });
                }
                catch { }
            }

            items.Sort((a, b) => b.ModifiedMs.CompareTo(a.ModifiedMs));

            return new BackupListDto
            {
                BackupsDir = backupsDir,
                PendingRestore = File.Exists(Path.Combine(_dataDir, "nexus-pending-restore.txt")),
                PendingReset = File.Exists(Path.Combine(_dataDir, "nexus-pending-reset.xml")),
                Items = items,
            };
        }

        public object CreateBackup()
        {
            string path = NexusMaintenance.Backup(_dataDir);
            var fi = new FileInfo(path);
            return new
            {
                ok = true,
                fileName = fi.Name,
                path = fi.FullName,
                sizeBytes = fi.Length,
                message = $"Copia de seguridad creada: {fi.Name}",
            };
        }

        public object QueueRestoreBackup(string fileName)
        {
            if (string.IsNullOrWhiteSpace(fileName) || Path.GetFileName(fileName) != fileName)
                throw new ArgumentException("Nombre de copia no válido.");

            string fullPath = Path.Combine(_dataDir, "Backups", fileName);
            if (!File.Exists(fullPath))
                throw new FileNotFoundException("La copia seleccionada no existe.", fullPath);

            NexusMaintenance.Restore(_dataDir, fullPath);
            return new
            {
                ok = true,
                fileName,
                message = "Restauración encolada. Reinicia el motor Nexus para aplicarla de forma segura.",
            };
        }

        public object QueueSelectiveReset(string scope, string profileName = "")
        {
            string normalizedScope = (scope ?? "").Trim().ToLowerInvariant();
            string profileFile = "";
            if (normalizedScope == "profile")
            {
                profileFile = string.IsNullOrWhiteSpace(profileName)
                    ? "Default.xml"
                    : (profileName.EndsWith(".xml", StringComparison.OrdinalIgnoreCase) ? profileName : profileName + ".xml");
            }

            NexusMaintenance.QueueReset(_dataDir, normalizedScope, profileFile);
            return new
            {
                ok = true,
                scope = normalizedScope,
                message = $"Restablecimiento ({normalizedScope}) encolado con copia automática previa. Reinicia el motor para aplicarlo.",
            };
        }

        public object ExportDiagnosticsZip()
        {
            string diagDir = Path.Combine(_dataDir, "Diagnostics");
            Directory.CreateDirectory(diagDir);
            string fileName = $"Nexus-Diag-{DateTime.UtcNow:yyyyMMdd-HHmmss}.zip";
            string destPath = Path.Combine(diagDir, fileName);

            var status = GetStatus();
            var ctrls = ListControllers();
            var net = GetNetworkStatus(0);

            var sysSb = new StringBuilder();
            sysSb.AppendLine($"EngineVersion: {status.EngineVersion}");
            sysSb.AppendLine($"OS: {Environment.OSVersion}");
            sysSb.AppendLine($"Is64BitProcess: {Environment.Is64BitProcess}");
            sysSb.AppendLine($"Running: {status.Running}");
            sysSb.AppendLine($"ViiperReady: {status.ViiperReady} ({status.ViiperStatus})");

            var connSb = new StringBuilder();
            connSb.AppendLine($"ControllersCount: {ctrls.Count}");
            foreach (var c in ctrls)
            {
                connSb.AppendLine($"Slot {c.Slot}: {c.DisplayName} [{c.DeviceType}] {c.ConnectionType} Bat={c.Battery}% Charging={c.Charging} Profile={c.ActiveProfile}");
            }

            var setSb = new StringBuilder();
            setSb.AppendLine($"DSU: enabled={net.Config.DsuEnabled} port={net.Config.DsuPort} smoothing={net.Config.DsuSmoothingEnabled}");
            setSb.AppendLine($"DSX: enabled={net.Config.DsxEnabled} port={net.Config.DsxPort} running={net.DsxRunning}");
            setSb.AppendLine($"SunshineBridge: {net.Config.SunshineBridgeEnabled} Moonlight={net.Config.UseMoonlight}");
            setSb.AppendLine($"OSC: {net.Config.OscEnabled}:{net.Config.OscPort} OpenRGB={net.Config.OpenRgbEnabled}:{net.Config.OpenRgbPort}");
            setSb.AppendLine($"vJoy: {net.VjoyAvailable} ({net.VjoyStatus})");

            var errSb = new StringBuilder();
            foreach (var entry in GetLogs("", warningsOnly: true, showDiagnostics: false, maxEntries: 100))
            {
                errSb.AppendLine($"[{entry.Time}] {entry.Message}");
            }
            if (!string.IsNullOrWhiteSpace(_lastError))
            {
                errSb.AppendLine($"LastError: {_lastError}");
            }

            NexusMaintenance.ExportDiagnostics(destPath, sysSb.ToString(), connSb.ToString(), setSb.ToString(), errSb.ToString());

            return new
            {
                ok = true,
                fileName,
                path = destPath,
                message = $"ZIP de diagnóstico redactado creado: {fileName}",
            };
        }
    }
}
