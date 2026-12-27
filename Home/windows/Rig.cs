using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using static M;

[StructLayout(LayoutKind.Sequential)]
struct Prim             // one rounded bone, already projected to the screen
{
    public V4 a, b;     // x, y, depth, radius
    public V4 sh;       // shadow end points on the ground
    public V4 up;       // "back of the cat" direction in view space, w = blend softness
    public V4 info;     // part, t0, t1, which ear (1 or -1)
}
[StructLayout(LayoutKind.Sequential)]
struct Uniforms
{
    public V4 view, headC, headF, headL, headU, fur, fur2, eye, pupil, outline, line, inner, acc;
    public V4 p1;       // pattern, outline width, eye mode, eye open
    public V4 p2;       // mouth, spinner (-1 = none), nose, eye size
    public V4 bounds;
    public V4 p3;       // shadow alpha, pupil size, animal, portrait shader
}
enum Part { body = 0, neck, head, foreleg, forelow, hindleg, hindlow, paw, ear, tail, acc, white, muzzle }

sealed class RigFrame
{
    public List<Prim> prims = new List<Prim>(80);
    public Uniforms u;
    public V2 head, earTop, paw;
    public List<V2[]> bones = new List<V2[]>();
}

/// Canvas: 240 x 220 units, ground point of the cat at (120, 58), y up.
sealed class Rig
{
    public const float CanvasW = 240, CanvasH = 220, OriginX = 120, OriginY = 58;
    const float camS = 0.42f, camC = 0.9075f;       // camera looks down about 25 degrees
    public static V2 ProjectGround(float x, float y) => new V2(x, y * camS);

    readonly RigFrame o;
    readonly bool debugBones;
    readonly Pose pose; readonly float ch, sh, cx, sx, cy, sy; readonly bool rolling;
    V3 F, L, U; float hs;

    Rig(Pose p, float heading, RigFrame target, bool bones)
    {
        debugBones = bones;
        o = target ?? new RigFrame();
        o.prims.Clear(); o.bones.Clear();
        pose = p; ch = cos(heading); sh = sin(heading); cx = cos(p.rollX); sx = sin(p.rollX); cy = cos(p.rollY); sy = sin(p.rollY);
        rolling = abs(p.rollX) > 0.01f || abs(p.rollY) > 0.01f;
    }
    V3 Rot(V3 v) { if (!rolling) return v; var a = new V3(v.x * cy + v.z * sy, v.y, -v.x * sy + v.z * cy); return new V3(a.x, a.y * cx - a.z * sx, a.y * sx + a.z * cx); }
    V3 World(V3 q)
    {
        const float pivot = 23;
        q.z -= pivot; q = Rot(q); q.z += pivot;
        q.x *= 1 - pose.squash * 0.5f; q.y *= 1 - pose.squash * 0.5f; q.z = q.z * (1 + pose.squash) + pose.lift;
        return new V3(q.x * ch - q.y * sh, q.x * sh + q.y * ch, q.z);
    }
    V3 ViewDir(V3 d) { var q = Rot(d); var w = new V3(q.x * ch - q.y * sh, q.x * sh + q.y * ch, q.z); return new V3(w.x, w.y * camS + w.z * camC, -w.y * camC + w.z * camS); }
    static V3 Proj(V3 w) => new V3(w.x + OriginX, w.y * camS + w.z * camC + OriginY, -w.y * camC + w.z * camS);
    static V2 Ground(V3 w) => new V2(w.x + w.z * 0.24f + OriginX, (w.y - w.z * 0.02f) * camS + OriginY - 1);
    V2 Flat(V3 p) { var q = Proj(World(p)); return new V2(q.x, q.y); }
    V3 H(float f, float l, float u) => pose.head + (F * f + L * l + U * u) * hs;

