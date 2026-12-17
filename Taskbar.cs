using System;
using System.Drawing;
using System.Windows.Forms;
using System.Runtime.InteropServices;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Threading.Tasks;
using Microsoft.Win32;
partial class Clock
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h, int n);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int height, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int RegisterWindowMessage(string s);
    static readonly int TaskbarCreated = RegisterWindowMessage("TaskbarCreated");
    static bool ShellWindow(IntPtr h)
    {
        var s = new System.Text.StringBuilder(256);
        GetClassName(h, s, 256);
        return new[] { "Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland", "XamlExplorerHostIslandWindow", "ControlCenterWindow" }.Contains(s.ToString());
    }
    bool OwnPanel(IntPtr h)
    {
        return panel != null && !panel.IsDisposed && !panel.Disposing && panel.IsHandleCreated && panel.Handle == h;
    }
    protected override void WndProc(ref Message m)
    {
        if (PairMessage(m)) return;
        if (m.Msg==0x202) shiftReleased=(m.WParam.ToInt64() & 4)!=0;
        base.WndProc(ref m);
        if (m.Msg == TaskbarCreated && tray != null && !IsDisposed)
        {
            ResetSnap();
            tray.Visible = false;
            tray.Visible = true;
            BeginInvoke((Action)PositionClock);
        }
    }
    string[][] cells; int[] columnX, columnWidth; int inset = 4, columnGap = 6, rowHeight = 18, topInset = 2; float uiDpi = 96; string lastLayer;
    string[] Cells(int i, DateTimeOffset instant)
    {
        var t = TimeZoneInfo.ConvertTime(instant, zones[i]);
        var result = new System.Collections.Generic.List<string> { names[i], t.ToString(twelve ? "hh:mm tt" : "HH:mm", System.Globalization.CultureInfo.GetCultureInfo("zh-CN")) };
        if (date)
            result.Add(t.ToString("MM-dd"));
        if (week)
            result.Add(t.ToString("ddd", System.Globalization.CultureInfo.GetCultureInfo("zh-CN")));
        return result.ToArray();
    }
    static StringFormat TextFormat()
    {
        var f = (StringFormat)StringFormat.GenericTypographic.Clone();
        f.FormatFlags |= StringFormatFlags.NoWrap | StringFormatFlags.MeasureTrailingSpaces;
        return f;
    }
    void Reflow()
    {
        ForeColor = Fluent.Text(Fluent.TaskbarDark);
        var now = Now();
        cells = new[] { Cells(0, now), Cells(1, now) };
        using (var g = CreateGraphics())
        using (var f = TextFormat())
        {
            float scale = uiDpi / 96f;
            if (Font.Unit != GraphicsUnit.Pixel || Math.Abs(Font.Size - 12 * scale) > 0.01f)
            {
                var previous = Font;
                Font = new Font("Microsoft YaHei UI", 12 * scale, GraphicsUnit.Pixel);
                previous.Dispose();
            }
            inset = (int)Math.Round(4 * scale);
            columnGap = (int)Math.Round(8 * scale);
            topInset = (int)Math.Round(4 * scale);
            rowHeight = Math.Max((int)Math.Round(18 * scale), (int)Math.Ceiling(Font.GetHeight(g)) + 2);
            columnWidth = new int[cells[0].Length];
            columnX = new int[columnWidth.Length];
            int x = inset;
            for (int c = 0; c < columnWidth.Length; c++)
            {
                columnX[c] = x;
                columnWidth[c] = (int)Math.Ceiling(Math.Max(g.MeasureString(cells[0][c], Font, 2000, f).Width, g.MeasureString(cells[1][c], Font, 2000, f).Width)) + 1;
                x += columnWidth[c] + columnGap;
            }
            Size = new Size(x - columnGap + inset, rowHeight * 2 + topInset * 2);
        }
    }
    void DrawRows(Graphics g)
    {
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
        using (var brush = new SolidBrush(ForeColor))
        using (var f = TextFormat())
        {
            float textHeight = Font.GetHeight(g);
            for (int row = 0; row < 2; row++)
                for (int c = 0; c < columnX.Length; c++)
                    g.DrawString(cells[row][c], Font, brush, new PointF(columnX[c], topInset + row * rowHeight + (rowHeight - textHeight) / 2), f);
        }
    }
    [StructLayout(LayoutKind.Sequential)]
    struct POINT
    {
        public int x, y; public POINT(int a, int b)
        {
            x = a;
            y = b;
        }
    }
    [StructLayout(LayoutKind.Sequential)]
    struct SIZE
    {
        public int x, y; public SIZE(int a, int b)
        {
            x = a;
            y = b;
        }
    }
    [StructLayout(LayoutKind.Sequential, Pack = 1)]
    struct BLEND
    {
        public byte op, flags, alpha, format;
    }
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr hwnd);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr hwnd, IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
    [DllImport("user32.dll", SetLastError = true)] static extern bool UpdateLayeredWindow(IntPtr hwnd, IntPtr dst, ref POINT pos, ref SIZE size, IntPtr source, ref POINT zero, int key, ref BLEND blend, int flags);
    Bitmap MakeSurface(bool hitSurface)
    {
        var b = new Bitmap(Width, Height, System.Drawing.Imaging.PixelFormat.Format32bppArgb);
        b.SetResolution(uiDpi, uiDpi);
        using (var g = Graphics.FromImage(b))
        {
            g.Clear(hitSurface ? Color.FromArgb(1, 0, 0, 0) : Color.Transparent);
            DrawRows(g);
        }
        return b;
    }
    void PaintLayer()
    {
        if (!Visible || !IsHandleCreated || cells == null)
            return;
        string key = Left + "," + Top + "," + Width + "," + Height + "," + uiDpi + "," + ForeColor.ToArgb() + ":" + String.Join("|", cells[0]) + "/" + String.Join("|", cells[1]);
        if (key == lastLayer)
            return;
        if (lastLayer == null)
        {
            int ex = GetWindowLong(Handle, -20);
            SetOwner32(Handle, -20, ex & ~0x80000);
            SetOwner32(Handle, -20, ex | 0x80000);
        }
        using (var b = MakeSurface(true))
        {
            IntPtr screen = GetDC(IntPtr.Zero), memory = IntPtr.Zero, hbitmap = IntPtr.Zero, old = IntPtr.Zero;
            try
            {
                memory = CreateCompatibleDC(screen);
                hbitmap = b.GetHbitmap(Color.FromArgb(0));
                old = SelectObject(memory, hbitmap);
                var pos = new POINT(Left, Top);
                var sz = new SIZE(Width, Height);
                var zero = new POINT(0, 0);
                var blend = new BLEND { alpha = 255, format = 1 };
                if (UpdateLayeredWindow(Handle, screen, ref pos, ref sz, memory, ref zero, 0, ref blend, 2))
                    lastLayer = key;
            }
            finally { if (old != IntPtr.Zero) SelectObject(memory, old); if (hbitmap != IntPtr.Zero) DeleteObject(hbitmap); if (memory != IntPtr.Zero) DeleteDC(memory); if (screen != IntPtr.Zero) ReleaseDC(IntPtr.Zero, screen); }
        }
    }
    const int WidgetGap = 8;
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc cb, IntPtr l);
    DateTime lastScan = DateTime.MinValue; System.Collections.Generic.List<Rectangle> blocks = new System.Collections.Generic.List<Rectangle>();
    void Scan(IntPtr bar, Rectangle area)
    {
        if ((DateTime.UtcNow - lastScan).TotalSeconds < 3)
            return;
        lastScan = DateTime.UtcNow;
        blocks.Clear();
        EnumProc cb = (h, l) => { RECT r; if (h!=battery && !OwnWindow(h) && !ShellWindow(h) && IsWindowVisible(h) && GetWindowRect(h, out r)) { var b = Rectangle.FromLTRB(r.L, r.T, r.R, r.B); if (b.Width > 0 && b.Width < area.Width * 0.75 && b.Height <= area.Height + 8 && b.IntersectsWith(area)) { blocks.Add(b); } } return true; };
        EnumWindows(cb, IntPtr.Zero);
        EnumChildWindows(bar, cb, IntPtr.Zero);
        try
        {
            var root = System.Windows.Automation.AutomationElement.FromHandle(bar);
            var items = root.FindAll(System.Windows.Automation.TreeScope.Descendants, new System.Windows.Automation.PropertyCondition(System.Windows.Automation.AutomationElement.ControlTypeProperty, System.Windows.Automation.ControlType.Button));
            foreach (System.Windows.Automation.AutomationElement a in items)
            {
                if (a.Current.ProcessId == Process.GetCurrentProcess().Id || a.Current.IsOffscreen)
                    continue;
                var r = a.Current.BoundingRectangle;
                if (r.IsEmpty)
                    continue;
                var b = Rectangle.FromLTRB((int)r.Left, (int)r.Top, (int)r.Right, (int)r.Bottom);
                if (b.Width > 0 && b.IntersectsWith(area))
                    blocks.Add(b);
            }
        }
        catch { }
    }
    static int Fit(int desired, int width, Rectangle area, System.Collections.Generic.List<Rectangle> occupied)
    {
        var candidates = new System.Collections.Generic.List<int> { area.Left + WidgetGap, area.Right - width - WidgetGap };
        foreach (var b in occupied)
        {
            candidates.Add(b.Left - width - WidgetGap);
            candidates.Add(b.Right + WidgetGap);
        }
        int best = int.MinValue;
        long distance = long.MaxValue;
        foreach (int x in candidates)
        {
            if (x < area.Left || x + width > area.Right || occupied.Any(b => x < b.Right + WidgetGap && x + width > b.Left - WidgetGap))
                continue;
            long d = Math.Abs((long)x - desired);
            if (d < distance)
            {
                best = x;
                distance = d;
            }
        }
        return best;
    }
    // Resolve once per user gesture. Other widgets may reposition in response to us;
    // their new rectangles must never become a new automatic drag command.
    sealed class SnapAnchor
    {
        internal bool Valid; internal int Offset, PreviousWidth;
        internal void Reset()
        {
            Valid = false;
        }
        internal int Resolve(int desired, int width, Rectangle area, System.Collections.Generic.List<Rectangle> obstacles)
        {
            if (width > area.Width)
                return int.MinValue;
            if (!Valid)
            {
                int found = Fit(desired, width, area, obstacles);
                if (found == int.MinValue)
                    return found;
                Offset = found - area.Left;
                PreviousWidth = width;
                Valid = true;
            }
            if (width != PreviousWidth)
            {
                Offset += PreviousWidth - width;
                PreviousWidth = width;
            }
            return Math.Max(area.Left, Math.Min(area.Right - width, area.Left + Offset));
        }
    }
    readonly SnapAnchor anchor = new SnapAnchor(); int baseX;
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    static bool OwnWindow(IntPtr h)
    {
        uint pid;
        GetWindowThreadProcessId(h, out pid);
        return pid == (uint)Process.GetCurrentProcess().Id;
    }
    void ResetSnap()
    {
        anchor.Reset();
        lastScan = DateTime.MinValue;
    }
    [DllImport("user32.dll", EntryPoint = "SetWindowLongPtrW", SetLastError = true)] static extern IntPtr SetOwner64(IntPtr h, int index, IntPtr value);
    [DllImport("user32.dll", EntryPoint = "SetWindowLongW", SetLastError = true)] static extern int SetOwner32(IntPtr h, int index, int value);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
    [DllImport("user32.dll")] static extern bool IsWindow(IntPtr h);
    delegate void WinEventProc(IntPtr hook, uint ev, IntPtr hwnd, int obj, int child, uint thread, uint time);
    [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint min, uint max, IntPtr module, WinEventProc proc, uint pid, uint thread, uint flags);
    [DllImport("user32.dll")] static extern bool UnhookWinEvent(IntPtr hook);
    IntPtr foregroundHook; WinEventProc eventCallback; bool eventQueued, stopping;
    static bool AttachOwner(IntPtr window, IntPtr owner)
    {
        if (window == IntPtr.Zero || owner == IntPtr.Zero || !IsWindow(owner))
            return false;
        if (GetWindow(window, 4) == owner)
            return true;
        if (IntPtr.Size == 8)
            SetOwner64(window, -8, owner);
        else
            SetOwner32(window, -8, owner.ToInt32());
        return GetWindow(window, 4) == owner;
    }
    void StartWindowWatch()
    {
        if (foregroundHook != IntPtr.Zero || stopping)
            return;
        eventCallback = (hook, ev, hwnd, obj, child, thread, time) => { if (stopping || IsDisposed || !IsHandleCreated || eventQueued) return; eventQueued = true; try { BeginInvoke((Action)(() => { eventQueued = false; if (!stopping && !IsDisposed) PositionClock(); })); } catch (InvalidOperationException) { eventQueued = false; } };
        foregroundHook = SetWinEventHook(3, 7, IntPtr.Zero, eventCallback, 0, 0, 2);
    }
    void StopWindowWatch()
    {
        stopping = true;
        if (foregroundHook != IntPtr.Zero)
        {
            UnhookWinEvent(foregroundHook);
            foregroundHook = IntPtr.Zero;
        }
    }
    void SyncTaskbarLayer(IntPtr bar)
    {
        // An owned top-level window stays above its owner when Explorer is activated.
        // This changes our own window only; it does not reparent or inject into Explorer.
        bool attached = AttachOwner(Handle, bar);
        bool wanted = (GetWindowLong(bar, -20) & 8) != 0;
        bool current = (GetWindowLong(Handle, -20) & 8) != 0;
        if (!attached || wanted != current)
            SetWindowPos(Handle, wanted ? new IntPtr(-1) : new IntPtr(-2), 0, 0, 0, 0, 0x13);
    }
    void PositionClock()
    {
        if (IsDisposed || Disposing)
            return;
        var bar = FindBar();
        RECT r, n=new RECT();
        if (bar == IntPtr.Zero || !IsWindowVisible(bar) || !GetWindowRect(bar, out r))
        {
            Hide();
            return;
        }
        RefreshLayout(bar);
        if (r.B - r.T < 20 || r.R - r.L < Width)
        {
            Hide();
            return;
        }
        var fg = GetForegroundWindow();
        RECT f;
        var bounds = Screen.FromHandle(bar).Bounds;
        if (fg != bar && fg != Handle && !OwnPanel(fg) && !ShellWindow(fg) && GetWindowRect(fg, out f) && f.L <= bounds.Left && f.T <= bounds.Top && f.R >= bounds.Right && f.B >= bounds.Bottom)
        {
            Hide();
            return;
        }
        var notify = FindWindowEx(bar, IntPtr.Zero, "TrayNotifyWnd", null);
        int right = r.R - (int)((bar == FindWindow("Shell_TrayWnd", null) ? 260 : 100) * uiDpi / 96f);
        bool hasNotify=notify != IntPtr.Zero && GetWindowRect(notify, out n);
        if (hasNotify)
            right = n.L;
        baseX = right - Width - 8;
        int x = Math.Max(r.L, Math.Min(r.R - Width, right - Width - 8 + shift));
        int y = r.T + Math.Max(0, (r.B - r.T - Height) / 2);
        if (y < bounds.Top || y + Height > bounds.Bottom)
        {
            Hide();
            return;
        }
        int target;
        // Match the battery safe limit on displays without a notification window.
        int pairRight=hasNotify ? right-4 : Math.Min(right-4,r.R-Math.Max(140,(r.R-r.L)/8));
        var pairArea=Rectangle.FromLTRB(r.L,r.T,pairRight,r.B);
        bool paired=PairPosition(bar,pairArea,ref x,out target);
        if (!paired && snap && !dragging)
        {
            var area = Rectangle.FromLTRB(r.L, r.T, right - 4, r.B);
            if (area != previousArea || bar != previousBar)
            {
                ResetSnap();
                previousArea = area;
                previousBar = bar;
            }
            if (!anchor.Valid)
                Scan(bar, area);
            int fit = anchor.Resolve(x, Width, area, blocks);
            if (fit == int.MinValue)
            {
                Hide();
                return;
            }
            x = fit;
        }
        Location = new Point(x, y);
        if (paired)
        {
            SetProp(Handle,TargetKey,(IntPtr)target);
            SetProp(Handle,PeerKey,battery);
            PostMessage(battery,PairUpdate,Handle,IntPtr.Zero);
        }
        SyncTaskbarLayer(bar);
        if (!Visible)
        {
            lastLayer = null;
            Show();
        }
        PaintLayer();
    }
    protected override void OnPaint(PaintEventArgs e)
    {
        PaintLayer();
    }
    string monitor = "";
    string layoutKey;
    Rectangle previousArea;
    IntPtr previousBar;
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr value);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr hwnd);
    static void EnableDpi()
    {
        try
        {
            if (SetProcessDpiAwarenessContext(new IntPtr(-4)))
                return;
        }
        catch (EntryPointNotFoundException) { }
        SetProcessDPIAware();
    }
    void OnUi(Action run)
    {
        if (stopping || IsDisposed || !IsHandleCreated)
            return;
        if (InvokeRequired)
        {
            try
            {
                BeginInvoke((Action)(() => OnUi(run)));
            }
            catch (InvalidOperationException) { }
            return;
        }
        run();
    }
    void ThemeChanged(object sender, UserPreferenceChangedEventArgs e)
    {
        OnUi(() => { layoutKey = null; PositionClock(); });
    }
    void DisplayChanged(object sender, EventArgs e)
    {
        OnUi(() => { ResetSnap(); layoutKey = null; if (panel != null) panel.Close(); PositionClock(); });
    }
    void AddDisplays(ToolStripMenuItem position)
    {
        position.DropDownOpening += (o, e) =>
        {
            while (position.DropDownItems.Count > 3)
            {
                var old = position.DropDownItems[3];
                position.DropDownItems.RemoveAt(3);
                old.Dispose();
            }
            if (joined) position.DropDownItems.Add(new ToolStripMenuItem("交换时钟和电量条",null,(sender,args)=>{
                if (!joined) return;
                swap=true;
                RECT br;
                if (!GetWindowRect(battery,out br)) { ClearMotion(); return; }
                groupRequest=Math.Min(Left,br.L);
                dropping=fromBattery=true;
                lastMotion=DateTime.UtcNow;
                PositionClock();
                ClearMotion();
            }));
            position.DropDownItems.Add(new ToolStripSeparator());
            foreach (var screen in Screen.AllScreens)
            {
                var target = screen.Primary ? "" : screen.DeviceName;
                var item = new ToolStripMenuItem(screen.Primary ? "主显示器" : "显示器 " + screen.DeviceName.Split('\\').Last()) { Checked = monitor == target };
                item.Click += (s, args) =>
                {
                    try
                    {
                        Directory.CreateDirectory(Path.GetDirectoryName(cfg));
                        File.WriteAllText(cfg + ".screen", target);
                        monitor = target;
                        DisplayChanged(this, EventArgs.Empty);
                    }
                    catch (Exception ex) { MessageBox.Show(ex.Message); }
                };
                position.DropDownItems.Add(item);
            }
            Fluent.StyleMenu(position.DropDown, uiDpi / 96f);
        };
    }
    IntPtr FindBar()
    {
        if (monitor != "")
        {
            IntPtr h = IntPtr.Zero;
            while ((h = FindWindowEx(IntPtr.Zero, h, "Shell_SecondaryTrayWnd", null)) != IntPtr.Zero)
                if (Screen.FromHandle(h).DeviceName == monitor && IsWindowVisible(h))
                    return h;
        }
        return FindWindow("Shell_TrayWnd", null);
    }
    void RefreshLayout(IntPtr bar)
    {
        float dpi = uiDpi;
        try
        {
            uint value = GetDpiForWindow(bar);
            if (value > 0)
                dpi = value;
        }
        catch (EntryPointNotFoundException) { using (var g = CreateGraphics()) dpi = g.DpiX; }
        string key = Now().UtcTicks / TimeSpan.TicksPerMinute + "|" + date + week + twelve + "|" + dpi;
        if (key == layoutKey)
            return;
        layoutKey = key;
        uiDpi = dpi;
        Reflow();
    }
}



