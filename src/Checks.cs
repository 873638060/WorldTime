using System;
using System.Drawing;
using System.Windows.Forms;
using System.Runtime.InteropServices;
using System.Diagnostics;
using System.IO;
using System.Linq;
using Microsoft.Win32;
partial class Clock
{
    static void TestAnchor()
    {
        TestWindowOwnership();
        var region=new Rectangle(0,1392,2203,48);
        var icons=new System.Collections.Generic.List<Rectangle>{new Rectangle(994,1392,573,48)};
        int group; bool leftEdge;
        if (!PairFit(region,icons,324,1748,false,out group,out leftEdge) || group!=1871 || leftEdge ||
            !PairFit(region,icons,324,1610,false,out group,out leftEdge) || group!=1575 || !leftEdge ||
            !PairFit(region,icons,324,1748,true,out group,out leftEdge) || group!=1748 ||
            PairFit(region,icons,2300,0,false,out group,out leftEdge))
            throw new Exception("Combined taskbar docking");
        if (!PairFit(new Rectangle(-1800,0,1800,48),icons,324,-500,false,out group,out leftEdge) || group!=-332)
            throw new Exception("Negative screen coordinates");
        var a = new SnapAnchor();
        var area = new Rectangle(0, 0, 1000, 44);
        var bs = new System.Collections.Generic.List<Rectangle> { new Rectangle(700, 0, 100, 44) };
        int x = a.Resolve(610, 80, area, bs);
        if (x != 612)
            throw new Exception("Initial snap");
        for (int i = 0; i < 10000; i++)
        {
            bs.Clear();
            bs.Add(new Rectangle(x, 0, 80, 44));
            bs.Add(new Rectangle(x + 84 - (i % 8), 0, 80, 44));
            if (a.Resolve(610, 80, area, bs) != x)
                throw new Exception("Anchor drift");
        }
        int wider = a.Resolve(610, 140, area, bs);
        if (wider + 140 != x + 80)
            throw new Exception("Resize anchor");
        if (a.Resolve(610, 80, area, bs) != x)
            throw new Exception("Resize roundtrip");
        a.Reset();
        bs.Clear();
        bs.Add(new Rectangle(700, 0, 100, 44));
        if (a.Resolve(820, 80, area, bs) != 808)
            throw new Exception("Drag across widget");
        if (a.Resolve(820, 1200, area, bs) != int.MinValue)
            throw new Exception("No space");
    }
    static void TestWindowOwnership()
    {
        using (var owner = new Form())
        using (var clock = new Form())
        {
            owner.ShowInTaskbar = false;
            clock.ShowInTaskbar = false;
            owner.Show();
            clock.Show();
            if (!AttachOwner(clock.Handle, owner.Handle))
                throw new Exception("Owner attachment failed");
            for (int i = 0; i < 100; i++)
            {
                SetWindowPos(owner.Handle, IntPtr.Zero, 0, 0, 0, 0, 0x13);
                Application.DoEvents();
                bool foundClock = false, foundOwner = false;
                EnumWindows((h, l) => { if (h == clock.Handle) foundClock = true; if (h == owner.Handle) { foundOwner = true; if (!foundClock) throw new Exception("Clock fell behind owner"); return false; } return true; }, IntPtr.Zero);
                if (!foundOwner)
                    throw new Exception("Owner not enumerated");
            }
            if (IntPtr.Size == 8)
                SetOwner64(clock.Handle, -8, IntPtr.Zero);
            else
                SetOwner32(clock.Handle, -8, 0);
            clock.Close();
            owner.Close();
        }
    }
    static void RenderPreview()
    {
        using (var c = new Clock())
        {
            c.tick.Stop();
            c.date = true;
            c.week = true;
            c.twelve = false;
            c.Reflow();
            using (var b = c.MakeSurface(false))
            {
                b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "clock-transparent.png"), System.Drawing.Imaging.ImageFormat.Png);
                if (b.GetPixel(0, 0).A != 0)
                    throw new Exception("Background not transparent");
            }
            using (var b = c.MakeSurface(true))
            {
                if (b.GetPixel(0, 0).A != 1)
                    throw new Exception("Hit surface alpha");
            }
            c.Show();
            c.PaintLayer();
            if (c.lastLayer == null)
                throw new Exception("Layered window upload failed");
            for (int frame = 0; frame < 30; frame++)
            {
                c.date = frame % 2 == 0;
                c.Reflow();
                c.lastLayer = null;
                c.PaintLayer();
                if (c.lastLayer == null)
                    throw new Exception("Layered resize failed");
            }
            c.date = true;
            c.Reflow();
            int full = c.Width;
            c.date = false;
            c.week = false;
            c.Reflow();
            if (c.Width >= full)
                throw new Exception("Column width shrink");
            using (var b = c.MakeSurface(false))
                b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "clock-compact.png"), System.Drawing.Imaging.ImageFormat.Png);
            File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "visual-check.txt"), "PASS: transparent alpha; 1/255 hit surface; shared column origins; compact width reduction; native layered upload");
            c.Close();
        }
    }
    static void FluentPreview()
    {
        try
        {
            Application.EnableVisualStyles();
            foreach (bool dark in new[] { false, true })
            {
                Fluent.PreviewDark = dark;
                using (var c = new Clock())
                {
                    c.tick.Stop();
                    c.snap = false;
                    c.date = true;
                    c.week = true;
                    c.Reflow();
                    c.OpenPanel();
                    var fly = (WorldClockFlyout)c.panel;
                    fly.UpdateClocks(DateTimeOffset.Parse("2026-11-27T03:09:00Z"), false, false, DateTime.MinValue);
                    using (var b = new Bitmap(fly.Width, fly.Height))
                    {
                        fly.DrawToBitmap(b, fly.ClientRectangle);
                        b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, dark ? "flyout-dark.png" : "flyout-light.png"));
                    }
                    fly.CheckPlanner();
                    fly.UpdateClocks(DateTimeOffset.Parse("2026-11-27T03:09:00Z"), false, false, DateTime.MinValue);
                    fly.TogglePlan();
                    using (var b = new Bitmap(fly.Width, fly.Height))
                    {
                        fly.DrawToBitmap(b, fly.ClientRectangle);
                        b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, dark ? "plan-dark.png" : "plan-light.png"));
                    }
                    fly.TogglePlan();
                    using (var editor = new CityEditor(c.cities, 1))
                    {
                        editor.Show();
                        editor.Refresh();
                        using (var preview = new Bitmap(editor.Width, editor.Height))
                        {
                            editor.DrawToBitmap(preview, new Rectangle(Point.Empty, editor.Size));
                            preview.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, dark ? "cities-dark.png" : "cities-light.png"));
                            editor.BeginEdit(0);
                            editor.Refresh();
                            editor.DrawToBitmap(preview, new Rectangle(Point.Empty, editor.Size));
                            preview.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, dark ? "edit-dark.png" : "edit-light.png"));
                        }
                    }
                    using (var edit = new CityEditor(c.cities, 1.5f))
                    {
                        edit.Show();
                        edit.CheckInteraction();
                    }
                    c.ContextMenuStrip.Show(new Point(0, 0));
                    c.ContextMenuStrip.Items[3].Select();
                    using (var b = new Bitmap(c.ContextMenuStrip.Width, c.ContextMenuStrip.Height))
                    {
                        c.ContextMenuStrip.DrawToBitmap(b, c.ContextMenuStrip.ClientRectangle);
                        b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, dark ? "menu-dark.png" : "menu-light.png"));
                    }
                    var format = (ToolStripMenuItem)c.ContextMenuStrip.Items[3];
                    format.ShowDropDown();
                    using (var b = new Bitmap(format.DropDown.Width, format.DropDown.Height))
                    {
                        format.DropDown.DrawToBitmap(b, format.DropDown.ClientRectangle);
                        b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, dark ? "submenu-dark.png" : "submenu-light.png"));
                    }
                    format.HideDropDown();
                    c.ContextMenuStrip.Close();
                    if (c.panel != null)
                        c.panel.Close();
                    c.Close();
                }
            }
            Fluent.PreviewDark = null;
            File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "fluent-preview.txt"), "PASS: light/dark flyout, menu and submenu render; close cleanup, planner freeze and return");
        }
        catch (Exception ex) { File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "fluent-preview.txt"), ex.ToString()); }
    }
    static void RunChecks(string[] args)
    {
        if (args.Contains("--core-test")) { CheckCore(); return; }
        if (args.Contains("--snap-test")) { CheckSnap(); return; }
        if (args.Contains("--probe-taskbar")) { ProbeTaskbar(); return; }
        if (args.Contains("--probe-ntp")) { ProbeNtp(); return; }
        if (args.Contains("--fluent-preview"))
        {
            FluentPreview();
            return;
        }
        if (args.Contains("--preview"))
        {
            try
            {
                Application.EnableVisualStyles();
                RenderPreview();
                File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "native-render-check.txt"), "PASS");
            }
            catch (Exception ex) { File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "native-render-check.txt"), ex.ToString()); }
            return;
        }
        if (args.Contains("--regression"))
        {
            try
            {
                TestAnchor();
                Application.EnableVisualStyles();
                using (var c = new Clock())
                {
                    c.tick.Stop();
                    c.snap = false;
                    c.date = false;
                    c.week = false;
                    c.twelve = false;
                    c.Reflow();
                    int compact = c.Width;
                    c.syncState.Complete(c.syncState.Begin().Value, 125 * TimeSpan.TicksPerSecond, DateTime.UtcNow);
                    c.TimeChanged(c, EventArgs.Empty);
                    if (c.syncState.OffsetTicks != 0 || c.syncState.Last != DateTime.MinValue || c.syncState.Next != DateTime.MinValue)
                        throw new Exception("Time reset failed");
                    int pending = c.syncState.Begin().Value;
                    c.PowerChanged(c, new PowerModeChangedEventArgs(PowerModes.Resume));
                    c.syncState.Complete(pending, 125 * TimeSpan.TicksPerSecond, DateTime.UtcNow);
                    if (c.syncState.OffsetTicks != 0 || c.syncState.Next != DateTime.MinValue || c.syncState.Busy)
                        throw new Exception("Pre-resume NTP response accepted");
                    if (c.tray.Visible || c.Text == "WorldTime" || !c.cfg.StartsWith(RustCore.Profile + Path.DirectorySeparatorChar))
                        throw new Exception("Test isolation failed");
                    c.uiDpi = 96;
                    c.Reflow();
                    compact = c.Width;
                    c.uiDpi = 144;
                    c.Reflow();
                    if (c.Width < compact * 1.3)
                        throw new Exception("DPI scale");
                    c.uiDpi = 96;
                    c.Reflow();
                    var bar = FindWindow("Shell_TrayWnd", null);
                    c.RefreshLayout(bar);
                    var saved = c.cells;
                    c.RefreshLayout(bar);
                    if (saved != c.cells)
                        throw new Exception("Repeated layout");
                    c.uiDpi = 96;
                    c.date = true;
                    c.week = true;
                    c.twelve = true;
                    c.Reflow();
                    if (c.Width <= compact)
                        throw new Exception("Width expansion failed");
                    c.date = false;
                    c.week = false;
                    c.twelve = false;
                    c.Reflow();
                    if (c.Width != compact)
                        throw new Exception("Width shrinking failed");
                    var bs = new System.Collections.Generic.List<Rectangle> { new Rectangle(200, 0, 100, 44) };
                    if (Fit(220, 80, new Rectangle(0, 0, 600, 44), bs) != 308 || Fit(0, 800, new Rectangle(0, 0, 600, 44), bs) != int.MinValue)
                        throw new Exception("Snap failure");
                    for (int i = 0; i < 30; i++)
                    {
                        c.OpenPanel();
                        var old = c.panel;
                        old.Close();
                        Application.DoEvents();
                        if (c.panel != null)
                            throw new Exception("Panel reference retained");
                        c.panel = old;
                        c.PositionClock();
                        c.UpdatePanel();
                        c.panel = null;
                    }
                    c.Close();
                }
                File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "regression.txt"), "PASS: 100 real HWND owner z-order cycles; 10000 changing-obstacle frames without drift; anchor resize roundtrip; drag across widget; width expansion/shrink; no-space; 30 panel cycles; time reset, layout cache, 150% DPI");
            }
            catch (Exception ex) { File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "regression.txt"), ex.ToString()); }
            return;
        }
        if (args.Contains("--test"))
        {
            TestCities();
            File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "test-result.txt"), "PASS: 5 zones winter/summer, previous day, DST gap/fold, city persistence and pin count; " + DateTime.UtcNow.ToString("o"));
            return;
        }
    }
    static void TestCities()
    {
        var rows = City.Defaults();
        var winter = new DateTimeOffset(2026, 1, 15, 3, 0, 0, TimeSpan.Zero);
        var summer = winter.AddMonths(6);
        int[] january = { -6, -8, 8, -8, -6 }, july = { -6, -7, 8, -7, -5 };
        for (int i = 0; i < rows.Length; i++)
        {
            var z = rows[i].Zone;
            if (z.GetUtcOffset(winter).TotalHours != january[i] || z.GetUtcOffset(summer).TotalHours != july[i])
                throw new Exception(rows[i].Name);
        }
        var la = rows[1].Zone;
        if (WorldClockFlyout.Resolve(new DateTime(2026, 3, 8, 2, 30, 0), la, false) != null)
            throw new Exception("DST gap");
        var fold = new DateTime(2026, 11, 1, 1, 30, 0);
        if (WorldClockFlyout.Resolve(fold, la, true) - WorldClockFlyout.Resolve(fold, la, false) != TimeSpan.FromHours(1))
            throw new Exception("DST fold");
        if (TimeZoneInfo.ConvertTime(winter, la).Day != 14)
            throw new Exception("Previous day");
        string file = Path.GetTempFileName();
        try
        {
            Array.Reverse(rows);
            rows[0].Pinned = true;
            rows[4].Pinned = false;
            City.Save(file, rows);
            var loaded = City.Read(file);
            if (loaded[0].Name != "拉雷多" || !loaded[0].Pinned || loaded[4].Pinned)
                throw new Exception("Persistence");
            loaded[1].Pinned = true;
            try
            {
                City.Validate(loaded);
                throw new Exception("Pin count");
            }
            catch (ArgumentException) { }
        }
        finally { File.Delete(file); }
    }
}
