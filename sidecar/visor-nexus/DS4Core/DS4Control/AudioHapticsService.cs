/*
DS4Windows
Copyright (C) 2026  DS4Windows contributors

This program is free software: you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation, either version 3 of the License, or
(at your option) any later version.
*/

using DS4Windows.InputDevices;
using DS4Windows.Switch2;
using NAudio.CoreAudioApi;
using NAudio.CoreAudioApi.Interfaces;
using NAudio.Dmo;
using NAudio.Wave;
using System;
using System.Buffers.Binary;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Collections.Generic;

namespace DS4Windows
{
    /// <summary>
    /// Owns per-controller audio capture and presentation for profile-scoped
    /// Audio Haptics. Captured audio is shaped into the native DualSense 3 kHz
    /// stereo haptics lane and merged into game carriers when one is active.
    /// </summary>
    public sealed class AudioHapticsService : IDisposable
    {
        internal static bool SupportsDevice(DS4Device device) =>
            device is DualSenseDevice or Switch2RuntimeInputDevice;

        private const int ControllerCount = ControlService.MAX_DS4_CONTROLLER_COUNT;
        private readonly object[] slotLocks = Enumerable.Range(0,
            ControllerCount).Select(_ => new object()).ToArray();
        private readonly SlotRuntime[] slots = new SlotRuntime[ControllerCount];
        private readonly object[] rumbleTestOwners = new object[ControllerCount];
        private bool disposed;
        private readonly NexusSystemAudioSelection systemAudioSelection = new();

        public void Start(int slot, DS4Device device,
            AudioHapticsProfileSettings settings, OutContType outputType,
            string requestedPhysicalEndpointId,
            int controllerAudioUsbipPort = -1)
        {
            if (slot < 0 || slot >= slots.Length)
            {
                return;
            }

            lock (slotLocks[slot])
            {
                if (rumbleTestOwners[slot] != null) return; // Physical rumble audition temporarily owns the grips.
                settings = (settings ?? new AudioHapticsProfileSettings()).Clone();
                // A queued refresh from a previous test must not stop a newer
                // audition. Resolve the active lease under the same slot gate
                // that starts/stops runtimes; service Stop still stops immediately.
                if (ReferenceEquals(slots[slot]?.Device, device) && slots[slot]?.SignalPreviewActive == true)
                    settings.Enabled = true;
                if (!settings.Enabled || !SupportsDevice(device))
                {
                    Stop(slot);
                    if (settings.Enabled && device != null)
                        AppLogger.LogToGui("Audio Haptics supports DualSense, DualSense Edge, Switch 2 Pro and Joy-Con 2 controllers.", true);
                    return;
                }

                if (disposed)
                {
                    return;
                }

                OutContType normalizedOutputType = outputType.Normalize();
                SlotRuntime runtime = slots[slot];
                if (runtime != null && ReferenceEquals(runtime.Device, device) &&
                    runtime.TryUpdateSettings(settings,
                        normalizedOutputType, requestedPhysicalEndpointId,
                        controllerAudioUsbipPort))
                {
                    return;
                }

                Interlocked.Exchange(ref slots[slot], null)?.Dispose();
                runtime = new SlotRuntime(slot, device,
                    settings, normalizedOutputType,
                    requestedPhysicalEndpointId, controllerAudioUsbipPort, systemAudioSelection);
                try
                {
                    runtime.Start();
                    startupFailures[slot] = null;
                    Volatile.Write(ref slots[slot], runtime);
                    AppLogger.LogToGui(
                        $"Audio Haptics started for controller {slot + 1}: {runtime.SourceDisplayName}.",
                        false);
                }
                catch (Exception exception)
                {
                    runtime.Dispose();
                    startupFailures[slot] = exception.Message;
                    AppLogger.LogToGui(
                        $"Audio Haptics could not start for controller {slot + 1}: {exception.Message}",
                        true);
                }
            }
        }

        public void Stop(int slot)
        {
            if (slot < 0 || slot >= slots.Length)
            {
                return;
            }

            lock (slotLocks[slot])
            {
                rumbleTestOwners[slot] = null;
                SlotRuntime runtime = Interlocked.Exchange(ref slots[slot], null);
                startupFailures[slot] = null;
                runtime?.Dispose();
            }
        }

        internal IDisposable SuspendForRumbleTest(int slot, Action restore)
        {
            object owner = new object();
            lock (slotLocks[slot])
            {
                Stop(slot);
                rumbleTestOwners[slot] = owner;
                startupFailures[slot] = "Audio haptics paused for the temporary HID rumble test.";
            }
            return new NexusPreviewLease(() =>
            {
                lock (slotLocks[slot])
                {
                    if (!ReferenceEquals(rumbleTestOwners[slot], owner)) return;
                    rumbleTestOwners[slot] = null; startupFailures[slot] = null;
                }
                restore();
            }, TimeSpan.FromSeconds(5));
        }

        public void ResetForServiceStop()
        {
            for (int slot = 0; slot < slots.Length; slot++)
            {
                Stop(slot);
            }

            disposed = false;
        }

        /// <summary>
        /// Applies the newest audio-derived haptic frame directly to an
        /// incoming game haptics block. Calling this also grants the game
        /// carrier ownership of cadence for a short lease, preventing a second
        /// standalone write stream from competing with it.
        /// </summary>
        public bool ApplyToGameHaptics(int slot, byte[] report,
            int sampleOffset, int sampleLength)
        {
            if (slot < 0 || slot >= slots.Length || report == null ||
                sampleOffset < 0 || sampleLength < SlotRuntime.FrameBytes ||
                sampleOffset + SlotRuntime.FrameBytes > report.Length)
            {
                return false;
            }

            // Feedback callbacks must not wait for cold capture teardown. The
            // runtime rechecks disposal under its frame gate before publication.
            SlotRuntime runtime = Volatile.Read(ref slots[slot]);
            return runtime?.ApplyToGameHaptics(report, sampleOffset) == true;
        }

        public AudioHapticsRuntimeStatus GetStatus(int slot)
        {
            if (slot < 0 || slot >= slots.Length)
            {
                return AudioHapticsRuntimeStatus.Inactive;
            }
            return Volatile.Read(ref slots[slot])?.Status ??
                (Volatile.Read(ref startupFailures[slot]) is string failure ? new AudioHapticsRuntimeStatus(false, failure) : AudioHapticsRuntimeStatus.Inactive);
        }

        internal string GetOutputDiagnostics(int slot) => (uint)slot < (uint)slots.Length
            ? Volatile.Read(ref slots[slot])?.OutputDiagnostics ?? "No audio-haptics output runtime is open."
            : "No controller slot selected.";

        public AudioHapticsTelemetry GetTelemetry(int slot)
        {
            if ((uint)slot >= (uint)slots.Length)
            {
                return new AudioHapticsTelemetry { StatusMessage = "No controller slot selected." };
            }
            SlotRuntime runtime = Volatile.Read(ref slots[slot]);
            if (runtime != null)
            {
                return runtime.GetTelemetrySnapshot();
            }
            string failure = Volatile.Read(ref startupFailures[slot]);
            return new AudioHapticsTelemetry
            {
                RuntimeOpen = false,
                StatusMessage = failure ?? "Audio Haptics is disabled.",
            };
        }

        private readonly string[] startupFailures = new string[ControllerCount];

        internal IDisposable PreviewSignal(int slot, DS4Device expectedDevice,
            AudioHapticsProfileSettings settings, OutContType outputType,
            string physicalEndpoint, int usbipPort)
        {
            if ((uint)slot >= (uint)slots.Length) return null;
            lock (slotLocks[slot])
            {
                // Start and acquire the audition lease atomically so an older
                // queued profile restore cannot slip between them.
                Start(slot, expectedDevice, settings, outputType, physicalEndpoint, usbipPort);
                return ReferenceEquals(slots[slot]?.Device, expectedDevice)
                    ? slots[slot]?.PreviewSignal() : null;
            }
        }

        internal void RestoreAfterPreview(int slot, DS4Device expectedDevice,
            AudioHapticsProfileSettings settings, OutContType outputType,
            string physicalEndpoint, int usbipPort)
        {
            if ((uint)slot >= (uint)slots.Length) return;
            lock (slotLocks[slot])
            {
                if (!ReferenceEquals(slots[slot]?.Device, expectedDevice) ||
                    slots[slot]?.SignalPreviewActive == true) return;
                Start(slot, expectedDevice, settings, outputType, physicalEndpoint, usbipPort);
            }
        }

        public void Dispose()
        {
            if (disposed)
            {
                return;
            }
            disposed = true;
            for (int slot = 0; slot < slots.Length; slot++)
            {
                Stop(slot);
            }
        }

        internal sealed class SlotRuntime : IDisposable
        {
            internal const int TargetSampleRate = 3000;
            internal const int FramesPerPacket = 32;
            internal const int FrameBytes = FramesPerPacket * 2;
            private static readonly byte[] SilentFrame = new byte[FrameBytes];
            private const int QueueCapacity = 4;
            // Audio-derived haptics are live feedback, not media playback.
            // Waiting for a jitter reservoir makes an impact feel detached
            // from the sound that caused it, so begin with the first complete
            // 10.667 ms DualSense haptics packet.
            internal const int WriterPrebufferFrames = 1;
            private const int GameCarrierLeaseMilliseconds = 42;
            internal const int CaptureBufferMilliseconds = 5;
            internal const int MaximumLivePacketAgeMilliseconds = 24;
            internal const int UsbOutputLatencyMilliseconds = 10;
            private const int CaptureRetryIntervalMilliseconds = 250;
            private const int BluetoothTransportRetryIntervalMilliseconds =
                2000;
            private const int TelemetryIntervalMilliseconds = 5000;

            private readonly int slot;
            private readonly DS4Device device;
            private readonly DualSenseDevice dualSense;
            private readonly Switch2RuntimeInputDevice nintendo;
            private Switch2AudioHapticsOutput nintendoOutput;
            private AudioHapticsProfileSettings settings;
            private OutContType outputType;
            private string requestedPhysicalEndpointId;
            private int controllerAudioUsbipPort;
            private readonly object captureLifecycleLock = new object();
            // Never hold either short gate across StopRecording/Dispose of a
            // capture, which may wait for a callback to return.
            private readonly object captureProcessingLock = new object();
            private readonly object nintendoAdmissionLock = new object();
            private readonly object standaloneOutputLock = new object();
            private readonly object frameLock = new object();
            private readonly byte[][] frameQueue = Enumerable.Range(0,
                QueueCapacity).Select(_ => new byte[FrameBytes]).ToArray();
            private readonly long[] frameQueueTimestamps =
                new long[QueueCapacity];
            private readonly long[] frameQueueGenerations = new long[QueueCapacity];
            private readonly long[] frameQueueSessionGenerations = new long[QueueCapacity];
            private object captureSource;
            private long captureGeneration = 1;
            private long pcmSessionGeneration;
            private long latestFrameSessionGeneration;
            private object stoppedCaptureSource;
            private Exception stoppedCaptureException;
            private readonly byte[] captureFrame = new byte[FrameBytes];
            private readonly byte[] latestFrame = new byte[FrameBytes];
            private readonly byte[] writerFrame = new byte[FrameBytes];
            private readonly ManualResetEventSlim stopped = new(false);

