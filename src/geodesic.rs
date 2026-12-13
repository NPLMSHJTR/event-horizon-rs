//! General Relativity Schwarzschild Null Geodesic Integrator (RK4)
//!
//! In Schwarzschild spacetime (r_s = 2GM/c^2 = 1), null geodesics obey the exact
//! Binet orbital equation d^2u/dphi^2 + u = (3/2) r_s u^2 (u = 1/r), which in
//! 3D Cartesian coordinates yields the central acceleration:
//!
//!   d^2 r / dlambda^2 = -(3/2) * r_s * |L|^2 / r^5 * r,   where L = r x v is conserved.

use crate::math::{blackbody_rgb, fbm3, Rgb, Vec3};

pub const SCHWARZSCHILD_R: f64 = 1.0;
pub const PHOTON_SPHERE_R: f64 = 1.5 * SCHWARZSCHILD_R;
pub const DISK_INNER_R: f64 = 2.65 * SCHWARZSCHILD_R;
pub const DISK_OUTER_R: f64 = 9.8 * SCHWARZSCHILD_R;

/// Exact analytical critical impact parameter b_crit = (3 * sqrt(3) / 2) * r_s.
pub fn critical_impact_parameter(rs: f64) -> f64 {
    1.5 * 3.0_f64.sqrt() * rs
}

#[derive(Copy, Clone, Debug)]
pub enum RayFate {
    Captured,
    Escaped {
        final_dir: Vec3,
        min_radius: f64,
        deflection_rad: f64,
    },
}

#[derive(Copy, Clone, Debug)]
pub struct TraceResult {
    pub fate: RayFate,
    pub disk_color: Rgb,
    pub disk_alpha: f32,
    pub min_radius: f64,
    pub steps: u32,
}

#[derive(Copy, Clone, Debug)]
pub struct DiskSettings {
    pub time: f64,
    pub doppler_strength: f64,
    pub disk_intensity: f64,
    pub photon_ring_boost: f64,
}

impl Default for DiskSettings {
    fn default() -> Self {
        Self {
            time: 0.0,
            doppler_strength: 1.0,
            disk_intensity: 1.35,
            photon_ring_boost: 1.0,
        }
    }
}

#[inline]
fn geodesic_accel(pos: Vec3, h2: f64, rs: f64) -> Vec3 {
    let r2 = pos.len_sq();
    let r = r2.sqrt();
    let factor = -1.5 * rs * h2 / (r2 * r2 * r);
    pos * factor
}

#[inline]
fn rk4_step(pos: Vec3, vel: Vec3, h2: f64, rs: f64, dt: f64) -> (Vec3, Vec3) {
    let k1p = vel;
    let k1v = geodesic_accel(pos, h2, rs);

    let p2 = pos + k1p * (0.5 * dt);
    let v2 = vel + k1v * (0.5 * dt);
    let k2p = v2;
    let k2v = geodesic_accel(p2, h2, rs);

    let p3 = pos + k2p * (0.5 * dt);
    let v3 = vel + k2v * (0.5 * dt);
    let k3p = v3;
    let k3v = geodesic_accel(p3, h2, rs);

    let p4 = pos + k3p * dt;
    let v4 = vel + k3v * dt;
    let k4p = v4;
    let k4v = geodesic_accel(p4, h2, rs);

    let next_p = pos + (k1p + k2p * 2.0 + k3p * 2.0 + k4p) * (dt / 6.0);
    let next_v = vel + (k1v + k2v * 2.0 + k3v * 2.0 + k4v) * (dt / 6.0);
    (next_p, next_v)
}

