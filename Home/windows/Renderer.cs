using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;

/// A picture in memory that both the GPU copy and GDI+ can write to. Premultiplied, top row first.
sealed class Surface : IDisposable
{
    public readonly int w, h; public readonly IntPtr bits, dc; public readonly Bitmap bmp;
    readonly IntPtr dib, old;
    public Rectangle painted;
    public readonly bool overlay;
    public Surface(int w, int h, bool overlay = false)
    {
        this.overlay = overlay; this.w = w; this.h = h; dc = Native.CreateCompatibleDC(IntPtr.Zero);
        var bi = new Native.BITMAPINFO { size = 40, w = w, h = -h, planes = 1, bpp = 32 };
        dib = Native.CreateDIBSection(dc, ref bi, 0, out bits, IntPtr.Zero, 0);
        if (dib == IntPtr.Zero) throw new InvalidOperationException("Windows could not make a picture of " + w + " x " + h);
        old = Native.SelectObject(dc, dib); bmp = new Bitmap(w, h, w * 4, PixelFormat.Format32bppPArgb, bits);
    }
    public unsafe void Clear() { var p = (uint*)bits; for (int i = 0; i < w * h; i++) p[i] = 0; }
    public void Dispose() { bmp.Dispose(); Native.SelectObject(dc, old); Native.DeleteObject(dib); Native.DeleteDC(dc); }
}

/// Draws the cat with Direct3D 11, which every Windows 10 and 11 has. Without a graphics card it falls back to the processor.
sealed unsafe class Renderer
{
    static Renderer shared; static readonly object gate = new object();
    public static Renderer Shared { get { lock (gate) return shared ?? (shared = new Renderer()); } }
    public bool Software { get; private set; }

    IntPtr dev, ctx, vs, ps, cbU, cbP;
    sealed class Target { public int w, h; public IntPtr tex, rtv, staging; public long used; }
    Target petTarget;
    readonly List<Target> targets = new List<Target>(); long clock;

    [StructLayout(LayoutKind.Sequential)] struct Tex2D { public int w, h, mips, array, format, sampleCount, sampleQuality, usage, bind, cpu, misc; }
    [StructLayout(LayoutKind.Sequential)] struct Buf { public int size, usage, bind, cpu, misc, stride; }
    [StructLayout(LayoutKind.Sequential)] struct GpuPrim { public Prim shape; public V4 bodyBox, shadowBox; }
    [StructLayout(LayoutKind.Sequential)] struct Box { public int left, top, front, right, bottom, back; }
    [StructLayout(LayoutKind.Sequential)] struct Mapped { public IntPtr data; public int row, depth; }
    [StructLayout(LayoutKind.Sequential)] struct Viewport { public float x, y, w, h, min, max; }

    [DllImport("d3d11.dll")] static extern int D3D11CreateDevice(IntPtr adapter, int type, IntPtr sw, uint flags, IntPtr levels, uint nLevels, uint sdk, out IntPtr dev, out int level, out IntPtr ctx);

    static void* Fn(IntPtr o, int i) => (*(void***)o)[i];
    static void Ok(int hr, string what) { if (hr < 0) throw new InvalidOperationException(what + " failed (0x" + hr.ToString("X8") + ")"); }
    static void Release(ref IntPtr p) { if (p != IntPtr.Zero) { Marshal.Release(p); p = IntPtr.Zero; } }

