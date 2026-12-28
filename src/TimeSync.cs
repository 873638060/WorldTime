using System;
using System.Threading.Tasks;
using Microsoft.Win32;

// Only the UI thread mutates this state. The network worker returns a number
// and never touches a form, the system clock, or any profile.
internal sealed class SyncState
{
    int revision;
    internal bool Busy { get; private set; }
    internal long OffsetTicks { get; private set; }
    internal DateTime Last { get; private set; }
    internal DateTime Next { get; private set; }

    internal void Reset()
    {
        revision++;
        OffsetTicks = 0;
        Last = Next = DateTime.MinValue;
        // Keep a pending query busy until its worker actually finishes.
    }

    internal int? Begin()
    {
        if (Busy) return null;
        Busy = true;
        return revision;
    }

    internal void Complete(int request, long correction, DateTime now)
    {
        Busy = false;
        var result = RustCore.ApplyNtp(request, revision, correction);
        if (result.RetrySeconds == 0) return;
        OffsetTicks = result.Ticks;
        Last = result.Synced == 1 ? now : DateTime.MinValue;
        Next = now.AddSeconds(result.RetrySeconds);
    }
}

partial class Clock
{
    readonly SyncState syncState = new SyncState();

    void PowerChanged(object sender, PowerModeChangedEventArgs e)
    {
        if (e.Mode == PowerModes.Resume)
            TimeChanged(sender, e);
    }

    void TimeChanged(object sender, EventArgs e)
    {
        OnUi(() => {
            TimeZoneInfo.ClearCachedData();
            syncState.Reset();
            layoutKey = null;
            PositionClock();
            UpdatePanel();
        });
    }

    DateTimeOffset Now()
    {
        return DateTimeOffset.UtcNow.AddTicks(syncState.OffsetTicks);
    }

    async void Sync()
    {
        if (testing || IsDisposed || Disposing) return;
        var request = syncState.Begin();
        if (!request.HasValue) return;
        UpdatePanel();
        long ticks = RustCore.Unavailable;
        try
        {
            ticks = await Task.Run((Func<long>)RustCore.QueryNtp);
        }
        catch (EntryPointNotFoundException) { }
        catch (DllNotFoundException) { }
        if (IsDisposed || Disposing) return;
        syncState.Complete(request.Value, ticks, DateTime.UtcNow);
        PositionClock();
        UpdatePanel();
    }
}
