using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Linq;
using System.Threading.Tasks;
using System.Windows.Automation;

partial class Clock
{
    // Only taskbar buttons may displace an established anchor. Another overlay
    // can be following us, so do not feed its movement back into the clock.
    List<Rectangle> fixedBlocks = new List<Rectangle>();
    List<Rectangle> shellButtons = new List<Rectangle>();
    readonly Stopwatch lastButtonRead = new Stopwatch();
    int scanGeneration;
    bool readingButtons;

    static List<Rectangle> ReadButtons(IntPtr bar, Rectangle area)
    {
        try
        {
            var root = AutomationElement.FromHandle(bar);
            var buttons = root.FindAll(TreeScope.Descendants,
                new PropertyCondition(AutomationElement.ControlTypeProperty, ControlType.Button));
            var result = new List<Rectangle>(buttons.Count);
            int own;
            using (var process = Process.GetCurrentProcess()) own = process.Id;
            foreach (AutomationElement item in buttons)
            {
                var info = item.Current;
                if (info.ProcessId == own || info.IsOffscreen) continue;
                var r = info.BoundingRectangle;
                if (r.IsEmpty) continue;
                var b = Rectangle.FromLTRB((int)r.Left, (int)r.Top, (int)r.Right, (int)r.Bottom);
                if (b.Width > 0 && b.IntersectsWith(area)) result.Add(b);
            }
            return result;
        }
        // Explorer may recreate a UIA element during enumeration. Never replace
        // a good snapshot with partial results from a failed background scan.
        catch (Exception) { return null; }
    }

    internal static bool CanApplyButtons(int captured, int current, bool active, bool moving, bool paired)
    {
        return captured == current && active && !moving && !paired;
    }

    // Discover buttons on a worker even for the initial scan. The same snapshot
    // serves the standalone and paired available regions, filtered at use time.
    IntPtr observedBar;
    Rectangle observedArea;
    List<Rectangle> observedButtons;
    readonly Stopwatch awaitingButtons = new Stopwatch();

    bool PrepareButtons(IntPtr bar, Rectangle area)
    {
        if (testing || !snap) return true;
        if (observedBar != bar || observedArea != area)
        {
            observedBar = bar;
            observedArea = area;
            observedButtons = null;
            lastButtonRead.Reset();
            awaitingButtons.Restart();
            ResetSnap();
        }
        if (!readingButtons && !dragging && (!lastButtonRead.IsRunning || lastButtonRead.ElapsedMilliseconds >= 3000))
            RefreshButtons(bar, area);
        return observedButtons != null || awaitingButtons.ElapsedMilliseconds >= 1800;
    }

    async void RefreshButtons(IntPtr bar, Rectangle area)
    {
        int captured = scanGeneration;
        readingButtons = true;
        lastButtonRead.Restart();
        List<Rectangle> updated;
        try { updated = await Task.Run(() => ReadButtons(bar, area)); }
        finally { readingButtons = false; }
        if (stopping || IsDisposed || Disposing) return;
        if (captured != scanGeneration || bar != observedBar || area != observedArea || !snap || dragging)
        {
            lastButtonRead.Reset();
            return;
        }
        bool first = observedButtons == null;
        if (updated == null && !first) return;
        observedButtons = updated ?? new List<Rectangle>();
        if (CanApplyButtons(captured, scanGeneration, anchor.Valid, dragging, joined) && bar == previousBar)
        {
            var current = observedButtons.FindAll(b => b.IntersectsWith(previousArea));
            if (!shellButtons.SequenceEqual(current)) shellButtons = current;
        }
        if (first || joined || !anchor.Valid) lastScan = DateTime.MinValue;
        if (first && !fromBattery) PositionClock();
    }

    sealed partial class SnapAnchor
    {
        List<Rectangle> cachedButtons;
        Rectangle cachedArea;
        int cachedX;

        internal int ResolveLive(int desired, int width, Rectangle area, List<Rectangle> all,
            List<Rectangle> other, List<Rectangle> buttons)
        {
            // The other windows are a snapshot taken once per gesture.
            if (Valid && width == PreviousWidth && area == cachedArea && cachedButtons == buttons)
                return cachedX;
            int preferred = Resolve(desired, width, area, all);
            if (preferred == int.MinValue) return preferred;
            cachedButtons = buttons;
            cachedArea = area;
            cachedX = preferred;
            if (buttons.Any(b => preferred < b.Right + WidgetGap && preferred + width > b.Left - WidgetGap))
            {
                // A temporary detour must not change Offset or the saved shift.
                // No slot means hide until the buttons change or the user moves.
                var current = new List<Rectangle>(other);
                current.AddRange(buttons);
                cachedX = new SnapAnchor().Resolve(preferred, width, area, current);
            }
            return cachedX;
        }
    }
}
