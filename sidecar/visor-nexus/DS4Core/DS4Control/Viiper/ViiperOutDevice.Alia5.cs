// EmuCores, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;
using System.Threading;
using Nexus.Viiper;

namespace DS4Windows;

public sealed partial class ViiperOutDevice
{
    private Alia5Connection alia5;
    private long alia5Generation;
    private int alia5RuntimeFault;
    private int alia5WantConnected;
    private int alia5Reconnecting;
    private string alia5Type;
    private byte alia5Red, alia5Green, alia5Blue, alia5FlashOn, alia5FlashOff;

    private void ConnectAlia5()
    {
        DisconnectAlia5();
        if (audioOnlySidecar) throw new NotSupportedException("Virtual audio sidecars are unavailable in the Alia5 migration preview. Use the physical controller audio device.");
        string name = viiperType switch {
            ViiperVirtualDeviceType.Xbox360 => "xbox360",
            ViiperVirtualDeviceType.DualShock4 => "dualshock4",
            ViiperVirtualDeviceType.DualSense => "dualsense",
            ViiperVirtualDeviceType.DualSenseEdge => "dualsenseedge",
            _ => throw new NotSupportedException("This output mode is unavailable in the Alia5 migration preview. Select Xbox 360, DualShock 4, DualSense or DualSense Edge.")
        };
        alia5Type = name;
        long generation = Interlocked.Increment(ref alia5Generation);
        Volatile.Write(ref alia5WantConnected, 1);
        try
        {
            var connection = OpenAlia5Connection(name, generation);
            alia5 = connection;
            Interlocked.Exchange(ref alia5RuntimeFault, 0);
            connected = true;
        }
        catch
        {
            Volatile.Write(ref alia5WantConnected, 0);
            Interlocked.Exchange(ref alia5RuntimeFault, 1);
            throw;
        }
        AppLogger.LogToGui("Alia5 VIIPER " + name + " connected. Native virtual audio/haptics passthrough is unavailable in this preview.", false);
    }

    private Alia5Connection OpenAlia5Connection(string name, long generation)
    {
        var status = Alia5ViiperBackend.Status(true);
        if (!status.Ready) throw new IOException(status.DisplayText + ". Open Controller and Driver Setup to check the latest Alia5 VIIPER.");
        var connection = new Alia5Connection(name, File.ReadAllText(Alia5ViiperBackend.KeyPath).Trim(),
            packet => { if (Interlocked.Read(ref alia5Generation) == generation) ApplyAlia5Feedback(packet); },
            error => HandleAlia5Fault(generation, error), Alia5ViiperBackend.ApiPort);
        try { connection.Connect(); return connection; }
        catch { connection.Dispose(); throw; }
    }

    private void HandleAlia5Fault(long generation, Exception error)
    {
        if (Interlocked.Read(ref alia5Generation) != generation || Volatile.Read(ref alia5WantConnected) == 0) return;
        connected = false;
        Interlocked.Exchange(ref alia5RuntimeFault, 1);
        Interlocked.Exchange(ref alia5, null)?.Dispose();
        AppLogger.LogToGui("Alia5 VIIPER output disconnected: " + error.Message + " (reintentando reconexión...)", true);
        ScheduleAlia5Reconnect(generation);
    }

    private void ScheduleAlia5Reconnect(long generation)
    {
        if (Interlocked.CompareExchange(ref alia5Reconnecting, 1, 0) != 0) return;
        _ = System.Threading.Tasks.Task.Run(async () =>
        {
            try
            {
                int[] delaysMs = { 500, 1000, 2000, 3000, 5000 };
                for (int attempt = 0; ; attempt++)
                {
                    int delay = delaysMs[Math.Min(attempt, delaysMs.Length - 1)];
                    await System.Threading.Tasks.Task.Delay(delay).ConfigureAwait(false);
                    if (Volatile.Read(ref alia5WantConnected) == 0 || Interlocked.Read(ref alia5Generation) != generation)
                        return;
                    string name = alia5Type;
                    if (string.IsNullOrEmpty(name)) return;
                    long nextGen = generation + 1;
                    if (Interlocked.CompareExchange(ref alia5Generation, nextGen, generation) != generation)
                        return;
                    generation = nextGen;
                    try
                    {
                        var connection = OpenAlia5Connection(name, nextGen);
                        if (Volatile.Read(ref alia5WantConnected) == 0 || Interlocked.Read(ref alia5Generation) != nextGen)
                        {
                            connection.Dispose();
                            return;
                        }
                        Interlocked.Exchange(ref alia5, connection);
                        Interlocked.Exchange(ref alia5RuntimeFault, 0);
                        connected = true;
                        AppLogger.LogToGui("Alia5 VIIPER " + name + " reconectado automáticamente.", false);
                        return;
                    }
                    catch (Exception ex)
                    {
                        Interlocked.Exchange(ref alia5RuntimeFault, 1);
                        if (attempt == 0 || attempt % 5 == 0)
                            AppLogger.LogToGui("Alia5 VIIPER fallo al reconectar (" + (attempt + 1) + "): " + ex.Message, true);
                    }
                }
            }
            finally
            {
                Volatile.Write(ref alia5Reconnecting, 0);
            }
        });
    }

    private void DisconnectAlia5()
    {
        Volatile.Write(ref alia5WantConnected, 0);
        Interlocked.Increment(ref alia5Generation);
        connected = false; Interlocked.Exchange(ref alia5RuntimeFault, 0);
        Interlocked.Exchange(ref alia5, null)?.Dispose();
    }

    private void SubmitAlia5(DS4State state, int device)
    {
        if (!connected) return;
        long generation = Interlocked.Read(ref alia5Generation);
        Volatile.Write(ref lastInputDeviceIndex, device);
        try { alia5?.Send(ViiperStatePacketBuilder.Build(viiperType, state, device)); }
        catch (Exception e) { HandleAlia5Fault(generation, e); }
    }

    private void ApplyAlia5Feedback(byte[] packet)
    {
        int index = Volatile.Read(ref lastInputDeviceIndex);
        if (!connected || index < 0 || Program.rootHub == null || index >= Program.rootHub.DS4Controllers.Length || !Global.EnableOutputDataToDS4[index]) return;
        var target = Program.rootHub.DS4Controllers[index];
        if (target == null) return;
        StandardFeedback frame = StandardFeedback.Decode(alia5Type, packet);
        if (frame.ColorUpdated) { alia5Red = frame.Red; alia5Green = frame.Green; alia5Blue = frame.Blue; }
        if (frame.BlinkUpdated) { alia5FlashOn = frame.FlashOn; alia5FlashOff = frame.FlashOff; }
        if ((frame.ColorUpdated || frame.BlinkUpdated) && ShouldApplyGameLightbar(index))
            ApplyLightbar(target, alia5Red, alia5Green, alia5Blue, alia5FlashOn, alia5FlashOff);
        if (frame.MotorsUpdated)
        {
            Program.rootHub.SetDevRumble(target, frame.Large, frame.Small, index);
            ApplyGameRumbleTriggerVibration(target, index, frame.Small, frame.Large);
        }
    }
}
