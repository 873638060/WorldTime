using System;
using System.Linq;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using Microsoft.Win32;

// WinForms implementation of Fluent spacing, type hierarchy and interaction.
// Uses system DWM corners when available; no WinUI runtime is required.
static class Fluent
{
    internal static bool? PreviewDark;
    internal static bool Dark
    {
        get
        {
            if (PreviewDark.HasValue)
                return PreviewDark.Value;
            if (SystemInformation.HighContrast)
                return SystemColors.Window.GetBrightness() < .5f;
            try
            {
                using (var k = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"))
                    return k != null && Convert.ToInt32(k.GetValue("AppsUseLightTheme", 1)) == 0;
            }
            catch { return false; }
        }
    }
    internal static bool TaskbarDark
    {
        get
        {
            try
            {
                using (var k = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"))
                    return k == null || Convert.ToInt32(k.GetValue("SystemUsesLightTheme", 0)) == 0;
            }
            catch { return true; }
        }
    }
    internal static Color Surface(bool dark)
    {
        return SystemInformation.HighContrast ? SystemColors.Window : dark ? Color.FromArgb(32, 32, 32) : Color.FromArgb(249, 249, 249);
    }
    internal static Color Card(bool dark)
    {
        return SystemInformation.HighContrast ? SystemColors.Window : dark ? Color.FromArgb(43, 43, 43) : Color.White;
    }
    internal static Color Text(bool dark)
    {
        return SystemInformation.HighContrast ? SystemColors.WindowText : dark ? Color.FromArgb(245, 245, 245) : Color.FromArgb(26, 26, 26);
    }
    internal static Color Muted(bool dark)
    {
        return SystemInformation.HighContrast ? SystemColors.WindowText : dark ? Color.FromArgb(184, 184, 184) : Color.FromArgb(96, 96, 96);
    }
    internal static Color Border(bool dark)
    {
        return SystemInformation.HighContrast ? SystemColors.WindowText : dark ? Color.FromArgb(67, 67, 67) : Color.FromArgb(224, 224, 224);
    }
    internal static Color Hover(bool dark)
    {
        return SystemInformation.HighContrast ? SystemColors.Highlight : dark ? Color.FromArgb(58, 58, 58) : Color.FromArgb(235, 235, 235);
    }
    internal static Color Accent(bool dark)
    {
        return SystemInformation.HighContrast ? SystemColors.Highlight : dark ? Color.FromArgb(96, 205, 255) : Color.FromArgb(0, 103, 192);
    }
    internal static Font Font(float px, float scale, bool bold = false)
    {
        return new Font("Segoe UI", px * scale, bold ? FontStyle.Bold : FontStyle.Regular, GraphicsUnit.Pixel);
    }
    internal static GraphicsPath Round(RectangleF r, float radius)
    {
        var p = new GraphicsPath();
        float d = Math.Min(radius * 2, Math.Min(r.Width, r.Height));
        if (d <= 0)
        {
            p.AddRectangle(r);
            return p;
        }
        p.AddArc(r.X, r.Y, d, d, 180, 90);
        p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
        p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
        p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
        p.CloseFigure();
        return p;
    }
    internal static void Fill(Graphics g, Rectangle r, Color c, float radius)
    {
        using (var p = Round(r, radius))
        using (var b = new SolidBrush(c))
            g.FillPath(b, p);
    }
    [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr hwnd, int attr, ref int value, int count);
    internal static void WindowStyle(IntPtr hwnd, bool dark)
    {
        try
        {
            int corner = 2, mode = dark ? 1 : 0;
            DwmSetWindowAttribute(hwnd, 33, ref corner, 4);
            DwmSetWindowAttribute(hwnd, 20, ref mode, 4);
        }
        catch (DllNotFoundException) { }
        catch (EntryPointNotFoundException) { }
    }
    internal static void StyleMenu(ToolStripDropDown menu, float scale)
    {
        bool dark = Dark;
        menu.AutoSize = true;
        menu.MinimumSize = new Size((int)(244 * scale), 0);
        menu.Font = Font(14, scale);
        menu.Padding = new Padding((int)(4 * scale));
        menu.BackColor = Surface(dark);
        menu.ForeColor = Text(dark);
        menu.Renderer = new FluentMenuRenderer(dark, scale);
        menu.DropShadowEnabled = true;
        var cm = menu as ContextMenuStrip;
        if (cm != null)
        {
            cm.ShowImageMargin = true;
            cm.ShowCheckMargin = false;
        }
        foreach (ToolStripItem item in menu.Items)
        {
            item.AutoSize = false;
            item.Size = new Size((int)(236 * scale), (int)((item is ToolStripSeparator ? 9 : 32) * scale));
            item.ForeColor = Text(dark);
            item.Font = menu.Font;
            var sub = item as ToolStripMenuItem;
            if (sub != null && sub.HasDropDownItems)
                StyleMenu(sub.DropDown, scale);
        }
        if (menu.Tag == null)
        {
            menu.Tag = true;
            menu.SizeChanged += (s, e) => { if (menu.Width > 0 && menu.Height > 0) { using (var p = Round(new RectangleF(0, 0, menu.Width, menu.Height), 8 * scale)) { var old = menu.Region; menu.Region = new Region(p); if (old != null) old.Dispose(); } } };
            menu.Opened += (s, e) => WindowStyle(menu.Handle, Dark);
        }
    }
}

sealed class FluentMenuRenderer : ToolStripProfessionalRenderer
{
    readonly bool dark; readonly float scale;
    internal FluentMenuRenderer(bool d, float s)
    {
        dark = d;
        scale = s;
        RoundedEdges = false;
    }
    protected override void OnRenderToolStripBackground(ToolStripRenderEventArgs e)
    {
        e.Graphics.Clear(Fluent.Surface(dark));
    }
    protected override void OnRenderImageMargin(ToolStripRenderEventArgs e)
    {
    }
    protected override void OnRenderToolStripBorder(ToolStripRenderEventArgs e)
    {
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        using (var p = Fluent.Round(new RectangleF(.5f, .5f, e.ToolStrip.Width - 1, e.ToolStrip.Height - 1), 8 * scale))
        using (var pen = new Pen(Fluent.Border(dark)))
            e.Graphics.DrawPath(pen, p);
    }
    protected override void OnRenderMenuItemBackground(ToolStripItemRenderEventArgs e)
    {
        if (e.Item.Selected || e.Item.Pressed)
        {
            e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
            Fluent.Fill(e.Graphics, new Rectangle(0, 0, e.Item.Width, e.Item.Height), Fluent.Hover(dark), 4 * scale);
        }
    }
    protected override void OnRenderItemText(ToolStripItemTextRenderEventArgs e)
    {
        var r = new Rectangle((int)(36 * scale), 0, e.Item.Width - (int)(64 * scale), e.Item.Height);
        TextRenderer.DrawText(e.Graphics, e.Text, e.TextFont, r, e.Item.Enabled ? Fluent.Text(dark) : Fluent.Muted(dark), TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
        var item = e.Item as ToolStripMenuItem;
        if (item != null && !item.Checked && item.Tag is string)
        {
            using (var f = new Font("Segoe MDL2 Assets", 14 * scale, FontStyle.Regular, GraphicsUnit.Pixel))
                TextRenderer.DrawText(e.Graphics, (string)item.Tag, f, new Rectangle((int)(8 * scale), 0, (int)(20 * scale), e.Item.Height), Fluent.Text(dark), TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
        }
    }
    protected override void OnRenderItemCheck(ToolStripItemImageRenderEventArgs e)
    {
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        float x = 12 * scale, y = e.Item.Height / 2f;
        using (var p = new Pen(Fluent.Text(dark), 1.5f * scale))
            e.Graphics.DrawLines(p, new[] { new PointF(x, y), new PointF(x + 3 * scale, y + 3 * scale), new PointF(x + 9 * scale, y - 4 * scale) });
    }
    protected override void OnRenderArrow(ToolStripArrowRenderEventArgs e)
    {
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        float x = e.Item.Width - 16 * scale, y = e.Item.Height / 2f;
        using (var p = new Pen(Fluent.Muted(dark), 1.2f * scale))
            e.Graphics.DrawLines(p, new[] { new PointF(x - 2 * scale, y - 4 * scale), new PointF(x + 2 * scale, y), new PointF(x - 2 * scale, y + 4 * scale) });
    }
    protected override void OnRenderSeparator(ToolStripSeparatorRenderEventArgs e)
    {
        using (var p = new Pen(Fluent.Border(dark)))
            e.Graphics.DrawLine(p, 8 * scale, e.Item.Height / 2, e.Item.Width - 8 * scale, e.Item.Height / 2);
    }
}

sealed class FluentButton : Button
{
    readonly bool dark, primary; readonly float scale; bool hover, down;
    internal FluentButton(string text, bool d, float s, bool accent = false)
    {
        Text = text;
        AccessibleName = text;
        dark = d;
        scale = s;
        primary = accent;
        Font = Fluent.Font(14, s);
        FlatStyle = FlatStyle.Flat;
        FlatAppearance.BorderSize = 0;
        Cursor = Cursors.Hand;
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
    }
    protected override void OnMouseEnter(EventArgs e)
    {
        hover = true;
        Invalidate();
        base.OnMouseEnter(e);
    }
    protected override void OnMouseLeave(EventArgs e)
    {
        hover = false;
        down = false;
        Invalidate();
        base.OnMouseLeave(e);
    }
    protected override void OnMouseDown(MouseEventArgs e)
    {
        down = true;
        Invalidate();
        base.OnMouseDown(e);
    }
    protected override void OnMouseUp(MouseEventArgs e)
    {
        down = false;
        Invalidate();
        base.OnMouseUp(e);
    }
    protected override void OnPaint(PaintEventArgs e)
    {
        e.Graphics.Clear(Parent.BackColor);
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        var bg = primary ? Fluent.Accent(dark) : (hover || down ? Fluent.Hover(dark) : Fluent.Card(dark));
        if (!Enabled)
            bg = Fluent.Hover(dark);
        var rect = new Rectangle(0, 0, Width - 1, Height - 1);
        Fluent.Fill(e.Graphics, rect, bg, 4 * scale);
        using (var path = Fluent.Round(rect, 4 * scale))
        using (var pen = new Pen(primary ? bg : Fluent.Border(dark)))
            e.Graphics.DrawPath(pen, path);
        Color fg = primary ? (dark ? Color.FromArgb(0, 40, 60) : Color.White) : Fluent.Text(dark);
        if (!Enabled)
            fg = Fluent.Muted(dark);
        TextRenderer.DrawText(e.Graphics, Text, Font, ClientRectangle, fg, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
        if (Focused && ShowFocusCues)
        {
            var r = ClientRectangle;
            r.Inflate(-3, -3);
            ControlPaint.DrawFocusRectangle(e.Graphics, r, fg, bg);
        }
    }
}

sealed class CityCard : Control
{
    bool sun;
    readonly bool dark; readonly float scale; readonly Font cityFont, timeFont, smallFont;
    string city = "", time = "", offset = "", date = "";
    internal CityCard(bool d, float s)
    {
        dark = d;
        scale = s;
        cityFont = Fluent.Font(14, s, true);
        timeFont = Fluent.Font(30, s, true);
        smallFont = Fluent.Font(11, s);
        SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer, true);
        AccessibleRole = AccessibleRole.StaticText;
    }
    internal void UpdateTime(string name, DateTimeOffset t, DateTimeOffset local, bool twelve, int day, bool daytime)
    {
        sun = daytime;
        city = name;
        time = t.ToString(twelve ? "hh:mm tt" : "HH:mm", CultureInfo.GetCultureInfo("zh-CN"));
        var delta = t.Offset - local.Offset;
        offset = "UTC" + (t.Offset.Ticks < 0 ? "−" : "+") + t.Offset.Duration().ToString(@"hh\:mm") + " · " + (delta == TimeSpan.Zero ? "与本地相同" : (delta.Ticks < 0 ? "慢 " : "快 ") + Math.Abs(delta.TotalHours).ToString("0.##") + " 小时");
        date = (day == 0 ? "今天" : day == -1 ? "昨天" : day == 1 ? "明天" : t.ToString("MM-dd")) + " · " + t.ToString("MM-dd ddd", CultureInfo.GetCultureInfo("zh-CN"));
        AccessibleName = city + (sun ? " 日间 " : " 夜间 ") + time + " " + date + " " + offset;
        Invalidate();
    }
    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.Clear(Parent.BackColor);
        g.SmoothingMode = SmoothingMode.AntiAlias;
        var r = new Rectangle(0, 0, Width - 1, Height - 1);
        Fluent.Fill(g, r, Fluent.Card(dark), 4 * scale);
        using (var p = Fluent.Round(r, 4 * scale))
        using (var pen = new Pen(Fluent.Border(dark)))
            g.DrawPath(pen, p);
        var flags = TextFormatFlags.NoPadding | TextFormatFlags.SingleLine | TextFormatFlags.VerticalCenter;
        int pad = (int)(12 * scale), leftWidth = (int)(166 * scale);
        DrawSky(g);
        TextRenderer.DrawText(g, city, cityFont, new Rectangle(pad + (int)(24 * scale), (int)(10 * scale), leftWidth - (int)(34 * scale), (int)(24 * scale)), Fluent.Text(dark), flags | TextFormatFlags.EndEllipsis);
        TextRenderer.DrawText(g, offset, smallFont, new Rectangle(pad, (int)(38 * scale), leftWidth, (int)(20 * scale)), Fluent.Muted(dark), flags);
        TextRenderer.DrawText(g, time, timeFont, new Rectangle((int)(174 * scale), (int)(5 * scale), Width - (int)(186 * scale), (int)(34 * scale)), Fluent.Text(dark), flags | TextFormatFlags.Right);
        TextRenderer.DrawText(g, date, smallFont, new Rectangle((int)(174 * scale), (int)(39 * scale), Width - (int)(186 * scale), (int)(20 * scale)), Fluent.Muted(dark), flags | TextFormatFlags.Right);
    }
    void DrawSky(Graphics g)
    {
        float x = 21 * scale, y = 22 * scale;
        using (var ink = new SolidBrush(SystemInformation.HighContrast ? ForeColor : sun ? Color.FromArgb(224, 142, 20) : dark ? Color.LightSteelBlue : Color.SlateBlue))
        {
            float r = (sun ? 4 : 7) * scale;
            g.FillEllipse(ink, x - r, y - r, 2 * r, 2 * r);
            if (sun)
            {
                using (var p = new Pen(ink, 1.6f * scale))
                    for (int i = 0; i < 8; i++)
                    {
                        float dx = (float)Math.Cos(i * Math.PI / 4) * scale, dy = (float)Math.Sin(i * Math.PI / 4) * scale;
                        g.DrawLine(p, x + 6 * dx, y + 6 * dy, x + 8 * dx, y + 8 * dy);
                    }
            }
            else
                using (var mask = new SolidBrush(Fluent.Card(dark)))
                    g.FillEllipse(mask, x - r + 4 * scale, y - r - 3 * scale, 2 * r, 2 * r);
        }
    }
    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            cityFont.Dispose();
            timeFont.Dispose();
            smallFont.Dispose();
        }
        base.Dispose(disposing);
    }
}

sealed class WorldClockFlyout : Form
{
    internal readonly CityCard[] Cards; internal readonly FluentButton SyncButton, SettingsButton, CloseButton; internal readonly Label SyncStatus;
    readonly bool dark; readonly float scale; readonly Func<bool> menuVisible; Panel body; Label subtitle;
    internal WorldClockFlyout(float s, Action sync, Action<Point> settings, Func<bool> isMenuVisible, City[] cities, Action manage)
    {
        scale = s;
        dark = Fluent.Dark;
        menuVisible = isMenuVisible;
        Text = "世界时钟";
        AccessibleName = Text;
        AutoScaleMode = AutoScaleMode.None;
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        StartPosition = FormStartPosition.Manual;
        TopMost = true;
        BackColor = Fluent.Surface(dark);
        ForeColor = Fluent.Text(dark);
        Font = Fluent.Font(14, s);
        KeyPreview = true;
        ClientSize = new Size(P(408), P(580));
        var title = LabelAt("世界时钟", 16, 16, 134, 32, 20, true);
        Controls.Add(title);
        subtitle = LabelAt("各地时间 · 相对本机日期", 16, 52, 340, 20, 12, false);
        subtitle.ForeColor = Fluent.Muted(dark);
        Controls.Add(subtitle);
        CloseButton = new FluentButton("×", dark, s);
        CloseButton.AccessibleName = "关闭世界时钟";
        CloseButton.SetBounds(P(360), P(16), P(32), P(32));
        CloseButton.Click += (o, e) => Close();
        Controls.Add(CloseButton);
        body = new Panel { AutoScroll = true, BackColor = BackColor };
        body.SetBounds(P(16), P(84), P(376), P(392));
        Controls.Add(body);
        Cards = new CityCard[cities.Length];
        for (int i = 0; i < Cards.Length; i++)
        {
            Cards[i] = new CityCard(dark, s);
            Cards[i].SetBounds(0, P(i * 80), P(376), P(72));
            body.Controls.Add(Cards[i]);
        }
        SyncStatus = LabelAt("使用系统时间", 16, 492, 376, 20, 12, false);
        SyncStatus.ForeColor = Fluent.Muted(dark);
        Controls.Add(SyncStatus);
        SettingsButton = new FluentButton("显示设置", dark, s);
        SettingsButton.SetBounds(P(16), P(528), P(184), P(36));
        SettingsButton.Click += (o, e) => settings(PointToScreen(new Point(P(16), SettingsButton.Top - P(8))));
        Controls.Add(SettingsButton);
        SyncButton = new FluentButton("立即校时", dark, s, true);
        SyncButton.SetBounds(P(208), P(528), P(184), P(36));
        SyncButton.Click += (o, e) => sync();
        Controls.Add(SyncButton);
        this.cities = cities;
        var edit = new FluentButton("管理城市", dark, s);
        edit.SetBounds(P(154), P(16), P(92), P(32));
        edit.Click += (o, e) => { Close(); manage(); };
        Controls.Add(edit);
        plan = new FluentButton("时间推演", dark, s);
        plan.SetBounds(P(254), P(16), P(96), P(32));
        Controls.Add(plan);
        picker = new DateTimePicker { Format = DateTimePickerFormat.Custom, CustomFormat = "yyyy-MM-dd   HH:mm", ShowUpDown = true, AccessibleName = "本机日期和时间", Visible = false };
        picker.SetBounds(P(16), P(80), P(208), P(30));
        Controls.Add(picker);
        later = new CheckBox { Text = "第二次出现", Visible = false };
        later.SetBounds(P(240), P(80), P(150), P(26));
        Controls.Add(later);
        slider = new TrackBar { Maximum = 1439, TickFrequency = 120, SmallChange = 1, LargeChange = 60, AutoSize = false, Visible = false, AccessibleName = "本地时间轴" };
        slider.SetBounds(P(10), P(112), P(388), P(40));
        Controls.Add(slider);
        plan.Click += (o, e) => TogglePlan();
        picker.ValueChanged += (o, e) => { if (!setting) RefreshTime(); };
        slider.Scroll += (o, e) => { if (!setting) picker.Value = picker.Value.Date.AddMinutes(slider.Value); };
        later.CheckedChanged += (o, e) => { if (!setting) RefreshTime(); };
        CloseButton.TabIndex = 0;
        SettingsButton.TabIndex = 1;
        SyncButton.TabIndex = 2;
    }
    int P(int x)
    {
        return (int)Math.Round(x * scale);
    }
    Label LabelAt(string text, int x, int y, int w, int h, int size, bool bold)
    {
        return new Label { Text = text, AutoSize = false, Location = new Point(P(x), P(y)), Size = new Size(P(w), P(h)), Font = Fluent.Font(size, scale, bold), ForeColor = ForeColor, BackColor = BackColor, TextAlign = ContentAlignment.MiddleLeft };
    }
    Rectangle lastAnchor, lastWork;
    internal void Place(Rectangle anchor, Rectangle work)
    {
        lastAnchor = anchor;
        lastWork = work;
        int maxHeight = Math.Min(P((planning ? 652 : 580) - 80 * Math.Max(0, 5 - Cards.Length)), work.Height - P(16));
        Height = maxHeight;
        int footer = Height - P(88);
        LayoutCards();
        SyncStatus.Top = footer;
        SettingsButton.Top = SyncButton.Top = Height - P(52);
        int x = Math.Max(work.Left + P(8), Math.Min(anchor.Right - Width, work.Right - Width - P(8)));
        int y = anchor.Top - Height - P(8);
        if (y < work.Top)
            y = anchor.Bottom + P(8);
        y = Math.Max(work.Top + P(8), Math.Min(y, work.Bottom - Height - P(8)));
        Location = new Point(x, y);
    }
    readonly City[] cities;
    FluentButton plan; DateTimePicker picker; TrackBar slider; CheckBox later;
    DateTimeOffset live; bool planning, setting, twelveHour;
    string rendered;
    void LayoutCards()
    {
        body.Top = P(planning ? 156 : 84);
        body.Height = Math.Max(P(80), Height - P(104) - body.Top);
        bool scroll = P(Cards.Length * 80 - 8) > body.Height;
        foreach (var card in Cards)
            card.Width = body.Width - (scroll ? SystemInformation.VerticalScrollBarWidth : 0);
    }
    internal void CheckPlanner()
    {
        var before = Cards[0].AccessibleName;
        TogglePlan();
        picker.Value = picker.Value.AddDays(1);
        if (Cards[0].AccessibleName == before)
            throw new Exception("Date unchanged");
        string frozen = Cards[0].AccessibleName;
        var start = live;
        UpdateClocks(start.AddHours(3), twelveHour, false, DateTime.MinValue);
        if (Cards[0].AccessibleName != frozen)
            throw new Exception("Preview moved");
        TogglePlan();
        if (Cards[0].AccessibleName == frozen)
            throw new Exception("Did not return to live");
    }
    internal void TogglePlan()
    {
        setting = true;
        planning = !planning;
        if (planning)
        {
            var t = live.LocalDateTime;
            picker.Value = t.Date.AddHours(t.Hour).AddMinutes(t.Minute);
            later.Checked = TimeZoneInfo.Local.IsAmbiguousTime(t) && live.ToLocalTime().Offset == TimeZoneInfo.Local.GetAmbiguousTimeOffsets(t).Min();
        }
        picker.Visible = slider.Visible = planning;
        plan.Text = planning ? "返回实时" : "时间推演";
        plan.AccessibleName = plan.Text;
        setting = false;
        Place(lastAnchor, lastWork);
        RefreshTime();
    }
    internal static DateTimeOffset? Resolve(DateTime wall, TimeZoneInfo zone, bool second)
    {
        wall = DateTime.SpecifyKind(wall, DateTimeKind.Unspecified);
        if (zone.IsInvalidTime(wall))
            return RustCore.CheckWallTime(wall, new TimeSpan[0], second, null);
        var options = zone.IsAmbiguousTime(wall) ? zone.GetAmbiguousTimeOffsets(wall) : new[] { zone.GetUtcOffset(wall) };
        DateTimeOffset? expected = null;
        if (RustCore.Strict) expected = new DateTimeOffset(wall, second ? options.Min() : options.Max());
        return RustCore.CheckWallTime(wall, options, second, expected);
    }
    void RefreshTime()
    {
        var instant = live;
        later.Visible = planning && TimeZoneInfo.Local.IsAmbiguousTime(picker.Value);
        if (planning)
        {
            slider.Value = picker.Value.Hour * 60 + picker.Value.Minute;
            var selected = Resolve(picker.Value, TimeZoneInfo.Local, later.Checked);
            body.Visible = selected.HasValue;
            if (!selected.HasValue)
            {
                subtitle.Text = "此本地时刻因夏令时跳过，请调整时间";
                return;
            }
            instant = selected.Value;
        }
        else
            body.Visible = true;
        var local = instant.ToLocalTime();
        subtitle.Text = planning ? "推演 · 本机 " + local.ToString("yyyy-MM-dd HH:mm zzz") : "各地时间 · 相对本机日期";
        string key = instant.UtcTicks / TimeSpan.TicksPerMinute + "|" + local.Offset + "|" + twelveHour;
        if (rendered == key)
            return;
        rendered = key;
        for (int i = 0; i < Cards.Length; i++)
        {
            int days; bool sun;
            var cityTime = RustCore.Project(instant, cities[i].Zone, local, out days, out sun);
            Cards[i].UpdateTime(cities[i].Name, cityTime, local, twelveHour, days, sun);
        }
    }
    internal void UpdateClocks(DateTimeOffset now, bool twelve, bool syncing, DateTime lastSync)
    {
        live = now;
        twelveHour = twelve;
        RefreshTime();
        SyncButton.Enabled = !syncing;
        SyncButton.Text = syncing ? "正在校时…" : "立即校时";
        SyncStatus.Text = syncing ? "正在获取网络时间…" : lastSync == DateTime.MinValue ? "使用系统时间 · 离线也可使用" : "已联网校时 · " + lastSync.ToLocalTime().ToString("HH:mm");
    }
    protected override CreateParams CreateParams
    {
        get
        {
            var c = base.CreateParams;
            c.ExStyle |= 0x80;
            c.ClassStyle |= 0x20000;
            return c;
        }
    }
    protected override void OnShown(EventArgs e)
    {
        base.OnShown(e);
        Fluent.WindowStyle(Handle, dark);
        SyncButton.Focus();
    }
    protected override bool ProcessCmdKey(ref Message msg, Keys key)
    {
        if (key == Keys.Escape)
        {
            Close();
            return true;
        }
        return base.ProcessCmdKey(ref msg, key);
    }
    protected override void OnDeactivate(EventArgs e)
    {
        base.OnDeactivate(e);
        if (!IsDisposed && IsHandleCreated)
            BeginInvoke((Action)(() => { if (!IsDisposed && !ContainsFocus && !menuVisible()) Close(); }));
    }
    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        using (var pen = new Pen(Fluent.Border(dark)))
            e.Graphics.DrawRectangle(pen, 0, 0, Width - 1, Height - 1);
    }
}