/// Evaluate relativistic accretion disk emission + Doppler beaming + gravitational redshift
/// at equatorial intersection point `hit` for a photon traveling along `ray_dir`.
fn shade_accretion_hit(hit: Vec3, ray_dir: Vec3, disk: &DiskSettings) -> (Rgb, f32) {
    let r = (hit.x * hit.x + hit.z * hit.z).sqrt();
    if !(DISK_INNER_R..=DISK_OUTER_R).contains(&r) {
        return (Rgb::default(), 0.0);
    }

    // Smooth radial density profile with bright inner photon-edge & soft outer feathering
    let u = (r - DISK_INNER_R) / (DISK_OUTER_R - DISK_INNER_R);
    let inner_fade = ((r - DISK_INNER_R) / 0.42).clamp(0.0, 1.0);
    let outer_fade = ((DISK_OUTER_R - r) / 2.2).clamp(0.0, 1.0);
    let radial_profile = inner_fade * outer_fade * outer_fade * (1.0 / (0.35 + 1.45 * u));

    // Differential Keplerian shear spiral filaments (inner rings orbit faster: omega ~ r^(-3/2))
    let phi = hit.z.atan2(hit.x);
    let omega = 1.65 / (r * r.sqrt());
    let spiral_angle = phi + disk.time * omega + 3.4 * r.ln();
    let sx = spiral_angle.cos() * (0.9 + 0.35 * r);
    let sz = spiral_angle.sin() * (0.9 + 0.35 * r);

    let rings = 0.62 + 0.38 * (r * 4.8 + 1.6 * fbm3(sx * 0.55, r * 0.8, sz * 0.55)).sin();
    let turb = fbm3(sx * 0.9, r * 1.15 - disk.time * 0.15, sz * 0.9);
    let filament = (0.38 + 0.95 * turb * rings).clamp(0.12, 1.45);

    // Relativistic Keplerian tangential velocity (counter-clockwise in XZ plane: (-z/r, 0, x/r))
    let beta_mag = (0.5 * SCHWARZSCHILD_R / (r - SCHWARZSCHILD_R).max(0.25))
        .sqrt()
        .clamp(0.0, 0.72);
    let tangent = Vec3::new(-hit.z / r, 0.0, hit.x / r);
    let gamma = 1.0 / (1.0 - beta_mag * beta_mag).sqrt();

    // Ray travels from camera toward emitter, so photon emission direction toward camera is -ray_dir
    let emit_to_cam = (-ray_dir).normalize();
    let cos_theta = tangent.dot(emit_to_cam);

    // Gravitational redshift * relativistic Doppler shift factor g
    let grav_shift = (1.0 - SCHWARZSCHILD_R / r).max(0.05).sqrt();
    let doppler_raw = grav_shift / (gamma * (1.0 - beta_mag * cos_theta).max(0.18));
    let g = 1.0 + (doppler_raw - 1.0) * disk.doppler_strength.clamp(0.0, 1.6);

    // Effective observed temperature & I_obs ~ g^4 relativistic beaming
    let base_temp = 2400.0 + 6600.0 * (1.0 - u).powf(1.35);
    let obs_temp = (base_temp * g.clamp(0.42, 2.35)).clamp(1300.0, 17_500.0);
    let color = blackbody_rgb(obs_temp);

    let beaming = g.clamp(0.35, 2.2).powf(3.2);
    let luminance = (radial_profile * filament * beaming * disk.disk_intensity) as f32;
    let alpha = (radial_profile * (0.55 + 0.45 * turb)).clamp(0.0, 0.92) as f32;

    (color.scale(luminance), alpha)
}

