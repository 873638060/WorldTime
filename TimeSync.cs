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
    void PowerChanged(object sender, PowerModeChangedEventArgs e)
    {
        if (e.Mode == PowerModes.Resume)
            TimeChanged(sender, e);
    }
    int revision;
    void TimeChanged(object sender, EventArgs e)
    {
        OnUi(() => { TimeZoneInfo.ClearCachedData(); revision++; offset = 0; lastSync = nextSync = DateTime.MinValue; layoutKey = null; PositionClock(); UpdatePanel(); });
    }
    DateTimeOffset Now()
    {
        return DateTimeOffset.UtcNow.AddSeconds(offset);
    }
    static double Query(string host)
    {
        using (var udp = new UdpClient())
        {
            udp.Client.ReceiveTimeout = 3500;
            udp.Client.SendTimeout = 3500;
            udp.Connect(host, 123);
            byte[] p = new byte[48];
            p[0] = 0x23;
            var t1 = DateTime.UtcNow;
            var epoch = new DateTime(1900, 1, 1, 0, 0, 0, DateTimeKind.Utc);
            double stamp = (t1 - epoch).TotalSeconds;
            uint sec = (uint)Math.Floor(stamp), frac = (uint)((stamp - Math.Floor(stamp)) * 4294967296.0);
            for (int i = 0; i < 4; i++)
            {
                p[40 + i] = (byte)(sec >> (24 - i * 8));
                p[44 + i] = (byte)(frac >> (24 - i * 8));
            }
            var sw = Stopwatch.StartNew();
            udp.Send(p, p.Length);
            IPEndPoint peer = null;
            var reply = udp.Receive(ref peer);
            var t4 = t1.Add(sw.Elapsed);
            if (reply.Length < 48 || (reply[0] & 7) != 4 || (reply[0] >> 6) == 3 || reply[1] == 0 || reply[1] > 15 || sw.Elapsed.TotalSeconds > 3)
                throw new Exception("无效 NTP 响应");
            for (int i = 0; i < 8; i++)
                if (reply[24 + i] != p[40 + i])
                    throw new Exception("NTP 请求不匹配");
            var t2 = ReadStamp(reply, 32, epoch);
            var t3 = ReadStamp(reply, 40, epoch);
            return ((t2 - t1).TotalSeconds + (t3 - t4).TotalSeconds) / 2;
        }
    }
    static DateTime ReadStamp(byte[] p, int at, DateTime epoch)
    {
        ulong a = 0, b = 0;
        for (int i = 0; i < 4; i++)
        {
            a = (a << 8) | p[at + i];
            b = (b << 8) | p[at + 4 + i];
        }
        return epoch.AddSeconds(a + b / 4294967296.0);
    }
    async void Sync()
    {
        if (syncing || IsDisposed || Disposing)
            return;
        int request = revision;
        syncing = true;
        UpdatePanel();
        try
        {
            double correction = await Task.Run(() => { foreach (var host in new[] { "time.cloudflare.com", "time.windows.com" }) { try { double value = Query(host); return value; } catch { } } throw new Exception("网络校时不可用"); });
            if (IsDisposed || request != revision)
                return;
            offset = correction;
            lastSync = DateTime.UtcNow;
            nextSync = DateTime.UtcNow.AddMinutes(30);
        }
        catch { if (request != revision) return; offset = 0; lastSync = DateTime.MinValue; nextSync = DateTime.UtcNow.AddMinutes(5); }
        finally { syncing = false; if (!IsDisposed) { PositionClock(); UpdatePanel(); } }
    }
}