    void Add(V3 a, float ra, V3 b, float rb, Part part, float k, V3? up = null, float t0 = 0, float t1 = 1, float side = 0)
    {
        V3 wa = World(a), wb = World(b); V2 ga = Ground(wa), gb = Ground(wb);
        o.prims.Add(new Prim { a = new V4(Proj(wa), ra), b = new V4(Proj(wb), rb), sh = new V4(ga.x, ga.y, gb.x, gb.y), up = new V4(ViewDir(up ?? new V3(0, 0, 1)), k), info = new V4((float)part, t0, t1, side) });
    }
    void Leg(V3 root, V3 paw, bool front, bool heavy)
    {
        float width = heavy ? 1.48f : 1;
        var knee = V3.Mix(root, paw, 0.52f) + new V3(front ? -2 : 4, 0, 0); var foot = paw + new V3(3.2f, 0, 0);
        Add(root, (front ? 8 : 9.4f) * width, knee, 6.7f * width, front ? Part.foreleg : Part.hindleg, 6, t1: 0.5f);
        Add(knee, 6.7f * width, paw, 6 * width, front ? Part.forelow : Part.hindlow, 4, t0: 0.5f);
        Add(paw, 6.2f * width, foot, 6 * width, Part.paw, 2, side: root.y);
        if (heavy)
        {
            // Rounded, fur-covered toes.
            for (int i = -1; i <= 1; i++)
                Add(foot, 5, foot + new V3(6 - abs(i), i * 5, -2), 4.1f, Part.paw, 1.5f, side: root.y);
        }
        if (debugBones) o.bones.Add(new[] { Flat(root), Flat(knee), Flat(paw), Flat(foot) });
    }

    const float LyutsikExtension = 13;

    public static V2 LyutsikOffset(Style s, float heading)
    {
        // The standard tap spans 33 units from hip to chest. Add the longer stride and swing.
        float extra = LyutsikExtension * s.bodyLength + 16.5f * (s.bodyLength - 1) + 4;
        return ProjectGround(cos(heading) * extra, sin(heading) * extra);
    }

    public static Pose LyutsikPose(Pose p, Act act, float t, float toyShow)
    {
        // Extend before the normal length adjustment. Fold up to sleep or reach a toy.
        float stand = smooth((p.hip.z - 17) / 10) * (1 - p.tuck) * (1 - toyShow);
        float extra = LyutsikExtension * stand;
        p.hip.x -= extra; p.hl.x -= extra; p.hr.x -= extra;
        p.chest.x += extra; p.fl.x += extra; p.fr.x += extra;
        p.head += new V3(extra + 7 * stand, 0, -4 * stand);
        if (act != Act.leftPaw && act != Act.rightPaw && act != Act.bothPaws) return p;
        // Wind up wide, then drive the paw down and let the shoulders take the weight.
        float lift = smooth(t / .055f) * (1 - smooth((t - .07f) / .046f));
        float hit = smooth((t - .08f) / .048f) * (1 - smooth((t - .17f) / .13f));
        var swing = new V3(11 * lift + 3 * hit, 8 * lift, 10 * lift);
        if (act != Act.rightPaw) p.fl += swing;
        swing.y = -swing.y;
        if (act != Act.leftPaw) p.fr += swing;
        p.chest.z += 2 * lift - 3 * hit;
        p.head.x -= 5 * hit;
        p.headPitch += .08f * lift - .16f * hit;
        p.squash -= .055f * hit;
        return p;
    }

    public static RigFrame Build(Pose pose, Style s, float heading, EyeMode eyes, float spinner, float time, float shadow = 1, RigFrame target = null, bool bones = true)
    {
        // Work on a pose copy. Move each limb with its joint and keep the paws on the ground.
        if (s.bodyLength != 1 && s.animal != Animal.picture)
        {
            var delta = (pose.chest - pose.hip) * (s.bodyLength - 1);
            var offset = new V3(delta.x * .5f, delta.y * .5f, 0);
            var front = offset + new V3(0, 0, delta.z * .65f);
            pose.hip -= offset;
            pose.hl -= offset; pose.hr -= offset;
            pose.chest += front; pose.head += front;
            pose.fl += offset; pose.fr += offset;
        }
        if (s.IsLyutsik)
        {
            // Give the broad torso room when sitting or lying, without lifting the feet or tail.
            float rise = max(0, pose.hipR * s.chub - pose.hip.z) * (1 - pose.tuck);
            pose.hip.z += rise;
            pose.tailBase.z -= rise;
            // Carry the heavy tail out to the side, retaining the curled resting poses.
            float raised = smooth(pose.tailUp) * (1 - pose.tuck);
            pose.tailUp -= .54f * raised;
            pose.tailSide += .72f * raised;
            pose.tailSideCurl += .058f * raised;
            pose.fl.y *= 1.53f; pose.fr.y *= 1.53f;
            pose.hl.y *= 1.65f; pose.hr.y *= 1.65f;
        }
        return new Rig(pose, heading, target, bones).Run(s, eyes, spinner, time, shadow);
    }

