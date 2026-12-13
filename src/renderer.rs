//! Physically-based Black Hole Framebuffer Renderer with Gravitationally Lensed Starfield,
//! Separable HDR Bloom, and Multi-Threaded Tile Support.

use crate::geodesic::{trace_geodesic, DiskSettings, RayFate, SCHWARZSCHILD_R};
use crate::math::{aces_to_srgb_u8, fbm3, noise3, Rgb, Vec3};

#[derive(Copy, Clone, Debug)]
pub struct CameraParams {
    pub distance: f64,
    pub inclination_rad: f64,
    pub azimuth_rad: f64,
    pub fov_deg: f64,
    pub time: f64,
    pub doppler_strength: f64,
    pub disk_intensity: f64,
    pub starfield_enabled: bool,
    pub bloom_enabled: bool,
    pub photon_ring_boost: f64,
}

impl Default for CameraParams {
    fn default() -> Self {
        Self {
            distance: 18.5,
            inclination_rad: 13.0_f64.to_radians(),
            azimuth_rad: 0.0,
            fov_deg: 46.0,
            time: 0.0,
            doppler_strength: 1.0,
            disk_intensity: 1.45,
            starfield_enabled: true,
            bloom_enabled: true,
            photon_ring_boost: 1.0,
        }
    }
}

struct CameraBasis {
    origin: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    tan_half_fov: f64,
}

impl CameraBasis {
    fn from_params(params: &CameraParams) -> Self {
        let dist = params.distance.clamp(4.2, 60.0);
        let inc = params.inclination_rad.clamp(-1.52, 1.52);
        let az = params.azimuth_rad;

        let origin = Vec3::new(
            dist * inc.cos() * az.sin(),
            dist * inc.sin(),
            dist * inc.cos() * az.cos(),
        );
        let forward = (-origin).normalize();
        let world_up = Vec3::new(0.0, 1.0, 0.0);
        let right = forward.cross(world_up).normalize();
        let up = right.cross(forward).normalize();
        let tan_half_fov = (params.fov_deg.clamp(18.0, 95.0) * 0.5).to_radians().tan();

        Self {
            origin,
            forward,
            right,
            up,
            tan_half_fov,
        }
    }

    #[inline]
    fn ray_dir(&self, ndc_x: f64, ndc_y: f64, aspect: f64) -> Vec3 {
        (self.forward
            + self.right * (ndc_x * aspect * self.tan_half_fov)
            + self.up * (ndc_y * self.tan_half_fov))
            .normalize()
    }
}

/// Procedural gravitationally-lensed deep-space background (Milky Way nebula + pinpoint stars).
fn sample_starfield(dir: Vec3) -> Rgb {
    // Tilted galactic plane coordinate
    let gal_y = dir.y * 0.82 + dir.x * 0.45 - dir.z * 0.35;
    let band = (-gal_y * gal_y * 11.0).exp();
    let neb_n = fbm3(dir.x * 4.5 + 3.1, dir.y * 4.5 - 1.7, dir.z * 4.5 + 0.8);
    let dust = (neb_n - 0.32).max(0.0) * band;

    let mut col = Rgb::new(
        (0.008 + 0.11 * dust) as f32,
        (0.011 + 0.14 * dust) as f32,
        (0.022 + 0.24 * dust) as f32,
    );

    // Multi-scale crisp lensed star lattice
    for &(scale, thresh, gain) in &[(42.0_f64, 0.84_f64, 1.9_f32), (88.0, 0.88, 1.25)] {
        let s = noise3(dir.x * scale, dir.y * scale, dir.z * scale);
        if s > thresh {
            let p = ((s - thresh) / (1.0 - thresh)).powf(5.5) as f32 * gain;
            let tint = noise3(dir.x * scale + 17.3, dir.y * scale - 9.1, dir.z * scale) as f32;
            let star_rgb = Rgb::new(0.78 + 0.28 * tint, 0.84 + 0.14 * tint, 1.0 - 0.25 * tint);
            col.add_scaled(star_rgb, p);
        }
    }
    col
}

/// Render a contiguous slice of scanlines `[y_start, y_end)` into linear HDR RGB floats (`3 * w * rows`).
pub fn render_hdr_rows(
    width: usize,
    height: usize,
    y_start: usize,
    y_end: usize,
    params: &CameraParams,
    out_hdr: &mut [f32],
) {
    let basis = CameraBasis::from_params(params);
    let aspect = (width as f64) / (height.max(1) as f64);
    let disk = DiskSettings {
        time: params.time,
        doppler_strength: params.doppler_strength,
        disk_intensity: params.disk_intensity,
        photon_ring_boost: params.photon_ring_boost,
    };
    let r_escape = (params.distance * 2.2).max(40.0);

    for (local_y, y) in (y_start..y_end).enumerate() {
        let ndc_y = 1.0 - 2.0 * ((y as f64) + 0.5) / (height as f64);
        let row_offset = local_y * width * 3;
        for x in 0..width {
            let ndc_x = 2.0 * ((x as f64) + 0.5) / (width as f64) - 1.0;
            let dir = basis.ray_dir(ndc_x, ndc_y, aspect);
            let tr = trace_geodesic(basis.origin, dir, &disk, SCHWARZSCHILD_R, 260, r_escape);

            let mut pixel = tr.disk_color;
            if let RayFate::Escaped { final_dir, .. } = tr.fate {
                if params.starfield_enabled {
                    let bg = sample_starfield(final_dir);
                    let trans = (1.0 - tr.disk_alpha).clamp(0.0, 1.0);
                    pixel.add_scaled(bg, trans);
                }
            }

            let idx = row_offset + x * 3;
            out_hdr[idx] = pixel.r;
            out_hdr[idx + 1] = pixel.g;
            out_hdr[idx + 2] = pixel.b;
        }
    }
}

