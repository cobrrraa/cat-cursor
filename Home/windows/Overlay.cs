using System;
using System.Collections.Concurrent;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Threading;
using System.Windows.Forms;

/// A see-through window that always stays on top.
class Layer : NativeWindow, IDisposable
{
    Surface s;
    readonly bool interactive;
    public Layer(bool clickable) { interactive=clickable; CreateHandle(new CreateParams { Caption = "Cat Cursor layer", Style = unchecked((int)0x80000000), ExStyle = 0x80000 | 0x8 | 0x80 | 0x08000000 | (clickable ? 0 : 0x20) }); }
    protected override void WndProc(ref Message m){
        if(m.Msg==0x14){m.Result=(IntPtr)1;return;} // WM_ERASEBKGND: only present premultiplied frames
        if(!interactive && m.Msg==0x84){m.Result=(IntPtr)(-1);return;}
        if(m.Msg==0x21){m.Result=(IntPtr)3;return;}
        base.WndProc(ref m);
    }
    public Surface Canvas(int w, int h) { if (s == null || s.w != w || s.h != h) { s?.Dispose(); s = new Surface(w, h); } return s; }
    public void Present(int x, int y, double alpha)
    {
        var at = new Native.POINT { x = x, y = y }; var zero = new Native.POINT(); var size = new Native.SIZE { w = s.w, h = s.h };
        var b = new Native.BLEND { alpha = (byte)Math.Round(255 * Math.Max(0, Math.Min(1, alpha))), format = 1 };
        Native.GdiFlush();
        if(!Native.UpdateLayeredWindow(Handle, IntPtr.Zero, ref at, ref size, s.dc, ref zero, 0, ref b, 2)){
            Show(false);
            throw new FrameLost();
        }
    }
    public void Show(bool on) => Native.ShowWindow(Handle, on ? 8 : 0);
    public void Raise() => Native.SetWindowPos(Handle, (IntPtr)(-1), 0, 0, 0, 0, 0x413);        // other always-on-top windows may have covered us
    public void Dispose() { DestroyHandle(); s?.Dispose(); s = null; }
}

/// Hears clicks and scrolling anywhere on the screen. It never registers for the keyboard.
sealed class Ears : NativeWindow, IDisposable
{
    public int left, right, other; public bool primary, secondary, middle; public double scroll;
    readonly byte[] buf = new byte[128];
    public Ears()
    {
        CreateHandle(new CreateParams { Parent = (IntPtr)(-3) });
        if(!Native.RegisterRawInputDevices(new[] { new Native.RAWDEVICE { page = 1, usage = 2, flags = 0x100, target = Handle } }, 1, 8 + IntPtr.Size)) { DestroyHandle(); throw new InvalidOperationException("Windows не разрешила события мыши"); }
    }
    protected override void WndProc(ref Message m)
    {
        if (m.Msg == 0xFF)
        {
            int n = buf.Length, head = 8 + 2 * IntPtr.Size;
            int read=Native.GetRawInputData(m.LParam, 0x10000003, buf, ref n, head);
            if (read >= head+8 && read<=buf.Length && BitConverter.ToInt32(buf, 0) == 0)
            {
                int f = BitConverter.ToUInt16(buf, head + 4); short d = BitConverter.ToInt16(buf, head + 6);
                if ((f & 1) != 0) left++; if ((f & 4) != 0) right++; if ((f & 0x10) != 0) other++;
                if((f&1)!=0)primary=true; if((f&2)!=0)primary=false;
                if((f&4)!=0)secondary=true; if((f&8)!=0)secondary=false;
                if((f&16)!=0)middle=true; if((f&32)!=0)middle=false;
                if ((f & 0xC00) != 0) scroll += d / 120.0 * 6;
            }
        }
        base.WndProc(ref m);
    }

    public void Dispose(){
        Native.RegisterRawInputDevices(new[]{new Native.RAWDEVICE{page=1,usage=2,flags=1,target=IntPtr.Zero}},1,8+IntPtr.Size);
        DestroyHandle();
    }
}