/// Trace a single null geodesic from `origin` along unit vector `dir`.
pub fn trace_geodesic(
    origin: Vec3,
    dir: Vec3,
    disk: &DiskSettings,
    rs: f64,
    max_steps: u32,
    r_escape: f64,
) -> TraceResult {
    let dir_n = dir.normalize();
    let ang_mom = origin.cross(dir_n);
    let h2 = ang_mom.len_sq();

    let mut pos = origin;
    let mut vel = dir_n;
    let mut min_radius = pos.len();
    let mut accum = Rgb::default();
    let mut transmittance: f32 = 1.0;

    for step in 0..max_steps {
        let r = pos.len();
        if r < min_radius {
            min_radius = r;
        }
        if r <= rs * 1.005 {
            // Subtle warm photon-ring edge scatter right near the shadow limb
            return TraceResult {
                fate: RayFate::Captured,
                disk_color: accum,
                disk_alpha: 1.0 - transmittance,
                min_radius,
                steps: step,
            };
        }
        if r > r_escape && pos.dot(vel) > 0.0 {
            let final_dir = vel.normalize();
            let cos_def = dir_n.dot(final_dir).clamp(-1.0, 1.0);
            let deflection_rad = cos_def.acos();

            // Subtle Einstein photon-sphere glow for grazing rays passing just outside 1.5 r_s
            if disk.photon_ring_boost > 0.0 && min_radius < 2.25 * rs {
                let prox = ((2.25 * rs - min_radius) / (0.75 * rs)).clamp(0.0, 1.0);
                let ring_glow = (prox * prox * prox * 0.45 * disk.photon_ring_boost) as f32;
                accum.add_scaled(Rgb::new(1.0, 0.84, 0.62), ring_glow * transmittance);
            }

            return TraceResult {
                fate: RayFate::Escaped {
                    final_dir,
                    min_radius,
                    deflection_rad,
                },
                disk_color: accum,
                disk_alpha: 1.0 - transmittance,
                min_radius,
                steps: step,
            };
        }

        // Adaptive step size: fine resolution near photon sphere & disk, larger strides far out
        let mut dt = (0.055 * r).clamp(0.018, 0.55);
        if pos.y.abs() < 0.75 && r < DISK_OUTER_R + 1.0 {
            dt = dt.min(0.11);
        }

        let (next_pos, next_vel) = rk4_step(pos, vel, h2, rs, dt);

        // Exact interpolated equatorial plane (y = 0) crossing test
        if (pos.y > 0.0 && next_pos.y <= 0.0) || (pos.y < 0.0 && next_pos.y >= 0.0) {
            let denom = pos.y - next_pos.y;
            if denom.abs() > 1e-12 {
                let frac = (pos.y / denom).clamp(0.0, 1.0);
                let hit = pos.lerp(next_pos, frac);
                let hit_dir = vel.lerp(next_vel, frac);
                let (emit, alpha) = shade_accretion_hit(hit, hit_dir, disk);
                if alpha > 0.0 {
                    accum.add_scaled(emit, transmittance);
                    transmittance *= (1.0 - alpha * 0.78).max(0.08);
                }
            }
        }

        pos = next_pos;
        vel = next_vel;
    }

    let final_dir = vel.normalize();
    let deflection_rad = dir_n.dot(final_dir).clamp(-1.0, 1.0).acos();
    TraceResult {
        fate: RayFate::Escaped {
            final_dir,
            min_radius,
            deflection_rad,
        },
        disk_color: accum,
        disk_alpha: 1.0 - transmittance,
        min_radius,
        steps: max_steps,
    }
}

/// Trace an equatorial 2D null geodesic launched from (-14, 0, impact_b) along +X
/// and collect `(x, z)` sample points for the interactive spacetime bending diagram.
pub fn sample_equatorial_geodesic(impact_b: f64, max_points: usize) -> Vec<(f32, f32)> {
    let origin = Vec3::new(-14.0, 0.0, impact_b);
    let dir = Vec3::new(1.0, 0.0, 0.0);
    let h2 = origin.cross(dir).len_sq();

    let mut pts = Vec::with_capacity(max_points);
    let mut pos = origin;
    let mut vel = dir;
    pts.push((pos.x as f32, pos.z as f32));

    for _ in 1..max_points {
        let r = pos.len();
        if r <= SCHWARZSCHILD_R * 1.02 || r > 18.0 {
            break;
        }
        let dt = (0.07 * r).clamp(0.03, 0.35);
        let (np, nv) = rk4_step(pos, vel, h2, SCHWARZSCHILD_R, dt);
        pos = np;
        vel = nv;
        pts.push((pos.x as f32, pos.z as f32));
    }
    pts
}
