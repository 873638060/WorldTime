using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;

partial class Clock
{
    static void CheckSnap()
    {
        Require(RustCore.Strict, "Snap test requires strict comparisons");
        int start = RustCore.SnapComparisons;
        var area = new Rectangle(0, 0, 1000, 44);
        var blocks = new List<Rectangle>();
        var a = new SnapAnchor();
        int calls = 0;
        Action<int, int, int, string> check = (desired, width, expected, label) => {
            int actual = a.Resolve(desired, width, area, blocks);
            calls++;
            Require(actual == expected, label + ": expected " + expected + ", got " + actual);
        };

        // An exact tie keeps the first candidate, including when it is a widget edge.
        check(460, 80, 8, "Equal distances to taskbar edges");
        a.Reset();
        blocks.Add(new Rectangle(700, 0, 100, 44));
        check(710, 80, 612, "Equal distances to widget edges");
        const int driftFrames = 10000;
        for (int i = 0; i < driftFrames; i++)
        {
            blocks[0] = new Rectangle(612 + i % 9, 0, 80, 44);
            check(i % 2 == 0 ? 0 : 1000, 80, 612, "Moving obstacle frame " + i);
        }
        check(0, 140, 552, "Keep right edge on expansion");
        check(0, 80, 612, "Width round trip");
        area = new Rectangle(-1800, -44, 600, 44);
        blocks.Clear();
        check(0, 80, -1280, "Clamp on a narrower display");
        check(0, 601, int.MinValue, "Too wide with a valid anchor");
        Require(a.Valid && a.Offset == 612 && a.PreviousWidth == 80, "Clamp corrupted anchor");
        area.Width = 1800;
        check(0, 80, -1188, "Restore relative offset on a negative display");
        a.Reset();
        check(-40, 80, -88, "New gesture on a negative display");
        area = new Rectangle(-8, 0, 1000, 44);
        a.Reset();
        check(0, 80, 0, "Zero is a valid position");

        area.X = 0;
        a.Reset();
        blocks.Add(new Rectangle(460, 0, 190, 44));
        blocks.Add(new Rectangle(400, 0, 100, 44));
        check(410, 80, 312, "Unsorted overlapping obstacles");
        a.Reset();
        check(630, 80, 658, "Reset permits crossing the obstacles");
        a.Reset();
        blocks[0] = new Rectangle(0, 0, 400, 44);
        blocks[1] = new Rectangle(495, 0, 505, 44);
        check(410, 80, int.MinValue, "Gap one pixel too small");
        Require(!a.Valid, "No space must not commit an anchor");
        blocks[1] = new Rectangle(496, 0, 504, 44);
        check(410, 80, 408, "Recover when the gap fits exactly");

        // Model the anchor as a right edge relative to the current work area.
        // Only the first successful placement after a reset may choose a new edge.
        const int seed = 73129, randomFrames = 10000;
        var random = new Random(seed);
        int? right = null;
        a.Reset();
        for (int i = 0; i < randomFrames; i++)
        {
            if (random.Next(7) == 0) { a.Reset(); right = null; }
            area = new Rectangle(random.Next(-3840, 1921), 0, random.Next(120, 2601), 44);
            int desired = random.Next(area.Left - 500, area.Right + 500);
            int width = random.Next(40, 400);
            blocks.Clear();
            int count = random.Next(10);
            for (int j = 0; j < count; j++)
                blocks.Add(new Rectangle(random.Next(area.Left, area.Right), 0, random.Next(5, 500), 44));
            int expected = int.MinValue;
            if (width <= area.Width)
            {
                if (!right.HasValue)
                {
                    int initial = Fit(desired, width, area, blocks);
                    if (initial != int.MinValue) right = initial + width - area.Left;
                }
                if (right.HasValue)
                    expected = area.Left + Math.Max(0, Math.Min(area.Width - width, right.Value - width));
            }
            check(desired, width, expected, "Random frame " + i);
            Require(a.Valid == right.HasValue && (!a.Valid || a.Offset + a.PreviousWidth == right.Value),
                "Anchor state at frame " + i);
        }
        Require(RustCore.SnapComparisons - start == calls, "Expected one comparison per snap request");
        int framesBefore = RustCore.FrameComparisons;
        CheckFrameGeometry();
        CheckDynamicSnap();
        CheckPairLayouts();
        Require(RustCore.FrameComparisons > framesBefore && RustCore.Differences == 0, "Frame comparisons");
        File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "snap-test.txt"),
            "PASS: snap comparisons=" + RustCore.SnapComparisons + "; frame comparisons=" +
            RustCore.FrameComparisons + "; differences=" + RustCore.Differences +
            "; moving obstacle frames=" + driftFrames + "; random frames=" + randomFrames + "; seed=" + seed +
            "; pair comparisons=" + RustCore.PairComparisons +
            "; dynamic avoidance, no-space recovery, scan invalidation, cache checks");
    }

    static void CheckPairLayouts()
    {
        var peer = new Rectangle(200, 0, 120, 48);
        Require(RustCore.Join(96, 96, 80, peer, 1) == 1, "24 px join");
        Require(RustCore.Join(95, 95, 80, peer, -1) == -1, "25 px independent");
        Require(RustCore.Join(700, 344, 80, peer, 0) == 0, "Saved requested position");
        Require(RustCore.Join(100, 344, 80, peer, 1) == 1, "Visible position wins");
        var blocks = new List<Rectangle>();
        var random = new Random(7033);
        for (int i = 0; i < 10000; ++i)
        {
            int left = random.Next(-3840, 1921);
            var area = new Rectangle(left, 48, random.Next(120, 3500), 48);
            int clock = random.Next(60, 220), battery = random.Next(50, 360);
            int width = clock + WidgetGap + battery;
            bool tracking = i % 3 == 0, first = (i & 1) == 0;
            bool? preferred = i % 5 == 0 ? (bool?)(i % 2 != 0) : null;
            blocks.Clear();
            int n = random.Next(12);
            for (int j = 0; j < n; j++)
                blocks.Add(new Rectangle(random.Next(left - 320, area.Right + 200),
                    j % 7 == 0 ? 96 : 48, random.Next(8, 402), 48));
            int x; bool atLeft;
            if (!PairFit(area, blocks, width, random.Next(left - 200, area.Right + 200),
                tracking, out x, out atLeft, preferred)) continue;
            int cx = first ? x : x + battery + WidgetGap;
            int bx = first ? x + clock + WidgetGap : x;
            Require((first ? bx - cx - clock : cx - bx - battery) == 8, "Pair gap");
            Require(x >= left + 8 && x + width <= area.Right - 8, "Group edge");
            foreach (var b in blocks)
                if (b.IntersectsWith(area)) Require(x + width <= b.Left - 8 || x >= b.Right + 8, "Group obstacle");
        }
        Require(RustCore.PairComparisons == 10004, "Pair coverage");
    }

    static void CheckFrameGeometry()
    {
        var sample = new RustCore.FrameInput {
            Left = -1920, Top = -48, Right = 0, Bottom = 0, ScreenTop = -1080, ScreenBottom = 0,
            Width = 140, Height = 40, Dpi = 144, Notify = int.MinValue
        };
        var cache = new FrameCache();
        var first = cache.Get(sample);
        Require(first.X == -298 && first.Y == -44 && first.Tray == -150, "Secondary frame");
        int before = RustCore.FrameComparisons;
        for (int i = 0; i < 10000; ++i) cache.Get(sample);
        Require(RustCore.FrameComparisons == before, "Repeated frames crossed ABI");
        sample.Dpi = 192;
        Require(cache.Get(sample).X == -348, "DPI cache invalidation");
        sample.Primary = 1;
        Require(cache.Get(sample).X == -668, "Primary tray fallback");
        sample.Notify = 0;
        Require(cache.Get(sample).X == -148, "Tray at zero");
        sample.ScreenTop = -42;
        Require(!cache.Get(sample).Visible, "Screen edge");

        foreach (int dpi in new[] { 96, 120, 144, 168, 192, 240 })
        foreach (int left in new[] { -3840, -1920, 0, 1920 })
        foreach (int top in new[] { -1080, 0, 1020 })
        foreach (int primary in new[] { 0, 1 })
        foreach (int notify in new[] { int.MinValue, left + 1660 })
        foreach (int width in new[] { 80, 260, 360, 1921 })
        foreach (int shift in new[] { int.MinValue, -75, 0, 42, int.MaxValue })
        {
            var f = RustCore.ComputeFrame(new RustCore.FrameInput {
                Left = left, Right = left + 1920, Top = top, Bottom = top + 60,
                ScreenTop = top, ScreenBottom = top + 60, Primary = primary, Notify = notify,
                Dpi = dpi, Width = width, Height = 48, Shift = shift
            });
            Require(f.Visible == (width <= 1920), "Taskbar width");
            if (f.Visible)
                Require(f.X >= left && f.X + width <= left + 1920 && f.Y == top + 6, "Drag bounds");
        }
    }

    static void CheckDynamicSnap()
    {
        var area = new Rectangle(0, 0, 1000, 48);
        var a = new SnapAnchor();
        var empty = new List<Rectangle>();
        var icon = new List<Rectangle> { new Rectangle(900, 0, 100, 48) };
        var full = new List<Rectangle> { area };
        Require(a.ResolveLive(912, 80, area, empty, empty, empty) == 912, "Initial right edge");
        Require(a.ResolveLive(912, 80, area, empty, empty, icon) == 812, "New shell button");
        int before = RustCore.SnapComparisons;
        for (int i = 0; i < 10000; ++i)
            Require(a.ResolveLive(i, 80, area, empty, empty, icon) == 812, "Detour drift");
        Require(before == RustCore.SnapComparisons, "Stable detour crossed ABI");
        Require(a.ResolveLive(912, 80, area, empty, empty, full) == int.MinValue, "Occupied");
        Require(a.Offset == 912 && a.Valid, "Temporary displacement changed the saved anchor");
        Require(a.ResolveLive(912, 80, area, empty, empty, empty) == 912, "Restore after hiding");
        Require(a.ResolveLive(912, 140, area, empty, empty, icon) == 752, "Wide detour");
        Require(a.ResolveLive(912, 80, area, empty, empty, empty) == 912, "Width and icon round trip");
        a.Reset();
        Require(a.ResolveLive(0, 80, area, empty, empty, empty) == 8, "Gesture invalidation");
        Require(CanApplyButtons(3, 3, true, false, false) &&
            !CanApplyButtons(2, 3, true, false, false) && !CanApplyButtons(3, 3, false, false, false) &&
            !CanApplyButtons(3, 3, true, true, false) && !CanApplyButtons(3, 3, true, false, true),
            "Reject stale, disabled, dragging and paired snapshots");
    }

    // Read actual shell geometry without moving or showing a clock.
    static void ProbeTaskbar()
    {
        using (var c = new Clock())
        {
            c.tick.Stop();
            var bar = c.FindBar();
            RECT r = new RECT(), n = new RECT();
            Require(bar != IntPtr.Zero && GetWindowRect(bar, out r), "No taskbar");
            c.RefreshLayout(bar);
            var notify = FindWindowEx(bar, IntPtr.Zero, "TrayNotifyWnd", null);
            int edge = notify != IntPtr.Zero && GetWindowRect(notify, out n) ? n.L : int.MinValue;
            var frame = c.TaskbarFrame(bar, r, System.Windows.Forms.Screen.FromHandle(bar).Bounds, edge);
            Require(frame.Visible, "No visible horizontal taskbar");
            var area = Rectangle.FromLTRB(r.L, r.T, frame.Tray - 4, r.B);
            c.Scan(bar, area);
            int x = c.anchor.ResolveLive(frame.X, c.Width, area, c.blocks, c.fixedBlocks, c.shellButtons);
            if (x != int.MinValue)
            {
                Require(area.Left <= x && x + c.Width <= area.Right, "Probe bounds");
                foreach (var b in c.blocks)
                    Require(x >= b.Right + WidgetGap || x + c.Width <= b.Left - WidgetGap, "Probe overlap");
            }
            Require(!c.Visible && !c.tray.Visible && !c.joined && RustCore.Differences == 0, "Probe isolation");
            File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "taskbar-probe.txt"),
                "PASS: read-only primary taskbar; dpi=" + c.uiDpi + "; width=" + c.Width +
                "; obstacles=" + c.blocks.Count + "; buttons=" + c.shellButtons.Count +
                "; x=" + (x == int.MinValue ? "hidden" : x.ToString()) + "; differences=" + RustCore.Differences);
            c.Close();
        }
    }
}