sealed class FrameLost : Exception { }

sealed class Overlay
{
    readonly Model model;
    Thread thread;
    volatile bool stop;
    public volatile bool HasYarn;
    int toss;
    public Overlay(Model m){model=m;}
    public void ToggleYarn(){if(!stop)Interlocked.Exchange(ref toss,1);}
    public void Start(){
        if(thread!=null && thread.IsAlive)return;
        Interlocked.Exchange(ref allowedUntil,0);
        stop=false;
        thread=new Thread(()=>{try{
            int failures=0;
            while(!stop){
                try{Loop(ref failures);break;}
                catch(FrameLost){if(++failures>=6)throw new InvalidOperationException("Windows не обновила прозрачное окно. Выключите и включите питомца в трее.");Thread.Sleep(120);}
            }
        }catch(Exception e){Program.Oops(e);}})
            {IsBackground=true,Name="Home pet"};
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
    }
    public void Stop(){
        stop=true;Interlocked.Exchange(ref toss,0);
        if(thread!=null && thread!=Thread.CurrentThread && thread.Join(1800))thread=null;
    }
    internal static bool Blocked(int hr,int state)=>hr!=0 || state<5 || state>7;
    // Shell queries can stall during drag/drop. A stale answer always suspends input.
    int pending;
    long allowedUntil;
    void CheckShell(){
        if(Interlocked.CompareExchange(ref pending,1,0)!=0)return;
        ThreadPool.QueueUserWorkItem(_=>{
            try{
                long start=System.Diagnostics.Stopwatch.GetTimestamp();
                int hr=Native.SHQueryUserNotificationState(out int status);
                Interlocked.Exchange(ref allowedUntil,Blocked(hr,status)?0:start+System.Diagnostics.Stopwatch.Frequency/2);
            }catch(System.Runtime.InteropServices.COMException){Interlocked.Exchange(ref allowedUntil,0);}
            finally{Interlocked.Exchange(ref pending,0);}
        });
    }
    void Loop(ref int failures){
        var yarn=new Yarn(); Ears ears=null;
        using(var win=new Layer(false)){
            var follower=new Follower();
            var clock=System.Diagnostics.Stopwatch.StartNew();
            double before=0,S=1,nextCheck=0;
            bool blocked=true,visible=false,swapped=false;
            try{
                while(!stop){
                    for(int budget=128;budget>0 && !stop && Native.PeekMessage(out var msg,IntPtr.Zero,0,0,1);budget--){
                        Native.TranslateMessage(ref msg);Native.DispatchMessage(ref msg);
                    }
                    double now=clock.Elapsed.TotalSeconds;
                    double dt=Math.Max(.001,Math.Min(.05,now-before));before=now;
                    bool check=now>=nextCheck;
                    if(check){
                        nextCheck=now+.2;
                        CheckShell();
                    }
                    blocked=System.Diagnostics.Stopwatch.GetTimestamp()>=Interlocked.Read(ref allowedUntil);
                    if(stop)break;
                    if(blocked || !Native.GetCursorPos(out var at)){
                        if(visible){win.Show(false);visible=false;}
                        ears?.Dispose();ears=null;yarn.Remove();HasYarn=false;
                        Interlocked.Exchange(ref toss,0);Thread.Sleep(120);continue;
                    }
                    if(check || !visible){
                        S=Native.Scale(at);
                        swapped=Native.GetSystemMetrics(23)!=0;
                        // WS_EX_TOPMOST is set once. Do not reorder Explorer drag windows.
                    }
                    if(!visible)follower.jump(new P2(at.x/S,-at.y/S));
                    if(!model.mouseActions && ears!=null){ears.Dispose();ears=null;}
                    if(model.mouseActions && ears==null)ears=new Ears();
                    if(Interlocked.Exchange(ref toss,0)!=0){if(yarn.Present)yarn.Remove();else yarn.Toss();}
                    var m=new MouseSample {p=new P2(at.x/S,-at.y/S),typed=false,busy=false,small=false,volume=null};
                    if(ears!=null){
                        m.left=swapped?ears.secondary:ears.primary;m.right=swapped?ears.primary:ears.secondary;
                        m.other=ears.middle;m.leftClicks=swapped?ears.right:ears.left;
                        m.rightClicks=swapped?ears.left:ears.right;m.otherClicks=ears.other;m.scroll=ears.scroll;
                        ears.left=ears.right=ears.other=0;ears.scroll=0;
                    }
                    double k=model.set.size/100;follower.size=k;follower.allowSleep=model.set.naps;follower.toy=Toys.Read(model.set.toy);
                    follower.step(dt,m);
                    if(follower.cue is Act cue)model.Sound(cue);
                    double z=S*k*follower.shrink,x0=follower.pos.x*S-Rig.OriginX*z,y0=-follower.pos.y*S+Rig.OriginY*z;
                    var style = model.Current;
                    if (style.IsLyutsik)
                    {
                        // Align the longer cat's striking paw with the pointer.
                        var shift = Rig.LyutsikOffset(style, follower.anim.heading);
                        x0 -= shift.x * z;
                        y0 += shift.y * z;
                    }
                    int left=(int)Math.Floor(x0),bottom=(int)Math.Ceiling(y0);
                    var c=win.Canvas((int)Math.Ceiling(Rig.CanvasW*z)+1,(int)Math.Ceiling(Rig.CanvasH*z)+1);
                    Still.Live(c,follower.anim,style,(float)z,(float)((left-x0)/z),(float)((y0-bottom)/z));
                    win.Present(left,bottom-c.h,model.set.opacity);
                    if(!visible){win.Show(true);visible=true;}
                    yarn.Step(dt,at,m.left,S);HasYarn=yarn.Present;failures=0;
                    if(follower.anim.act==Act.sleep && follower.idle>45 && !yarn.Moving)Thread.Sleep(40);
                    else if(Native.DwmFlush()!=0)Thread.Sleep(10);
                }
            }finally{ears?.Dispose();yarn.Remove();HasYarn=false;}
        }
    }
}

