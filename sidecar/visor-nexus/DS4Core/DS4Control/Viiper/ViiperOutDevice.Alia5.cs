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
        var status = Alia5ViiperBackend.Status(true);
        if (!status.Ready) throw new IOException(status.DisplayText + ". Open Controller and Driver Setup to check the latest Alia5 VIIPER.");
        var connection = new Alia5Connection(name, File.ReadAllText(Alia5ViiperBackend.KeyPath).Trim(),
            packet => { if (Interlocked.Read(ref alia5Generation) == generation) ApplyAlia5Feedback(packet); },
            error => { if (Interlocked.Read(ref alia5Generation) != generation) return; Interlocked.Exchange(ref alia5RuntimeFault, 1); connected = false; AppLogger.LogToGui("Alia5 VIIPER output disconnected: " + error.Message, true); }, Alia5ViiperBackend.ApiPort);
        try { connection.Connect(); alia5 = connection; connected = true; }
        catch { Interlocked.Exchange(ref alia5RuntimeFault, 1); connection.Dispose(); throw; }
        AppLogger.LogToGui("Alia5 VIIPER " + name + " connected. Native virtual audio/haptics passthrough is unavailable in this preview.", false);
    }

    private void DisconnectAlia5()
    {
        Interlocked.Increment(ref alia5Generation);
        connected = false; Interlocked.Exchange(ref alia5RuntimeFault, 0);
        Interlocked.Exchange(ref alia5, null)?.Dispose();
    }

    private void SubmitAlia5(DS4State state, int device)
    {
        if (!connected) return;
        Volatile.Write(ref lastInputDeviceIndex, device);
        try { alia5?.Send(ViiperStatePacketBuilder.Build(viiperType, state, device)); }
        catch (Exception e) { DisconnectAlia5(); AppLogger.LogToGui("Alia5 VIIPER input failed: " + e.Message, true); }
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