            private WasapiCapture capture;
            private ProcessLoopbackWaveCapture processCapture;
            private Thread writerThread;
            private AudioHapticsProcessor processor;
            private NativeHapticsDsp nativeDsp;
            private float[] nativeStereoScratch = Array.Empty<float>();
            private readonly byte[] nativePacketScratch = new byte[16 * NativeHapticsDsp.PacketBytes];
            private readonly int[] nativeActionScratch = new int[16];
            private WaveFormat captureFormat;
            private MMDevice captureEndpoint;
            private MMDevice usbOutputEndpoint;
            private WasapiOut usbOutput;
            private BufferedWaveProvider usbProvider;
            private byte[] usbScratch = Array.Empty<byte>();
            private int captureFramePosition;
            private int queueRead;
            private int queueWrite;
            private int queuedFrames;
            private bool latestFrameAvailable;
            private long latestFrameTimestamp;
            private double resampleCredit;
            private long lastGameCarrierTimestamp;
            private long capturedPackets;
            private long capturedNonSilentPackets;
            private long gameCarrierMixes;
            private long gameCarrierMisses;
            private long standaloneWrites;
            private long standaloneWriteFailures;
            private long standaloneCarrierDeferrals;
            private bool standaloneHapticsActive;
            private bool standaloneMayOwnBluetoothHaptics;
            private int maximumCapturedMagnitude;
            private int started;
            private int disposed;
            private int writerFailed;
            private string writerFailureMessage;
            private long nextCaptureFailureLogTimestamp;
            private long nextCaptureCleanupLogTimestamp;
            private int consecutiveBluetoothWriteFailures;
            private string sourceDisplayName = "audio source";
            private AudioHapticsRuntimeStatus status =
                AudioHapticsRuntimeStatus.Starting;
            private long nextCaptureRetryTimestamp;
            private long nextBluetoothTransportRetryTimestamp;
            private int bluetoothTransportReady;
            private readonly NexusSystemAudioSelection systemAudioSelection;
            private int captureMaintenanceScheduled;
            private int captureRestartRequested;
            private long nextCaptureMaintenanceTimestamp;
            private long nextSystemAudioCheckTimestamp;

            public SlotRuntime(int slot, DS4Device device,
                AudioHapticsProfileSettings settings, OutContType outputType,
                string requestedPhysicalEndpointId,
                int controllerAudioUsbipPort, NexusSystemAudioSelection systemAudioSelection = null)
            {
                this.slot = slot;
                this.systemAudioSelection = systemAudioSelection ?? new NexusSystemAudioSelection();
                this.device = device;
                dualSense = device as DualSenseDevice;
                nintendo = device as Switch2RuntimeInputDevice;
                this.settings = settings;
                this.outputType = outputType;
                this.requestedPhysicalEndpointId =
                    requestedPhysicalEndpointId ?? string.Empty;
                this.controllerAudioUsbipPort = controllerAudioUsbipPort;
            }

            public string SourceDisplayName => sourceDisplayName;
            public AudioHapticsRuntimeStatus Status => new(status.Active,
                status.Active ? Environment.TickCount64 - lastSignalAt < 500
                    ? "Haptic signal generated" : "Listening — play audio or use Test vibration"
                    : status.Message, sourceDisplayName,
                Environment.TickCount64 - meterAt < 500 ? Volatile.Read(ref inputPeak) : 0,
                Environment.TickCount64 - meterAt < 500 ? Volatile.Read(ref outputPeak) : 0, Interlocked.Read(ref nexusUnderruns));
            private float inputPeak, outputPeak;
            private long nexusUnderruns;
            private long meterAt;
            private long dtxIdleBlocks;
            private long dtxAudioBlocks;
            private long dtxZeroFlushBlocks;
            private int lastWriterFrameMagnitude;
            private long lastWriterFrameAt;
            private int activeDspKind; // 0 = none, 1 = Rust native, 2 = C# fallback
            internal DS4Device Device => device;

            internal AudioHapticsTelemetry GetTelemetrySnapshot()
            {
                long nowTick = Environment.TickCount64;
                bool freshMeter = nowTick - Volatile.Read(ref meterAt) < 500;
                bool freshWriter = nowTick - Volatile.Read(ref lastWriterFrameAt) < 500;
                WaveFormat fmt = Volatile.Read(ref captureFormat);
                int dspKind = Volatile.Read(ref activeDspKind);
                string dspLabel = dspKind switch
                {
                    1 => "Rust (visor_haptics.dll)",
                    2 => "C# (fallback)",
                    _ => "Sin señal aún",
                };
                int qFrames;
                lock (frameLock) { qFrames = queuedFrames; }
                return new AudioHapticsTelemetry
                {
                    RuntimeOpen = Volatile.Read(ref disposed) == 0,
                    Active = status.Active,
                    StatusMessage = Status.Message,
                    SourceDisplayName = sourceDisplayName ?? string.Empty,
                    CaptureSampleRate = fmt?.SampleRate ?? 0,
                    CaptureChannels = fmt?.Channels ?? 0,
                    InputPeak = freshMeter ? Volatile.Read(ref inputPeak) : 0f,
                    OutputPeak = freshMeter ? Volatile.Read(ref outputPeak) : 0f,
                    LastFrameMagnitude = freshWriter ? Volatile.Read(ref lastWriterFrameMagnitude) : 0,
                    MaxCapturedMagnitude = Volatile.Read(ref maximumCapturedMagnitude),
                    DspEngine = dspLabel,
                    NativeDspLoaded = dspKind == 1,
                    CapturedPackets = Interlocked.Read(ref capturedPackets),
                    CapturedNonSilentPackets = Interlocked.Read(ref capturedNonSilentPackets),
                    QueuedFrames = qFrames,
                    Underruns = Interlocked.Read(ref nexusUnderruns),
                    DtxIdleBlocks = Interlocked.Read(ref dtxIdleBlocks),
                    DtxAudioBlocks = Interlocked.Read(ref dtxAudioBlocks),
                    DtxZeroFlushBlocks = Interlocked.Read(ref dtxZeroFlushBlocks),
                    StandaloneWrites = Interlocked.Read(ref standaloneWrites),
                    StandaloneWriteFailures = Interlocked.Read(ref standaloneWriteFailures),
                    CarrierDeferrals = Interlocked.Read(ref standaloneCarrierDeferrals),
                    GameCarrierMixes = Interlocked.Read(ref gameCarrierMixes),
                    GameCarrierMisses = Interlocked.Read(ref gameCarrierMisses),
                    BluetoothTransportReady = Volatile.Read(ref bluetoothTransportReady) != 0,
                    SignalPreviewActive = SignalPreviewActive,
                    UsbFramesQueued = Interlocked.Read(ref usbFramesQueued),
                    LastTestResult = lastTestResult ?? string.Empty,
                };
            }
            private long signalPreviewStarted;
            private long lastSignalAt = long.MinValue / 2;

            internal bool SignalPreviewActive
            {
                get
                {
                    long stamp = Volatile.Read(ref signalPreviewStarted);
                    return Volatile.Read(ref disposed) == 0 && stamp > 0 &&
                        Stopwatch.GetTimestamp() - stamp < Stopwatch.Frequency * 3;
                }
            }

            internal IDisposable PreviewSignal()
            {
                if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0) return null;
                if (device.ConnectionType == ConnectionType.USB && usbOutput == null) return null;
                long stamp = Stopwatch.GetTimestamp();
                long generatedBefore = Interlocked.Read(ref generatedTestFrames);
                long writtenBefore = Interlocked.Read(ref standaloneWrites);
                long failuresBefore = Interlocked.Read(ref standaloneWriteFailures);
                long pcmBefore = Interlocked.Read(ref usbFramesQueued);
                Interlocked.Exchange(ref signalPreviewStarted, stamp);
                lastTestResult = "Audio-haptics test in progress.";
                return new NexusPreviewLease(() =>
                {
                    if (Interlocked.CompareExchange(ref signalPreviewStarted, 0, stamp) != stamp) return;
                    lastTestResult = $"Last audio-haptics test: elapsed {(Stopwatch.GetTimestamp() - stamp) * 1000 / Stopwatch.Frequency} ms; generated blocks {Interlocked.Read(ref generatedTestFrames) - generatedBefore}; Bluetooth accepted blocks {Interlocked.Read(ref standaloneWrites) - writtenBefore}; Bluetooth rejected blocks {Interlocked.Read(ref standaloneWriteFailures) - failuresBefore}; USB sample frames queued {Interlocked.Read(ref usbFramesQueued) - pcmBefore}. Software counters do not confirm felt haptics.";
                }, TimeSpan.FromSeconds(3));
            }

            public void Start()
            {
                if (Interlocked.Exchange(ref started, 1) != 0)
                {
                    return;
                }

                status = AudioHapticsRuntimeStatus.Starting;
                ScheduleCaptureMaintenance();

                if (nintendo != null)
                {
                    // Nintendo uses its existing authenticated HD-rumble owner
                    // for both transports, not a Windows USB audio endpoint or
                    // the physical DualSense Bluetooth helper.
                    EnsureNintendoOutput();
                }
                else if (device.ConnectionType != ConnectionType.BT)
                {
                    EnsureUsbHapticsOutput();
                    Volatile.Write(ref bluetoothTransportReady, 1);
                }
                else
                {
                    // The combined template is cheap to seed. The dedicated
                    // writer owns pacer preparation and retries it without
                    // coupling Audio Haptics startup to speaker playback.
                    dualSense.EnsureBluetoothCombinedOutputTransport();
                    Volatile.Write(ref bluetoothTransportReady, 0);
                    Volatile.Write(ref nextBluetoothTransportRetryTimestamp,
                        0);
                }

                writerThread = new Thread(WriterLoop)
                {
                    IsBackground = true,
                    Name = $"DS4W Audio Haptics {slot + 1}",
                    Priority = ThreadPriority.Highest,
                };
                writerThread.Start();
                UpdateRuntimeStatus();
            }