/// A ball of yarn that lives on the screen. Drag it, throw it, or let the cat bump into it. Screen pixels, y down.
sealed class Yarn
{
    sealed class Ball : Layer
    {
        public bool localHeld; public Action grab, away; public Ball() : base(true) { }
        protected override void WndProc(ref Message m) { if(m.Msg==0x200 && (m.WParam.ToInt64()&1)==0)localHeld=false; if (m.Msg == 0x201) { localHeld=true; grab(); } else if(m.Msg==0x202 || m.Msg==0x215) localHeld=false; else if (m.Msg == 0x204) { away(); return; } base.WndProc(ref m); }
    }
    Ball win; double x, y, vx, vy, spin, lx, ly, S = 1; bool grabbed, gone, red;
    const double R = 17;
    public bool Present => win != null;
    public bool Moving => win != null && (grabbed || M.hypot(vx, vy) > 3);

    public void Toss()
    {
        Native.GetCursorPos(out var p); S = Native.Scale(p); gone = false;
        if (win == null) win = new Ball { grab = () => { grabbed = true; vx = vy = 0; }, away = () => gone = true };
        x = lx = p.x; y = ly = p.y; vx = M.random(380, 620) * (M.random(0, 1) < 0.5 ? 1 : -1) * S; vy = M.random(-300, 300) * S;
        Paint(); win.Show(true); win.Raise();
    }
    public void Remove() { win?.Dispose(); win = null; grabbed = false; }