/// Apply fast separable HDR bright-pass bloom and ACES Filmic tone mapping into RGBA8.
pub fn postprocess_hdr_to_rgba(
    width: usize,
    height: usize,
    hdr: &[f32],
    bloom_enabled: bool,
    rgba_out: &mut [u8],
) {
    let n = width * height;
    if !bloom_enabled || width < 8 || height < 8 {
        for (rgb, px) in hdr
            .as_chunks::<3>()
            .0
            .iter()
            .zip(rgba_out.as_chunks_mut::<4>().0.iter_mut())
        {
            px[0] = aces_to_srgb_u8(rgb[0]);
            px[1] = aces_to_srgb_u8(rgb[1]);
            px[2] = aces_to_srgb_u8(rgb[2]);
            px[3] = 255;
        }
        return;
    }

    // 1. Extract HDR bright glow above threshold 0.65
    let mut glow_a = vec![0.0_f32; n * 3];
    for (rgb, out) in hdr
        .as_chunks::<3>()
        .0
        .iter()
        .zip(glow_a.as_chunks_mut::<3>().0.iter_mut())
    {
        let (r, g, b) = (rgb[0], rgb[1], rgb[2]);
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        if lum > 0.65 {
            let excess = ((lum - 0.65) / lum).min(1.0);
            out[0] = r * excess;
            out[1] = g * excess;
            out[2] = b * excess;
        }
    }

    // 2. Two-pass separable box-Gaussian blur (radius scales modestly with resolution)
    let radius = ((width.min(height) / 64) as isize).clamp(2, 7);
    let mut glow_b = vec![0.0_f32; n * 3];
    let inv_k = 1.0 / (2 * radius + 1) as f32;

    // Horizontal pass
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let mut sr = 0.0_f32;
            let mut sg = 0.0_f32;
            let mut sb = 0.0_f32;
            for dx in -radius..=radius {
                let sx = (x as isize + dx).clamp(0, (width - 1) as isize) as usize;
                let idx = (row + sx) * 3;
                sr += glow_a[idx];
                sg += glow_a[idx + 1];
                sb += glow_a[idx + 2];
            }
            let out = (row + x) * 3;
            glow_b[out] = sr * inv_k;
            glow_b[out + 1] = sg * inv_k;
            glow_b[out + 2] = sb * inv_k;
        }
    }

    // Vertical pass + ACES composite
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let mut sr = 0.0_f32;
            let mut sg = 0.0_f32;
            let mut sb = 0.0_f32;
            for dy in -radius..=radius {
                let sy = (y as isize + dy).clamp(0, (height - 1) as isize) as usize;
                let idx = (sy * width + x) * 3;
                sr += glow_b[idx];
                sg += glow_b[idx + 1];
                sb += glow_b[idx + 2];
            }
            let idx = (row + x) * 3;
            let r = hdr[idx] + sr * inv_k * 0.52;
            let g = hdr[idx + 1] + sg * inv_k * 0.52;
            let b = hdr[idx + 2] + sb * inv_k * 0.52;

            let p = (row + x) * 4;
            rgba_out[p] = aces_to_srgb_u8(r);
            rgba_out[p + 1] = aces_to_srgb_u8(g);
            rgba_out[p + 2] = aces_to_srgb_u8(b);
            rgba_out[p + 3] = 255;
        }
    }
}

/// Reusable single-threaded renderer engine (ideal for WebAssembly and quick tests).
pub struct BlackHoleRenderer {
    width: usize,
    height: usize,
    hdr: Vec<f32>,
    rgba: Vec<u8>,
}

impl BlackHoleRenderer {
    pub fn new(width: usize, height: usize) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            hdr: vec![0.0; w * h * 3],
            rgba: vec![0; w * h * 4],
        }
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        let w = width.max(1);
        let h = height.max(1);
        if w != self.width || h != self.height {
            self.width = w;
            self.height = h;
            self.hdr.resize(w * h * 3, 0.0);
            self.rgba.resize(w * h * 4, 0);
        }
    }

    pub fn render(&mut self, params: &CameraParams) {
        render_hdr_rows(
            self.width,
            self.height,
            0,
            self.height,
            params,
            &mut self.hdr,
        );
        postprocess_hdr_to_rgba(
            self.width,
            self.height,
            &self.hdr,
            params.bloom_enabled,
            &mut self.rgba,
        );
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }
}
