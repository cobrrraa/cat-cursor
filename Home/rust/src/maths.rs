use std::ops::{Add, AddAssign, Mul, Sub, SubAssign};
use std::sync::Mutex;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

impl V2 {
    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl V3 {
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn length(self) -> f32 {
        ((self.x * self.x + self.y * self.y + self.z * self.z) as f64).sqrt() as f32
    }

    #[inline]
    pub fn unit(self) -> Self {
        self * (1.0 / self.length())
    }

    #[inline]
    pub fn cross(a: Self, b: Self) -> Self {
        Self::new(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    }

    #[inline]
    pub fn mix(a: Self, b: Self, t: f32) -> Self {
        a + (b - a) * t
    }
}

impl Add for V3 {
    type Output = Self;
    #[inline]
    fn add(self, b: Self) -> Self {
        Self::new(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}

impl AddAssign for V3 {
    #[inline]
    fn add_assign(&mut self, b: Self) {
        self.x += b.x;
        self.y += b.y;
        self.z += b.z;
    }
}

impl Sub for V3 {
    type Output = Self;
    #[inline]
    fn sub(self, b: Self) -> Self {
        Self::new(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}

impl SubAssign for V3 {
    #[inline]
    fn sub_assign(&mut self, b: Self) {
        self.x -= b.x;
        self.y -= b.y;
        self.z -= b.z;
    }
}

impl Mul<f32> for V3 {
    type Output = Self;
    #[inline]
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k, self.z * k)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl V4 {
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    #[inline]
    pub const fn from_v3(v: V3, w: f32) -> Self {
        Self {
            x: v.x,
            y: v.y,
            z: v.z,
            w,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P2 {
    pub x: f64,
    pub y: f64,
}

impl P2 {
    #[inline]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

pub const PI: f32 = std::f64::consts::PI as f32;

/// Match C# `(float)Math.Sin(a)` (computed in f64 then cast to f32) for bit-exact parity.
#[inline]
pub fn sin(a: f32) -> f32 {
    (a as f64).sin() as f32
}

#[inline]
pub fn cos(a: f32) -> f32 {
    (a as f64).cos() as f32
}

#[inline]
pub fn abs(a: f32) -> f32 {
    a.abs()
}

#[inline]
pub fn max(a: f32, b: f32) -> f32 {
    if a >= b { a } else { b }
}

#[inline]
pub fn min(a: f32, b: f32) -> f32 {
    if a <= b { a } else { b }
}

#[inline]
pub fn clamp(x: f32, a: f32, b: f32) -> f32 {
    max(a, min(b, x))
}

#[inline]
pub fn clamp01(x: f32) -> f32 {
    clamp(x, 0.0, 1.0)
}

#[inline]
pub fn smooth(x: f32) -> f32 {
    let t = clamp01(x);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn frac(x: f32) -> f32 {
    x - (x as f64).floor() as f32
}

#[inline]
pub fn wrap_angle(a: f32) -> f32 {
    let mut x = a % (2.0 * PI);
    if x > PI {
        x -= 2.0 * PI;
    }
    if x < -PI {
        x += 2.0 * PI;
    }
    x
}

#[inline]
pub fn hypot_f32(a: f32, b: f32) -> f32 {
    ((a * a + b * b) as f64).sqrt() as f32
}

#[inline]
pub fn hypot_f64(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}

static RNG_STATE: Mutex<u64> = Mutex::new(0x9E3779B97F4A7C15);

pub fn rand_f64() -> f64 {
    let mut state = RNG_STATE.lock().unwrap();
    if *state == 0x9E3779B97F4A7C15 {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1);
        *state = seed ^ 0x517CC1B727220A95;
        if *state == 0 {
            *state = 1;
        }
    }
    // xorshift64*
    let mut x = *state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    let v = x.wrapping_mul(0x2545F4914F6CDD1D);
    ((v >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

pub fn random(a: f64, b: f64) -> f64 {
    a + (b - a) * rand_f64()
}
