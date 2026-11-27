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
class Clock : Form {
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindow(string c,string t);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr p,IntPtr a,string c,string t);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out RECT r);
 [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
 struct RECT { public int L,T,R,B; }
 string[] names={"墨城","洛杉矶","深圳","蒂华纳","拉雷多"};
 string[] ids={"Central Standard Time (Mexico)","Pacific Standard Time","China Standard Time","Pacific Standard Time (Mexico)","Central Standard Time"};
 bool date=false,week=false,twelve=false,snap=true; ToolStripMenuItem h12,h24; TimeZoneInfo[] zones;
 NotifyIcon tray; Form panel; Timer tick=new Timer(); DateTime nextSync=DateTime.MinValue;
 double offset; DateTime lastSync=DateTime.MinValue; string status="系统时间 · 尚未联网校时"; bool syncing; int shift=0; bool dragging; Point origin; int startShift;
 string cfg=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"WorldTime","settings.txt");
 protected override bool ShowWithoutActivation {get{return true;}}
 protected override CreateParams CreateParams {get {var c=base.CreateParams;c.ExStyle|=0x08000000|0x80;return c;}}
 public Clock(){
 using(var stream=typeof(Clock).Assembly.GetManifestResourceStream("WorldTime.ico")) using(var embedded=new Icon(stream)){Icon=(Icon)embedded.Clone();}
 zones=ids.Select(TimeZoneInfo.FindSystemTimeZoneById).ToArray();
 Text="WorldTime"; FormBorderStyle=FormBorderStyle.None; ShowInTaskbar=false; TopMost=true; Width=160; Height=44; DoubleBuffered=true; BackColor=Color.FromArgb(32,34,38); ForeColor=Color.White; Font=new Font("Microsoft YaHei UI",9);
 try {if(File.Exists(cfg)) int.TryParse(File.ReadAllText(cfg),out shift);}catch{}
 var menu=new ContextMenuStrip();
 var open=new ToolStripMenuItem("世界时钟",null,(o,e)=>OpenPanel()){Tag="\uE917"};
 var content=new ToolStripMenuItem("显示内容"){Tag="\uE8A5"};
 var d=new ToolStripMenuItem("日期"){CheckOnClick=true};var w=new ToolStripMenuItem("星期"){CheckOnClick=true};
 var format=new ToolStripMenuItem("时间格式"){Tag="\uE823"};h12=new ToolStripMenuItem("12 小时制");h24=new ToolStripMenuItem("24 小时制");
 var position=new ToolStripMenuItem("位置"){Tag="\uE759"};var sn=new ToolStripMenuItem("自动吸附"){CheckOnClick=true};
 var reset=new ToolStripMenuItem("恢复默认位置",null,(o,e)=>{shift=0;ResetSnap();PositionClock();Save();});
 d.Click+=(o,e)=>{date=d.Checked;Changed();};w.Click+=(o,e)=>{week=w.Checked;Changed();};h12.Click+=(o,e)=>{twelve=true;Changed();};h24.Click+=(o,e)=>{twelve=false;Changed();};sn.Click+=(o,e)=>{snap=sn.Checked;Changed();};
 content.DropDownItems.AddRange(new ToolStripItem[]{d,w});format.DropDownItems.AddRange(new ToolStripItem[]{h24,h12});position.DropDownItems.AddRange(new ToolStripItem[]{sn,new ToolStripSeparator(),reset});
 try{var p=File.ReadAllText(cfg+".display").Split(',');date=p[0]=="1";week=p[1]=="1";twelve=p[2]=="1";snap=p[3]=="1";}catch{}
 d.Checked=date;w.Checked=week;h12.Checked=twelve;h24.Checked=!twelve;sn.Checked=snap;
 var auto=new ToolStripMenuItem("开机自启动"){CheckOnClick=true,Tag="\uE7E8"};try{using(var key=Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run"))auto.Checked=key!=null&&key.GetValue("WorldTime")!=null;}catch(System.Security.SecurityException){}
 auto.Click+=(o,e)=>{try{using(var key=Registry.CurrentUser.CreateSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run")){if(auto.Checked)key.SetValue("WorldTime","\""+Application.ExecutablePath+"\"");else key.DeleteValue("WorldTime",false);}}catch(Exception ex){MessageBox.Show(ex.Message);auto.Checked=!auto.Checked;}};
 var syncItem=new ToolStripMenuItem("立即校时",null,(o,e)=>Sync()){Tag="\uE895"};
 menu.Items.AddRange(new ToolStripItem[]{open,new ToolStripSeparator(),content,format,position,new ToolStripSeparator(),auto,syncItem,new ToolStripMenuItem("在 time.is 核对",null,(o,e)=>Process.Start("https://time.is/")){Tag="\uE774"},new ToolStripSeparator(),new ToolStripMenuItem("退出",null,(o,e)=>Close()){Tag="\uE8BB"}});
 float menuScale;using(var g=CreateGraphics())menuScale=g.DpiX/96f;
 Fluent.StyleMenu(menu,menuScale);bool menuDark=Fluent.Dark;menu.Opening+=(o,e)=>{syncItem.Enabled=!syncing;if(menuDark!=Fluent.Dark){menuDark=Fluent.Dark;Fluent.StyleMenu(menu,menuScale);}};
 ContextMenuStrip=menu;
 tray=new NotifyIcon{Icon=Icon,Text="WorldTime 世界时钟",Visible=true,ContextMenuStrip=menu};tray.MouseClick+=(s,e)=>{if(e.Button==MouseButtons.Left)OpenPanel();};
 MouseDown+=(s,e)=>{if(e.Button==MouseButtons.Left){origin=Cursor.Position;shift=Left-baseX;startShift=shift;dragging=true;Capture=true;}};
 MouseMove+=(s,e)=>{if(dragging){shift=startShift+Cursor.Position.X-origin.X;PositionClock();}};
 MouseUp+=(s,e)=>{if(dragging){bool moved=Math.Abs(Cursor.Position.X-origin.X)>=5;dragging=false;Capture=false;if(moved){ResetSnap();PositionClock();Save();}else OpenPanel();}};
 tick.Interval=1000;tick.Tick+=(s,e)=>{PositionClock();Invalidate();UpdatePanel();if(DateTime.UtcNow>=nextSync)Sync();};tick.Start();
 Shown+=(s,e)=>StartWindowWatch(); SystemEvents.PowerModeChanged+=PowerChanged;
 FormClosed+=(s,e)=>{StopWindowWatch();SystemEvents.PowerModeChanged-=PowerChanged;tick.Dispose();tray.Dispose();if(panel!=null)panel.Dispose();};
 }
 void PowerChanged(object sender,PowerModeChangedEventArgs e){if(e.Mode==PowerModes.Resume){offset=0;lastSync=DateTime.MinValue;nextSync=DateTime.MinValue;status="系统时间 · 唤醒后重新校时";}}
 void Save(){try{Directory.CreateDirectory(Path.GetDirectoryName(cfg));File.WriteAllText(cfg,shift.ToString());}catch{}}
 DateTimeOffset Now(){return DateTimeOffset.UtcNow.AddSeconds(offset);}
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,System.Text.StringBuilder s,int n);
 [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr h,int n);
 [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int RegisterWindowMessage(string s);
 static readonly int TaskbarCreated=RegisterWindowMessage("TaskbarCreated");
 static bool ShellWindow(IntPtr h){var s=new System.Text.StringBuilder(256);GetClassName(h,s,256);return new[]{"Progman","WorkerW","Shell_TrayWnd","Shell_SecondaryTrayWnd","Windows.UI.Core.CoreWindow","NotifyIconOverflowWindow","TopLevelWindowForOverflowXamlIsland","XamlExplorerHostIslandWindow","ControlCenterWindow"}.Contains(s.ToString());}
 bool OwnPanel(IntPtr h){return panel!=null&&!panel.IsDisposed&&!panel.Disposing&&panel.IsHandleCreated&&panel.Handle==h;}
 protected override void WndProc(ref Message m){base.WndProc(ref m);if(m.Msg==TaskbarCreated&&tray!=null&&!IsDisposed){ResetSnap();tray.Visible=false;tray.Visible=true;BeginInvoke((Action)PositionClock);}}
 void Changed(){ResetSnap();h12.Checked=twelve;h24.Checked=!twelve;try{Directory.CreateDirectory(Path.GetDirectoryName(cfg));File.WriteAllText(cfg+".display",String.Join(",",new[]{date?"1":"0",week?"1":"0",twelve?"1":"0",snap?"1":"0"}));}catch{}PositionClock();Invalidate();}
 string Row(int i){var t=TimeZoneInfo.ConvertTime(Now(),zones[i]);return names[i]+"  "+t.ToString(twelve?"hh:mm tt":"HH:mm",System.Globalization.CultureInfo.GetCultureInfo("zh-CN"))+(date?"  "+t.ToString("MM-dd"):"")+(week?"  "+t.ToString("ddd",System.Globalization.CultureInfo.GetCultureInfo("zh-CN")):"");}
 string[][] cells;int[] columnX,columnWidth;int inset=4,columnGap=6,rowHeight=18,topInset=2;float uiDpi=96;string lastLayer;
 string[] Cells(int i,DateTimeOffset instant){var t=TimeZoneInfo.ConvertTime(instant,zones[i]);var result=new System.Collections.Generic.List<string>{names[i],t.ToString(twelve?"hh:mm tt":"HH:mm",System.Globalization.CultureInfo.GetCultureInfo("zh-CN"))};if(date)result.Add(t.ToString("MM-dd"));if(week)result.Add(t.ToString("ddd",System.Globalization.CultureInfo.GetCultureInfo("zh-CN")));return result.ToArray();}
 static StringFormat TextFormat(){var f=(StringFormat)StringFormat.GenericTypographic.Clone();f.FormatFlags|=StringFormatFlags.NoWrap|StringFormatFlags.MeasureTrailingSpaces;return f;}
 void Reflow(){ForeColor=Fluent.Text(Fluent.TaskbarDark);var now=Now();cells=new[]{Cells(0,now),Cells(1,now)};using(var g=CreateGraphics())using(var f=TextFormat()){uiDpi=g.DpiX;float scale=uiDpi/96f;inset=(int)Math.Round(4*scale);columnGap=(int)Math.Round(8*scale);topInset=(int)Math.Round(4*scale);rowHeight=Math.Max((int)Math.Round(18*scale),(int)Math.Ceiling(Font.GetHeight(g))+2);columnWidth=new int[cells[0].Length];columnX=new int[columnWidth.Length];int x=inset;for(int c=0;c<columnWidth.Length;c++){columnX[c]=x;columnWidth[c]=(int)Math.Ceiling(Math.Max(g.MeasureString(cells[0][c],Font,2000,f).Width,g.MeasureString(cells[1][c],Font,2000,f).Width))+1;x+=columnWidth[c]+columnGap;}Size=new Size(x-columnGap+inset,rowHeight*2+topInset*2);}}
 void DrawRows(Graphics g){g.TextRenderingHint=System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;using(var brush=new SolidBrush(ForeColor))using(var f=TextFormat()){float textHeight=Font.GetHeight(g);for(int row=0;row<2;row++)for(int c=0;c<columnX.Length;c++)g.DrawString(cells[row][c],Font,brush,new PointF(columnX[c],topInset+row*rowHeight+(rowHeight-textHeight)/2),f);}}
 [StructLayout(LayoutKind.Sequential)]struct POINT {public int x,y;public POINT(int a,int b){x=a;y=b;}}
 [StructLayout(LayoutKind.Sequential)]struct SIZE {public int x,y;public SIZE(int a,int b){x=a;y=b;}}
 [StructLayout(LayoutKind.Sequential,Pack=1)]struct BLEND {public byte op,flags,alpha,format;}
 [DllImport("user32.dll")]static extern IntPtr GetDC(IntPtr hwnd);
 [DllImport("user32.dll")]static extern int ReleaseDC(IntPtr hwnd,IntPtr dc);
 [DllImport("gdi32.dll")]static extern IntPtr CreateCompatibleDC(IntPtr dc);
 [DllImport("gdi32.dll")]static extern bool DeleteDC(IntPtr dc);
 [DllImport("gdi32.dll")]static extern IntPtr SelectObject(IntPtr dc,IntPtr obj);
 [DllImport("gdi32.dll")]static extern bool DeleteObject(IntPtr obj);
 [DllImport("user32.dll",SetLastError=true)]static extern bool UpdateLayeredWindow(IntPtr hwnd,IntPtr dst,ref POINT pos,ref SIZE size,IntPtr source,ref POINT zero,int key,ref BLEND blend,int flags);
 Bitmap MakeSurface(bool hitSurface){var b=new Bitmap(Width,Height,System.Drawing.Imaging.PixelFormat.Format32bppArgb);b.SetResolution(uiDpi,uiDpi);using(var g=Graphics.FromImage(b)){g.Clear(hitSurface?Color.FromArgb(1,0,0,0):Color.Transparent);DrawRows(g);}return b;}
 void PaintLayer(){if(!Visible||!IsHandleCreated||cells==null)return;string key=Left+","+Top+","+Width+","+Height+","+uiDpi+","+ForeColor.ToArgb()+":"+String.Join("|",cells[0])+"/"+String.Join("|",cells[1]);if(key==lastLayer)return;if(lastLayer==null){int ex=GetWindowLong(Handle,-20);SetOwner32(Handle,-20,ex&~0x80000);SetOwner32(Handle,-20,ex|0x80000);}using(var b=MakeSurface(true)){IntPtr screen=GetDC(IntPtr.Zero),memory=IntPtr.Zero,hbitmap=IntPtr.Zero,old=IntPtr.Zero;try{memory=CreateCompatibleDC(screen);hbitmap=b.GetHbitmap(Color.FromArgb(0));old=SelectObject(memory,hbitmap);var pos=new POINT(Left,Top);var sz=new SIZE(Width,Height);var zero=new POINT(0,0);var blend=new BLEND{alpha=255,format=1};if(UpdateLayeredWindow(Handle,screen,ref pos,ref sz,memory,ref zero,0,ref blend,2))lastLayer=key;}finally{if(old!=IntPtr.Zero)SelectObject(memory,old);if(hbitmap!=IntPtr.Zero)DeleteObject(hbitmap);if(memory!=IntPtr.Zero)DeleteDC(memory);if(screen!=IntPtr.Zero)ReleaseDC(IntPtr.Zero,screen);}}}  const int WidgetGap=8;
 delegate bool EnumProc(IntPtr h,IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb,IntPtr l);
 [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p,EnumProc cb,IntPtr l);
 DateTime lastScan=DateTime.MinValue;System.Collections.Generic.List<Rectangle> blocks=new System.Collections.Generic.List<Rectangle>();
 void Scan(IntPtr bar,Rectangle area){if((DateTime.UtcNow-lastScan).TotalSeconds<3)return;lastScan=DateTime.UtcNow;blocks.Clear();EnumProc cb=(h,l)=>{RECT r;if(!OwnWindow(h)&&!ShellWindow(h)&&IsWindowVisible(h)&&GetWindowRect(h,out r)){var b=Rectangle.FromLTRB(r.L,r.T,r.R,r.B);if(b.Width>0&&b.Width<area.Width*0.75&&b.Height<=area.Height+8&&b.IntersectsWith(area)){blocks.Add(b);}}return true;};EnumWindows(cb,IntPtr.Zero);EnumChildWindows(bar,cb,IntPtr.Zero);
 try{var root=System.Windows.Automation.AutomationElement.FromHandle(bar);var items=root.FindAll(System.Windows.Automation.TreeScope.Descendants,new System.Windows.Automation.PropertyCondition(System.Windows.Automation.AutomationElement.ControlTypeProperty,System.Windows.Automation.ControlType.Button));foreach(System.Windows.Automation.AutomationElement a in items){if(a.Current.ProcessId==Process.GetCurrentProcess().Id||a.Current.IsOffscreen)continue;var r=a.Current.BoundingRectangle;if(r.IsEmpty)continue;var b=Rectangle.FromLTRB((int)r.Left,(int)r.Top,(int)r.Right,(int)r.Bottom);if(b.Width>0&&b.IntersectsWith(area))blocks.Add(b);}}catch{}
 }
 static int Fit(int desired,int width,Rectangle area,System.Collections.Generic.List<Rectangle> occupied){var candidates=new System.Collections.Generic.List<int>{area.Left+WidgetGap,area.Right-width-WidgetGap};foreach(var b in occupied){candidates.Add(b.Left-width-WidgetGap);candidates.Add(b.Right+WidgetGap);}int best=int.MinValue;long distance=long.MaxValue;foreach(int x in candidates){if(x<area.Left||x+width>area.Right||occupied.Any(b=>x<b.Right+WidgetGap&&x+width>b.Left-WidgetGap))continue;long d=Math.Abs((long)x-desired);if(d<distance){best=x;distance=d;}}return best;}
 // Resolve once per user gesture. Other widgets may reposition in response to us;
 // their new rectangles must never become a new automatic drag command.
 sealed class SnapAnchor {
   internal bool Valid; internal int Offset,PreviousWidth;
   internal void Reset(){Valid=false;}
   internal int Resolve(int desired,int width,Rectangle area,System.Collections.Generic.List<Rectangle> obstacles){
     if(width>area.Width)return int.MinValue;
     if(!Valid){int found=Fit(desired,width,area,obstacles);if(found==int.MinValue)return found;Offset=found-area.Left;PreviousWidth=width;Valid=true;}
     if(width!=PreviousWidth){Offset+=PreviousWidth-width;PreviousWidth=width;}
     return Math.Max(area.Left,Math.Min(area.Right-width,area.Left+Offset));
   }
 }
 readonly SnapAnchor anchor=new SnapAnchor();int baseX;
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 static bool OwnWindow(IntPtr h){uint pid;GetWindowThreadProcessId(h,out pid);return pid==(uint)Process.GetCurrentProcess().Id;}
 void ResetSnap(){anchor.Reset();lastScan=DateTime.MinValue;}
 [DllImport("user32.dll",EntryPoint="SetWindowLongPtrW",SetLastError=true)] static extern IntPtr SetOwner64(IntPtr h,int index,IntPtr value);
 [DllImport("user32.dll",EntryPoint="SetWindowLongW",SetLastError=true)] static extern int SetOwner32(IntPtr h,int index,int value);
 [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h,uint cmd);
 [DllImport("user32.dll")] static extern bool IsWindow(IntPtr h);
 delegate void WinEventProc(IntPtr hook,uint ev,IntPtr hwnd,int obj,int child,uint thread,uint time);
 [DllImport("user32.dll")] static extern IntPtr SetWinEventHook(uint min,uint max,IntPtr module,WinEventProc proc,uint pid,uint thread,uint flags);
 [DllImport("user32.dll")] static extern bool UnhookWinEvent(IntPtr hook);
 IntPtr foregroundHook;WinEventProc eventCallback;bool eventQueued,stopping;
 static bool AttachOwner(IntPtr window,IntPtr owner){if(window==IntPtr.Zero||owner==IntPtr.Zero||!IsWindow(owner))return false;if(GetWindow(window,4)==owner)return true;if(IntPtr.Size==8)SetOwner64(window,-8,owner);else SetOwner32(window,-8,owner.ToInt32());return GetWindow(window,4)==owner;}
 void StartWindowWatch(){if(foregroundHook!=IntPtr.Zero||stopping)return;eventCallback=(hook,ev,hwnd,obj,child,thread,time)=>{if(stopping||IsDisposed||!IsHandleCreated||eventQueued)return;eventQueued=true;try{BeginInvoke((Action)(()=>{eventQueued=false;if(!stopping&&!IsDisposed)PositionClock();}));}catch(InvalidOperationException){eventQueued=false;}};foregroundHook=SetWinEventHook(3,7,IntPtr.Zero,eventCallback,0,0,2);}
 void StopWindowWatch(){stopping=true;if(foregroundHook!=IntPtr.Zero){UnhookWinEvent(foregroundHook);foregroundHook=IntPtr.Zero;}}
 void SyncTaskbarLayer(IntPtr bar){
 // An owned top-level window stays above its owner when Explorer is activated.
 // This changes our own window only; it does not reparent or inject into Explorer.
 bool attached=AttachOwner(Handle,bar);bool wanted=(GetWindowLong(bar,-20)&8)!=0;bool current=(GetWindowLong(Handle,-20)&8)!=0;
 if(!attached||wanted!=current)SetWindowPos(Handle,wanted?new IntPtr(-1):new IntPtr(-2),0,0,0,0,0x13);
 }
 void PositionClock(){
 if(IsDisposed||Disposing)return;Reflow();
 var bar=FindWindow("Shell_TrayWnd",null); RECT r,n; if(bar==IntPtr.Zero||!IsWindowVisible(bar)||!GetWindowRect(bar,out r)){Hide();return;}
 if(r.B-r.T<20||r.R-r.L<Width){Hide();return;}
 var fg=GetForegroundWindow();RECT f;var bounds=Screen.FromHandle(bar).Bounds;
 if(fg!=bar&&fg!=Handle&&!OwnPanel(fg)&&!ShellWindow(fg)&&GetWindowRect(fg,out f)&&f.L<=bounds.Left&&f.T<=bounds.Top&&f.R>=bounds.Right&&f.B>=bounds.Bottom){Hide();return;}
 var notify=FindWindowEx(bar,IntPtr.Zero,"TrayNotifyWnd",null);int right=r.R-260;if(notify!=IntPtr.Zero&&GetWindowRect(notify,out n))right=n.L;
 baseX=right-Width-8;int x=Math.Max(r.L,Math.Min(r.R-Width,right-Width-8+shift));int y=r.T+Math.Max(0,(r.B-r.T-Height)/2);
 if(y<bounds.Top||y+Height>bounds.Bottom){Hide();return;}
 if(snap&&!dragging){var area=Rectangle.FromLTRB(r.L,r.T,right-4,r.B);if(!anchor.Valid)Scan(bar,area);int fit=anchor.Resolve(x,Width,area,blocks);if(fit==int.MinValue){Hide();return;}x=fit;}Location=new Point(x,y);SyncTaskbarLayer(bar);if(!Visible){lastLayer=null;Show();}PaintLayer();
 }
 protected override void OnPaint(PaintEventArgs e){PaintLayer();}
 void OpenPanel(){if(panel!=null&&!panel.IsDisposed){panel.Close();panel=null;return;}float scale;using(var g=CreateGraphics())scale=g.DpiX/96f;
 var opened=new WorldClockFlyout(scale,()=>Sync(),p=>{ContextMenuStrip.Show(p);},()=>ContextMenuStrip.Visible); opened.Icon=Icon;
 panel=opened;opened.FormClosed+=(o,e)=>{if(Object.ReferenceEquals(panel,opened))panel=null;};opened.Place(Bounds,Screen.FromControl(this).WorkingArea);UpdatePanel();opened.Show();}
 void UpdatePanel(){var view=panel as WorldClockFlyout;if(view==null||view.IsDisposed||view.Disposing)return;view.UpdateClocks(Now(),zones,twelve,syncing,lastSync);} static double Query(string host){
 using(var udp=new UdpClient()){udp.Client.ReceiveTimeout=3500;udp.Client.SendTimeout=3500;udp.Connect(host,123);byte[] p=new byte[48];p[0]=0x23;var t1=DateTime.UtcNow;var epoch=new DateTime(1900,1,1,0,0,0,DateTimeKind.Utc);double stamp=(t1-epoch).TotalSeconds;uint sec=(uint)Math.Floor(stamp),frac=(uint)((stamp-Math.Floor(stamp))*4294967296.0);for(int i=0;i<4;i++){p[40+i]=(byte)(sec>>(24-i*8));p[44+i]=(byte)(frac>>(24-i*8));}var sw=Stopwatch.StartNew();udp.Send(p,p.Length);IPEndPoint peer=null;var reply=udp.Receive(ref peer);var t4=t1.Add(sw.Elapsed);if(reply.Length<48||(reply[0]&7)!=4||(reply[0]>>6)==3||reply[1]==0||reply[1]>15||sw.Elapsed.TotalSeconds>3)throw new Exception("无效 NTP 响应");for(int i=0;i<8;i++)if(reply[24+i]!=p[40+i])throw new Exception("NTP 请求不匹配");var t2=ReadStamp(reply,32,epoch);var t3=ReadStamp(reply,40,epoch);return ((t2-t1).TotalSeconds+(t3-t4).TotalSeconds)/2;}}
 static DateTime ReadStamp(byte[] p,int at,DateTime epoch){ulong a=0,b=0;for(int i=0;i<4;i++){a=(a<<8)|p[at+i];b=(b<<8)|p[at+4+i];}return epoch.AddSeconds(a+b/4294967296.0);}
 async void Sync(){if(syncing||IsDisposed||Disposing)return;syncing=true;status="正在联网校时…";UpdatePanel();try{string source="";double correction=await Task.Run(()=>{foreach(var host in new[]{"time.cloudflare.com","time.windows.com"}){try{double value=Query(host);source=host;return value;}catch{}}throw new Exception("网络校时不可用");});if(IsDisposed)return;offset=correction;lastSync=DateTime.UtcNow;status="NTP · "+source+"\n校正 "+offset.ToString("+0.000;-0.000;0")+" 秒";nextSync=DateTime.UtcNow.AddMinutes(30);}catch{offset=0;lastSync=DateTime.MinValue;status="离线 / 校时失败 · 使用系统时间";nextSync=DateTime.UtcNow.AddMinutes(5);}finally{syncing=false;if(!IsDisposed){Invalidate();UpdatePanel();}}}
 static void TestAnchor(){TestWindowOwnership();var a=new SnapAnchor();var area=new Rectangle(0,0,1000,44);var bs=new System.Collections.Generic.List<Rectangle>{new Rectangle(700,0,100,44)};int x=a.Resolve(610,80,area,bs);if(x!=612)throw new Exception("Initial snap");for(int i=0;i<10000;i++){bs.Clear();bs.Add(new Rectangle(x,0,80,44));bs.Add(new Rectangle(x+84-(i%8),0,80,44));if(a.Resolve(610,80,area,bs)!=x)throw new Exception("Anchor drift");}int wider=a.Resolve(610,140,area,bs);if(wider+140!=x+80)throw new Exception("Resize anchor");if(a.Resolve(610,80,area,bs)!=x)throw new Exception("Resize roundtrip");a.Reset();bs.Clear();bs.Add(new Rectangle(700,0,100,44));if(a.Resolve(820,80,area,bs)!=808)throw new Exception("Drag across widget");if(a.Resolve(820,1200,area,bs)!=int.MinValue)throw new Exception("No space");}
 static void TestWindowOwnership(){using(var owner=new Form())using(var clock=new Form()){owner.ShowInTaskbar=false;clock.ShowInTaskbar=false;owner.Show();clock.Show();if(!AttachOwner(clock.Handle,owner.Handle))throw new Exception("Owner attachment failed");for(int i=0;i<100;i++){SetWindowPos(owner.Handle,IntPtr.Zero,0,0,0,0,0x13);Application.DoEvents();bool foundClock=false,foundOwner=false;EnumWindows((h,l)=>{if(h==clock.Handle)foundClock=true;if(h==owner.Handle){foundOwner=true;if(!foundClock)throw new Exception("Clock fell behind owner");return false;}return true;},IntPtr.Zero);if(!foundOwner)throw new Exception("Owner not enumerated");}if(IntPtr.Size==8)SetOwner64(clock.Handle,-8,IntPtr.Zero);else SetOwner32(clock.Handle,-8,0);clock.Close();owner.Close();}}
 static void RenderPreview(){using(var c=new Clock()){c.tick.Stop();c.date=true;c.week=true;c.twelve=false;c.Reflow();using(var b=c.MakeSurface(false)){b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"clock-transparent.png"),System.Drawing.Imaging.ImageFormat.Png);if(b.GetPixel(0,0).A!=0)throw new Exception("Background not transparent");}using(var b=c.MakeSurface(true)){if(b.GetPixel(0,0).A!=1)throw new Exception("Hit surface alpha");}c.Show();c.PaintLayer();if(c.lastLayer==null)throw new Exception("Layered window upload failed");for(int frame=0;frame<30;frame++){c.date=frame%2==0;c.Reflow();c.lastLayer=null;c.PaintLayer();if(c.lastLayer==null)throw new Exception("Layered resize failed");}c.date=true;c.Reflow();int full=c.Width;c.date=false;c.week=false;c.Reflow();if(c.Width>=full)throw new Exception("Column width shrink");using(var b=c.MakeSurface(false))b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"clock-compact.png"),System.Drawing.Imaging.ImageFormat.Png);File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"visual-check.txt"),"PASS: transparent alpha; 1/255 hit surface; shared column origins; compact width reduction; native layered upload");c.Close();}}
 static void FluentPreview(){try{Application.EnableVisualStyles();foreach(bool dark in new[]{false,true}){Fluent.PreviewDark=dark;using(var c=new Clock()){c.tick.Stop();c.snap=false;c.date=true;c.week=true;c.Reflow();c.OpenPanel();var fly=(WorldClockFlyout)c.panel;fly.UpdateClocks(DateTimeOffset.Parse("2026-11-27T03:09:00Z"),c.zones,false,false,DateTime.MinValue);using(var b=new Bitmap(fly.Width,fly.Height)){fly.DrawToBitmap(b,fly.ClientRectangle);b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,dark?"flyout-dark.png":"flyout-light.png"));}
 c.ContextMenuStrip.Show(new Point(0,0));c.ContextMenuStrip.Items[3].Select();using(var b=new Bitmap(c.ContextMenuStrip.Width,c.ContextMenuStrip.Height)){c.ContextMenuStrip.DrawToBitmap(b,c.ContextMenuStrip.ClientRectangle);b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,dark?"menu-dark.png":"menu-light.png"));}
 var format=(ToolStripMenuItem)c.ContextMenuStrip.Items[3];format.ShowDropDown();using(var b=new Bitmap(format.DropDown.Width,format.DropDown.Height)){format.DropDown.DrawToBitmap(b,format.DropDown.ClientRectangle);b.Save(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,dark?"submenu-dark.png":"submenu-light.png"));}format.HideDropDown();c.ContextMenuStrip.Close();if(c.panel!=null)c.panel.Close();c.Close();}}
 Fluent.PreviewDark=null;File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"fluent-preview.txt"),"PASS: light/dark flyout, menu and submenu render; close cleanup");}catch(Exception ex){File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"fluent-preview.txt"),ex.ToString());}}
 [STAThread] static void Main(string[] args){if(args.Contains("--fluent-preview")){FluentPreview();return;}if(args.Contains("--preview")){try{Application.EnableVisualStyles();RenderPreview();File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"native-render-check.txt"),"PASS");}catch(Exception ex){File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"native-render-check.txt"),ex.ToString());}return;}if(args.Contains("--regression")){try{TestAnchor();Application.EnableVisualStyles();using(var c=new Clock()){c.tick.Stop();c.snap=false;c.date=false;c.week=false;c.twelve=false;c.Reflow();int compact=c.Width;c.date=true;c.week=true;c.twelve=true;c.Reflow();if(c.Width<=compact)throw new Exception("Width expansion failed");c.date=false;c.week=false;c.twelve=false;c.Reflow();if(c.Width!=compact)throw new Exception("Width shrinking failed");var bs=new System.Collections.Generic.List<Rectangle>{new Rectangle(200,0,100,44)};if(Fit(220,80,new Rectangle(0,0,600,44),bs)!=308||Fit(0,800,new Rectangle(0,0,600,44),bs)!=int.MinValue)throw new Exception("Snap failure");for(int i=0;i<30;i++){c.OpenPanel();var old=c.panel;old.Close();Application.DoEvents();if(c.panel!=null)throw new Exception("Panel reference retained");c.panel=old;c.PositionClock();c.UpdatePanel();c.panel=null;}c.Close();}File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"regression.txt"),"PASS: 100 real HWND owner z-order cycles; 10000 changing-obstacle frames without drift; anchor resize roundtrip; drag across widget; width expansion/shrink; no-space; 30 panel cycles");}catch(Exception ex){File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"regression.txt"),ex.ToString());}return;}if(args.Contains("--test")){foreach(var id in new[]{"Central Standard Time (Mexico)","Pacific Standard Time","China Standard Time"})TimeZoneInfo.ConvertTime(DateTimeOffset.UtcNow,TimeZoneInfo.FindSystemTimeZoneById(id));File.WriteAllText(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"test-result.txt"),"PASS: timezone conversion; "+DateTime.UtcNow.ToString("o"));return;}bool created;using(var mutex=new System.Threading.Mutex(true,"Local\\WorldTime.Portable",out created)){if(!created)return;SetProcessDPIAware();Application.EnableVisualStyles();Application.Run(new Clock());}}
}