            public bool ApplyToGameHaptics(byte[] report, int sampleOffset)
            {
                if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0)
                {
                    return false;
                }

                lock (frameLock)
                {
                    if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0)
                        return false;
                    long now = Stopwatch.GetTimestamp();
                    long audition = Interlocked.Read(ref signalPreviewStarted);
                    double elapsed = (now - audition) * 1000.0 / Stopwatch.Frequency;
                    if (audition > 0 && elapsed >= 0 && elapsed < 3000)
                    {
                        NexusHapticsTestSignal.Fill(report.AsSpan(sampleOffset, FrameBytes), elapsed, TargetSampleRate);
                        return true;
                    }
                    bool liveFrameAvailable = latestFrameAvailable &&
                        (latestFrameSessionGeneration == 0 ||
                            latestFrameSessionGeneration == processCapture?.CurrentSessionGeneration) &&
                        !IsLivePacketExpired(latestFrameTimestamp,
                            now);
                    AudioHapticsProfileSettings activeSettings =
                        Volatile.Read(ref settings);
                    if (!ApplyLiveFrame(activeSettings.Mode, latestFrame,
                            liveFrameAvailable, report, sampleOffset))
                    {
                        Interlocked.Increment(ref gameCarrierMisses);
                        return false;
                    }
                    Volatile.Write(ref lastGameCarrierTimestamp, now);
                    Interlocked.Increment(ref gameCarrierMixes);
                    return true;
                }
            }

            internal static bool ApplyLiveFrame(AudioHapticsMode mode,
                byte[] derivedFrame, bool liveFrameAvailable, byte[] report,
                int sampleOffset)
            {
                // With no fresh audio-derived packet, leave native game
                // haptics intact and do not suppress the standalone cadence.
                // A carrier is only a carrier after it actually receives
                // Audio Haptics.
                if (!liveFrameAvailable)
                {
                    return false;
                }

                if (mode == AudioHapticsMode.Replace)
                {
                    Buffer.BlockCopy(derivedFrame, 0, report, sampleOffset,
                        FrameBytes);
                    return true;
                }

                for (int index = 0; index < FrameBytes; index++)
                {
                    report[sampleOffset + index] =
                        AudioHapticsProcessor.MixSigned8(
                            report[sampleOffset + index],
                            derivedFrame[index]);
                }
                return true;
            }

            private void StartEndpointCapture()
            {
                using MMDeviceEnumerator enumerator = new MMDeviceEnumerator();
                MMDevice endpoint = null;
                AudioHapticsProfileSettings activeSettings =
                    Volatile.Read(ref settings);
                if (activeSettings.Source ==
                    AudioHapticsSourceKind.ControllerAudio)
                {
                    endpoint = DualSenseAudioPassthrough.FindActiveGameAudioEndpoint(
                        enumerator, null,
                        DualSenseAudioPassthrough.GetEndpointKind(outputType),
                        controllerAudioUsbipPort);
                    if (endpoint == null)
                    {
                        sourceDisplayName =
                            "Waiting for controller audio source";
                        status = new AudioHapticsRuntimeStatus(false,
                            "Waiting for the emulated controller audio endpoint");
                        return;
                    }
                }
                else
                {
                    endpoint = ResolveSystemAudioEndpoint(enumerator);
                    if (endpoint == null)
                        throw new InvalidOperationException("Choose speakers/headphones as the Windows default output, or select an app source. Controller playback is excluded from System audio.");
                }

                captureEndpoint = endpoint;
                sourceDisplayName = endpoint.FriendlyName;
                capture = new LowLatencyLoopbackCapture(endpoint,
                    CaptureBufferMilliseconds);
                BindCaptureSource(capture, capture.WaveFormat, activeSettings);
                capture.DataAvailable += Capture_DataAvailable;
                capture.RecordingStopped += Capture_RecordingStopped;
                try
                {
                    capture.StartRecording();
                }
                catch
                {
                    // A source can disappear between endpoint discovery and
                    // StartRecording. Never leave that half-started object in
                    // the field: EnsureCapture treats a non-null field as a
                    // healthy stream and would otherwise never retry.
                    RetireFailedCaptures();
                    Volatile.Write(ref processor, null);
                    throw;
                }
                RebuildCaptureProcessor(Volatile.Read(ref settings));
                UpdateRuntimeStatus();
                AppLogger.LogToGui($"Audio Haptics source for controller {slot + 1} ({device?.DisplayName}): {sourceDisplayName}.", false);
            }

            private MMDevice ResolveSystemAudioEndpoint(MMDeviceEnumerator enumerator)
            {
                string defaultId = null;
                try
                {
                    using var current = enumerator.GetDefaultAudioEndpoint(DataFlow.Render, Role.Multimedia);
                    defaultId = current.ID;
                }
                catch { /* Endpoint invalidation can temporarily remove the default. */ }
                var devices = new List<MMDevice>();
                var candidates = new List<NexusSystemAudioSelection.Endpoint>();
                MMDevice selected = null;
                try
                {
                    foreach (var endpoint in enumerator.EnumerateAudioEndPoints(DataFlow.Render, DeviceState.Active))
                    {
                        devices.Add(endpoint);
                        try { candidates.Add(new(endpoint.ID, DualSenseAudioPassthrough.IsControllerAudioEndpoint(endpoint))); }
                        catch { /* A device may disappear during enumeration. */ }
                    }
                    string preferredId = Volatile.Read(ref settings)?.PreferredAudioEndpointId;
                    string id = systemAudioSelection.Select(defaultId, candidates, preferredId);
                    if (id != null) selected = devices.FirstOrDefault(d => d.ID == id);
                    return selected;
                }
                finally
                {
                    foreach (var endpoint in devices)
                        if (!ReferenceEquals(endpoint, selected)) endpoint.Dispose();
                }
            }

            private void StartProcessCapture()
            {
                AudioHapticsProfileSettings activeSettings =
                    Volatile.Read(ref settings);
                if (activeSettings.AutomaticGameDetection)
                {
                    processCapture = ProcessLoopbackWaveCapture
                        .CreateAutomatic(slot);
                    sourceDisplayName = "Waiting for a detected game";
                    status = new AudioHapticsRuntimeStatus(false,
                        "Waiting for a game");
                }
                else
                {
                    int processId = ProcessLoopbackWaveCapture.ResolveProcessId(
                        activeSettings);
                    if (processId <= 0)
                    {
                        throw new InvalidOperationException(
                            "The selected app is unavailable. Start that app, or choose System audio in Audio Haptics.");
                    }
                    processCapture = new ProcessLoopbackWaveCapture(processId,
                        followExclusiveRenderRoute: true);
                    sourceDisplayName = string.IsNullOrWhiteSpace(
                        activeSettings.DisplayName) ? $"process {processId}" :
                        activeSettings.DisplayName;
                }
                BindCaptureSource(processCapture, processCapture.WaveFormat, activeSettings);
                processCapture.DataAvailable += Capture_DataAvailable;
                processCapture.RecordingStopped += Capture_RecordingStopped;
                processCapture.SourceChanged += ProcessCapture_SourceChanged;
                try
                {
                    processCapture.StartRecording();
                }
                catch
                {
                    // Process loopback activation races app-session and route
                    // changes during a fast source switch. Roll back every
                    // partially assigned field so the 250 ms recovery loop
                    // can acquire a fresh Windows capture client.
                    RetireFailedCaptures();
                    Volatile.Write(ref processor, null);
                    throw;
                }
                UpdateRuntimeStatus();
            }

            private void StartCaptureForCurrentSettings()
            {
                InitializeCapture(StartCaptureCore);
            }

            private void InitializeCapture(Action initialize)
            {
                try { initialize(); }
                catch
                {
                    // Endpoint properties, WaveFormat and callback binding can
                    // fail before StartRecording. Roll back the entire attempt
                    // so a non-null dead capture cannot suppress recovery.
                    RetireFailedCaptures();
                    throw;
                }
            }

            private void StartCaptureCore()
            {
                AudioHapticsProfileSettings activeSettings =
                    Volatile.Read(ref settings);
                if (activeSettings.Source ==
                    AudioHapticsSourceKind.AppSession)
                {
                    StartProcessCapture();
                }
                else
                {
                    StartEndpointCapture();
                }
            }

            // COM start/stop/recovery may wait for a Windows audio callback. It
            // must never run on the cadence worker, UI, or profile mutation gate.
            private void ScheduleCaptureMaintenance()
            {
                if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0) return;
                long now = Stopwatch.GetTimestamp();
                if (now < Volatile.Read(ref nextCaptureMaintenanceTimestamp) ||
                    Interlocked.CompareExchange(ref captureMaintenanceScheduled, 1, 0) != 0) return;
                Volatile.Write(ref nextCaptureMaintenanceTimestamp,
                    now + Stopwatch.Frequency * CaptureRetryIntervalMilliseconds / 1000);
                _ = Task.Run(() =>
                {
                    try
                    {
                        lock (captureLifecycleLock)
                        {
                            if (Volatile.Read(ref disposed) != 0) return;
                            if (Interlocked.Exchange(ref captureRestartRequested, 0) != 0)
                            {
                                RetireFailedCaptures();
                                Volatile.Write(ref nextCaptureRetryTimestamp, 0);
                            }
                            RefreshSystemCaptureEndpoint();
                            EnsureCapture();
                        }
                    }
                    catch (Exception error) { ReportCaptureStartFailure(error); }
                    finally { Volatile.Write(ref captureMaintenanceScheduled, 0); }
                });
            }

            private void RefreshSystemCaptureEndpoint()
            {
                if (Volatile.Read(ref settings).Source != AudioHapticsSourceKind.SystemAudio ||
                    captureEndpoint == null || captureSource == null) return;
                long now = Stopwatch.GetTimestamp();
                if (now < nextSystemAudioCheckTimestamp) return;
                nextSystemAudioCheckTimestamp = now + Stopwatch.Frequency;
                bool currentInvalid = false;
                try { currentInvalid = captureEndpoint.State != DeviceState.Active; }
                catch { currentInvalid = true; }
                using var enumerator = new MMDeviceEnumerator();
                using var endpoint = ResolveSystemAudioEndpoint(enumerator);
                if (currentInvalid || (endpoint != null && !string.Equals(endpoint.ID, captureEndpoint.ID, StringComparison.Ordinal)))
                {
                    RetireFailedCaptures();
                    Volatile.Write(ref nextCaptureRetryTimestamp, 0);
                }
            }

            private void EnsureCapture()
            {
                if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0)
                {
                    return;
                }

                RetireStoppedCapture();
                AudioHapticsProfileSettings activeSettings =
                    Volatile.Read(ref settings);
                if (!activeSettings.Enabled) return;
                bool missing = activeSettings.Source ==
                    AudioHapticsSourceKind.AppSession
                        ? processCapture == null : capture == null;
                if (!missing)
                {
                    return;
                }

                long now = Stopwatch.GetTimestamp();
                if (now < Volatile.Read(ref nextCaptureRetryTimestamp))
                {
                    return;
                }

                lock (captureLifecycleLock)
                {
                    activeSettings = Volatile.Read(ref settings);
                    missing = activeSettings.Source ==
                        AudioHapticsSourceKind.AppSession
                            ? processCapture == null : capture == null;
                    if (!missing || Volatile.Read(ref disposed) != 0)
                    {
                        return;
                    }

                    Volatile.Write(ref nextCaptureRetryTimestamp,
                        now + Stopwatch.Frequency *
                            CaptureRetryIntervalMilliseconds / 1000);
                    try
                    {
                        StartCaptureForCurrentSettings();
                    }
                    catch (Exception exception)
                    {
                        ReportCaptureStartFailure(exception);
                    }
                }
            }

            private void EnsureBluetoothTransport()
            {
                if (dualSense == null || device.ConnectionType != ConnectionType.BT ||
                    Volatile.Read(ref bluetoothTransportReady) != 0 ||
                    Volatile.Read(ref disposed) != 0)
                {
                    return;
                }

                long now = Stopwatch.GetTimestamp();
                if (now < Volatile.Read(
                        ref nextBluetoothTransportRetryTimestamp))
                {
                    return;
                }

                Volatile.Write(ref nextBluetoothTransportRetryTimestamp,
                    now + Stopwatch.Frequency *
                        BluetoothTransportRetryIntervalMilliseconds / 1000);
                if (dualSense.PrepareBluetoothSpeakerClockTransport())
                {
                    Volatile.Write(ref bluetoothTransportReady, 1);
                    UpdateRuntimeStatus();
                }
                else
                {
                    status = new AudioHapticsRuntimeStatus(false,
                        "Starting Bluetooth haptics transport");
                }
            }

            private void EnsureNintendoOutput()
            {
                if (nintendo == null) return;
                lock (nintendoAdmissionLock)
                {
                    if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0 ||
                        !Volatile.Read(ref settings).Enabled) return;
                    if (nintendoOutput != null)
                    {
                        UpdateRuntimeStatus();
                        return;
                    }
                    if (nintendo.TryCreateAudioHapticsOutput(out var output))
                    {
                        nintendoOutput = output;
                        UpdateRuntimeStatus();
                    }
                }
            }

            private void UpdateRuntimeStatus()
            {
                if (Volatile.Read(ref disposed) != 0)
                {
                    status = AudioHapticsRuntimeStatus.Inactive;
                    return;
                }

                if (Volatile.Read(ref writerFailed) != 0)
                {
                    status = new AudioHapticsRuntimeStatus(false, writerFailureMessage);
                    return;
                }

                if (dualSense != null && device.ConnectionType == ConnectionType.USB && usbOutput == null)
                {
                    status = new AudioHapticsRuntimeStatus(false, usbOutputFailure ?? "Waiting for the controller's USB audio endpoint");
                    return;
                }

                AudioHapticsProfileSettings activeSettings =
                    Volatile.Read(ref settings);
                bool captureReady = activeSettings.Source ==
                    AudioHapticsSourceKind.AppSession
                        ? processCapture != null : capture != null;
                captureReady &= Volatile.Read(ref captureSource) != null;
                if (!captureReady)
                {
                    status = new AudioHapticsRuntimeStatus(false,
                        "Waiting for audio source");
                    return;
                }

                if (activeSettings.Source == AudioHapticsSourceKind.AppSession &&
                    processCapture?.CurrentProcessId <= 0)
                {
                    status = new AudioHapticsRuntimeStatus(false,
                        activeSettings.AutomaticGameDetection ? "Waiting for a detected game" :
                            "Waiting for the selected application");
                    return;
                }

                if (nintendo != null && Volatile.Read(ref nintendoOutput)?.IsReady != true)
                {
                    status = new AudioHapticsRuntimeStatus(false,
                        "Waiting for the controller's HD rumble output");
                    return;
                }

                if (dualSense != null && device.ConnectionType == ConnectionType.BT &&
                    Volatile.Read(ref bluetoothTransportReady) == 0)
                {
                    status = new AudioHapticsRuntimeStatus(false,
                        "Starting Bluetooth haptics transport");
                    return;
                }

                status = AudioHapticsRuntimeStatus.Running;
            }

            public bool TryUpdateSettings(
                AudioHapticsProfileSettings nextSettings,
                OutContType nextOutputType, string nextPhysicalEndpointId,
                int nextUsbipPort)
            {
                if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0 ||
                    Volatile.Read(ref started) == 0)
                {
                    return false;
                }

                nextSettings = (nextSettings ??
                    new AudioHapticsProfileSettings()).Clone();
                nextOutputType = nextOutputType.Normalize();
                nextPhysicalEndpointId ??= string.Empty;
                AudioHapticsProfileSettings previousSettings =
                    Volatile.Read(ref settings);

                bool sourceChanged = previousSettings.Source !=
                    nextSettings.Source ||
                    previousSettings.AutomaticGameDetection !=
                        nextSettings.AutomaticGameDetection;
                bool processChanged = nextSettings.Source ==
                    AudioHapticsSourceKind.AppSession &&
                    !nextSettings.AutomaticGameDetection &&
                    !SettingsMatchProcessIdentity(previousSettings,
                        nextSettings);
                bool controllerEndpointChanged = nextSettings.Source ==
                    AudioHapticsSourceKind.ControllerAudio &&
                    (outputType != nextOutputType ||
                        controllerAudioUsbipPort != nextUsbipPort);
                bool systemEndpointChanged = nextSettings.Source ==
                    AudioHapticsSourceKind.SystemAudio &&
                    !string.Equals(previousSettings.PreferredAudioEndpointId,
                        nextSettings.PreferredAudioEndpointId, StringComparison.Ordinal);
                bool restartCapture = sourceChanged || processChanged ||
                    controllerEndpointChanged || systemEndpointChanged;
                bool restartUsbOutput = dualSense != null && device.ConnectionType !=
                    ConnectionType.BT &&
                    !string.Equals(requestedPhysicalEndpointId,
                        nextPhysicalEndpointId, StringComparison.Ordinal);

                if (restartUsbOutput)
                {
                    return false;
                }

                lock (captureProcessingLock)
                {
                    if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0)
                        return false;
                    lock (nintendoAdmissionLock)
                    {
                        if (restartCapture || previousSettings.Mode != nextSettings.Mode ||
                            previousSettings.Enabled != nextSettings.Enabled)
                            ResetCapturedFramesNoLock();
                        Volatile.Write(ref settings, nextSettings);
                        outputType = nextOutputType;
                        requestedPhysicalEndpointId = nextPhysicalEndpointId;
                        controllerAudioUsbipPort = nextUsbipPort;
                        if (restartCapture)
                        {
                            captureSource = null; // Reject already-copied callbacks immediately.
                            Volatile.Write(ref captureRestartRequested, 1);
                            Volatile.Write(ref nextCaptureMaintenanceTimestamp, 0);
                        }
                        else RebuildCaptureProcessor(nextSettings);
                    }
                }
                ScheduleCaptureMaintenance();
                UpdateRuntimeStatus();
                return true;
            }

            private void RebuildCaptureProcessor(AudioHapticsProfileSettings nextSettings)
            {
                lock (captureProcessingLock)
                {
                    // RecordingStopped retires the format under this same gate.
                    // Test and use it together so a copied callback cannot clear
                    // it between the profile update's check and dereference.
                    if (captureFormat != null)
                        Volatile.Write(ref processor,
                            new AudioHapticsProcessor(nextSettings, captureFormat.SampleRate));
                    nativeDsp?.UpdateSettings(nextSettings);
                }
            }

            private static bool SettingsMatchProcessIdentity(
                AudioHapticsProfileSettings left,
                AudioHapticsProfileSettings right)
            {
                return left.ProcessId == right.ProcessId &&
                    string.Equals(left.ExecutableName,
                        right.ExecutableName,
                        StringComparison.OrdinalIgnoreCase) &&
                    string.Equals(left.ProcessPath, right.ProcessPath,
                        StringComparison.OrdinalIgnoreCase) &&
                    string.Equals(left.SessionIdentifier,
                        right.SessionIdentifier,
                        StringComparison.OrdinalIgnoreCase) &&
                    string.Equals(left.SessionInstanceIdentifier,
                        right.SessionInstanceIdentifier,
                        StringComparison.OrdinalIgnoreCase);
            }

            private void ResetCapturedFrames()
            {
                lock (captureProcessingLock)
                    ResetCapturedFramesNoLock();
            }

            private void ResetCapturedFramesNoLock()
            {
                lock (nintendoAdmissionLock)
                {
                    Interlocked.Exchange(ref nintendoOutput, null)?.Dispose();
                    if (nintendo != null) standaloneHapticsActive = false;
                    lock (frameLock)
                    {
                        captureGeneration = unchecked(captureGeneration + 1);
                        if (captureGeneration == 0) captureGeneration = 1;
                        queueRead = 0;
                        queueWrite = 0;
                        queuedFrames = 0;
                        latestFrameAvailable = false;
                        latestFrameTimestamp = 0;
                        latestFrameSessionGeneration = 0;
                        captureFramePosition = 0;
                        resampleCredit = 0;
                        Array.Clear(captureFrame, 0, captureFrame.Length);
                        Array.Clear(latestFrame, 0, latestFrame.Length);
                    }
                }
            }

            private void BindCaptureSource(object source, WaveFormat format,
                AudioHapticsProfileSettings activeSettings)
            {
                lock (captureProcessingLock)
                {
                    captureSource = source;
                    pcmSessionGeneration = (source as ProcessLoopbackWaveCapture)?.CurrentSessionGeneration ?? 0;
                    captureFormat = format;
                    processor = new AudioHapticsProcessor(activeSettings, format.SampleRate);
                }
            }

            private void RetireCaptureSource(object source)
            {
                lock (captureProcessingLock)
                {
                    if (source == null || !ReferenceEquals(source, captureSource)) return;
                    captureSource = null;
                    pcmSessionGeneration = 0;
                    captureFormat = null;
                    processor = null;
                    ResetCapturedFramesNoLock();
                }
            }

            private void Capture_DataAvailable(object sender,
                WaveInEventArgs eventArgs)
            {
                lock (captureProcessingLock)
                {
                    WaveFormat format = captureFormat;
                    if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0 || !ReferenceEquals(sender, captureSource) ||
                        !Volatile.Read(ref settings).Enabled || Volatile.Read(ref captureRestartRequested) != 0 || eventArgs.BytesRecorded <= 0 || format == null)
                        return;
                    if (sender is ProcessLoopbackWaveCapture appCapture &&
                        (eventArgs is not ProcessAudioWaveInEventArgs packet ||
                            packet.SessionGeneration != appCapture.CurrentSessionGeneration)) return;
                    long incomingSessionGeneration = (eventArgs as ProcessAudioWaveInEventArgs)?.SessionGeneration ?? 0;
                    if (incomingSessionGeneration != pcmSessionGeneration)
                    {
                        // The new lease can deliver before SourceChanged is
                        // notified. Never complete a 64-byte packet using two
                        // different process sources or the previous filter state.
                        ResetCapturedFramesNoLock();
                        pcmSessionGeneration = incomingSessionGeneration;
                        processor = new AudioHapticsProcessor(Volatile.Read(ref settings), format.SampleRate);
                    }
                    ProcessPcm(eventArgs.Buffer, eventArgs.BytesRecorded,
                        format);
                }
            }

            private void Capture_RecordingStopped(object sender,
                StoppedEventArgs eventArgs)
            {
                lock (captureProcessingLock)
                {
                    if (Volatile.Read(ref disposed) != 0 || !ReferenceEquals(sender, captureSource)) return;
                    captureSource = null;
                    captureFormat = null;
                    processor = null;
                    pcmSessionGeneration = 0;
                    ResetCapturedFramesNoLock();
                    stoppedCaptureException = eventArgs?.Exception;
                    Volatile.Write(ref stoppedCaptureSource, sender);
                    Volatile.Write(ref nextCaptureRetryTimestamp, 0);
                    status = new AudioHapticsRuntimeStatus(false, "Audio capture stopped; reconnecting");
                }
                // Resource retirement belongs to the writer/control owner.
                // A stopped callback must never wait on captureLifecycleLock:
                // that owner may hold it while StopRecording joins this thread.
            }

            private void RetireStoppedCapture()
            {
                if (Volatile.Read(ref stoppedCaptureSource) == null) return;
                bool recognized = false;
                Exception exception;
                lock (captureLifecycleLock)
                {
                    object source;
                    lock (captureProcessingLock)
                    {
                        source = stoppedCaptureSource;
                        exception = stoppedCaptureException;
                        stoppedCaptureSource = null;
                        stoppedCaptureException = null;
                    }
                    if (source == null) return;
                    if (ReferenceEquals(source, capture))
                    {
                        RetireCapture(stopRecording: false);
                        recognized = true;
                    }
                    else if (ReferenceEquals(source, processCapture))
                    {
                        RetireProcessCapture(stopRecording: false);
                        recognized = true;
                    }
                }

                if (recognized)
                {
                    Volatile.Write(ref nextCaptureRetryTimestamp, 0);
                    status = new AudioHapticsRuntimeStatus(false,
                        exception == null ?
                            "Audio capture stopped; reconnecting" :
                            $"Capture stopped: {exception.Message}");
                    if (exception != null)
                    {
                        AppLogger.LogToGui(
                            $"Audio Haptics capture stopped for controller {slot + 1}: {exception.Message}",
                            true);
                    }
                }
            }

            private void RetireCapture(bool stopRecording)
            {
                WasapiCapture current = capture;
                MMDevice endpoint = captureEndpoint;
                RetireCaptureSource(current);
                capture = null;
                captureEndpoint = null;
                if (current == null)
                {
                    endpoint?.Dispose();
                    return;
                }

                current.DataAvailable -= Capture_DataAvailable;
                current.RecordingStopped -= Capture_RecordingStopped;
                if (stopRecording)
                {
                    try { current.StopRecording(); } catch { }
                }
                try { current.Dispose(); }
                finally { endpoint?.Dispose(); }
            }

            private void RetireFailedCaptures()
            {
                // Each retirement clears its published field before disposal.
                // A failing driver/COM Dispose must not mask the primary error
                // or prevent retirement of the other source.
                try { RetireProcessCapture(stopRecording: true); }
                catch (Exception exception) { ReportCaptureStartFailure(exception, cleanup: true); }
                try { RetireCapture(stopRecording: true); }
                catch (Exception exception) { ReportCaptureStartFailure(exception, cleanup: true); }
            }

            private void ReportCaptureStartFailure(Exception exception, bool cleanup = false)
            {
                long now = Stopwatch.GetTimestamp();
                Volatile.Write(ref nextCaptureRetryTimestamp,
                    now + Stopwatch.Frequency * CaptureRetryIntervalMilliseconds / 1000);
                if (!cleanup)
                    status = new AudioHapticsRuntimeStatus(false,
                        $"Waiting for audio source: {exception.Message}");
                ref long nextLog = ref (cleanup ? ref nextCaptureCleanupLogTimestamp : ref nextCaptureFailureLogTimestamp);
                if (now < Volatile.Read(ref nextLog)) return;
                Volatile.Write(ref nextLog,
                    now + Stopwatch.Frequency * TelemetryIntervalMilliseconds / 1000);
                LogFailure(
                    $"Audio Haptics source {(cleanup ? "cleanup" : "start")} failed for controller {slot + 1}; retrying: {exception.Message}");
            }

            private static void LogFailure(string message)
            {
                // Fault reporting itself can race a closing UI subscriber.
                // Status remains visible even if that subscriber has retired.
                try { AppLogger.LogToGui(message, true); }
                catch { }
            }

            private void RetireProcessCapture(bool stopRecording)
            {
                ProcessLoopbackWaveCapture current = processCapture;
                RetireCaptureSource(current);
                processCapture = null;
                if (current == null)
                {
                    return;
                }

                current.DataAvailable -= Capture_DataAvailable;
                current.RecordingStopped -= Capture_RecordingStopped;
                current.SourceChanged -= ProcessCapture_SourceChanged;
                if (stopRecording)
                {
                    try { current.StopRecording(); } catch { }
                }
                current.Dispose();
            }

            private void ProcessCapture_SourceChanged(object sender,
                ProcessAudioSourceChangedEventArgs eventArgs)
            {
                lock (captureProcessingLock)
                {
                    if (Volatile.Read(ref disposed) != 0 || !ReferenceEquals(sender, captureSource)) return;
                    ResetCapturedFramesNoLock();
                    pcmSessionGeneration = (sender as ProcessLoopbackWaveCapture)?.CurrentSessionGeneration ?? 0;
                    if (captureFormat != null)
                        processor = new AudioHapticsProcessor(Volatile.Read(ref settings), captureFormat.SampleRate);
                    sourceDisplayName = eventArgs.DisplayName;
                }
                UpdateRuntimeStatus();
            }

            private void ProcessPcm(byte[] buffer, int byteCount,
                WaveFormat format)
            {
                AudioHapticsProfileSettings activeSettings =
                    Volatile.Read(ref settings);
                AudioHapticsProcessor activeProcessor =
                    Volatile.Read(ref processor);
                if (activeProcessor == null)
                {
                    return;
                }

                int channels = Math.Max(1, format.Channels);
                int bytesPerSample = Math.Max(1, format.BitsPerSample / 8);
                int frameBytes = Math.Max(1, format.BlockAlign);
                int frameCount = byteCount / frameBytes;
                double outputPerInput = TargetSampleRate /
                    (double)format.SampleRate;
                bool preserveCapturedNativeHaptics =
                    dualSense != null && device.ConnectionType != ConnectionType.BT &&
                    !string.Equals(captureEndpoint?.ID, usbOutputEndpoint?.ID, StringComparison.OrdinalIgnoreCase) &&
                    activeSettings.Source ==
                        AudioHapticsSourceKind.ControllerAudio &&
                    channels >= 4 && activeSettings.Mode ==
                        AudioHapticsMode.Mix;

                if (dualSense != null && !preserveCapturedNativeHaptics)
                {
                    nativeDsp ??= NativeHapticsDsp.TryCreate(activeSettings);
                    if (nativeDsp != null)
                    {
                        ProcessPcmNative(buffer, byteCount, format, channels, bytesPerSample, frameBytes, frameCount, activeSettings);
                        return;
                    }
                }

                float blockInput = 0, blockOutput = 0;
                Volatile.Write(ref activeDspKind, 2);
                for (int frame = 0; frame < frameCount; frame++)
                {
                    int offset = frame * frameBytes;
                    float left = ReadSample(buffer, byteCount, offset, format);
                    float right = channels > 1 ? ReadSample(buffer, byteCount,
                        offset + bytesPerSample, format) : left;
                    activeProcessor.Process(left, right, out float hapticLeft,
                        out float hapticRight);

                    if (preserveCapturedNativeHaptics)
                    {
                        byte nativeLeft = AudioHapticsProcessor.Quantize(
                            ReadSample(buffer, byteCount,
                                offset + bytesPerSample * 2, format));
                        byte nativeRight = AudioHapticsProcessor.Quantize(
                            ReadSample(buffer, byteCount,
                                offset + bytesPerSample * 3, format));
                        hapticLeft = unchecked((sbyte)
                            AudioHapticsProcessor.MixSigned8(nativeLeft,
                                AudioHapticsProcessor.Quantize(hapticLeft))) /
                            127.0f;
                        hapticRight = unchecked((sbyte)
                            AudioHapticsProcessor.MixSigned8(nativeRight,
                                AudioHapticsProcessor.Quantize(hapticRight))) /
                            127.0f;
                    }

                    blockInput = Math.Max(blockInput, Math.Max(Math.Abs(left), Math.Abs(right)));
                    blockOutput = Math.Max(blockOutput, Math.Max(Math.Abs(hapticLeft), Math.Abs(hapticRight)));
                    resampleCredit += outputPerInput;
                    while (resampleCredit >= 1.0)
                    {
                        PushHapticSample(hapticLeft, hapticRight);
                        resampleCredit -= 1.0;
                    }
                }
                Volatile.Write(ref inputPeak, blockInput);
                Volatile.Write(ref outputPeak, blockOutput);
                Volatile.Write(ref meterAt, Environment.TickCount64);
            }

            private void ProcessPcmNative(byte[] buffer, int byteCount,
                WaveFormat format, int channels, int bytesPerSample,
                int frameBytes, int frameCount,
                AudioHapticsProfileSettings activeSettings)
            {
                int needed = frameCount * 2;
                if (nativeStereoScratch.Length < needed)
                {
                    nativeStereoScratch = new float[needed];
                }

                float blockInput = 0f;
                for (int frame = 0; frame < frameCount; frame++)
                {
                    int offset = frame * frameBytes;
                    float left = ReadSample(buffer, byteCount, offset, format);
                    float right = channels > 1 ? ReadSample(buffer, byteCount,
                        offset + bytesPerSample, format) : left;
                    nativeStereoScratch[frame * 2] = left;
                    nativeStereoScratch[frame * 2 + 1] = right;
                    blockInput = Math.Max(blockInput, Math.Max(Math.Abs(left), Math.Abs(right)));
                }

                if (dualSense != null && activeSettings.Mode == AudioHapticsMode.Mix)
                {
                    nativeDsp.SetRumble(dualSense.LeftHeavySlowRumble, dualSense.RightLightFastRumble);
                }
                else
                {
                    nativeDsp.SetRumble(0, 0);
                }

                int produced = nativeDsp.PushStereo(
                    format.SampleRate,
                    nativeStereoScratch,
                    frameCount,
                    nativePacketScratch,
                    nativeActionScratch);

                Volatile.Write(ref activeDspKind, 1);
                float blockOutput = 0f;
                for (int p = 0; p < produced; p++)
                {
                    int action = nativeActionScratch[p];
                    if (action == NativeHapticsDsp.ActionIdle)
                    {
                        Interlocked.Increment(ref dtxIdleBlocks);
                        continue;
                    }
                    if (action == NativeHapticsDsp.ActionSendZeroFlush)
                    {
                        Interlocked.Increment(ref dtxZeroFlushBlocks);
                    }
                    else
                    {
                        Interlocked.Increment(ref dtxAudioBlocks);
                    }
                    Buffer.BlockCopy(nativePacketScratch, p * NativeHapticsDsp.PacketBytes, captureFrame, 0, FrameBytes);
                    int mag = MaximumSignedMagnitude(captureFrame);
                    blockOutput = Math.Max(blockOutput, mag / 127.0f);
                    EnqueueCapturedFrame();
                }

                Volatile.Write(ref inputPeak, blockInput);
                Volatile.Write(ref outputPeak, blockOutput);
                Volatile.Write(ref meterAt, Environment.TickCount64);
            }

            private void PushHapticSample(float left, float right)
            {
                captureFrame[captureFramePosition++] =
                    AudioHapticsProcessor.Quantize(left);
                captureFrame[captureFramePosition++] =
                    AudioHapticsProcessor.Quantize(right);
                if (captureFramePosition < FrameBytes)
                {
                    return;
                }

                EnqueueCapturedFrame();
                captureFramePosition = 0;
            }

            private void EnqueueCapturedFrame()
            {
                lock (frameLock)
                {
                    long capturedAt = Stopwatch.GetTimestamp();
                    Buffer.BlockCopy(captureFrame, 0, latestFrame, 0,
                        FrameBytes);
                    latestFrameAvailable = true;
                    latestFrameTimestamp = capturedAt;
                    latestFrameSessionGeneration = pcmSessionGeneration;
                    if (queuedFrames == QueueCapacity)
                    {
                        queueRead = (queueRead + 1) % QueueCapacity;
                        queuedFrames--;
                    }
                    Buffer.BlockCopy(captureFrame, 0, frameQueue[queueWrite], 0,
                        FrameBytes);
                    frameQueueTimestamps[queueWrite] = capturedAt;
                    frameQueueGenerations[queueWrite] = captureGeneration;
                    frameQueueSessionGenerations[queueWrite] = pcmSessionGeneration;
                    queueWrite = (queueWrite + 1) % QueueCapacity;
                    queuedFrames++;
                }
                int maximumMagnitude = MaximumSignedMagnitude(captureFrame);
                Interlocked.Increment(ref capturedPackets);
                if (maximumMagnitude > 0)
                {
                    Interlocked.Increment(ref capturedNonSilentPackets);
                    UpdateMaximum(ref maximumCapturedMagnitude,
                        maximumMagnitude);
                }
            }

            private void WriterLoop()
            {
                RunWriter(WriterLoopCore);
            }

            private void RunWriter(Action run)
            {
                try { run(); }
                catch (Exception exception)
                {
                    if (Volatile.Read(ref disposed) != 0) return;
                    // An unhandled Thread exception terminates the mapper.
                    // Retire this producer instead, with an explicit failure
                    // and no automatic retry loop for an unknown writer fault.
                    writerFailureMessage = $"Audio Haptics stopped: {exception.Message}. Turn Audio Haptics off and on to retry.";
                    Volatile.Write(ref writerFailed, 1);
                    try { ResetCapturedFrames(); }
                    catch (Exception cleanup) { LogFailure($"Audio Haptics feedback cleanup failed: {cleanup.Message}"); }
                    StopStandaloneOutput();
                    lock (captureLifecycleLock) RetireFailedCaptures();
                    UpdateRuntimeStatus();
                    LogFailure($"Audio Haptics writer stopped for controller {slot + 1}: {exception.Message}");
                }
            }

            private void WriterLoopCore()
            {
                using MultimediaThreadRegistration mmcss =
                    MultimediaThreadRegistration.EnterProAudio();
                Stopwatch clock = Stopwatch.StartNew();
                long nextPacketTicks = clock.ElapsedTicks;
                long packetIntervalTicks = Stopwatch.Frequency *
                    FramesPerPacket / TargetSampleRate;
                long packetIntervalRemainder = Stopwatch.Frequency *
                    FramesPerPacket % TargetSampleRate;
                long packetPhaseRemainder = 0;
                long nextTelemetryTimestamp = Stopwatch.GetTimestamp() +
                    Stopwatch.Frequency * TelemetryIntervalMilliseconds / 1000;
                bool prebuffered = false;

                while (Volatile.Read(ref disposed) == 0)
                {
                    ScheduleCaptureMaintenance();
                    EnsureBluetoothTransport();
                    EnsureUsbHapticsOutput();
                    EnsureNintendoOutput();
                    if (dualSense != null && device.ConnectionType == ConnectionType.BT && dualSense.StandaloneBluetoothHapticsBackpressured())
                    {
                        // Keep enough frames for the native prime gate, but
                        // leave queue space for controls. Consume the newest
                        // source packet only when the media writer has room.
                        Thread.Sleep(1);
                        continue;
                    }
                    WaitUntil(clock, nextPacketTicks);
                    if (Volatile.Read(ref disposed) != 0) break;
                    nextPacketTicks += packetIntervalTicks;
                    packetPhaseRemainder += packetIntervalRemainder;
                    if (packetPhaseRemainder >= TargetSampleRate)
                    {
                        nextPacketTicks++;
                        packetPhaseRemainder -= TargetSampleRate;
                    }
                    if (clock.ElapsedTicks - nextPacketTicks >
                        packetIntervalTicks * 3)
                    {
                        nextPacketTicks = clock.ElapsedTicks +
                            packetIntervalTicks;
                        packetPhaseRemainder = 0;
                    }

                    bool hasFrame = false;
                    long frameTimestamp = 0;
                    long frameGeneration;
                    long frameSessionGeneration = 0;
                    lock (frameLock)
                    {
                        frameGeneration = captureGeneration;
                        if (!prebuffered)
                        {
                            prebuffered = queuedFrames >=
                                WriterPrebufferFrames;
                        }
                        if (prebuffered && queuedFrames > 0)
                        {
                            // Always consume the newest complete packet. A
                            // delayed vibration cannot catch up meaningfully;
                            // replaying queued history only creates latency.
                            int newest = (queueWrite + QueueCapacity - 1) %
                                QueueCapacity;
                            Buffer.BlockCopy(frameQueue[newest], 0,
                                writerFrame, 0, FrameBytes);
                            frameTimestamp = frameQueueTimestamps[newest];
                            frameGeneration = frameQueueGenerations[newest];
                            frameSessionGeneration = frameQueueSessionGenerations[newest];
                            queueRead = queueWrite;
                            queuedFrames = 0;
                            hasFrame = true;
                        }
                    }
                    if (hasFrame && IsLivePacketExpired(frameTimestamp,
                        Stopwatch.GetTimestamp()))
                    {
                        hasFrame = false;
                    }
                    if (!hasFrame)
                    {
                        if (prebuffered && Environment.TickCount64 - lastSignalAt < 500 && !SignalPreviewActive) Interlocked.Increment(ref nexusUnderruns);
                        Array.Clear(writerFrame, 0, FrameBytes);
                    }

                    long audition = Interlocked.Read(ref signalPreviewStarted);
                    double elapsed = (Stopwatch.GetTimestamp() - audition) * 1000.0 / Stopwatch.Frequency;
                    if (audition > 0 && elapsed >= 0 && elapsed < 3000)
                    {
                        NexusHapticsTestSignal.Fill(writerFrame, elapsed, TargetSampleRate);
                        Interlocked.Increment(ref generatedTestFrames);
                        hasFrame = true;
                    }
                    int frameMagnitude = hasFrame ?
                        MaximumSignedMagnitude(writerFrame) : 0;
                    Volatile.Write(ref lastWriterFrameMagnitude, frameMagnitude);
                    Volatile.Write(ref lastWriterFrameAt, Environment.TickCount64);
                    if (frameMagnitude > 0) lastSignalAt = Environment.TickCount64;
                    bool publishStandaloneFrame = ShouldPublishStandaloneFrame(
                        hasFrame, frameMagnitude, standaloneHapticsActive);

                    if (nintendo != null)
                    {
                        if (publishStandaloneFrame)
                            TryPublishNintendoFrame(frameGeneration, hasFrame, frameMagnitude, frameTimestamp,
                                frameSessionGeneration);
                    }
                    else
                    {
                        PublishStandaloneSonyFrame(publishStandaloneFrame, frameMagnitude);
                    }

                    long telemetryNow = Stopwatch.GetTimestamp();
                    if (telemetryNow >= nextTelemetryTimestamp)
                    {
                        LogTelemetry();
                        nextTelemetryTimestamp = telemetryNow +
                            Stopwatch.Frequency *
                                TelemetryIntervalMilliseconds / 1000;
                    }
                }
            }

            private void PublishStandaloneSonyFrame(bool publishStandaloneFrame, int frameMagnitude)
            {
                lock (standaloneOutputLock)
                {
                    // Stop/fault neutralization shares this final gate. A
                    // copied frame cannot reassert output after it.
                    if (Volatile.Read(ref disposed) != 0 || Volatile.Read(ref writerFailed) != 0)
                        return;
                    if (frameMagnitude > 0) lastUsbPcmSignal = Environment.TickCount64;
                    dualSense.SetAudioHapticsPcm(this, frameMagnitude > 0 ||
                        Environment.TickCount64 - lastUsbPcmSignal < 150);
                    if (device.ConnectionType == ConnectionType.BT)
                    {
                        if (Volatile.Read(ref bluetoothTransportReady) == 0)
                        {
                            return;
                        }

                        long carrierTimestamp = Volatile.Read(
                            ref lastGameCarrierTimestamp);
                        bool gameCarrierOwnsCadence = carrierTimestamp > 0 &&
                            Stopwatch.GetTimestamp() - carrierTimestamp <=
                                Stopwatch.Frequency *
                                    GameCarrierLeaseMilliseconds / 1000;
                        if (!gameCarrierOwnsCadence && publishStandaloneFrame)
                        {
                            // The device updates its persistent cache before
                            // downstream admission can throw or return false.
                            // Reserve cleanup before that first side effect.
                            if (frameMagnitude > 0) standaloneMayOwnBluetoothHaptics = true;
                            if (dualSense.WriteBluetoothHapticsSamples(writerFrame,
                                    0, FrameBytes))
                            {
                                consecutiveBluetoothWriteFailures = 0;
                                Interlocked.Increment(ref standaloneWrites);
                                standaloneHapticsActive = frameMagnitude > 0;
                                if (frameMagnitude == 0) standaloneMayOwnBluetoothHaptics = false;
                            }
                            else
                            {
                                Interlocked.Increment(
                                    ref standaloneWriteFailures);
                                if (++consecutiveBluetoothWriteFailures >= 3)
                                {
                                    consecutiveBluetoothWriteFailures = 0;
                                    Volatile.Write(ref bluetoothTransportReady,
                                        0);
                                    Volatile.Write(ref
                                        nextBluetoothTransportRetryTimestamp,
                                        0);
                                    status = new AudioHapticsRuntimeStatus(false,
                                        "Recovering Bluetooth haptics transport");
                                }
                            }
                        }
                        else if (gameCarrierOwnsCadence && publishStandaloneFrame)
                        {
                            Interlocked.Increment(
                                ref standaloneCarrierDeferrals);
                        }
                    }
                    else
                    {
                        if (publishStandaloneFrame)
                        {
                            WriteUsbFrame(writerFrame);
                            standaloneHapticsActive = frameMagnitude > 0;
                        }
                        else if (Environment.TickCount64 - lastUsbPcmSignal >= 150)
                            dualSense.SetAudioHapticsPcm(this, false);
                    }
                }
            }

            internal static bool ShouldPublishStandaloneFrame(bool hasFrame,
                int maximumMagnitude, bool hapticsActive)
            {
                // Endpoint and app-session capture continue yielding valid
                // zero-filled packets while the selected source is silent.
                // Publishing every one of those packets creates a second HID
                // cadence that can contend with controller speaker audio. A
                // silent frame only needs publication once: to release a
                // previously active derived effect.
                return (hasFrame && maximumMagnitude > 0) || hapticsActive;
            }

            private bool TryPublishNintendoFrame(long frameGeneration, bool hasFrame,
                int frameMagnitude, long frameTimestamp, long frameSessionGeneration)
            {
                lock (nintendoAdmissionLock)
                {
                    if (Volatile.Read(ref disposed) != 0 || frameGeneration != captureGeneration ||
                        !Volatile.Read(ref settings).Enabled || nintendoOutput == null) return false;
                    if (hasFrame && frameSessionGeneration != 0 &&
                        frameSessionGeneration != processCapture?.CurrentSessionGeneration) return false;
                    bool accepted = hasFrame && frameMagnitude > 0
                        ? nintendoOutput.TryWrite(writerFrame, Volatile.Read(ref settings).Mode, frameTimestamp)
                        : nintendoOutput.TryWithdraw();
                    if (accepted)
                    {
                        standaloneHapticsActive = frameMagnitude > 0;
                        Interlocked.Increment(ref standaloneWrites);
                    }
                    else Interlocked.Increment(ref standaloneWriteFailures);
                    return accepted;
                }
            }

            private void LogTelemetry()
            {
                if (!Global.VerboseStartupLogging)
                {
                    return;
                }

                AppLogger.LogToGui(
                    $"Audio Haptics stats controller={slot + 1} " +
                    $"source='{sourceDisplayName}' " +
                    $"captured={Interlocked.Read(ref capturedPackets)} " +
                    $"nonSilent={Interlocked.Read(ref capturedNonSilentPackets)} " +
                    $"peak={Volatile.Read(ref maximumCapturedMagnitude)} " +
                    $"carrierMixes={Interlocked.Read(ref gameCarrierMixes)} " +
                    $"carrierMisses={Interlocked.Read(ref gameCarrierMisses)} " +
                    $"standaloneWrites={Interlocked.Read(ref standaloneWrites)} " +
                    $"standaloneFailures={Interlocked.Read(ref standaloneWriteFailures)} " +
                    $"carrierDeferrals={Interlocked.Read(ref standaloneCarrierDeferrals)}.",
                    false);
            }

            private static int MaximumSignedMagnitude(byte[] frame)
            {
                int maximum = 0;
                for (int index = 0; index < frame.Length; index++)
                {
                    int magnitude = Math.Abs((int)unchecked((sbyte)frame[index]));
                    maximum = Math.Max(maximum, magnitude);
                }
                return maximum;
            }

            private static void UpdateMaximum(ref int target, int candidate)
            {
                int observed;
                do
                {
                    observed = Volatile.Read(ref target);
                    if (candidate <= observed)
                    {
                        return;
                    }
                }
                while (Interlocked.CompareExchange(ref target, candidate,
                    observed) != observed);
            }

            internal static bool IsLivePacketExpired(long capturedAt,
                long now)
            {
                return capturedAt <= 0 || now < capturedAt ||
                    now - capturedAt > Stopwatch.Frequency *
                        MaximumLivePacketAgeMilliseconds / 1000;
            }

            private void StartUsbHapticsOutput()
            {
                MMDevice endpoint = NexusDualSenseAudioEndpoint.Find(device, requestedPhysicalEndpointId);
                AppLogger.LogToGui($"Audio Haptics USB output for {device.DisplayName}: {endpoint.FriendlyName} (matched physical controller).", false);

                usbOutputEndpoint = endpoint;
                WaveFormat format = endpoint.AudioClient.MixFormat;
                string volume;
                try { volume = $"endpoint volume {endpoint.AudioEndpointVolume.MasterVolumeLevelScalar:P0}, muted {endpoint.AudioEndpointVolume.Mute}"; }
                catch { volume = "endpoint volume/mute unavailable"; }
                usbEndpointDiagnostics = $"Matched physical USB audio: {endpoint.FriendlyName}; {format.SampleRate} Hz, {format.Channels} channels, {format.BitsPerSample}-bit, {format.Encoding}; {volume}; haptic channels 3/4";
                AppLogger.LogToGui(usbEndpointDiagnostics, false);
                usbProvider = new BufferedWaveProvider(format)
                {
                    BufferDuration = TimeSpan.FromMilliseconds(250),
                    DiscardOnBufferOverflow = true,
                    ReadFully = true,
                };
                usbOutput = new WasapiOut(endpoint,
                    AudioClientShareMode.Shared, true,
                    UsbOutputLatencyMilliseconds);
                usbOutput.Init(usbProvider);
                usbOutput.Play();
            }

            private string usbEndpointDiagnostics = "USB audio endpoint not opened.";
            private long usbFramesQueued;
            private long generatedTestFrames;
            private string lastTestResult = "No audio-haptics test recorded in this runtime.";
            internal string OutputDiagnostics => lastTestResult + "\n" + (device.ConnectionType == ConnectionType.USB
                ? usbEndpointDiagnostics + $"; WASAPI state: {usbOutput?.PlaybackState.ToString() ?? "closed"}; total PCM sample frames queued: {Interlocked.Read(ref usbFramesQueued)}; format/volume/mute are snapshots from stream open, not proof of felt feedback."
                : "Bluetooth audio-haptics transport: " + (dualSense?.LastBluetoothHapticsWriteStatus ?? "Not a DualSense") + $"; accepted blocks {Interlocked.Read(ref standaloneWrites)}, rejected blocks {Interlocked.Read(ref standaloneWriteFailures)}, game-carrier deferrals {Interlocked.Read(ref standaloneCarrierDeferrals)}; helper realtime queued {dualSense?.BluetoothAudioPacerRealtimeHapticsQueueDepth}, presented {dualSense?.BluetoothAudioPacerRealtimeHapticsPresentedCount}");

            private long nextUsbOutputAttempt;
            private string usbOutputFailure;
            private void EnsureUsbHapticsOutput()
            {
                if (dualSense == null || device.ConnectionType != ConnectionType.USB || usbOutput != null ||
                    Environment.TickCount64 < nextUsbOutputAttempt || Volatile.Read(ref disposed) != 0) return;
                lock (standaloneOutputLock)
                {
                    if (Volatile.Read(ref disposed) != 0 || usbOutput != null) return;
                    nextUsbOutputAttempt = Environment.TickCount64 + 2000;
                    try { StartUsbHapticsOutput(); usbOutputFailure = null; }
                    catch (Exception ex)
                    {
                        usbOutput?.Dispose(); usbOutput = null;
                        usbOutputEndpoint?.Dispose(); usbOutputEndpoint = null;
                        usbProvider = null;
                        if (usbOutputFailure != ex.Message)
                            AppLogger.LogToGui("Audio Haptics USB output is waiting: " + ex.Message, true);
                        usbOutputFailure = ex.Message;
                    }
                    UpdateRuntimeStatus();
                }
            }

            private long lastUsbPcmSignal = long.MinValue / 2;

            private void WriteUsbFrame(byte[] frame)
            {
                WaveFormat format = usbProvider?.WaveFormat;
                if (format == null || format.Channels < 4)
                {
                    return;
                }

                int outputFrames = Math.Max(1, (int)Math.Round(
                    format.SampleRate * FramesPerPacket /
                    (double)TargetSampleRate));
                int bytesNeeded = checked(outputFrames * format.BlockAlign);
                if (usbScratch.Length < bytesNeeded)
                {
                    usbScratch = new byte[bytesNeeded];
                }
                Array.Clear(usbScratch, 0, bytesNeeded);
                int bytesPerSample = Math.Max(1, format.BitsPerSample / 8);
                for (int outputFrame = 0; outputFrame < outputFrames;
                    outputFrame++)
                {
                    double sourcePosition = (outputFrame + 0.5) *
                        FramesPerPacket / outputFrames - 0.5;
                    int sourceIndex = Math.Clamp((int)Math.Floor(
                        sourcePosition), 0, FramesPerPacket - 1);
                    int nextIndex = Math.Min(sourceIndex + 1,
                        FramesPerPacket - 1);
                    float fraction = (float)Math.Clamp(sourcePosition -
                        sourceIndex, 0.0, 1.0);
                    float left = Lerp(unchecked((sbyte)frame[sourceIndex * 2]) /
                            127.0f,
                        unchecked((sbyte)frame[nextIndex * 2]) / 127.0f,
                        fraction);
                    float right = Lerp(unchecked((sbyte)frame[
                            sourceIndex * 2 + 1]) / 127.0f,
                        unchecked((sbyte)frame[nextIndex * 2 + 1]) /
                            127.0f, fraction);
                    int outputOffset = outputFrame * format.BlockAlign;
                    WriteSample(usbScratch,
                        outputOffset + bytesPerSample * 2, format, left);
                    WriteSample(usbScratch,
                        outputOffset + bytesPerSample * 3, format, right);
                }
                usbProvider.AddSamples(usbScratch, 0, bytesNeeded);
                Interlocked.Add(ref usbFramesQueued, outputFrames);
            }

            private static float ReadSample(byte[] buffer, int byteCount,
                int offset, WaveFormat format)
            {
                if (offset < 0 || offset >= byteCount)
                {
                    return 0.0f;
                }
                if (IsIeeeFloatCaptureFormat(format) &&
                    format.BitsPerSample == 32 && offset + 3 < byteCount)
                {
                    return Math.Clamp(BitConverter.ToSingle(buffer, offset),
                        -1.0f, 1.0f);
                }
                return format.BitsPerSample switch
                {
                    16 when offset + 1 < byteCount =>
                        BinaryPrimitives.ReadInt16LittleEndian(
                            buffer.AsSpan(offset, 2)) / 32768.0f,
                    24 when offset + 2 < byteCount => ReadInt24(buffer,
                        offset) / 8388608.0f,
                    32 when offset + 3 < byteCount =>
                        BinaryPrimitives.ReadInt32LittleEndian(
                            buffer.AsSpan(offset, 4)) / 2147483648.0f,
                    _ => 0.0f,
                };
            }

            internal static bool IsIeeeFloatCaptureFormat(
                WaveFormat format) =>
                format?.Encoding == WaveFormatEncoding.IeeeFloat ||
                format is WaveFormatExtensible extensible &&
                extensible.SubFormat ==
                    AudioMediaSubtypes.MEDIASUBTYPE_IEEE_FLOAT;

            private static int ReadInt24(byte[] buffer, int offset)
            {
                int value = buffer[offset] | buffer[offset + 1] << 8 |
                    buffer[offset + 2] << 16;
                return (value & 0x800000) == 0 ? value :
                    value | unchecked((int)0xFF000000);
            }

            private static void WriteSample(byte[] buffer, int offset,
                WaveFormat format, float sample) =>
                NexusAudioSampleWriter.Write(buffer.AsSpan(offset), format.BitsPerSample,
                    IsIeeeFloatCaptureFormat(format), sample);

            private static float Lerp(float left, float right,
                float amount) => left + (right - left) * amount;

            private static void WaitUntil(Stopwatch clock, long targetTicks)
            {
                while (true)
                {
                    long remaining = targetTicks - clock.ElapsedTicks;
                    if (remaining <= 0)
                    {
                        return;
                    }
                    double remainingMs = remaining * 1000.0 /
                        Stopwatch.Frequency;
                    if (remainingMs > 1.5)
                    {
                        Thread.Sleep(1);
                    }
                    else if (remainingMs > 0.25)
                    {
                        Thread.Yield();
                    }
                    else
                    {
                        Thread.SpinWait(80);
                    }
                }
            }

            public void Dispose()
            {
                if (Interlocked.Exchange(ref disposed, 1) != 0)
                {
                    return;
                }
                status = AudioHapticsRuntimeStatus.Inactive;
                dualSense?.SetAudioHapticsPcm(this, false);
                // Revoke the exact Nintendo producer before stopping capture:
                // an in-flight writer can no longer publish into a successor.
                // Do not clear its shared PCM buffer while it is being read.
                Cleanup("capture state", () =>
                {
                    lock (captureProcessingLock)
                    {
                        captureSource = null;
                        stoppedCaptureSource = null;
                        stoppedCaptureException = null;
                        ResetCapturedFramesNoLock();
                        nativeDsp?.Dispose();
                        nativeDsp = null;
                    }
                });
                stopped.Set();
                StopStandaloneOutput();
                RetireCapturesForStop();
                if (writerThread != null &&
                    !ReferenceEquals(writerThread, Thread.CurrentThread))
                {
                    Cleanup("writer join", () => writerThread.Join(1200));
                }
                Cleanup("HD rumble producer", () =>
                {
                    lock (nintendoAdmissionLock)
                        Interlocked.Exchange(ref nintendoOutput, null)?.Dispose();
                });
                lock (standaloneOutputLock)
                {
                    Cleanup("USB audio renderer", () => usbOutput?.Dispose());
                    Cleanup("USB audio endpoint", () => usbOutputEndpoint?.Dispose());
                    usbOutput = null;
                    usbOutputEndpoint = null;
                    usbProvider = null;
                }
                // A timed-out writer still owns its wait handle. Never dispose
                // that handle beneath it; release it once that exact worker exits.
                if (writerThread?.IsAlive == true)
                    _ = Task.Run(() => { writerThread.Join(); stopped.Dispose(); });
                else Cleanup("stop event", stopped.Dispose);
            }

            private void RetireCapturesForStop()
            {
                if (!Monitor.TryEnter(captureLifecycleLock))
                {
                    _ = Task.Run(() => { lock (captureLifecycleLock) RetireFailedCaptures(); });
                    return;
                }
                WasapiCapture oldCapture;
                ProcessLoopbackWaveCapture oldProcess;
                MMDevice oldEndpoint;
                try
                {
                    oldCapture = capture; oldProcess = processCapture; oldEndpoint = captureEndpoint;
                    capture = null; processCapture = null; captureEndpoint = null;
                    if (oldCapture != null)
                    {
                        oldCapture.DataAvailable -= Capture_DataAvailable;
                        oldCapture.RecordingStopped -= Capture_RecordingStopped;
                    }
                    if (oldProcess != null)
                    {
                        oldProcess.DataAvailable -= Capture_DataAvailable;
                        oldProcess.RecordingStopped -= Capture_RecordingStopped;
                        oldProcess.SourceChanged -= ProcessCapture_SourceChanged;
                    }
                }
                finally { Monitor.Exit(captureLifecycleLock); }
                _ = Task.Run(() =>
                {
                    Cleanup("capture stop", () => oldCapture?.StopRecording());
                    Cleanup("capture disposal", () => oldCapture?.Dispose());
                    Cleanup("process capture stop", () => oldProcess?.StopRecording());
                    Cleanup("process capture disposal", () => oldProcess?.Dispose());
                    Cleanup("capture endpoint", () => oldEndpoint?.Dispose());
                });
            }

            private void StopStandaloneOutput()
            {
                lock (standaloneOutputLock)
                {
                    dualSense?.SetAudioHapticsPcm(this, false);
                    if ((standaloneHapticsActive || standaloneMayOwnBluetoothHaptics) && dualSense != null &&
                        device.ConnectionType == ConnectionType.BT)
                    {
                        Cleanup("Bluetooth haptics stop", () =>
                        {
                            if (dualSense.WriteBluetoothHapticsSamples(SilentFrame, 0,
                                FrameBytes, waitForWrite: true))
                                standaloneMayOwnBluetoothHaptics = false;
                            else
                                LogFailure($"Audio Haptics Bluetooth stop was not accepted for controller {slot + 1}.");
                        });
                    }
                    // Unlike finite samples, the renderer can retain queued
                    // PCM after its producer exits. Drop those samples and
                    // stop only this runtime's physical USB renderer.
                    Cleanup("USB audio queue", () => usbProvider?.ClearBuffer());
                    Cleanup("USB audio stop", () => usbOutput?.Stop());
                    standaloneHapticsActive = false;
                }
            }

            private void Cleanup(string resource, Action cleanup)
            {
                try { cleanup(); }
                catch (Exception exception)
                {
                    LogFailure($"Audio Haptics {resource} cleanup failed for controller {slot + 1}: {exception.Message}");
                }
            }

            private sealed class LowLatencyLoopbackCapture : WasapiCapture
            {
                public LowLatencyLoopbackCapture(MMDevice device,
                    int bufferMilliseconds) : base(device, false,
                        bufferMilliseconds)
                {
                }

                protected override AudioClientStreamFlags
                    GetAudioClientStreamFlags() =>
                    AudioClientStreamFlags.Loopback |
                        base.GetAudioClientStreamFlags();
            }
        }
    }

    public readonly struct AudioHapticsRuntimeStatus
    {
        public static AudioHapticsRuntimeStatus Inactive =>
            new AudioHapticsRuntimeStatus(false, "Audio Haptics is disabled.");
        public static AudioHapticsRuntimeStatus Starting =>
            new AudioHapticsRuntimeStatus(false, "Audio Haptics is starting.");
        public static AudioHapticsRuntimeStatus Running =>
            new AudioHapticsRuntimeStatus(true, "Audio Haptics is active.");

        public AudioHapticsRuntimeStatus(bool active, string message, string sourceName = "", float inputLevel = 0, float outputLevel = 0, long underruns = 0)
        {
            Active = active;
            Message = message ?? string.Empty;
            SourceName = sourceName ?? string.Empty; InputLevel = inputLevel; OutputLevel = outputLevel; Underruns = underruns;
        }

        public bool Active { get; }
        public string Message { get; }
        public string SourceName { get; }
        public float InputLevel { get; }
        public float OutputLevel { get; }
        public long Underruns { get; }
    }

    public sealed class AudioHapticsTelemetry
    {
        public bool RuntimeOpen { get; set; }
        public bool Active { get; set; }
        public string StatusMessage { get; set; } = string.Empty;
        public string SourceDisplayName { get; set; } = string.Empty;
        public int CaptureSampleRate { get; set; }
        public int CaptureChannels { get; set; }
        public float InputPeak { get; set; }
        public float OutputPeak { get; set; }
        public int LastFrameMagnitude { get; set; }
        public int MaxCapturedMagnitude { get; set; }
        public string DspEngine { get; set; } = "None";
        public bool NativeDspLoaded { get; set; }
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
        public bool SignalPreviewActive { get; set; }
        public long UsbFramesQueued { get; set; }
        public string LastTestResult { get; set; } = string.Empty;
    }
}
