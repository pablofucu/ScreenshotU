using System;
using System.Threading;

namespace DS4Windows;

// A bounded physical rumble audition, independent of audio endpoints and games.
internal sealed class NexusTimedRumbleTest : IDisposable
{
    private readonly object gate = new();
    private readonly Action<byte, byte> publish;
    private readonly Action release;
    private readonly Timer timer;
    private int phase;
    private bool disposed;

    internal NexusTimedRumbleTest(Action<byte, byte> publish, Action release, TimeSpan? interval = null)
    {
        this.publish = publish; this.release = release;
        timer = new Timer(_ =>
        {
            try { Tick(); }
            catch (Exception error)
            {
                System.Diagnostics.Trace.TraceError("Rumble test: " + error);
                try { Dispose(); } catch (Exception cleanup) { System.Diagnostics.Trace.TraceError("Rumble test cleanup: " + cleanup); }
            }
        }, null, Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
        try { publish(0, 180); timer.Change(interval ?? TimeSpan.FromSeconds(1), interval ?? TimeSpan.FromSeconds(1)); }
        catch { Dispose(); throw; }
    }
    private void Tick()
    {
        bool finish = false;
        lock (gate)
        {
            if (disposed) return;
            phase++;
            if (phase == 1) publish(180, 0);
            else if (phase == 2) publish(150, 150);
            else finish = true;
        }
        if (finish) Dispose();
    }
    public void Dispose()
    {
        lock (gate)
        {
            if (disposed) return;
            disposed = true; timer.Dispose();
        }
        release();
    }
}
