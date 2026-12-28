using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

sealed class City
{
    public string Name;
    public TimeZoneInfo Zone;
    public bool Pinned;
    public City(string name, string id, bool pinned)
    {
        Name = name.Trim();
        Zone = TimeZoneInfo.FindSystemTimeZoneById(id);
        Pinned = pinned;
        if (Name.Length == 0 || Name.Length > 20 || Name.Any(char.IsControl))
            throw new ArgumentException("城市名请用 1 至 20 个字符。");
    }
    public override string ToString()
    {
        return Name + "    ·    " + Zone.StandardName;
    }
    public static City[] Defaults()
    {
        return new[] { new City("墨西哥城", "Central Standard Time (Mexico)", true), new City("洛杉矶", "Pacific Standard Time", true), new City("深圳", "China Standard Time", false), new City("蒂华纳", "Pacific Standard Time (Mexico)", false), new City("拉雷多", "Central Standard Time", false) };
    }
    public static void Validate(City[] rows)
    {
        int expected = !RustCore.Strict ? 0 : rows.Count(c => c.Pinned) != 2 ? 1 :
            rows.Select(c => c.Name).Distinct(StringComparer.OrdinalIgnoreCase).Count() != rows.Length ? 2 : 0;
        int result = RustCore.CheckCities(rows, expected);
        if (result == 1)
            throw new ArgumentException("请勾选两座任务栏城市。");
        if (result == 2)
            throw new ArgumentException("城市名称不能重复。");
        if (result != 0)
            throw new ArgumentException("城市列表无效，未保存。");
    }
    public static City[] Read(string file)
    {
        if (!File.Exists(file))
            return Defaults();
        var rows = File.ReadAllLines(file).Select(line => { var p = line.Split('\t'); return new City(p[0], p[1], p[2] == "1"); }).ToArray();
        Validate(rows);
        return rows;
    }
    public static void Save(string file, City[] rows)
    {
        Validate(rows);
        Directory.CreateDirectory(Path.GetDirectoryName(file));
        string temp = file + ".tmp";
        File.WriteAllLines(temp, rows.Select(c => c.Name + "\t" + c.Zone.Id + "\t" + (c.Pinned ? "1" : "0")));
        if (File.Exists(file))
            File.Replace(temp, file, null);
        else
            File.Move(temp, file);
    }
}

