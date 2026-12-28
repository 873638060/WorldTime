using System;
using System.Drawing;
using System.IO;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Windows.Forms;

partial class Clock
{
    // The two apps publish only on their own HWND. No synchronous cross-process calls.
    const string BatteryKey = "KY.Pair1.Battery", PeerKey = "KY.Pair1.Peer", TargetKey = "KY.Pair1.X";
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr GetProp(IntPtr h,string key);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool SetProp(IntPtr h,string key,IntPtr value);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr RemoveProp(IntPtr h,string key);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h,int msg,IntPtr w,IntPtr l);
    static readonly int PairMove = RegisterWindowMessage("KY.Pair1.Move");
    static readonly int PairDrop = RegisterWindowMessage("KY.Pair1.Drop");
    static readonly int PairSwap = RegisterWindowMessage("KY.Pair1.Swap");
    static readonly int PairUpdate = RegisterWindowMessage("KY.Pair1.Update");
    IntPtr battery;
    bool clockFirst, dockLeft, joined, dropping, swap, fromBattery;
    int? groupRequest;
    DateTime lastMotion;
    string pairScreen;
    int savedLeft;
    bool shiftReleased;
    readonly System.Diagnostics.Stopwatch retryPair = new System.Diagnostics.Stopwatch();
    Rectangle rejectedArea;
    int rejectedWidth;

    bool PairMessage(Message m)
    {
        if (m.Msg!=PairMove && m.Msg!=PairDrop && m.Msg!=PairSwap) return false;
        if (!joined || dragging || m.WParam!=battery || battery==IntPtr.Zero || GetProp(battery,BatteryKey)==IntPtr.Zero) return true;
        groupRequest = unchecked((int)m.LParam.ToInt64()) - (clockFirst ? Width+WidgetGap : 0);
        fromBattery = true;
        lastMotion = DateTime.UtcNow;
        dropping = m.Msg!=PairMove;
        swap = m.Msg==PairSwap;
        PositionClock();
        if (dropping) ClearMotion();
        return true;
    }

    void ClearMotion()
    {
        dropping=swap=fromBattery=false;
        groupRequest=null;
    }

    void LeavePair()
    {
        if (joined)
        {
            RemoveProp(Handle,PeerKey);
            RemoveProp(Handle,TargetKey);
            joined=false;
            ResetSnap();
        }
        battery=IntPtr.Zero;
        ClearMotion();
    }

    bool FindBattery(Rectangle area, out Rectangle rect)
    {
        rect=Rectangle.Empty;
        RECT r;
        if (battery==IntPtr.Zero || !IsWindowVisible(battery) || GetProp(battery,BatteryKey)==IntPtr.Zero)
        {
            battery=IntPtr.Zero;
            EnumWindows((h,l)=>{
                if (GetProp(h,BatteryKey)==IntPtr.Zero || !IsWindowVisible(h)) return true;
                battery=h;
                return false;
            },IntPtr.Zero);
        }
        if (battery==IntPtr.Zero || !GetWindowRect(battery,out r)) return false;
        rect=Rectangle.FromLTRB(r.L,r.T,r.R,r.B);
        return rect.Width>0 && rect.Height>0 && rect.IntersectsWith(area);
    }

    // Choose an outer edge of a free interval, never an edge of the other member.
    static bool PairFit(Rectangle area, List<Rectangle> obstacles,int width,int desired,bool tracking,out int left,out bool atLeft, bool? preferredEdge=null)
    {
        left = 0;
        atLeft = false;
        bool found = RustCore.Strict && ReferencePairFit(area, obstacles, width, desired, tracking, out left, out atLeft, preferredEdge);
        return RustCore.Pair(area, obstacles, width, desired, tracking, preferredEdge, found, ref left, ref atLeft);
    }

    static bool ReferencePairFit(Rectangle area, List<Rectangle> obstacles,int width,int desired,bool tracking,out int left,out bool atLeft, bool? preferredEdge)
    {
        int lo=area.Left+WidgetGap, limit=area.Right-width-WidgetGap;
        var sorted=new List<Rectangle>(obstacles);
        sorted.Sort((a,b)=>a.Left.CompareTo(b.Left));
        long best=long.MaxValue;
        left=0; atLeft=false;
        for (int i=0;i<=sorted.Count;i++)
        {
            int hi=limit;
            if (i<sorted.Count)
            {
                if (!sorted[i].IntersectsWith(area)) continue;
                hi=Math.Min(hi,sorted[i].Left-WidgetGap-width);
            }
            if (lo<=hi)
            {
                bool nearLeft=preferredEdge ?? (Math.Abs((long)desired-lo)<Math.Abs((long)desired-hi));
                int x=tracking ? Math.Max(lo,Math.Min(hi,desired)) : (nearLeft ? lo : hi);
                long distance=Math.Abs((long)Math.Max(lo,Math.Min(hi,desired))-desired);
                if (distance<best) { best=distance; left=x; atLeft=nearLeft; }
            }
            if (i<sorted.Count) lo=Math.Max(lo,sorted[i].Right+WidgetGap);
        }
        return best!=long.MaxValue;
    }

    bool PairPosition(IntPtr bar,Rectangle area,ref int x,out int target)
    {
        target=0;
        Rectangle b;
        if (testing || !snap || !FindBattery(area,out b)) { LeavePair(); return false; }
        if (retryPair.IsRunning && !dropping && !dragging && area == rejectedArea &&
            rejectedWidth == Width + b.Width && retryPair.ElapsedMilliseconds < 3000)
        {
            battery = IntPtr.Zero;
            return false;
        }
        retryPair.Reset();
        string screen=Screen.FromHandle(bar).DeviceName;
        bool remember=false;
        if (!joined || pairScreen!=screen)
        {
            if (joined) LeavePair();
            if (battery==IntPtr.Zero || dragging) return false;
            string[] pref=new string[0];
            try { if (File.Exists(cfg+".pair")) pref=File.ReadAllLines(cfg+".pair"); } catch (IOException) {} catch (UnauthorizedAccessException) {}
            bool saved=pref.Length==4 && pref[0]==screen && int.TryParse(pref[3],out savedLeft) && savedLeft>=-1 && savedLeft<1000000;
            remember=!saved;
            int cx=Visible && Bounds.IntersectsWith(area) ? Left : x;
            // The first process may already have snapped away from its saved position.
            bool nearVisible=cx<=b.Right+24 && cx+Width>=b.Left-24;
            bool nearRequested=x<=b.Right+24 && x+Width>=b.Left-24;
            int expected = !nearVisible && !nearRequested ? -1 : (nearVisible?cx:x)+Width/2<b.Left+b.Width/2 ? 1 : 0;
            int order = saved ? (pref[1]=="clock" ? 1 : 0) : RustCore.Join(cx, x, Width, b, expected);
            if (order < 0) { battery=IntPtr.Zero; return false; }
            clockFirst = order == 1;
            dockLeft=saved && pref[2]=="left";
            pairScreen=screen;
            joined=true;
            ResetSnap();
        }
        if (fromBattery && (DateTime.UtcNow-lastMotion).TotalSeconds>1) ClearMotion();
        int total=Width+WidgetGap+b.Width;
        bool tracking=dragging || (fromBattery && !dropping);
        if (!tracking || lastScan==DateTime.MinValue) Scan(bar,area);
        // -1 follows the tray as it resizes. Other gaps keep their own selected edge.
        int desired=groupRequest ?? (remember || savedLeft<0 ? area.Right-total-WidgetGap : area.Left+savedLeft);
        if (dragging || (dropping && !fromBattery)) desired=x-(clockFirst?0:b.Width+WidgetGap);
        int start; bool nearLeft;
        if (!PairFit(area,blocks,total,desired,tracking,out start,out nearLeft,tracking || dropping ? (bool?)null : dockLeft))
        {
            rejectedArea = area;
            rejectedWidth = Width + b.Width;
            retryPair.Restart();
            LeavePair();
            return false;
        }
        if (swap) clockFirst=!clockFirst;
        if (dropping || remember)
        {
            dockLeft=nearLeft;
            savedLeft=!nearLeft && start==area.Right-total-WidgetGap ? -1 : start-area.Left;
            try {
                Directory.CreateDirectory(Path.GetDirectoryName(cfg));
                File.WriteAllLines(cfg+".pair",new[]{screen,clockFirst?"clock":"battery",dockLeft?"left":"right",savedLeft.ToString()});
            } catch (IOException) {} catch (UnauthorizedAccessException) {}
        }
        x=start+(clockFirst?0:b.Width+WidgetGap);
        target=start+(clockFirst?Width+WidgetGap:0);
        return true;
    }
}



