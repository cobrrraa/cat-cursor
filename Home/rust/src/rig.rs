use crate::maths::{abs, clamp01, cos, max, min, sin, smooth, PI, V2, V3, V4};
use crate::pose::{Act, EyeMode, Pose};
use crate::style::{Accessory, Animal, Style};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Prim {
    pub a: V4,
    pub b: V4,
    pub sh: V4,
    pub up: V4,
    pub info: V4,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Uniforms {
    pub view: V4,
    pub head_c: V4,
    pub head_f: V4,
    pub head_l: V4,
    pub head_u: V4,
    pub fur: V4,
    pub fur2: V4,
    pub eye: V4,
    pub pupil: V4,
    pub outline: V4,
    pub line: V4,
    pub inner: V4,
    pub acc: V4,
    pub p1: V4,
    pub p2: V4,
    pub bounds: V4,
    pub p3: V4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Part {
    Body = 0,
    Neck = 1,
    Head = 2,
    Foreleg = 3,
    Forelow = 4,
    Hindleg = 5,
    Hindlow = 6,
    Paw = 7,
    Ear = 8,
    Tail = 9,
    Acc = 10,
    White = 11,
    Muzzle = 12,
}

pub struct RigFrame {
    pub prims: Vec<Prim>,
    pub u: Uniforms,
    pub head: V2,
    pub ear_top: V2,
    pub paw: V2,
    pub bones: Vec<Vec<V2>>,
}

impl Default for RigFrame {
    fn default() -> Self {
        Self::new()
    }
}

impl RigFrame {
    pub fn new() -> Self {
        Self {
            prims: Vec::with_capacity(100),
            u: Uniforms::default(),
            head: V2::default(),
            ear_top: V2::default(),
            paw: V2::default(),
            bones: Vec::new(),
        }
    }
}

pub struct Rig<'a> {
    o: &'a mut RigFrame,
    debug_bones: bool,
    pose: Pose,
    ch: f32,
    sh: f32,
    cx: f32,
    sx: f32,
    cy: f32,
    sy: f32,
    rolling: bool,
    f_dir: V3,
    l_dir: V3,
    u_dir: V3,
    hs: f32,
}

impl<'a> Rig<'a> {
    pub const CANVAS_W: f32 = 240.0;
    pub const CANVAS_H: f32 = 220.0;
    pub const ORIGIN_X: f32 = 120.0;
    pub const ORIGIN_Y: f32 = 58.0;
    const CAM_S: f32 = 0.42;
    const CAM_C: f32 = 0.9075;
    const LYUTSIK_EXTENSION: f32 = 13.0;

    #[inline]
    pub fn project_ground(x: f32, y: f32) -> V2 {
        V2::new(x, y * Self::CAM_S)
    }

    pub fn lyutsik_offset(s: &Style, heading: f32) -> V2 {
        let extra = Self::LYUTSIK_EXTENSION * s.body_length + 16.5 * (s.body_length - 1.0) + 4.0;
        Self::project_ground(cos(heading) * extra, sin(heading) * extra)
    }

    pub fn lyutsik_pose(mut p: Pose, act: Act, t: f32, toy_show: f32) -> Pose {
        let stand = smooth((p.hip.z - 17.0) / 10.0) * (1.0 - p.tuck) * (1.0 - toy_show);
        let extra = Self::LYUTSIK_EXTENSION * stand;
        p.hip.x -= extra;
        p.hl.x -= extra;
        p.hr.x -= extra;
        p.chest.x += extra;
        p.fl.x += extra;
        p.fr.x += extra;
        p.head += V3::new(extra + 7.0 * stand, 0.0, -4.0 * stand);
        if !matches!(act, Act::LeftPaw | Act::RightPaw | Act::BothPaws) {
            return p;
        }
        let lift = smooth(t / 0.055) * (1.0 - smooth((t - 0.07) / 0.046));
        let hit = smooth((t - 0.08) / 0.048) * (1.0 - smooth((t - 0.17) / 0.13));
        let mut swing = V3::new(11.0 * lift + 3.0 * hit, 8.0 * lift, 10.0 * lift);
        if act != Act::RightPaw {
            p.fl += swing;
        }
        swing.y = -swing.y;
        if act != Act::LeftPaw {
            p.fr += swing;
        }
        p.chest.z += 2.0 * lift - 3.0 * hit;
        p.head.x -= 5.0 * hit;
        p.head_pitch += 0.08 * lift - 0.16 * hit;
        p.squash -= 0.055 * hit;
        p
    }

    pub fn build(
        mut pose: Pose,
        s: &Style,
        heading: f32,
        eyes: EyeMode,
        spinner: f32,
        time: f32,
        shadow: f32,
        target: &'a mut RigFrame,
        bones: bool,
    ) {
        if s.body_length != 1.0 && s.animal != Animal::Picture {
            let delta = (pose.chest - pose.hip) * (s.body_length - 1.0);
            let offset = V3::new(delta.x * 0.5, delta.y * 0.5, 0.0);
            let front = offset + V3::new(0.0, 0.0, delta.z * 0.65);
            pose.hip -= offset;
            pose.hl -= offset;
            pose.hr -= offset;
            pose.chest += front;
            pose.head += front;
            pose.fl += offset;
            pose.fr += offset;
        }
        if s.is_lyutsik() {
            let rise = max(0.0, pose.hip_r * s.chub - pose.hip.z) * (1.0 - pose.tuck);
            pose.hip.z += rise;
            pose.tail_base.z -= rise;
            let raised = smooth(pose.tail_up) * (1.0 - pose.tuck);
            pose.tail_up -= 0.54 * raised;
            pose.tail_side += 0.72 * raised;
            pose.tail_side_curl += 0.058 * raised;
            pose.fl.y *= 1.53;
            pose.fr.y *= 1.53;
            pose.hl.y *= 1.65;
            pose.hr.y *= 1.65;
        }
        target.prims.clear();
        target.bones.clear();
        let mut rig = Rig {
            o: target,
            debug_bones: bones,
            pose,
            ch: cos(heading),
            sh: sin(heading),
            cx: cos(pose.roll_x),
            sx: sin(pose.roll_x),
            cy: cos(pose.roll_y),
            sy: sin(pose.roll_y),
            rolling: abs(pose.roll_x) > 0.01 || abs(pose.roll_y) > 0.01,
            f_dir: V3::default(),
            l_dir: V3::default(),
            u_dir: V3::default(),
            hs: 1.0,
        };
        rig.run(s, eyes, spinner, time, shadow);
    }

    #[inline]
    fn rot(&self, v: V3) -> V3 {
        if !self.rolling {
            return v;
        }
        let a = V3::new(
            v.x * self.cy + v.z * self.sy,
            v.y,
            -v.x * self.sy + v.z * self.cy,
        );
        V3::new(
            a.x,
            a.y * self.cx - a.z * self.sx,
            a.y * self.sx + a.z * self.cx,
        )
    }

    #[inline]
    fn world(&self, mut q: V3) -> V3 {
        const PIVOT: f32 = 23.0;
        q.z -= PIVOT;
        q = self.rot(q);
        q.z += PIVOT;
        q.x *= 1.0 - self.pose.squash * 0.5;
        q.y *= 1.0 - self.pose.squash * 0.5;
        q.z = q.z * (1.0 + self.pose.squash) + self.pose.lift;
        V3::new(
            q.x * self.ch - q.y * self.sh,
            q.x * self.sh + q.y * self.ch,
            q.z,
        )
    }

    #[inline]
    fn view_dir(&self, d: V3) -> V3 {
        let q = self.rot(d);
        let w = V3::new(
            q.x * self.ch - q.y * self.sh,
            q.x * self.sh + q.y * self.ch,
            q.z,
        );
        V3::new(
            w.x,
            w.y * Self::CAM_S + w.z * Self::CAM_C,
            -w.y * Self::CAM_C + w.z * Self::CAM_S,
        )
    }

    #[inline]
    fn proj(w: V3) -> V3 {
        V3::new(
            w.x + Self::ORIGIN_X,
            w.y * Self::CAM_S + w.z * Self::CAM_C + Self::ORIGIN_Y,
            -w.y * Self::CAM_C + w.z * Self::CAM_S,
        )
    }

    #[inline]
    fn ground(w: V3) -> V2 {
        V2::new(
            w.x + w.z * 0.24 + Self::ORIGIN_X,
            (w.y - w.z * 0.02) * Self::CAM_S + Self::ORIGIN_Y - 1.0,
        )
    }

    #[inline]
    fn flat(&self, p: V3) -> V2 {
        let q = Self::proj(self.world(p));
        V2::new(q.x, q.y)
    }

    #[inline]
    fn h(&self, f: f32, l: f32, u: f32) -> V3 {
        self.pose.head + (self.f_dir * f + self.l_dir * l + self.u_dir * u) * self.hs
    }

    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        a: V3,
        ra: f32,
        b: V3,
        rb: f32,
        part: Part,
        k: f32,
        up: Option<V3>,
        t0: f32,
        t1: f32,
        side: f32,
    ) {
        let wa = self.world(a);
        let wb = self.world(b);
        let ga = Self::ground(wa);
        let gb = Self::ground(wb);
        self.o.prims.push(Prim {
            a: V4::from_v3(Self::proj(wa), ra),
            b: V4::from_v3(Self::proj(wb), rb),
            sh: V4::new(ga.x, ga.y, gb.x, gb.y),
            up: V4::from_v3(self.view_dir(up.unwrap_or(V3::new(0.0, 0.0, 1.0))), k),
            info: V4::new((part as i32) as f32, t0, t1, side),
        });
    }

    fn leg(&mut self, root: V3, paw: V3, front: bool, heavy: bool) {
        let width = if heavy { 1.48 } else { 1.0 };
        let knee = V3::mix(root, paw, 0.52) + V3::new(if front { -2.0 } else { 4.0 }, 0.0, 0.0);
        let foot = paw + V3::new(3.2, 0.0, 0.0);
        self.add(
            root,
            (if front { 8.0 } else { 9.4 }) * width,
            knee,
            6.7 * width,
            if front { Part::Foreleg } else { Part::Hindleg },
            6.0,
            None,
            0.0,
            0.5,
            0.0,
        );
        self.add(
            knee,
            6.7 * width,
            paw,
            6.0 * width,
            if front { Part::Forelow } else { Part::Hindlow },
            4.0,
            None,
            0.5,
            1.0,
            0.0,
        );
        self.add(paw, 6.2 * width, foot, 6.0 * width, Part::Paw, 2.0, None, 0.0, 1.0, root.y);
        if heavy {
            for i in -1..=1 {
                self.add(
                    foot,
                    5.0,
                    foot + V3::new(6.0 - abs(i as f32), i as f32 * 5.0, -2.0),
                    4.1,
                    Part::Paw,
                    1.5,
                    None,
                    0.0,
                    1.0,
                    root.y,
                );
            }
        }
        if self.debug_bones {
            let b = vec![self.flat(root), self.flat(knee), self.flat(paw), self.flat(foot)];
            self.o.bones.push(b);
        }
    }

    fn run(&mut self, s: &Style, eyes: EyeMode, spinner: f32, time: f32, shadow: f32) {
        let cat = s.portrait == 1 && s.animal == Animal::Cat;
        let dog = s.portrait == 2 && s.animal == Animal::Dog;
        let lyutsik = s.is_lyutsik();

        let axis = (self.pose.chest - self.pose.hip).unit();
        let dorsal = (V3::new(-axis.z, 0.0, axis.x) + V3::new(0.0, 0.0, 0.001)).unit();
        let mut hr = self.pose.hip_r * s.chub;
        let mut cr = self.pose.chest_r * s.chub;
        if dog {
            hr *= 1.08;
            cr *= 1.14;
        }
        if lyutsik {
            hr *= 1.27;
            cr *= 1.24;
        }
        self.add(self.pose.hip, hr, self.pose.chest, cr, Part::Body, 0.0, Some(dorsal), 0.0, 1.0, 0.0);
        if lyutsik {
            let drop = V3::new(0.0, 0.0, min(4.0, max(0.0, self.pose.hip.z - hr)) * (1.0 - self.pose.tuck));
            self.add(
                V3::mix(self.pose.hip, self.pose.chest, 0.32) - drop,
                hr,
                V3::mix(self.pose.hip, self.pose.chest, 0.65) - drop,
                cr,
                Part::Body,
                6.0,
                Some(dorsal),
                0.32,
                0.65,
                0.0,
            );
            let tuft = max(0.0, s.fluff - 1.0);
            for j in 0..5 {
                let t = 0.25 + 0.12 * j as f32;
                let r = hr + (cr - hr) * t;
                let middle = V3::mix(self.pose.hip, self.pose.chest, t) - drop;
                for d in [-1.0f32, 1.0f32] {
                    let outwards = V3::new(0.0, d * 0.87, -0.49);
                    self.add(
                        middle + outwards * (r - 5.0),
                        5.0,
                        middle + outwards * (r + 1.6 * tuft) - axis * 5.0,
                        0.65,
                        Part::Body,
                        2.0,
                        Some(dorsal),
                        t,
                        t,
                        0.0,
                    );
                }
                self.add(
                    middle - dorsal * (r - 5.0),
                    5.0,
                    middle - dorsal * (r + 1.5 * tuft) - axis * 5.0,
                    0.6,
                    Part::Body,
                    2.0,
                    Some(dorsal),
                    t,
                    t,
                    0.0,
                );
            }
        }

        // Head frame
        let cyaw = cos(self.pose.head_yaw);
        let syaw = sin(self.pose.head_yaw);
        let cp = cos(self.pose.head_pitch);
        let sp = sin(self.pose.head_pitch);
        let cr2 = cos(self.pose.head_roll);
        let sr = sin(self.pose.head_roll);
        self.f_dir = V3::new(cyaw * cp, syaw * cp, sp);
        let l0 = V3::new(-syaw, cyaw, 0.0);
        let u0 = V3::cross(self.f_dir, l0);
        self.l_dir = l0 * cr2 + u0 * sr;
        self.u_dir = u0 * cr2 - l0 * sr;
        self.hs = s.head * 1.1;

        let neck_end = V3::mix(self.pose.chest, self.pose.head, 0.6);
        self.add(self.pose.chest, cr * 0.92, neck_end, 13.0 * self.hs, Part::Neck, 9.0, Some(dorsal), 0.0, 1.0, 0.0);
        let big_r = 19.0 * self.hs;
        let u_dir = self.u_dir;
        self.add(self.h(-1.5, 0.0, 2.0), 18.0 * self.hs, self.h(3.0, 0.0, -3.0), 16.0 * self.hs, Part::Head, 8.0, Some(u_dir), 0.0, 1.0, 0.0);

        if lyutsik {
            for d in [-1.0f32, 1.0f32] {
                self.add(self.h(-1.0, d * 9.0, 0.0), 11.0 * self.hs, self.h(6.0, d * 10.0, -5.0), 10.0 * self.hs, Part::Head, 5.0, Some(u_dir), 0.0, 1.0, 0.0);
                self.add(self.h(12.0, d * 4.0, -7.0), 7.0 * self.hs, self.h(15.0, d * 3.0, -8.0), 5.0 * self.hs, Part::Muzzle, 3.0, Some(u_dir), 0.0, 1.0, 0.0);
                for j in 0..3 {
                    let jf = j as f32;
                    let y = 19.0 + 2.0 * s.fluff - jf * 1.7;
                    self.add(self.h(0.0, d * (14.0 - jf), 1.0 - 4.0 * jf), 6.0 * self.hs, self.h(-4.0, d * y, -3.0 - 6.0 * jf), 0.8, Part::Head, 2.0, Some(u_dir), 0.0, 1.0, 0.0);
                }
            }
        }

        let fox = s.animal == Animal::Fox;
        if dog {
            self.add(self.h(-3.0, 0.0, 0.5), 17.5 * self.hs, self.h(5.0, 0.0, -2.5), 15.5 * self.hs, Part::Head, 5.0, Some(u_dir), 0.0, 1.0, 0.0);
            self.add(self.h(6.0, 0.0, -5.0), 10.5 * self.hs, self.h(16.8, 0.0, -6.2), 7.8 * self.hs, Part::Muzzle, 5.5, Some(u_dir), 0.0, 1.0, 0.0);
            self.add(self.h(11.0, 0.0, -9.2), 6.8 * self.hs, self.h(16.2, 0.0, -9.2), 6.0 * self.hs, Part::Muzzle, 3.0, Some(u_dir), 0.0, 1.0, 0.0);
            for d in [-1.0f32, 1.0f32] {
                self.add(self.h(-4.0, d * 10.0, -3.0), 9.0 * self.hs, self.h(-6.0, d * 18.5, -6.0), 2.0, Part::Head, 3.5, Some(u_dir), 0.0, 1.0, 0.0);
                self.add(self.h(-6.0, d * 10.0, -6.0), 7.0 * self.hs, self.h(-7.0, d * 16.5, -11.0), 2.0, Part::Head, 3.5, Some(u_dir), 0.0, 1.0, 0.0);
            }
        } else if fox || s.animal == Animal::Dog {
            self.add(
                self.h(8.0, 0.0, -6.0),
                10.0 * self.hs,
                self.h(if fox { 23.0 } else { 19.0 }, 0.0, -7.0),
                (if fox { 3.2 } else { 7.0 }) * self.hs,
                Part::Muzzle,
                5.0,
                Some(u_dir),
                0.0,
                1.0,
                0.0,
            );
        }
        if s.animal == Animal::Bear {
            self.add(self.h(8.0, 0.0, -6.0), 9.0 * self.hs, self.h(15.0, 0.0, -6.0), 7.0 * self.hs, Part::Muzzle, 3.0, Some(u_dir), 0.0, 1.0, 0.0);
        }

        if cat {
            for d in [-1.0f32, 1.0f32] {
                // Soft, rounded Maine Coon cheek fluff & mane sweeping gently down (no sharp spikes).
                self.add(self.h(-2.5, d * 11.5, 0.5), 8.5, self.h(-5.0, d * 17.5, -3.5), 6.2, Part::Neck, 7.0, Some(u_dir), 0.1, 0.45, d);
                self.add(self.h(-3.0, d * 11.0, -5.5), 9.0, self.h(-4.5, d * 16.0, -11.5), 6.8, Part::Neck, 7.0, Some(u_dir), 0.35, 0.75, d);
                self.add(self.h(-1.0, d * 7.5, -10.5), 9.5, self.h(1.5, d * 7.0, -19.5), 5.6, Part::Neck, 6.5, Some(u_dir), 0.0, 1.0, d);
            }
            self.add(self.h(3.5, 0.0, -11.0), 10.0, self.h(4.0, 0.0, -20.0), 6.0, Part::Neck, 6.5, Some(u_dir), 0.0, 1.0, 0.0);
        }

        // Ears
        let e = s.ears;
        let back = self.pose.ear_back;
        let f_dir = self.f_dir;
        let l_dir = self.l_dir;
        for side in [1.0f32, -1.0f32] {
            if s.animal == Animal::Bunny {
                let flop = 0.12 + back * 0.7;
                let mid = self.h(-3.0 - 18.0 * flop, side * 9.0, 12.0 + 22.0 * e);
                let tip = self.h(-4.0 - 46.0 * flop, side * (11.0 + 6.0 * flop), 10.0 + 46.0 * e * (1.0 - flop * 0.5));
                self.add(self.h(-1.0, side * 7.0, 11.0), 6.0, mid, 7.2, Part::Ear, 5.0, Some(f_dir), 0.0, 0.5, side);
                self.add(mid, 7.2, tip, 3.6, Part::Ear, 3.0, Some(f_dir), 0.5, 1.0, side);
            } else if s.animal == Animal::Bear {
                self.add(self.h(-2.0, side * 12.0, 12.0), 7.0 * e, self.h(-3.0 - 4.0 * back, side * 14.0, 17.0), 7.0 * e, Part::Ear, 2.0, Some(f_dir), 0.0, 1.0, side);
            } else if dog {
                let high = e * (1.0 - 0.46 * self.pose.tuck) * (1.0 - 0.24 * back);
                let fold = side > 0.0;
                let mid = self.h(-3.0, side * 14.0, 10.0 + (if fold { 8.0 } else { 11.0 }) * high);
                let tip = self.h(-5.0 - 7.0 * back, side * (if fold { 17.0 } else { 15.0 }), 10.0 + (if fold { 13.0 } else { 18.0 }) * high);
                self.add(self.h(-2.0, side * 11.0, 8.0), 10.0, mid, 8.1, Part::Ear, 4.0, Some(f_dir), 0.0, 0.58, side);
                self.add(mid, 8.1, tip, if fold { 6.0 } else { 4.0 }, Part::Ear, 3.0, Some(f_dir), 0.58, 1.0, side);
                if fold {
                    self.add(tip + f_dir * 3.0, 5.9, tip + f_dir * 11.0 + l_dir * 6.0 - u_dir * 7.0, 2.4, Part::Ear, 2.0, Some(f_dir * -1.0), 0.9, 1.0, side);
                }
            } else if s.animal == Animal::Dog {
                self.add(self.h(-2.0, side * 13.0, 12.0), 6.0, self.h(-3.0 - 6.0 * back, side * 20.0, 6.0), 7.5 * e, Part::Ear, 3.0, Some(f_dir), 0.0, 0.5, side);
                self.add(self.h(-3.0 - 6.0 * back, side * 20.0, 6.0), 7.5 * e, self.h(-2.0 - 12.0 * back, side * 21.0, 6.0 - 15.0 * e), 6.0 * e, Part::Ear, 2.0, Some(f_dir), 0.5, 1.0, side);
            } else {
                let tall = (24.0 - 6.0 * back) * e * (1.0 - self.pose.tuck * 0.55);
                let spread = if lyutsik { 4.0 } else { 0.0 };
                let mid = self.h(-2.5 - 4.0 * back, side * (11.0 + spread * 0.6 + 2.0 * back), 9.0 + tall * 0.5);
                let tip = self.h(-4.0 - 11.0 * back, side * (13.0 + spread + 6.0 * back), 9.0 + tall);
                self.add(self.h(-2.0, side * 9.0, 7.0), 10.5, mid, 6.9, Part::Ear, 6.0, Some(f_dir), 0.0, 0.5, side);
                if cat {
                    self.add(tip, 1.9, tip + u_dir * 6.0 + l_dir * (side * 2.0) - f_dir * 2.0, 0.25, Part::Ear, 1.0, Some(f_dir), 0.95, 1.0, side);
                }
                self.add(mid, 6.9, tip, 1.5 + self.pose.tuck * 3.0, Part::Ear, 5.0, Some(f_dir), 0.5, 1.0, side);
            }
        }

        let fore = if lyutsik { 13.0 } else { 6.0 };
        let hind = if lyutsik { 15.0 } else { 7.0 };
        self.leg(self.pose.chest + V3::new(0.0, fore, -3.0), self.pose.fl, true, lyutsik);
        self.leg(self.pose.chest + V3::new(0.0, -fore, -3.0), self.pose.fr, true, lyutsik);
        self.leg(self.pose.hip + V3::new(-1.0, hind, -3.0), self.pose.hl, false, lyutsik);
        self.leg(self.pose.hip + V3::new(-1.0, -hind, -3.0), self.pose.hr, false, lyutsik);

        // Tail
        let mut tp = self.pose.hip + self.pose.tail_base;
        let mut el = self.pose.tail_up;
        let mut sd = self.pose.tail_side;
        let mut tail_bones = if self.debug_bones {
            Some(vec![self.flat(self.pose.hip), self.flat(tp)])
        } else {
            None
        };
        if s.animal == Animal::Bunny || s.animal == Animal::Bear {
            let n = self.pose.hip + V3::new(-hr * 0.95, 0.0, 4.0);
            self.add(
                n,
                7.0 * s.tail,
                n + V3::new(-1.0, 0.0, 1.0),
                7.0 * s.tail,
                if s.animal == Animal::Bunny { Part::White } else { Part::Tail },
                1.0,
                None,
                0.0,
                1.0,
                0.0,
            );
        } else {
            const N: i32 = 18;
            let mut seg = 60.0 * s.tail * (1.0 - self.pose.tuck * 0.55) / N as f32;
            if dog {
                el = 0.51 + self.pose.tail_up * 0.20;
                sd *= 0.48;
                seg *= 1.08;
            }
            let rad = |t: f32| -> f32 {
                if lyutsik {
                    6.2 + 2.5 * (s.fluff - 1.0) - 1.85 * t + 0.55 * sin(31.416 * t)
                } else if dog {
                    4.6 + 5.6 * (s.fluff - 1.0) * sin(PI * t) - 2.5 * t * t
                } else if cat {
                    5.0 + (s.fluff - 1.0) * 5.3 * sin(0.26 + t * 2.7)
                } else {
                    5.2 - 2.2 * t
                        + (s.fluff - 1.0) * 4.2 * sin(PI * min(1.0, 0.12 + t * 0.86))
                        + if t == 0.0 { 0.8 } else { 0.0 }
                }
            };
            for i in 0..N {
                let mut q = tp + V3::new(-cos(el) * cos(sd), cos(el) * sin(sd), sin(el)) * seg;
                if !self.rolling {
                    q.z = max(q.z, 4.5);
                }
                let t0 = i as f32 / N as f32;
                let t1 = (i + 1) as f32 / N as f32;
                self.add(
                    tp,
                    rad(t0),
                    q,
                    rad(t1),
                    Part::Tail,
                    if i == 0 { 7.0 } else { 1.5 },
                    Some(V3::new(-1.0, 0.0, 0.0)),
                    t0,
                    t1,
                    0.0,
                );
                if (cat || dog) && i >= 4 && i < 17 && i % 3 == 1 {
                    let tangent = (q - tp).unit();
                    let across = V3::new(sin(el) * cos(sd), -sin(el) * sin(sd), cos(el));
                    for side in [-1.0f32, 1.0f32] {
                        let fan = across * (rad(t1) * side);
                        self.add(
                            tp + fan * 0.53,
                            rad(t1) * 0.52,
                            q + fan * 1.14 + tangent * (if dog { 7.0 } else { 4.0 }),
                            0.65,
                            Part::Tail,
                            3.0,
                            Some(V3::new(-1.0, 0.0, 0.0)),
                            t0,
                            t1,
                            0.0,
                        );
                    }
                }
                tp = q;
                if let Some(ref mut tb) = tail_bones {
                    tb.push(self.flat(q));
                }
                let w = i as f32 / (N - 1) as f32;
                let share = 7.0 / N as f32 * (0.55 + 0.9 * w);
                if dog {
                    el += 0.193;
                    sd += 0.028 * sin(time * 5.0 - w * 2.0);
                    continue;
                }
                el += self.pose.tail_curl * 1.16 * share;
                sd += (self.pose.tail_side_curl + self.pose.tail_wave * sin(time * 3.2 - w * 3.4)) * share;
            }
        }

        // Accessories
        if matches!(s.accessory, Accessory::Collar | Accessory::Bow) {
            let n = V3::mix(self.pose.chest, self.pose.head, 0.42);
            let f = (self.pose.head - self.pose.chest).unit();
            let fw = (V3::new(f.z, 0.0, -f.x) + V3::new(0.001, 0.0, 0.0)).unit();
            let r = 12.6 * max(s.chub, self.hs);
            let mut prev = n + fw * (r * 0.9);
            for i in 1..=10 {
                let a = i as f32 / 10.0 * 2.0 * PI;
                let q = n + (fw * (cos(a) * 0.9) + V3::new(0.0, 1.0, 0.0) * sin(a)) * r;
                self.add(prev, 2.6, q, 2.6, Part::Acc, 0.0, None, 0.0, 1.0, 0.0);
                prev = q;
            }
            let c = n + fw * (r + 2.5) - f;
            if s.accessory == Accessory::Collar {
                self.add(c - f * 2.5, 4.0, c - f * 3.0, 4.0, Part::White, 0.0, None, 0.0, 1.0, 0.0);
            } else {
                for y in [1.0f32, -1.0f32] {
                    self.add(c + V3::new(0.0, y, 0.0), 1.6, c + V3::new(0.0, y * 8.5, 0.0) + f * 0.5, 5.0, Part::Acc, 0.0, None, 0.0, 1.0, 0.0);
                }
                self.add(c + fw * 2.0, 2.6, c + fw * 2.0, 2.5, Part::White, 0.0, None, 0.0, 1.0, 0.0);
            }
        } else if s.accessory == Accessory::Santa {
            let tilt = sin(time * 2.0) * 2.0;
            let mut prev = self.h(1.0, 12.5, 14.5);
            for i in 1..=10 {
                let a = i as f32 / 10.0 * 2.0 * PI;
                let q = self.h(1.0 + 10.0 * -sin(a), 12.5 * cos(a), 14.5);
                self.add(prev, 3.6, q, 3.6, Part::White, 0.0, None, 0.0, 1.0, 0.0);
                prev = q;
            }
            self.add(self.h(0.0, 0.0, 17.0), 11.5, self.h(-5.0, 4.0, 33.0), 5.5, Part::Acc, 0.0, None, 0.0, 1.0, 0.0);
            self.add(self.h(-5.0, 4.0, 33.0), 5.5, self.h(-12.0, 14.0 + tilt, 34.0), 2.6, Part::Acc, 1.0, None, 0.0, 1.0, 0.0);
            self.add(self.h(-13.0, 18.0 + tilt, 30.0), 4.8, self.h(-13.0, 18.0 + tilt, 30.1), 4.8, Part::White, 0.0, None, 0.0, 1.0, 0.0);
        }

        // Uniforms
        let hc = Self::proj(self.world(self.h(1.2, 0.0, 0.0)));
        let fur = Style::vec(&s.fur);
        let lum = fur.x * 0.3 + fur.y * 0.59 + fur.z * 0.11;
        let line_fn = |x: f32| if lum < 0.25 { x + (1.0 - x) * 0.26 } else { x * 0.72 };
        let vf = self.view_dir(self.f_dir);
        let vl = self.view_dir(self.l_dir);
        let vu = self.view_dir(self.u_dir);
        let ear_top_y = max(self.flat(self.h(-4.0, 13.0, 38.0)).y, self.flat(self.h(-4.0, -13.0, 38.0)).y);
        let paw_pt = self.flat(
            V3::mix(self.pose.fl, self.pose.fr, clamp01((self.pose.fr.x - self.pose.fl.x) / 12.0 + 0.5))
                + V3::new(5.0, 0.0, -4.0),
        );

        let u = &mut self.o.u;
        u.head_c = V4::from_v3(hc, big_r);
        u.head_f = V4::from_v3(vf, 0.0);
        u.head_l = V4::from_v3(vl, 0.0);
        u.head_u = V4::from_v3(vu, 0.0);
        u.fur = fur;
        u.fur2 = Style::vec(&s.fur2);
        u.eye = Style::vec(&s.eye);
        u.pupil = Style::vec(&s.pupil);
        u.outline = Style::vec(&s.outline);
        u.inner = Style::vec(&s.inner);
        u.acc = Style::vec(&s.accessory_color);
        u.line = V4::new(line_fn(fur.x), line_fn(fur.y), line_fn(fur.z), 1.0);
        u.p1 = V4::new(
            (s.pattern as i32) as f32,
            3.4 * s.outline_width,
            (eyes as i32) as f32,
            self.pose.eye_open,
        );
        u.p2 = V4::new(self.pose.mouth, spinner, if s.nose { 1.0 } else { 0.0 }, s.eye_size);
        u.p3 = V4::new(
            0.17 * shadow,
            s.pupil_size,
            (s.animal as i32) as f32,
            if cat { 2.0 } else if dog { 3.0 } else if lyutsik { 4.0 } else { 0.0 },
        );
        u.view.z = self.o.prims.len() as f32;
        u.view.w = time;
        self.o.head = V2::new(hc.x, hc.y);
        self.o.ear_top = V2::new(hc.x, ear_top_y);
        self.o.paw = paw_pt;

        if self.debug_bones {
            if let Some(tb) = tail_bones {
                self.o.bones.push(tb);
            }
            let spine = vec![
                self.flat(self.pose.hip),
                self.flat(V3::mix(self.pose.hip, self.pose.chest, 0.5)),
                self.flat(self.pose.chest),
                self.flat(neck_end),
                self.flat(self.pose.head),
            ];
            let ear_l = vec![self.flat(self.pose.head), self.flat(self.h(-2.0, 9.0, 14.0)), self.flat(self.h(-4.0, 13.0, 36.0))];
            let ear_r = vec![self.flat(self.pose.head), self.flat(self.h(-2.0, -9.0, 14.0)), self.flat(self.h(-4.0, -13.0, 36.0))];
            self.o.bones.push(spine);
            self.o.bones.push(ear_l);
            self.o.bones.push(ear_r);
        }
    }
}