    Renderer() { Create(); }
    void Create()
    {
        // 1 = graphics card, 5 = WARP, Windows' own software renderer
        int hr = D3D11CreateDevice(IntPtr.Zero, 1, IntPtr.Zero, 0x20, IntPtr.Zero, 0, 7, out dev, out _, out ctx);
        Software = hr < 0;
        if (hr < 0) Ok(D3D11CreateDevice(IntPtr.Zero, 5, IntPtr.Zero, 0x20, IntPtr.Zero, 0, 7, out dev, out _, out ctx), "Starting Direct3D 11");
        vs = LoadShader("vs.cso", 12);
        ps = LoadShader("fs.cso", 15);
        cbU = Buffer(sizeof(Uniforms)); cbP = Buffer(sizeof(GpuPrim) * 100);
    }
    void Reset()        // the graphics driver was updated or crashed: start over
    {
        foreach (var t in targets) Free(t);
        targets.Clear(); petTarget = null; Release(ref cbU); Release(ref cbP); Release(ref vs); Release(ref ps); Release(ref ctx); Release(ref dev); Create();
    }
    IntPtr LoadShader(string resource, int slot)
    {
        using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(resource))
        {
            if (stream == null) throw new InvalidDataException(resource);
            var data = new BinaryReader(stream).ReadBytes(checked((int)stream.Length));
            IntPtr shader;
            fixed (byte* bytes = data)
                Ok(((delegate* unmanaged[Stdcall]<IntPtr, byte*, IntPtr, IntPtr, IntPtr*, int>)Fn(dev, slot))
                    (dev, bytes, (IntPtr)data.Length, IntPtr.Zero, &shader), resource);
            return shader;
        }
    }
    IntPtr Buffer(int size)
    {
        var d = new Buf { size = (size + 15) / 16 * 16, bind = 4 }; IntPtr p;
        Ok(((delegate* unmanaged[Stdcall]<IntPtr, Buf*, IntPtr, IntPtr*, int>)Fn(dev, 3))(dev, &d, IntPtr.Zero, &p), "Buffer"); return p;
    }
    static void Free(Target t) { Release(ref t.rtv); Release(ref t.tex); Release(ref t.staging); }
    public static void ReleaseStudioTargets()
    {
        Renderer renderer;
        lock (gate) renderer = shared;
        renderer?.Trim();
    }
    void Trim()
    {
        lock (this)
        {
            // The context also retains a reference to the last bound render target.
            ((delegate* unmanaged[Stdcall]<IntPtr, uint, IntPtr*, IntPtr, void>)Fn(ctx, 33))(ctx, 0, null, IntPtr.Zero);
            for (int i = targets.Count - 1; i >= 0; --i)
            {
                if (targets[i] == petTarget) continue;
                Free(targets[i]);
                targets.RemoveAt(i);
            }
        }
    }
    Target For(int w, int h)
    {
        var t = targets.Find(x => x.w == w && x.h == h);
        if (t == null)
        {
            // Keep room for both live sizes (overlay and preview) even at very high DPI.
            long bytes = 8L * w * h;
            foreach (var old in targets) bytes += 8L * old.w * old.h;
            while (targets.Count >= 6 || (targets.Count > 1 && bytes > 16L * 1024 * 1024))
            {
                targets.Sort((a, b) => a.used.CompareTo(b.used));
                var old = targets[0];
                if (old == petTarget) petTarget = null;
                bytes -= 8L * old.w * old.h;
                Free(old);
                targets.RemoveAt(0);
            }
            t = new Target { w = w, h = h }; IntPtr p;
            var make = (delegate* unmanaged[Stdcall]<IntPtr, Tex2D*, IntPtr, IntPtr*, int>)Fn(dev, 5);
            var d = new Tex2D { w = w, h = h, mips = 1, array = 1, format = 87, sampleCount = 1, bind = 0x20 };       // BGRA, render target
            Ok(make(dev, &d, IntPtr.Zero, &p), "Texture"); t.tex = p;
            d.usage = 3; d.bind = 0; d.cpu = 0x20000;                                                                  // staging, readable
            Ok(make(dev, &d, IntPtr.Zero, &p), "Readback texture"); t.staging = p;
            Ok(((delegate* unmanaged[Stdcall]<IntPtr, IntPtr, IntPtr, IntPtr*, int>)Fn(dev, 9))(dev, t.tex, IntPtr.Zero, &p), "Render target"); t.rtv = p;
            targets.Add(t);
        }
        t.used = ++clock; return t;
    }

    /// Fills the surface with one frame. `ox`, `oy` is the canvas point at the bottom left corner.
    public void Draw(RigFrame f, Surface to, float scale, float ox = 0, float oy = 0)
    {
        lock (this)
        {
            if (!Try(f, to, scale, ox, oy)) { Reset(); if (!Try(f, to, scale, ox, oy)) throw new InvalidOperationException("The graphics driver stopped responding"); }
        }
    }
    bool Try(RigFrame f, Surface to, float scale, float ox, float oy)
    {
        var u = f.u; int n = Math.Min(100, f.prims.Count);
        u.view.x = scale; u.view.y = to.h; u.view.z = n; u.headC.x -= ox; u.headC.y -= oy;
        // Union of projected capsules and their flattened ground shadows, in pixels.
        // Smooth min never extends the union by more than the largest blend width.
        float x0 = to.w, y0 = to.h, x1 = 0, y1 = 0, blend = 0;
        float sx0=float.MaxValue, sy0=float.MaxValue, sx1=float.MinValue, sy1=float.MinValue;
        void Include(V4 p, float sx, float sy)
        {
            float r = p.w, shadow = .85f*r;
            x0 = Math.Min(x0, (p.x-r)*scale);
            x1 = Math.Max(x1, (p.x+r)*scale);
            y0 = Math.Min(y0, (p.y-r)*scale);
            y1 = Math.Max(y1, (p.y+r)*scale);
            sx0 = Math.Min(sx0, sx-shadow);
            sx1 = Math.Max(sx1, sx+shadow);
            sy0 = Math.Min(sy0, sy-shadow/2.1f);
            sy1 = Math.Max(sy1, sy+shadow/2.1f);
        }
        // Center and half extent. The extra margin keeps rounding in the conservative direction.
        static V4 Bounds(float ax, float ay, float bx, float by, float radius) =>
            new V4((ax+bx)*.5f, (ay+by)*.5f, Math.Abs(ax-bx)*.5f+radius+.02f, Math.Abs(ay-by)*.5f+radius+.02f);
        GpuPrim* pr = stackalloc GpuPrim[100];
        for (int i = 0; i < n; i++)
        {
            var q = f.prims[i];
            q.a.x -= ox; q.a.y -= oy; q.b.x -= ox; q.b.y -= oy; q.sh.x -= ox; q.sh.y -= oy; q.sh.z -= ox; q.sh.w -= oy; pr[i].shape = q;
            float radius = Math.Max(q.a.w, q.b.w);
            pr[i].bodyBox = Bounds(q.a.x, q.a.y, q.b.x, q.b.y, radius);
            pr[i].shadowBox = Bounds(q.sh.x, q.sh.y * 2.1f, q.sh.z, q.sh.w * 2.1f, radius * .85f);
            blend = Math.Max(blend, q.up.w);
            Include(q.a, q.sh.x, q.sh.y); Include(q.b, q.sh.z, q.sh.w);
        }
        // Shadow falloff 9 + smooth-min width 6. Round outwards.
        u.bounds = new V4(sx0-16, sy0-8, sx1+16, sy1+8);
        Target t; try { t = For(to.w, to.h); } catch (InvalidOperationException) { return false; }
        if (to.overlay) petTarget = t;
        var update = (delegate* unmanaged[Stdcall]<IntPtr, IntPtr, uint, IntPtr, void*, uint, uint, void>)Fn(ctx, 48);
        update(ctx, cbU, 0, IntPtr.Zero, &u, 0, 0); update(ctx, cbP, 0, IntPtr.Zero, pr, 0, 0);
        IntPtr rtv = t.rtv; IntPtr* cbs = stackalloc IntPtr[2]; cbs[0] = cbU; cbs[1] = cbP;
        // Keep derivative quads and the four AA sample positions unchanged.
        float pad = (blend + Math.Max(0, u.p1.y) + 3.5f)*scale + 2;
        int left = Math.Max(0,(int)Math.Floor(Math.Min(x0-pad,u.bounds.x*scale-2))) & ~1;
        int top = Math.Max(0,(int)Math.Floor(to.h-Math.Max(y1+pad,u.bounds.w*scale+2))) & ~1;
        int right = Math.Min(to.w,(int)Math.Ceiling(Math.Max(x1+pad,u.bounds.z*scale+2)));
        int bottom = Math.Min(to.h,(int)Math.Ceiling(to.h-Math.Min(y0-pad,u.bounds.y*scale-2)));
        var v = new Viewport { x=left, y=top, w=Math.Max(1,right-left), h=Math.Max(1,bottom-top), max=1 };
        var extent = Rectangle.Intersect(new Rectangle(0, 0, to.w, to.h), Rectangle.FromLTRB(left, top, right, bottom));
        // Include the old pose to erase its trail, even after switching from a sticker or GDI effects.
        // Initialize the entire DIB on first draw. Keep the old bounds intact if Map fails.
        var dirty = to.painted.IsEmpty ? new Rectangle(0, 0, to.w, to.h) :
            extent.IsEmpty ? to.painted : Rectangle.Union(to.painted, extent);
        V4 clear = default;
        ((delegate* unmanaged[Stdcall]<IntPtr,IntPtr,V4*,void>)Fn(ctx,50))(ctx,rtv,&clear);
        ((delegate* unmanaged[Stdcall]<IntPtr, uint, IntPtr*, IntPtr, void>)Fn(ctx, 33))(ctx, 1, &rtv, IntPtr.Zero);
        ((delegate* unmanaged[Stdcall]<IntPtr, uint, Viewport*, void>)Fn(ctx, 44))(ctx, 1, &v);
        ((delegate* unmanaged[Stdcall]<IntPtr, int, void>)Fn(ctx, 24))(ctx, 4);
        ((delegate* unmanaged[Stdcall]<IntPtr, IntPtr, IntPtr, uint, void>)Fn(ctx, 11))(ctx, vs, IntPtr.Zero, 0);
        ((delegate* unmanaged[Stdcall]<IntPtr, IntPtr, IntPtr, uint, void>)Fn(ctx, 9))(ctx, ps, IntPtr.Zero, 0);
        ((delegate* unmanaged[Stdcall]<IntPtr, uint, uint, IntPtr*, void>)Fn(ctx, 16))(ctx, 0, 2, cbs);
        ((delegate* unmanaged[Stdcall]<IntPtr, uint, uint, void>)Fn(ctx, 13))(ctx, 3, 0);
        // CopySubresourceRegion into the top-left of the staging texture.
        var box = new Box { left=dirty.Left, top=dirty.Top, right=dirty.Right, bottom=dirty.Bottom, back=1 };
        ((delegate* unmanaged[Stdcall]<IntPtr, IntPtr, uint, uint, uint, uint, IntPtr, uint, Box*, void>)Fn(ctx, 46))
            (ctx, t.staging, 0, 0, 0, 0, t.tex, 0, &box);
        Mapped m;
        if (((delegate* unmanaged[Stdcall]<IntPtr, IntPtr, uint, int, uint, Mapped*, int>)Fn(ctx, 14))(ctx, t.staging, 0, 1, 0, &m) < 0) return false;
        int rowBytes = dirty.Width * 4;
        byte* dst = (byte*)to.bits + (dirty.Top * to.w + dirty.Left) * 4;
        for (int y = 0; y < dirty.Height; y++)
            System.Buffer.MemoryCopy((byte*)m.data + y * m.row, dst + y * to.w * 4, rowBytes, rowBytes);
        to.painted = extent;
        ((delegate* unmanaged[Stdcall]<IntPtr, IntPtr, uint, void>)Fn(ctx, 15))(ctx, t.staging, 0);
        return true;
    }
}
