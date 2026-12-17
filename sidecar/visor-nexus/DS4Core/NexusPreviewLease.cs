// DS4Windows Nexus modifications, 2026. SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Threading;

namespace DS4Windows;

// Expiry does not depend on WPF rendering or an open tab.
internal sealed class NexusPreviewLease : IDisposable
{
    private Action release;
    private readonly Timer timer;
    internal NexusPreviewLease(Action release, TimeSpan duration)
    {
        this.release = release;
        timer = new Timer(_ =>
        {
            try { Dispose(); }
            catch (Exception ex) { System.Diagnostics.Trace.TraceError("Feedback preview cleanup: " + ex); }
        }, null, Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
        timer.Change(duration, Timeout.InfiniteTimeSpan);
    }
    public void Dispose()
    {
        try { Interlocked.Exchange(ref release, null)?.Invoke(); }
        finally { timer.Dispose(); }
    }
}
