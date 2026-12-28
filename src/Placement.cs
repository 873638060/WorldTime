using System;
using System.Collections.Generic;
using System.Drawing;
using System.Runtime.InteropServices;

// The DLL accepts only physical pixel values, never a window handle.
internal static partial class RustCore
{
    [StructLayout(LayoutKind.Sequential)]
    internal struct FrameInput
    {
        public int Left, Top, Right, Bottom, ScreenTop, ScreenBottom;
        public int Notify, Primary, Dpi, Width, Height, Shift;

        internal bool SameAs(FrameInput b)
        {
            return Left == b.Left && Top == b.Top && Right == b.Right && Bottom == b.Bottom &&
                ScreenTop == b.ScreenTop && ScreenBottom == b.ScreenBottom && Notify == b.Notify &&
                Primary == b.Primary && Dpi == b.Dpi && Width == b.Width && Height == b.Height && Shift == b.Shift;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct Frame
    {
        public int Tray, Base, X, Y;
        internal bool Visible { get { return Y != int.MinValue; } }
    }

    [StructLayout(LayoutKind.Sequential)]
    internal struct Placement
    {
        public int X, Offset, Status;
    }

    [DllImport(Native, CallingConvention = CallingConvention.Cdecl)]
    static extern Frame wt_frame(FrameInput input);
    [DllImport(Native, CallingConvention = CallingConvention.Cdecl)]
    static extern Placement wt_snap(int left, int right, int desired, int width, int offset,
        int previousWidth, [In] int[] pairs, int count);
    [DllImport(Native, CallingConvention = CallingConvention.Cdecl)]
    static extern Placement wt_pair_fit(int left, int right, int width, int desired,
        int tracking, int preferred, [In] int[] pairs, int count);
    [DllImport(Native, CallingConvention = CallingConvention.Cdecl)]
    static extern int wt_pair_join(int visible, int proposed, int width, int battery, int batteryWidth);

    static bool PlacementReady()
    {
        var probe = wt_snap(0, 1000, 610, 80, 0, 0, new[] { 700, 800 }, 1);
        return Marshal.SizeOf(typeof(FrameInput)) == 48 && Marshal.SizeOf(typeof(Frame)) == 16 &&
            Marshal.SizeOf(typeof(Placement)) == 12 && !wt_frame(new FrameInput()).Visible &&
            probe.Status == 1 && probe.X == 612 && probe.Offset == 612 &&
            wt_pair_fit(0, 1000, 200, 950, 0, -1, null, 0).X == 792 &&
            wt_pair_join(0, 0, 80, 104, 100) == 1;
    }

    internal static int FrameComparisons, SnapComparisons, PairComparisons;

    internal static int Join(int visible, int proposed, int width, Rectangle peer, int expected)
    {
        int order = wt_pair_join(visible, proposed, width, peer.Left, peer.Width);
        if (!Strict) return order;
        PairComparisons++;
        Compare(order == expected, "pair-join");
        return order == expected ? order : expected;
    }

    internal static bool Pair(Rectangle area, List<Rectangle> blocks, int width, int desired,
        bool tracking, bool? preferred, bool found, ref int left, ref bool edge)
    {
        int[] pairs = new int[checked(blocks.Count * 2)];
        int count = 0;
        foreach (var block in blocks)
        {
            if (!block.IntersectsWith(area)) continue;
            pairs[2 * count] = block.Left;
            pairs[2 * count + 1] = block.Right;
            count++;
        }
        var actual = wt_pair_fit(area.Left, area.Right, width, desired, tracking ? 1 : 0,
            preferred.HasValue ? (preferred.Value ? 1 : 0) : -1, pairs, count);
        if (!Strict)
        {
            left = actual.X;
            edge = actual.Offset != 0;
            return actual.Status == 1;
        }
        bool equal = actual.Status == (found ? 1 : 0) &&
            (!found || (left == actual.X && edge == (actual.Offset != 0)));
        PairComparisons++;
        Compare(equal, "pair-fit");
        if (!equal) return found;
        if (found) { left = actual.X; edge = actual.Offset != 0; }
        return actual.Status == 1;
    }

    // Independent reference for the transition. Use wide arithmetic so a bad
    // saved offset cannot wrap a drag to the opposite edge of the monitor.
    static Frame ReferenceFrame(FrameInput a)
    {
        var hidden = new Frame { Y = int.MinValue };
        if (a.Width <= 0 || a.Height <= 0 || a.Dpi <= 0 ||
            (long)a.Bottom - a.Top < 20 || (long)a.Right - a.Left < a.Width) return hidden;
        long y = a.Top + Math.Max(0L, ((long)a.Bottom - a.Top - a.Height) / 2);
        if (y < a.ScreenTop || y + a.Height > a.ScreenBottom) return hidden;
        long tray = a.Notify != int.MinValue ? a.Notify :
            a.Right - (long)((a.Primary != 0 ? 260 : 100) * (double)a.Dpi / 96);
        long origin = tray - a.Width - 8;
        if (origin < int.MinValue) return hidden;
        long requested = Math.Max(a.Left, Math.Min((long)a.Right - a.Width, origin + a.Shift));
        return new Frame { Tray = (int)tray, Base = (int)origin, X = (int)requested, Y = (int)y };
    }

    internal static Frame ComputeFrame(FrameInput input)
    {
        var actual = wt_frame(input);
        if (!Strict) return actual;
        var expected = ReferenceFrame(input);
        bool equal = expected.Tray == actual.Tray && expected.Base == actual.Base &&
            expected.X == actual.X && expected.Y == actual.Y;
        FrameComparisons++;
        Compare(equal, "taskbar-frame");
        return equal ? actual : expected;
    }

    internal static Placement Snap(Rectangle area, int desired, int width, int offset,
        int previousWidth, List<Rectangle> rectangles, int expectedX, int expectedOffset)
    {
        int count = previousWidth == 0 ? rectangles.Count : 0;
        int[] pairs = count == 0 ? null : new int[checked(count * 2)];
        for (int i = 0; i < count; ++i)
        {
            pairs[2 * i] = rectangles[i].Left;
            pairs[2 * i + 1] = rectangles[i].Right;
        }
        var actual = wt_snap(area.Left, area.Right, desired, width, offset, previousWidth, pairs, count);
        if (!Strict) return actual;
        var expected = new Placement { Status = expectedX == int.MinValue ? 0 : 1, X = expectedX, Offset = expectedOffset };
        bool equal = actual.Status == expected.Status && actual.X == expected.X &&
            (expected.Status == 0 || actual.Offset == expected.Offset);
        SnapComparisons++;
        Compare(equal, "taskbar-snap");
        return equal ? actual : expected;
    }
}

partial class Clock
{
    // Repeated timer and foreground events with identical inputs need no FFI.
    sealed class FrameCache
    {
        RustCore.FrameInput last;
        RustCore.Frame frame;
        bool valid;
        internal RustCore.Frame Get(RustCore.FrameInput input)
        {
            if (!valid || !last.SameAs(input))
            {
                frame = RustCore.ComputeFrame(input);
                last = input;
                valid = true;
            }
            return frame;
        }
    }
    readonly FrameCache frameCache = new FrameCache();

    RustCore.Frame TaskbarFrame(IntPtr bar, RECT r, Rectangle bounds, int notify)
    {
        return frameCache.Get(new RustCore.FrameInput {
            Left = r.L, Top = r.T, Right = r.R, Bottom = r.B,
            ScreenTop = bounds.Top, ScreenBottom = bounds.Bottom,
            Notify = notify, Primary = bar == FindWindow("Shell_TrayWnd", null) ? 1 : 0,
            Dpi = (int)uiDpi, Width = Width, Height = Height, Shift = shift
        });
    }
}