    RigFrame Run(Style s, EyeMode eyes, float spinner, float time, float shadow)
    {
        bool cat=s.portrait==1 && s.animal==Animal.cat;
        bool dog=s.portrait==2 && s.animal==Animal.dog;
        bool lyutsik = s.IsLyutsik;
        // Torso
        var axis = (pose.chest - pose.hip).Unit;
        var dorsal = (new V3(-axis.z, 0, axis.x) + new V3(0, 0, 0.001f)).Unit;
        float hr = pose.hipR * s.chub, cr = pose.chestR * s.chub;
        if(dog){hr*=1.08f;cr*=1.14f;}
        if (lyutsik) { hr *= 1.27f; cr *= 1.24f; }
        Add(pose.hip, hr, pose.chest, cr, Part.body, 0, dorsal);
        if (lyutsik)
        {
            // Low, rounded belly between the legs. Fold it in when the cat curls up.
            var drop = new V3(0, 0, min(4, max(0, pose.hip.z - hr)) * (1 - pose.tuck));
            Add(V3.Mix(pose.hip, pose.chest, .32f) - drop, hr, V3.Mix(pose.hip, pose.chest, .65f) - drop, cr,
                Part.body, 6, dorsal, .32f, .65f);
            // Tufts along the flanks and under the belly follow the spine as it bends.
            float tuft = max(0, s.fluff - 1);
            for (int j = 0; j < 5; j++)
            {
                float t = .25f + .12f * j, r = hr + (cr - hr) * t;
                var middle = V3.Mix(pose.hip, pose.chest, t) - drop;
                for (int d = -1; d <= 1; d += 2)
                {
                    var outwards = new V3(0, d * .87f, -.49f);
                    Add(middle + outwards * (r - 5), 5, middle + outwards * (r + 1.6f * tuft) - axis * 5, .65f,
                        Part.body, 2, dorsal, t, t);
                }
                Add(middle - dorsal * (r - 5), 5, middle - dorsal * (r + 1.5f * tuft) - axis * 5, .6f, Part.body, 2, dorsal, t, t);
            }
        }

        // Head frame
        float cyaw = cos(pose.headYaw), syaw = sin(pose.headYaw), cp = cos(pose.headPitch), sp = sin(pose.headPitch), cr2 = cos(pose.headRoll), sr = sin(pose.headRoll);
        F = new V3(cyaw * cp, syaw * cp, sp); V3 L0 = new V3(-syaw, cyaw, 0), U0 = V3.Cross(F, L0);
        L = L0 * cr2 + U0 * sr; U = U0 * cr2 - L0 * sr; hs = s.head * 1.1f;
        var neckEnd = V3.Mix(pose.chest, pose.head, 0.6f);
        Add(pose.chest, cr * 0.92f, neckEnd, 13 * hs, Part.neck, 9, dorsal);
        float R = 19 * hs;
        Add(H(-1.5f, 0, 2), 18 * hs, H(3, 0, -3), 16 * hs, Part.head, 8, U);
        if (lyutsik)
        {
            // Broad cheeks with a pair of short whisker pads.
            for (int d = -1; d <= 1; d += 2)
            {
                Add(H(-1, d * 9, 0), 11 * hs, H(6, d * 10, -5), 10 * hs, Part.head, 5, U);
                Add(H(12, d * 4, -7), 7 * hs, H(15, d * 3, -8), 5 * hs, Part.muzzle, 3, U);
                for (int j = 0; j < 3; j++)
                {
                    float y = 19 + 2 * s.fluff - j * 1.7f;
                    Add(H(0, d * (14 - j), 1 - 4 * j), 6 * hs, H(-4, d * y, -3 - 6 * j), .8f, Part.head, 2, U);
                }
            }
        }
        bool fox = s.animal == Animal.fox;
        if(dog){
            Add(H(-3,0,.5f),17.5f*hs,H(5,0,-2.5f),15.5f*hs,Part.head,5,U);
            Add(H(6,0,-5),10.5f*hs,H(16.8f,0,-6.2f),7.8f*hs,Part.muzzle,5.5f,U);
            Add(H(11,0,-9.2f),6.8f*hs,H(16.2f,0,-9.2f),6.0f*hs,Part.muzzle,3,U);
            foreach(float d in new[]{-1f,1f}){
                Add(H(-4,d*10,-3),9*hs,H(-6,d*18.5f,-6),2,Part.head,3.5f,U);
                Add(H(-6,d*10,-6),7*hs,H(-7,d*16.5f,-11),2,Part.head,3.5f,U);
            }
        }
        else if (fox || s.animal == Animal.dog) Add(H(8, 0, -6), 10 * hs, H(fox ? 23 : 19, 0, -7), (fox ? 3.2f : 7) * hs, Part.muzzle, 5, U);
        if (s.animal == Animal.bear) Add(H(8, 0, -6), 9 * hs, H(15, 0, -6), 7 * hs, Part.muzzle, 3, U);

        if(cat){
            foreach(float d in new[]{-1f,1f}){
                Add(H(-2.5f,d*11.5f,.5f),8.5f,H(-5,d*17.5f,-3.5f),6.2f,Part.neck,7,U,.1f,.45f,d);
                Add(H(-3,d*11,-5.5f),9,H(-4.5f,d*16,-11.5f),6.8f,Part.neck,7,U,.35f,.75f,d);
                Add(H(-1,d*7.5f,-10.5f),9.5f,H(1.5f,d*7,-19.5f),5.6f,Part.neck,6.5f,U,0,1,d);
            }
            Add(H(3.5f,0,-11),10,H(4,0,-20),6,Part.neck,6.5f,U,0,1);
        }
        // Ears
        float e = s.ears, back = pose.earBack;
        foreach (float side in new[] { 1f, -1f })
        {
            if (s.animal == Animal.bunny)
            {
                float flop = 0.12f + back * 0.7f;
                V3 mid = H(-3 - 18 * flop, side * 9, 12 + 22 * e), tip = H(-4 - 46 * flop, side * (11 + 6 * flop), 10 + 46 * e * (1 - flop * 0.5f));
                Add(H(-1, side * 7, 11), 6, mid, 7.2f, Part.ear, 5, F, 0, 0.5f, side);
                Add(mid, 7.2f, tip, 3.6f, Part.ear, 3, F, 0.5f, 1, side);
            }
            else if (s.animal == Animal.bear) Add(H(-2, side * 12, 12), 7 * e, H(-3 - 4 * back, side * 14, 17), 7 * e, Part.ear, 2, F, side: side);
            else if(dog){
                float high=e*(1-.46f*pose.tuck)*(1-.24f*back);
                bool fold=side>0;
                V3 mid=H(-3,side*14,10+(fold?8:11)*high);
                var tip=H(-5-7*back,side*(fold?17:15),10+(fold?13:18)*high);
                Add(H(-2,side*11,8),10,mid,8.1f,Part.ear,4,F,0,.58f,side);
                Add(mid,8.1f,tip,fold?6:4,Part.ear,3,F,.58f,1,side);
                if(fold)Add(tip+F*3,5.9f,tip+F*11+L*6-U*7,2.4f,Part.ear,2,F*(-1f),.9f,1,side);
            }
            else if (s.animal == Animal.dog)
            {
                Add(H(-2, side * 13, 12), 6, H(-3 - 6 * back, side * 20, 6), 7.5f * e, Part.ear, 3, F, t1: 0.5f, side: side);
                Add(H(-3 - 6 * back, side * 20, 6), 7.5f * e, H(-2 - 12 * back, side * 21, 6 - 15 * e), 6 * e, Part.ear, 2, F, t0: 0.5f, side: side);
            }
            else
            {   // Two bones, wide in the middle, for a leaf shape instead of a spike.
                float tall = (24 - 6 * back) * e * (1 - pose.tuck * 0.55f);
                float spread = lyutsik ? 4 : 0;
                V3 mid = H(-2.5f - 4 * back, side * (11 + spread * .6f + 2 * back), 9 + tall * 0.5f), tip = H(-4 - 11 * back, side * (13 + spread + 6 * back), 9 + tall);
                Add(H(-2, side * 9, 7), 10.5f, mid, 6.9f, Part.ear, 6, F, 0, 0.5f, side);
                if(cat) Add(tip,1.9f,tip+U*6+L*(side*2)-F*2,.25f,Part.ear,1,F,.95f,1,side);
                Add(mid, 6.9f, tip, 1.5f + pose.tuck * 3, Part.ear, 5, F, 0.5f, 1, side);
            }
        }

        float fore = lyutsik ? 13 : 6, hind = lyutsik ? 15 : 7;
        Leg(pose.chest + new V3(0, fore, -3), pose.fl, true, lyutsik); Leg(pose.chest + new V3(0, -fore, -3), pose.fr, true, lyutsik);
        Leg(pose.hip + new V3(-1, hind, -3), pose.hl, false, lyutsik); Leg(pose.hip + new V3(-1, -hind, -3), pose.hr, false, lyutsik);

        // Tail
        var tp = pose.hip + pose.tailBase; float el = pose.tailUp, sd = pose.tailSide;
        var tail = debugBones ? new List<V2>(20) { Flat(pose.hip), Flat(tp) } : null;
        if (s.animal == Animal.bunny || s.animal == Animal.bear)
        {
            var n = pose.hip + new V3(-hr * 0.95f, 0, 4);
            Add(n, 7 * s.tail, n + new V3(-1, 0, 1), 7 * s.tail, s.animal == Animal.bunny ? Part.white : Part.tail, 1);
        }
        else
        {
            const int n = 18; float seg = 60 * s.tail * (1 - pose.tuck * 0.55f) / n;
            if(dog){el=.51f+pose.tailUp*.20f;sd*=.48f;seg*=1.08f;}
            float Rad(float t) => lyutsik ? 6.2f + 2.5f * (s.fluff - 1) - 1.85f * t + .55f * sin(31.416f * t)
                : dog ? 4.6f+5.6f*(s.fluff-1)*sin(PI*t)-2.5f*t*t : cat ? (5f+(s.fluff-1)*5.3f*sin(.26f+t*2.7f)) : 5.2f - 2.2f * t + (s.fluff - 1) * 4.2f * sin(PI * min(1, 0.12f + t * 0.86f)) + (t == 0 ? 0.8f : 0);
            for (int i = 0; i < n; i++)
            {
                var q = tp + new V3(-cos(el) * cos(sd), cos(el) * sin(sd), sin(el)) * seg;
                if (!rolling) q.z = max(q.z, 4.5f);
                float t0 = (float)i / n, t1 = (float)(i + 1) / n;
                Add(tp, Rad(t0), q, Rad(t1), Part.tail, i == 0 ? 7 : 1.5f, new V3(-1, 0, 0), t0, t1);
                if((cat || dog) && i>=4 && i<17 && i%3==1){
                    var tangent=(q-tp).Unit;
                    var across=new V3(sin(el)*cos(sd),-sin(el)*sin(sd),cos(el));
                    foreach(float side in new[]{-1f,1f}){
                        var fan=across*(Rad(t1)*side);
                        Add(tp+fan*.53f,Rad(t1)*.52f,q+fan*1.14f+tangent*(dog?7:4),.65f,Part.tail,3,new V3(-1,0,0),t0,t1);
                    }
                }
                tp = q; tail?.Add(Flat(q));
                // Curls more towards the tip, with a slow wave running down it.
                float w = (float)i / (n - 1), share = 7f / n * (0.55f + 0.9f * w);
                if(dog){el+=.193f;sd+=.028f*sin(time*5-w*2);continue;}
                el += pose.tailCurl * 1.16f * share; sd += (pose.tailSideCurl + pose.tailWave * sin(time * 3.2f - w * 3.4f)) * share;
            }
        }

        // Accessories
        if (s.accessory == Accessory.collar || s.accessory == Accessory.bow)
        {
            V3 n = V3.Mix(pose.chest, pose.head, 0.42f), f = (pose.head - pose.chest).Unit, fw = (new V3(f.z, 0, -f.x) + new V3(0.001f, 0, 0)).Unit;
            float r = 12.6f * max(s.chub, hs); var prev = n + fw * (r * 0.9f);
            for (int i = 1; i <= 10; i++) { float a = i / 10f * 2 * PI; var q = n + (fw * (cos(a) * 0.9f) + new V3(0, 1, 0) * sin(a)) * r; Add(prev, 2.6f, q, 2.6f, Part.acc, 0); prev = q; }
            var c = n + fw * (r + 2.5f) - f;
            if (s.accessory == Accessory.collar) Add(c - f * 2.5f, 4, c - f * 3, 4, Part.white, 0);
            else
            {
                foreach (float y in new[] { 1f, -1f }) Add(c + new V3(0, y, 0), 1.6f, c + new V3(0, y * 8.5f, 0) + f * 0.5f, 5, Part.acc, 0);
                Add(c + fw * 2, 2.6f, c + fw * 2, 2.5f, Part.white, 0);
            }
        }
        else if (s.accessory == Accessory.santa)
        {
            float tilt = sin(time * 2) * 2; var prev = H(1, 12.5f, 14.5f);
            for (int i = 1; i <= 10; i++) { float a = i / 10f * 2 * PI; var q = H(1 + 10 * -sin(a), 12.5f * cos(a), 14.5f); Add(prev, 3.6f, q, 3.6f, Part.white, 0); prev = q; }
            Add(H(0, 0, 17), 11.5f, H(-5, 4, 33), 5.5f, Part.acc, 0);
            Add(H(-5, 4, 33), 5.5f, H(-12, 14 + tilt, 34), 2.6f, Part.acc, 1);
            Add(H(-13, 18 + tilt, 30), 4.8f, H(-13, 18 + tilt, 30.1f), 4.8f, Part.white, 0);
        }

        // Face frame, colours and switches for the shader
        var hc = Proj(World(H(1.2f, 0, 0))); var fur = Style.Vec(s.fur); float lum = fur.x * 0.3f + fur.y * 0.59f + fur.z * 0.11f;
        float Line(float x) => lum < 0.25f ? x + (1 - x) * 0.26f : x * 0.72f;
        o.u.headC = new V4(hc, R); o.u.headF = new V4(ViewDir(F), 0); o.u.headL = new V4(ViewDir(L), 0); o.u.headU = new V4(ViewDir(U), 0);
        o.u.fur = fur; o.u.fur2 = Style.Vec(s.fur2); o.u.eye = Style.Vec(s.eye); o.u.pupil = Style.Vec(s.pupil);
        o.u.outline = Style.Vec(s.outline); o.u.inner = Style.Vec(s.inner); o.u.acc = Style.Vec(s.accessoryColor);
        o.u.line = new V4(Line(fur.x), Line(fur.y), Line(fur.z), 1);
        o.u.p1 = new V4((int)s.pattern, 3.4f * s.outlineWidth, (int)eyes, pose.eyeOpen);
        o.u.p2 = new V4(pose.mouth, spinner, s.nose ? 1 : 0, s.eyeSize);
        o.u.p3 = new V4(0.17f * shadow, s.pupilSize, (int)s.animal, cat?2:dog?3:lyutsik?4:0);
        o.u.view.z = o.prims.Count; o.u.view.w = time;
        o.head = new V2(hc.x, hc.y); o.earTop = new V2(hc.x, max(Flat(H(-4, 13, 38)).y, Flat(H(-4, -13, 38)).y));
        o.paw = Flat(V3.Mix(pose.fl, pose.fr, clamp01((pose.fr.x - pose.fl.x) / 12 + 0.5f)) + new V3(5, 0, -4));
        if (!debugBones) return o;
        o.bones.Add(tail.ToArray());
        o.bones.Add(new[] { Flat(pose.hip), Flat(V3.Mix(pose.hip, pose.chest, 0.5f)), Flat(pose.chest), Flat(neckEnd), Flat(pose.head) });
        o.bones.Add(new[] { Flat(pose.head), Flat(H(-2, 9, 14)), Flat(H(-4, 13, 36)) }); o.bones.Add(new[] { Flat(pose.head), Flat(H(-2, -9, 14)), Flat(H(-4, -13, 36)) });
        return o;
    }
}