    public void Step(double dt, Native.POINT p, bool held, double scale)
    {
        if (win == null) return;
        if (gone) { Remove(); return; }
        double px = (p.x - lx) / dt, py = (p.y - ly) / dt, r = R * S; lx = p.x; ly = p.y; bool was = Moving;
        if (grabbed)
        {
            if (held || win.localHeld) { vx += (px - vx) * 0.35; vy += (py - vy) * 0.35; spin += (p.x - x) / r; x = p.x; y = p.y; }
            else { grabbed = false; double s = M.hypot(vx, vy), top = 1600 * S; if (s > top) { vx *= top / s; vy *= top / s; } }
        }
        else
        {
            double ox = x - p.x, oy = y - p.y, d = M.hypot(ox, oy), sp = M.hypot(px, py);
            if (!held && d < r + 4 && sp > 420 * S) { double n = Math.Max(d, 1), push = Math.Min(700 * S, sp * 0.45); vx = ox / n * push * 0.4 + px / sp * push; vy = oy / n * push * 0.4 + py / sp * push; }
            x += vx * dt; y += vy * dt; spin += vx * dt / r; double f = Math.Exp(-1.5 * dt); vx *= f; vy *= f;
            if (M.hypot(vx, vy) < 3) vx = vy = 0;
            var i = new Native.MONITORINFO { size = 40 }; Native.GetMonitorInfo(Native.MonitorFromPoint(new Native.POINT { x = (int)x, y = (int)y }, 2), ref i); var b = i.work;
            if (x < b.l + r) { x = b.l + r; vx = Math.Abs(vx) * 0.7; } if (x > b.r - r) { x = b.r - r; vx = -Math.Abs(vx) * 0.7; }
            if (y < b.t + r) { y = b.t + r; vy = Math.Abs(vy) * 0.7; } if (y > b.b - r) { y = b.b - r; vy = -Math.Abs(vy) * 0.7; }
        }
        if (Moving || was || red != Model.Red) Paint();
    }
    void Paint()
    {
        red = Model.Red; int n = (int)(64 * S); var c = win.Canvas(n, n); c.Clear();
        using (var g = Graphics.FromImage(c.bmp)) using (var gold = new SolidBrush(Style.Rgb(red ? "C23A54" : "E5B437"))) using (var ground = new SolidBrush(Color.FromArgb(36, 0, 0, 0)))
        using (var white = new Pen(Color.White, 4.6f) { StartCap = LineCap.Round, EndCap = LineCap.Round }) using (var thread = new Pen(gold, 2) { StartCap = LineCap.Round, EndCap = LineCap.Round }) using (var dark = new Pen(Style.Rgb(red ? "8E2239" : "B98A1E"), 1.1f)) using (var clip = new GraphicsPath())
        {
            Effects.Setup(g, n, (float)S); const float r = 16;
            g.FillEllipse(ground, 20, 11, 34, 11);
            g.DrawBezier(white, 38, 18, 48, 8, 52, 22, 61, 15); g.FillEllipse(Brushes.White, 32 - r - 1.8f, 32 - r - 1.8f, 2 * r + 3.6f, 2 * r + 3.6f); g.DrawBezier(thread, 38, 18, 48, 8, 52, 22, 61, 15);
            g.FillEllipse(gold, 32 - r, 32 - r, 2 * r, 2 * r);
            clip.AddEllipse(32 - r + 0.4f, 32 - r + 0.4f, 2 * r - 0.8f, 2 * r - 0.8f); g.SetClip(clip);
            foreach (var (turn, lines) in new[] { (0.5, 5), (-1.0, 4), (2.2, 4) })
            {
                var st = g.Save(); g.TranslateTransform(32, 32); g.RotateTransform((float)((turn - spin) * 57.29578));
                for (int i = 0; i < lines; i++) { float q = 3 + i * 3.2f; g.DrawBezier(dark, -r, q - 5, -r / 3, q + 3, r * 0.23f, q + 3.7f, r * 0.7f, q - 3); }
                g.Restore(st);
            }
        }
        win.Present((int)(x - n / 2.0), (int)(y - n / 2.0), 1);
    }
}
