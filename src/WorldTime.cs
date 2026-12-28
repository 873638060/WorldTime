using System;
using System.Drawing;
using System.Windows.Forms;
using System.Runtime.InteropServices;
using System.Diagnostics;
using System.IO;
using System.Linq;
using Microsoft.Win32;
[assembly: System.Reflection.AssemblyVersion("0.8.0.5")]
[assembly: System.Reflection.AssemblyInformationalVersion("0.8.0-rc1")]
partial class Clock : Form
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    struct RECT
    {
        public int L, T, R, B;
    }
    City[] cities; string[] names;
    static bool testing;
    void LoadCities()
    {
        try
        {
            cities = testing ? City.Defaults() : City.Read(cfg + ".cities");
        }
        catch (Exception ex) { cities = City.Defaults(); MessageBox.Show("无法载入城市，暂用默认列表。" + ex.Message); }
        SetPins();
    }
    void SetPins()
    {
        var pins = cities.Where(c => c.Pinned).ToArray();
        names = pins.Select(c => c.Name == "墨西哥城" ? "墨城" : new System.Globalization.StringInfo(c.Name).LengthInTextElements > 4 ? new System.Globalization.StringInfo(c.Name).SubstringByTextElements(0, 4) : c.Name).ToArray();
        zones = pins.Select(c => c.Zone).ToArray();
        layoutKey = null;
        ResetSnap();
    }
    void Manage()
    {
        using (var editor = new CityEditor(cities, uiDpi / 96f))
        {
            editor.StartPosition = FormStartPosition.Manual;
            var work = Screen.FromControl(this).WorkingArea;
            editor.Location = new Point(work.Left + Math.Max(0, (work.Width - editor.Width) / 2), work.Top + Math.Max(0, (work.Height - editor.Height) / 2));
            if (editor.ShowDialog() != DialogResult.OK)
                return;
            try
            {
                City.Save(cfg + ".cities", editor.Result);
                cities = editor.Result;
                SetPins();
                PositionClock();
            }
            catch (Exception ex) { MessageBox.Show("保存失败：" + ex.Message); }
        }
    }
    bool date = false, week = false, twelve = false, snap = true; ToolStripMenuItem h12, h24; TimeZoneInfo[] zones;
    NotifyIcon tray; Form panel; Timer tick = new Timer();
    int shift = 0; bool dragging; Point origin; int startShift, priorShift;
    readonly string cfg = Path.Combine(RustCore.Profile, "settings.txt");
    protected override bool ShowWithoutActivation
    {
        get
        {
            return true;
        }
    }
    protected override CreateParams CreateParams
    {
        get
        {
            var c = base.CreateParams;
            c.ExStyle |= 0x08000000 | 0x80;
            return c;
        }
    }
    public Clock()
    {
        using (var stream = typeof(Clock).Assembly.GetManifestResourceStream("WorldTime.ico"))
        using (var embedded = new Icon(stream))
        {
            Icon = (Icon)embedded.Clone();
        }
        LoadCities();
        AutoScaleMode = AutoScaleMode.None;
        Text = testing ? "WorldTime Test" : "WorldTime";
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        TopMost = true;
        Width = 160;
        Height = 44;
        DoubleBuffered = true;
        BackColor = Color.FromArgb(32, 34, 38);
        ForeColor = Color.White;
        Font = new Font("Microsoft YaHei UI", 9);
        if (!testing)
            try
            {
                if (File.Exists(cfg))
                    int.TryParse(File.ReadAllText(cfg), out shift);
            }
            catch { }
        if (!testing)
            try
            {
                if (File.Exists(cfg + ".screen"))
                    monitor = File.ReadAllText(cfg + ".screen");
            }
            catch (IOException) { }
        var menu = new ContextMenuStrip();
        var open = new ToolStripMenuItem("世界时钟", null, (o, e) => OpenPanel()) { Tag = "\uE917" };
        var content = new ToolStripMenuItem("显示内容") { Tag = "\uE8A5" };
        var d = new ToolStripMenuItem("日期") { CheckOnClick = true };
        var w = new ToolStripMenuItem("星期") { CheckOnClick = true };
        var format = new ToolStripMenuItem("时间格式") { Tag = "\uE823" };
        h12 = new ToolStripMenuItem("12 小时制");
        h24 = new ToolStripMenuItem("24 小时制");
        var position = new ToolStripMenuItem("位置") { Tag = "\uE759" };
        var sn = new ToolStripMenuItem("自动吸附") { CheckOnClick = true };
        var reset = new ToolStripMenuItem("恢复默认位置", null, (o, e) => { shift = 0; dockLeft=false; dropping=joined; ResetSnap(); PositionClock(); ClearMotion(); Save(); });
        d.Click += (o, e) => { date = d.Checked; Changed(); };
        w.Click += (o, e) => { week = w.Checked; Changed(); };
        h12.Click += (o, e) => { twelve = true; Changed(); };
        h24.Click += (o, e) => { twelve = false; Changed(); };
        sn.Click += (o, e) => {
            if (joined && !sn.Checked) { shift=Left-baseX; Save(); }
            snap=sn.Checked;
            Changed();
        };
        content.DropDownItems.AddRange(new ToolStripItem[] { d, w });
        format.DropDownItems.AddRange(new ToolStripItem[] { h24, h12 });
        position.DropDownItems.AddRange(new ToolStripItem[] { sn, new ToolStripSeparator(), reset });
        if (!testing)
            try
            {
                var p = File.ReadAllText(cfg + ".display").Split(',');
                date = p[0] == "1";
                week = p[1] == "1";
                twelve = p[2] == "1";
                snap = p[3] == "1";
            }
            catch { }
        d.Checked = date;
        w.Checked = week;
        h12.Checked = twelve;
        h24.Checked = !twelve;
        sn.Checked = snap;
        var auto = new ToolStripMenuItem("开机自启动（开发版禁用）") { Enabled = false, Tag = "\uE7E8" };
        var syncItem = new ToolStripMenuItem("立即校时", null, (o, e) => Sync()) { Tag = "\uE895" };
        menu.Items.AddRange(new ToolStripItem[] { open, new ToolStripSeparator(), content, format, position, new ToolStripMenuItem("管理城市", null, (o, e) => Manage()), new ToolStripSeparator(), auto, syncItem, new ToolStripMenuItem("在 time.is 核对", null, (o, e) => Process.Start("https://time.is/")) { Tag = "\uE774" }, new ToolStripSeparator(), new ToolStripMenuItem("退出", null, (o, e) => Close()) { Tag = "\uE8BB" } });
        AddDisplays(position);
        float menuScale;
        using (var g = CreateGraphics())
            menuScale = g.DpiX / 96f;
        Fluent.StyleMenu(menu, menuScale);
        bool menuDark = Fluent.Dark;
        menu.Opening += (o, e) => { syncItem.Enabled = !syncState.Busy; if (menuDark != Fluent.Dark || menuScale != uiDpi / 96f) { menuScale = uiDpi / 96f; menuDark = Fluent.Dark; Fluent.StyleMenu(menu, menuScale); } };
        ContextMenuStrip = menu;
        tray = new NotifyIcon { Icon = Icon, Text = "WorldTime 0.8.0-rc1 开发版", Visible = !testing, ContextMenuStrip = menu };
        tray.MouseClick += (s, e) => { if (e.Button == MouseButtons.Left) OpenPanel(); };
        MouseDown += (s, e) => {
            if (e.Button != MouseButtons.Left) return;
            origin = PointToScreen(e.Location);
            priorShift = shift;
            startShift = Left - baseX;
            dragging = true;
            Capture = true;
        };
        MouseMove += (s, e) => {
            if (!dragging) return;
            shift = startShift + PointToScreen(e.Location).X - origin.X;
            PositionClock();
        };
        MouseUp += (s, e) => {
            if (!dragging) return;
            int delta = PointToScreen(e.Location).X - origin.X;
            dragging = false;
            Capture = false;
            if (Math.Abs(delta) < 5) {
                shift = priorShift;
                PositionClock();
                OpenPanel();
                return;
            }
            shift = startShift + delta;
            dropping = true;
            swap = shiftReleased || (ModifierKeys & Keys.Shift) != 0;
            ResetSnap();
            PositionClock();
            ClearMotion();
            if (!joined) Save();
        };
        MouseCaptureChanged += (s,e) => {
            if (!dragging || Capture) return;
            dragging = false;
            shift = priorShift;
            ClearMotion();
            PositionClock();
        };
        tick.Interval = 1000;
        tick.Tick += (s, e) => { PositionClock(); UpdatePanel(); if (!testing && DateTime.UtcNow >= syncState.Next) Sync(); };
        tick.Start();
        Shown += (s, e) => StartWindowWatch();
        SystemEvents.PowerModeChanged += PowerChanged;
        SystemEvents.TimeChanged += TimeChanged;
        SystemEvents.DisplaySettingsChanged += DisplayChanged;
        SystemEvents.UserPreferenceChanged += ThemeChanged;
        FormClosed += (s, e) => { StopWindowWatch(); SystemEvents.PowerModeChanged -= PowerChanged; SystemEvents.TimeChanged -= TimeChanged; SystemEvents.DisplaySettingsChanged -= DisplayChanged; SystemEvents.UserPreferenceChanged -= ThemeChanged; tick.Dispose(); tray.Dispose(); if (panel != null) panel.Dispose(); };
    }
    void Save()
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(cfg));
            File.WriteAllText(cfg, shift.ToString());
        }
        catch { }
    }
    void Changed()
    {
        ResetSnap();
        h12.Checked = twelve;
        h24.Checked = !twelve;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(cfg));
            File.WriteAllText(cfg + ".display", String.Join(",", new[] { date ? "1" : "0", week ? "1" : "0", twelve ? "1" : "0", snap ? "1" : "0" }));
        }
        catch { }
        PositionClock();
        Invalidate();
    }
    void OpenPanel()
    {
        if (panel != null && !panel.IsDisposed)
        {
            panel.Close();
            panel = null;
            return;
        }
        float scale = uiDpi / 96f;
        var opened = new WorldClockFlyout(scale, () => Sync(), p => { ContextMenuStrip.Show(p); }, () => ContextMenuStrip.Visible, cities, Manage);
        opened.Icon = Icon;
        panel = opened;
        opened.FormClosed += (o, e) => { if (Object.ReferenceEquals(panel, opened)) panel = null; };
        opened.Place(Bounds, Screen.FromControl(this).WorkingArea);
        UpdatePanel();
        opened.Show();
    }
    void UpdatePanel()
    {
        var view = panel as WorldClockFlyout;
        if (view == null || view.IsDisposed || view.Disposing)
            return;
        view.UpdateClocks(Now(), twelve, syncState.Busy, syncState.Last);
    }
    [STAThread]
    static void Main(string[] args)
    {
        testing = args.Any(a => a == "--test" || a == "--regression" || a == "--preview" || a == "--fluent-preview" || a == "--core-test" || a == "--probe-ntp" || a == "--snap-test" || a == "--probe-taskbar");
        RustCore.Strict = testing;
        try
        {
            RustCore.EnsureReady();
            if (testing)
            {
                EnableDpi();
                RunChecks(args);
                return;
            }
        }
        catch (Exception ex)
        {
            Environment.ExitCode = 1;
            if (testing)
                File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "test-error.txt"), ex.ToString());
            else
                MessageBox.Show("无法载入开发版核心，请检查同目录下的 worldtime_core.dll。\n" + ex.Message, "WorldTime");
            return;
        }
        EnableDpi();
        bool created;
        using (var mutex = new System.Threading.Mutex(true, "Local\\WorldTime.Portable", out created))
        {
            if (!created)
                return;
            Application.EnableVisualStyles();
            Application.Run(new Clock());
        }
    }
}
