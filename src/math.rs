//! Fast inline 3D vector algebra, procedural plasma FBM noise, blackbody radiation,
//! and ACES filmic tone mapping.

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    #[inline]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub fn dot(self, rhs: Self) -> f64 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    #[inline]
    pub fn cross(self, rhs: Self) -> Self {
        Self {
            x: self.y * rhs.z - self.z * rhs.y,
            y: self.z * rhs.x - self.x * rhs.z,
            z: self.x * rhs.y - self.y * rhs.x,
        }
    }

    #[inline]
    pub fn len_sq(self) -> f64 {
        self.dot(self)
    }

    #[inline]
    pub fn len(self) -> f64 {
        self.len_sq().sqrt()
    }

    #[inline]
    pub fn normalize(self) -> Self {
        let l = self.len();
        if l > 1e-15 {
            self * (1.0 / l)
        } else {
            Self::default()
        }
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f64) -> Self {
        self + (other - self) * t
    }
}

impl Add for Vec3 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Self;
    #[inline]
    fn mul(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
}

impl Neg for Vec3 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y, -self.z)
    }
}

#[derive(Copy, Clone, Debug, Default)]
pub struct Rgb {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Rgb {
    #[inline]
    pub const fn new(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b }
    }

    #[inline]
    pub fn add_scaled(&mut self, other: Self, scale: f32) {
        self.r += other.r * scale;
        self.g += other.g * scale;
        self.b += other.b * scale;
    }

    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.r * s, self.g * s, self.b * s)
    }
}

#[inline]
fn hash3(ix: i32, iy: i32, iz: i32) -> f64 {
    let mut n = (ix.wrapping_mul(374_761_393))
        .wrapping_add(iy.wrapping_mul(668_265_263))
        .wrapping_add(iz.wrapping_mul(2_147_483_647));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    let u = (n ^ (n >> 16)) as u32;
    f64::from(u) * (1.0 / 4_294_967_296.0)
}

#[inline]
fn smoothstep(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// Smooth 3D value noise in [0, 1].
pub fn noise3(x: f64, y: f64, z: f64) -> f64 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let fx = smoothstep(x - f64::from(ix));
    let fy = smoothstep(y - f64::from(iy));
    let fz = smoothstep(z - f64::from(iz));

    let c000 = hash3(ix, iy, iz);
    let c100 = hash3(ix + 1, iy, iz);
    let c010 = hash3(ix, iy + 1, iz);
    let c110 = hash3(ix + 1, iy + 1, iz);
    let c001 = hash3(ix, iy, iz + 1);
    let c101 = hash3(ix + 1, iy, iz + 1);
    let c011 = hash3(ix, iy + 1, iz + 1);
    let c111 = hash3(ix + 1, iy + 1, iz + 1);

    let x00 = c000 + (c100 - c000) * fx;
    let x10 = c010 + (c110 - c010) * fx;
    let x01 = c001 + (c101 - c001) * fx;
    let x11 = c011 + (c111 - c011) * fx;

    let y0 = x00 + (x10 - x00) * fy;
    let y1 = x01 + (x11 - x01) * fy;

    y0 + (y1 - y0) * fz
}

/// 4-octave fractal Brownian motion for swirling accretion plasma filaments.
pub fn fbm3(x: f64, y: f64, z: f64) -> f64 {
    let mut sum = 0.0;
    let mut amp = 0.52;
    let mut freq = 1.0;
    for _ in 0..4 {
        sum += amp * noise3(x * freq, y * freq, z * freq);
        freq *= 2.05;
        amp *= 0.48;
    }
    sum
}

/// Approximate Planckian blackbody RGB tint for temperature in Kelvin (1200K .. 18000K).
pub fn blackbody_rgb(temp_kelvin: f64) -> Rgb {
    let t = (temp_kelvin.clamp(1200.0, 18_000.0) / 100.0) as f32;
    let r = if t <= 66.0 {
        1.0
    } else {
        (1.292_936 * (t - 60.0).powf(-0.133_205)).clamp(0.0, 1.0)
    };
    let g = if t <= 66.0 {
        (0.390_082 * t.ln() - 0.631_841).clamp(0.0, 1.0)
    } else {
        (1.129_891 * (t - 60.0).powf(-0.075_515)).clamp(0.0, 1.0)
    };
    let b = if t >= 66.0 {
        1.0
    } else if t <= 19.0 {
        0.0
    } else {
        (0.543_207 * (t - 10.0).ln() - 1.196_254).clamp(0.0, 1.0)
    };
    Rgb::new(r, g, b)
}

/// ACES Filmic tone mapping curve (Narkowicz 2015) + sRGB gamma encoding.
#[inline]
pub fn aces_to_srgb_u8(val: f32) -> u8 {
    let x = val.max(0.0);
    let mapped = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let clamped = mapped.clamp(0.0, 1.0);
    let srgb = if clamped <= 0.003_130_8 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}