sealed class CityEditor : Form
{
    readonly float scale;
    readonly bool dark = Fluent.Dark;
    readonly List<City> rows;
    readonly ToolTip hints = new ToolTip();
    readonly Panel home = new Panel(), details = new Panel(), list = new Panel();
    readonly TextBox name = new TextBox(), search = new TextBox();
    readonly ListBox zones = new ListBox();
    readonly Label count, title, warning;
    readonly Button save, apply;
    int editing = -1;
    public City[] Result;
    int P(int n)
    {
        return (int)Math.Round(n * scale);
    }
    void Put(Control parent, Control c, int x, int y, int w, int h)
    {
        c.SetBounds(P(x), P(y), P(w), P(h));
        parent.Controls.Add(c);
    }
    Label Caption(Control host, string text, int x, int y, int w, int h, int size, bool bold = false)
    {
        var label = new Label { Text = text, TextAlign = ContentAlignment.MiddleLeft, AutoEllipsis = true, UseMnemonic = false, Font = Fluent.Font(size, scale, bold), ForeColor = bold ? ForeColor : Fluent.Muted(dark) };
        Put(host, label, x, y, w, h);
        return label;
    }
    Button ActionButton(Control host, string text, int x, int y, int w, Action click, bool primary = false)
    {
        var b = new FluentButton(text, dark, scale, primary);
        b.Click += (o, e) => click();
        Put(host, b, x, y, w, 36);
        return b;
    }
    void Field(TextBox box, string caption, int y)
    {
        Caption(details, caption, 16, y, 424, 22, 13, true);
        var shell = new Panel { BackColor = Fluent.Card(dark) };
        Put(details, shell, 16, y + 26, 424, 36);
        box.BorderStyle = BorderStyle.None;
        box.BackColor = shell.BackColor;
        box.ForeColor = ForeColor;
        box.AccessibleName = caption;
        Put(shell, box, 10, 8, 404, 22);
        shell.Paint += (o, e) =>
        {
            using (var pen = new Pen(box.Focused ? Fluent.Accent(dark) : Fluent.Border(dark), box.Focused ? 2 : 1))
                e.Graphics.DrawLine(pen, 0, shell.Height - 1, shell.Width, shell.Height - 1);
        };
        shell.Click += (o, e) => box.Focus();
        box.Enter += (o, e) => shell.Invalidate();
        box.Leave += (o, e) => shell.Invalidate();
    }
    public CityEditor(City[] source, float dpi)
    {
        scale = dpi;
        rows = source.Select(c => new City(c.Name, c.Zone.Id, c.Pinned)).ToList();
        Text = "管理城市";
        ShowInTaskbar = false;
        TopMost = true;
        StartPosition = FormStartPosition.CenterScreen;
        FormBorderStyle = FormBorderStyle.None;
        AutoScaleMode = AutoScaleMode.None;
        Font = Fluent.Font(14, scale);
        BackColor = Fluent.Surface(dark);
        ForeColor = Fluent.Text(dark);
        ClientSize = new Size(P(456), P(480));
        Put(this, home, 1, 1, 454, 478);
        Put(this, details, 1, 1, 454, 478);
        details.Visible = false;
        var heading = Caption(home, Text, 16, 14, 214, 36, 20, true);
        EnableDrag(heading);
        EnableDrag(home);
        ActionButton(home, "＋ 添加城市", 278, 14, 116, () => BeginEdit(-1));
        var close = ActionButton(home, "×", 402, 14, 36, Close);
        close.AccessibleName = "关闭";
        count = Caption(home, "", 16, 54, 420, 22, 13);
        list.AutoScroll = true;
        Put(home, list, 16, 88, 422, 312);
        ActionButton(home, "恢复默认", 16, 426, 104, () => { rows.Clear(); rows.AddRange(City.Defaults()); RenderRows(0); });
        ActionButton(home, "取消", 222, 426, 104, Close);
        save = ActionButton(home, "保存", 334, 426, 104, () => { City.Validate(rows.ToArray()); Result = rows.ToArray(); DialogResult = DialogResult.OK; }, true);
        title = Caption(details, "", 16, 14, 378, 36, 20, true);
        EnableDrag(title);
        EnableDrag(details);
        var back = ActionButton(details, "×", 402, 14, 36, Back);
        back.AccessibleName = "取消编辑";
        Field(name, "城市名称", 62);
        name.MaxLength = 20;
        Field(search, "搜索时区 · 输入地区、UTC 偏移或英文时区名", 136);
        zones.DrawMode = DrawMode.OwnerDrawFixed;
        zones.BorderStyle = BorderStyle.None;
        zones.IntegralHeight = false;
        zones.BackColor = Fluent.Card(dark);
        zones.ForeColor = ForeColor;
        zones.ItemHeight = P(34);
        zones.AccessibleName = "时区";
        zones.DrawItem += DrawZone;
        Put(details, zones, 16, 208, 422, 170);
        search.TextChanged += (o, e) => Filter(null);
        warning = Caption(details, "", 16, 386, 422, 28, 13);
        ActionButton(details, "取消", 222, 426, 104, Back);
        apply = ActionButton(details, "确定", 334, 426, 104, ApplyEdit, true);
        if (dark && !SystemInformation.HighContrast)
        {
            zones.HandleCreated += (o, e) => SetWindowTheme(zones.Handle, "DarkMode_Explorer", null);
            list.HandleCreated += (o, e) => SetWindowTheme(list.Handle, "DarkMode_Explorer", null);
        }
        RenderRows(0);
    }
    [System.Runtime.InteropServices.DllImport("uxtheme.dll", CharSet = System.Runtime.InteropServices.CharSet.Unicode)]
    static extern int SetWindowTheme(IntPtr window, string app, string id);
    void EnableDrag(Control c)
    {
        Point origin = Point.Empty;
        c.MouseDown += (o, e) => { origin = Cursor.Position; };
        c.MouseMove += (o, e) => { if (e.Button == MouseButtons.Left && c.Capture) { var p = Cursor.Position; Location = new Point(Left + p.X - origin.X, Top + p.Y - origin.Y); origin = p; } };
    }
    void DrawZone(object o, DrawItemEventArgs e)
    {
        if (e.Index < 0)
            return;
        bool selected = (e.State & DrawItemState.Selected) != 0;
        using (var b = new SolidBrush(selected ? Fluent.Hover(dark) : zones.BackColor))
            e.Graphics.FillRectangle(b, e.Bounds);
        var r = e.Bounds;
        r.Inflate(-P(10), 0);
        TextRenderer.DrawText(e.Graphics, zones.Items[e.Index].ToString(), Font, r, selected ? Fluent.Accent(dark) : ForeColor, TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
    }
    void Filter(TimeZoneInfo target)
    {
        var key = search.Text.Trim();
        zones.BeginUpdate();
        zones.Items.Clear();
        foreach (var z in TimeZoneInfo.GetSystemTimeZones())
            if ((z.DisplayName + " " + z.Id + " " + z.StandardName).IndexOf(key, StringComparison.CurrentCultureIgnoreCase) >= 0)
                zones.Items.Add(z);
        zones.SelectedItem = target;
        if (zones.SelectedIndex < 0 && zones.Items.Count > 0)
            zones.SelectedIndex = 0;
        if (zones.SelectedIndex >= 0)
            zones.TopIndex = Math.Max(0, zones.SelectedIndex - 2);
        zones.EndUpdate();
        apply.Enabled = zones.SelectedIndex >= 0;
        warning.Text = zones.Items.Count == 0 ? "未找到匹配时区，请换个关键词。" : "";
    }
    internal void BeginEdit(int i)
    {
        editing = i;
        title.Text = i < 0 ? "添加城市" : "编辑城市";
        name.Text = i < 0 ? "" : rows[i].Name;
        search.Clear();
        Filter(i < 0 ? TimeZoneInfo.Local : rows[i].Zone);
        home.Visible = false;
        details.Visible = true;
        name.Focus();
        name.SelectAll();
    }
    void Back()
    {
        details.Visible = false;
        home.Visible = true;
        save.Focus();
    }
    void ApplyEdit()
    {
        var z = zones.SelectedItem as TimeZoneInfo;
        if (z == null)
        {
            warning.Text = "请选择时区。";
            return;
        }
        if (rows.Where((r, i) => i != editing).Any(r => String.Equals(r.Name, name.Text.Trim(), StringComparison.OrdinalIgnoreCase)))
        {
            warning.Text = "城市名称不能重复。";
            return;
        }
        try
        {
            var c = new City(name.Text, z.Id, editing >= 0 && rows[editing].Pinned);
            if (editing < 0)
            {
                editing = rows.Count;
                rows.Add(c);
            }
            else
                rows[editing] = c;
            Back();
            RenderRows(editing);
        }
        catch (ArgumentException ex) { warning.Text = ex.Message; }
    }
    void UpdateCount()
    {
        int n = rows.Count(r => r.Pinned);
        save.Enabled = n == 2;
        count.Text = "勾选两座城市显示在任务栏   ·   已选 " + n + " / 2";
        count.ForeColor = save.Enabled ? Fluent.Muted(dark) : Fluent.Accent(dark);
    }
    void MoveRow(int i, int delta)
    {
        var c = rows[i];
        rows.RemoveAt(i);
        rows.Insert(i + delta, c);
        RenderRows(i + delta);
    }
    void RowAction(Panel row, int x, string glyph, string description, Action click, bool enabled)
    {
        var b = new Button { Text = glyph, Font = new Font("Segoe MDL2 Assets", P(14), GraphicsUnit.Pixel), FlatStyle = FlatStyle.Flat, BackColor = row.BackColor, ForeColor = Fluent.Muted(dark), AccessibleName = description, Cursor = Cursors.Hand, Enabled = enabled };
        b.FlatAppearance.BorderSize = 0;
        b.FlatAppearance.MouseOverBackColor = Fluent.Hover(dark);
        hints.SetToolTip(b, description);
        b.Click += (o, e) => click();
        Put(row, b, x, 12, 32, 32);
    }
    void RenderRows(int focus)
    {
        list.SuspendLayout();
        hints.RemoveAll();
        list.AutoScrollPosition = Point.Empty;
        while (list.Controls.Count > 0)
            list.Controls[0].Dispose();
        int w = rows.Count > 5 ? 398 : 422;
        for (int j = 0; j < rows.Count; j++)
        {
            int i = j;
            var city = rows[i];
            var row = new Panel { BackColor = Fluent.Card(dark) };
            Put(list, row, 0, i * 64, w, 56);
            row.Paint += (o, e) =>
            {
                e.Graphics.Clear(BackColor);
                e.Graphics.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
                var bounds = new Rectangle(0, 0, row.Width - 1, row.Height - 1);
                Fluent.Fill(e.Graphics, bounds, row.BackColor, P(4));
                using (var path = Fluent.Round(bounds, P(4)))
                using (var pen = new Pen(Fluent.Border(dark)))
                    e.Graphics.DrawPath(pen, path);
            };
            var pin = new CheckBox { Appearance = Appearance.Button, Checked = city.Pinned, FlatStyle = FlatStyle.Flat, AccessibleName = city.Name + " 显示在任务栏", Cursor = Cursors.Hand };
            pin.FlatAppearance.BorderSize = 0;
            pin.FlatAppearance.CheckedBackColor = row.BackColor;
            pin.FlatAppearance.MouseOverBackColor = Fluent.Hover(dark);
            Put(row, pin, 6, 12, 32, 32);
            pin.Paint += (o, e) =>
            {
                var g = e.Graphics;
                g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
                var r = new Rectangle(P(7), P(7), P(18), P(18));
                if (pin.Checked)
                {
                    Fluent.Fill(g, r, Fluent.Accent(dark), P(4));
                    using (var p = new Pen(dark ? Color.Black : Color.White, 2 * scale))
                        g.DrawLines(p, new[] { new Point(P(11), P(16)), new Point(P(15), P(20)), new Point(P(22), P(12)) });
                }
                else
                    using (var path = Fluent.Round(r, P(4)))
                    using (var p = new Pen(Fluent.Muted(dark)))
                        g.DrawPath(p, path);
            };
            pin.CheckedChanged += (o, e) => { city.Pinned = pin.Checked; UpdateCount(); };
            var label = Caption(row, city.Name, 44, 5, w - 194, 24, 15, true);
            var zone = Caption(row, city.Zone.StandardName, 44, 29, w - 194, 20, 12);
            hints.SetToolTip(zone, city.Zone.DisplayName);
            hints.SetToolTip(label, city.Name);
            label.Click += (o, e) => pin.Checked = !pin.Checked;
            RowAction(row, w - 142, "\uE70E", "上移 " + city.Name, () => MoveRow(i, -1), i > 0);
            RowAction(row, w - 108, "\uE70D", "下移 " + city.Name, () => MoveRow(i, 1), i < rows.Count - 1);
            RowAction(row, w - 74, "\uE70F", "编辑 " + city.Name, () => BeginEdit(i), true);
            RowAction(row, w - 40, "\uE74D", "移除 " + city.Name, () => { rows.RemoveAt(i); RenderRows(Math.Max(0, i - 1)); }, true);
        }
        UpdateCount();
        list.ResumeLayout(true);
        if (list.Controls.Count > 0)
            list.ScrollControlIntoView(list.Controls[Math.Min(focus, list.Controls.Count - 1)]);
    }
    protected override void OnShown(EventArgs e)
    {
        base.OnShown(e);
        Fluent.WindowStyle(Handle, dark);
    }
    protected override bool ProcessCmdKey(ref Message msg, Keys key)
    {
        if (key == Keys.Escape)
        {
            if (details.Visible)
                Back();
            else
                Close();
            return true;
        }
        return base.ProcessCmdKey(ref msg, key);
    }
    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        using (var p = new Pen(Fluent.Border(dark)))
            e.Graphics.DrawRectangle(p, 0, 0, Width - 1, Height - 1);
    }
    protected override void Dispose(bool disposing)
    {
        if (disposing)
            hints.Dispose();
        base.Dispose(disposing);
    }
    internal void CheckInteraction()
    {
        MoveRow(0, 1);
        if (!rows[1].Pinned || rows[1].Name != "墨西哥城")
            throw new Exception("Reorder");
        BeginEdit(-1);
        name.Text = "测试城市";
        search.Text = "China Standard Time";
        ApplyEdit();
        if (rows.Count != 6 || rows[5].Zone.Id != "China Standard Time")
            throw new Exception("Add");
        BeginEdit(5);
        name.Text = "改名";
        ApplyEdit();
        if (rows[5].Name != "改名")
            throw new Exception("Edit");
        var pin = (CheckBox)list.Controls[0].Controls[0];
        pin.Checked = false;
        if (save.Enabled)
            throw new Exception("Pin count");
        foreach (Control page in Controls)
            foreach (Control child in page.Controls)
                if (!page.ClientRectangle.Contains(child.Bounds))
                    throw new Exception("Scaling " + child.Text);
    }
}
