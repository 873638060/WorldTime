using System;
using System.Diagnostics;
using System.Drawing;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Web.Script.Serialization;
using System.Windows.Forms;

// A short-lived x64 helper. Never call the product entry point or switch the
// interactive desktop. The private desktop handle dies with this process.
static class ClockBench
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr security);
    [DllImport("user32.dll", SetLastError = true)]
    static extern bool SetThreadDesktop(IntPtr desktop);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr FindWindow(string className, string title);

    // Starting an STA may create a hidden COM window before SetThreadDesktop.
    // The offscreen benchmark uses no OLE/drag-drop operations.
    [MTAThread]
    static int Main(string[] args)
    {
        try
        {
            var desktop = CreateDesktop("ClockBench-" + Guid.NewGuid().ToString("N"),
                IntPtr.Zero, IntPtr.Zero, 0, 0xC7, IntPtr.Zero);
            if (desktop == IntPtr.Zero || !SetThreadDesktop(desktop))
                throw new InvalidOperationException("Private desktop failed, Win32 " + Marshal.GetLastWin32Error());
            if (FindWindow("Shell_TrayWnd", null) != IntPtr.Zero)
                throw new InvalidOperationException("Expected an isolated desktop without Explorer.");
            var result = Measure(args[0], int.Parse(args[1]));
            Console.WriteLine(new JavaScriptSerializer().Serialize(result));
            return 0;
        }
        catch (Exception ex) { Console.Error.WriteLine(ex); return 1; }
    }

    static object Measure(string path, int seconds)
    {
        const BindingFlags Static = BindingFlags.NonPublic | BindingFlags.Static;
        const BindingFlags Instance = BindingFlags.NonPublic | BindingFlags.Instance;
        Application.SetUnhandledExceptionMode(UnhandledExceptionMode.ThrowException);
        var startup = Stopwatch.StartNew();
        var app = Assembly.LoadFrom(path);
        var type = app.GetType("Clock", true);
        type.GetField("testing", Static).SetValue(null, true);
        type.GetMethod("EnableDpi", Static).Invoke(null, null);
        var rust = app.GetType("RustCore");
        if (rust != null) rust.GetMethod("EnsureReady", Static).Invoke(null, null);
        Application.EnableVisualStyles();
        using (var clock = (Form)Activator.CreateInstance(type))
        using (var context = new ApplicationContext())
        using (var process = Process.GetCurrentProcess())
        {
            clock.Text = "ClockBench-" + process.Id;
            ((NotifyIcon)type.GetField("tray", Instance).GetValue(clock)).Visible = false;
            var timer = (Timer)type.GetField("tick", Instance).GetValue(clock);
            var layout = type.GetMethod("RefreshLayout", Instance);
            var key = type.GetField("layoutKey", Instance);
            var surface = type.GetMethod("MakeSurface", Instance);
            // The real Tick sees no taskbar. Supply the clock's own HWND for
            // DPI and render a frame only when its cached layout changes.
            Action draw = () => {
                var before = key.GetValue(clock);
                layout.Invoke(clock, new object[] { clock.Handle });
                if (before == null || !object.Equals(before, key.GetValue(clock)))
                    ((Bitmap)surface.Invoke(clock, new object[] { true })).Dispose();
            };
            draw();
            startup.Stop();
            var idle = new Stopwatch();
            var cpu = TimeSpan.Zero;
            int ticks = 0;
            timer.Tick += (sender, args) => {
                draw();
                if (++ticks == 2) // Exclude timer/JIT warm-up.
                {
                    cpu = process.TotalProcessorTime;
                    idle.Start();
                }
                if (ticks == seconds + 2)
                {
                    idle.Stop();
                    cpu = process.TotalProcessorTime - cpu;
                    context.ExitThread();
                }
            };
            try
            {
                Application.Run(context);
                if (ticks != seconds + 2) throw new InvalidOperationException("Incomplete idle sample.");
                process.Refresh();
                return new {
                    Mode = "isolated-offscreen-simulated-idle", Version = app.GetName().Version.ToString(),
                    RustCore = rust != null, InitializationMs = Math.Round(startup.Elapsed.TotalMilliseconds, 2),
                    IdleTicks = ticks - 2, IdleSeconds = Math.Round(idle.Elapsed.TotalSeconds, 3),
                    CpuMs = Math.Round(cpu.TotalMilliseconds, 3),
                    CpuPercentOneCore = Math.Round(100 * cpu.TotalSeconds / idle.Elapsed.TotalSeconds, 4),
                    WorkingSetBytes = process.WorkingSet64, PrivateBytes = process.PrivateMemorySize64,
                    Handles = process.HandleCount
                };
            }
            finally { clock.Close(); }
        }
    }
}
