//! Clean WebAssembly C-ABI Exports using explicit heap handles (`Box::into_raw`),
//! avoiding `static mut` completely for zero warnings on all modern Rust toolchains.

use std::ptr;

use crate::geodesic::sample_equatorial_geodesic;
use crate::renderer::{BlackHoleRenderer, CameraParams};

pub struct WasmEngine {
    renderer: BlackHoleRenderer,
    ray_scratch: Vec<f32>,
}

/// Allocate a new black-hole ray-tracing engine in WASM linear memory.
#[no_mangle]
pub extern "C" fn eh_create(width: u32, height: u32) -> *mut WasmEngine {
    let engine = WasmEngine {
        renderer: BlackHoleRenderer::new(width as usize, height as usize),
        ray_scratch: Vec::with_capacity(512),
    };
    Box::into_raw(Box::new(engine))
}

/// Resize the internal RGBA framebuffer.
///
/// # Safety
/// `ptr` must be null or a valid pointer previously returned by `eh_create`.
#[no_mangle]
pub unsafe extern "C" fn eh_resize(ptr: *mut WasmEngine, width: u32, height: u32) {
    if let Some(engine) = ptr.as_mut() {
        engine.renderer.resize(width as usize, height as usize);
    }
}

/// Render a full relativistic black-hole frame into the engine's linear RGBA buffer.
/// `flags`: bit 0 = starfield enabled, bit 1 = HDR bloom enabled, bit 2 = photon ring boost.
///
/// # Safety
/// `ptr` must be null or a valid pointer previously returned by `eh_create`.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn eh_render(
    ptr: *mut WasmEngine,
    distance: f32,
    inclination_rad: f32,
    azimuth_rad: f32,
    time: f32,
    doppler: f32,
    disk_intensity: f32,
    flags: u32,
) {
    if let Some(engine) = ptr.as_mut() {
        let params = CameraParams {
            distance: f64::from(distance),
            inclination_rad: f64::from(inclination_rad),
            azimuth_rad: f64::from(azimuth_rad),
            fov_deg: 46.0,
            time: f64::from(time),
            doppler_strength: f64::from(doppler),
            disk_intensity: f64::from(disk_intensity),
            starfield_enabled: (flags & 1) != 0,
            bloom_enabled: (flags & 2) != 0,
            photon_ring_boost: if (flags & 4) != 0 { 1.0 } else { 0.0 },
        };
        engine.renderer.render(&params);
    }
}

/// Pointer to the engine's `RGBA8` pixel buffer in linear memory.
///
/// # Safety
/// `ptr` must be null or a valid pointer previously returned by `eh_create`.
#[no_mangle]
pub unsafe extern "C" fn eh_pixels_ptr(ptr: *const WasmEngine) -> *const u8 {
    match ptr.as_ref() {
        Some(engine) => engine.renderer.rgba().as_ptr(),
        None => ptr::null(),
    }
}

/// Byte length (`width * height * 4`) of the engine's `RGBA8` pixel buffer.
///
/// # Safety
/// `ptr` must be null or a valid pointer previously returned by `eh_create`.
#[no_mangle]
pub unsafe extern "C" fn eh_pixels_len(ptr: *const WasmEngine) -> usize {
    match ptr.as_ref() {
        Some(engine) => engine.renderer.rgba().len(),
        None => 0,
    }
}

/// Trace an equatorial spacetime null geodesic at impact parameter `impact_b`
/// and store interleaved `[x0, z0, x1, z1, ...]` coordinates inside the engine's scratch buffer.
/// Returns the number of `(x, z)` points written.
///
/// # Safety
/// `ptr` must be null or a valid pointer previously returned by `eh_create`.
#[no_mangle]
pub unsafe extern "C" fn eh_trace_equatorial(
    ptr: *mut WasmEngine,
    impact_b: f32,
    max_points: usize,
) -> usize {
    let Some(engine) = ptr.as_mut() else {
        return 0;
    };
    let pts = sample_equatorial_geodesic(f64::from(impact_b), max_points.clamp(4, 256));
    engine.ray_scratch.clear();
    engine.ray_scratch.reserve(pts.len() * 2);
    for (x, z) in &pts {
        engine.ray_scratch.push(*x);
        engine.ray_scratch.push(*z);
    }
    pts.len()
}

/// Pointer to the interleaved `[x, z]` f32 scratch buffer filled by `eh_trace_equatorial`.
///
/// # Safety
/// `ptr` must be null or a valid pointer previously returned by `eh_create`.
#[no_mangle]
pub unsafe extern "C" fn eh_ray_ptr(ptr: *const WasmEngine) -> *const f32 {
    match ptr.as_ref() {
        Some(engine) => engine.ray_scratch.as_ptr(),
        None => ptr::null(),
    }
}

/// Free an engine handle previously allocated with `eh_create`.
///
/// # Safety
/// `ptr` must be null or a valid pointer returned by `eh_create` that has not already been freed.
#[no_mangle]
pub unsafe extern "C" fn eh_destroy(ptr: *mut WasmEngine) {
    if !ptr.is_null() {
        drop(Box::from_raw(ptr));
    }
}
