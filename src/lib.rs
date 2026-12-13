//! `event-horizon-rs` — Pure-Rust Schwarzschild Black Hole Relativistic Ray-Tracer.

pub mod geodesic;
pub mod math;
pub mod png;
pub mod renderer;
pub mod wasm_api;

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use crate::geodesic::{
        critical_impact_parameter, sample_equatorial_geodesic, trace_geodesic, DiskSettings,
        RayFate, PHOTON_SPHERE_R, SCHWARZSCHILD_R,
    };
    use crate::math::Vec3;
    use crate::png::encode_rgba_png;
    use crate::renderer::{BlackHoleRenderer, CameraParams};
    use crate::wasm_api::{
        eh_create, eh_destroy, eh_pixels_len, eh_pixels_ptr, eh_ray_ptr, eh_render,
        eh_trace_equatorial,
    };

    #[test]
    fn critical_impact_parameter_brackets_capture_and_escape() {
        let b_crit = critical_impact_parameter(SCHWARZSCHILD_R);
        assert!((b_crit - 2.598_076_211_353_316).abs() < 1e-12);

        let disk = DiskSettings::default();
        let captured = trace_geodesic(
            Vec3::new(-80.0, 0.0, b_crit - 0.02),
            Vec3::new(1.0, 0.0, 0.0),
            &disk,
            SCHWARZSCHILD_R,
            1200,
            100.0,
        );
        assert!(matches!(captured.fate, RayFate::Captured));

        let escaped = trace_geodesic(
            Vec3::new(-80.0, 0.0, b_crit + 0.02),
            Vec3::new(1.0, 0.0, 0.0),
            &disk,
            SCHWARZSCHILD_R,
            1200,
            100.0,
        );
        assert!(matches!(escaped.fate, RayFate::Escaped { .. }));
    }

    #[test]
    fn weak_field_einstein_gravitational_lensing_deflection_matches_gr() {
        let b = 20.0;
        let disk = DiskSettings::default();
        let res = trace_geodesic(
            Vec3::new(-180.0, 0.0, b),
            Vec3::new(1.0, 0.0, 0.0),
            &disk,
            SCHWARZSCHILD_R,
            2400,
            200.0,
        );
        let RayFate::Escaped { deflection_rad, .. } = res.fate else {
            panic!("weak-field ray at b=20 r_s must escape");
        };
        // Exact 2nd-order post-Newtonian Einstein deflection: 2*r_s/b + (15*pi/16)*(r_s/b)^2
        let expected = 2.0 / b + (15.0 * PI / 16.0) / (b * b);
        let rel_err = (deflection_rad - expected).abs() / expected;
        assert!(
            rel_err < 0.015,
            "deflection {deflection_rad} vs Einstein {expected} (rel_err={rel_err})"
        );
    }

    #[test]
    fn photon_sphere_tangential_ray_stays_at_1_5_rs() {
        let disk = DiskSettings {
            disk_intensity: 0.0,
            ..DiskSettings::default()
        };
        // Launching tangentially at r = 1.5 r_s hovers at the unstable photon sphere
        let res = trace_geodesic(
            Vec3::new(PHOTON_SPHERE_R, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            &disk,
            SCHWARZSCHILD_R,
            40,
            50.0,
        );
        assert!(
            (res.min_radius - PHOTON_SPHERE_R).abs() < 1e-3,
            "photon sphere min_r drifted to {}",
            res.min_radius
        );
    }

    #[test]
    fn doppler_beaming_makes_approaching_side_brighter_than_receding_side() {
        let mut renderer = BlackHoleRenderer::new(64, 36);
        let params = CameraParams {
            distance: 16.0,
            inclination_rad: 14.0_f64.to_radians(),
            doppler_strength: 1.2,
            starfield_enabled: false,
            bloom_enabled: false,
            ..CameraParams::default()
        };
        renderer.render(&params);
        let rgba = renderer.rgba();

        let mut left_sum: u64 = 0;
        let mut right_sum: u64 = 0;
        for y in 0..36 {
            for x in 0..32 {
                let idx = (y * 64 + x) * 4;
                left_sum += u64::from(rgba[idx]) + u64::from(rgba[idx + 1]) + u64::from(rgba[idx + 2]);
            }
            for x in 32..64 {
                let idx = (y * 64 + x) * 4;
                right_sum += u64::from(rgba[idx]) + u64::from(rgba[idx + 1]) + u64::from(rgba[idx + 2]);
            }
        }
        assert!(left_sum > 0 && right_sum > 0, "disk must emit visible pixels");
        assert!(
            left_sum != right_sum,
            "relativistic Doppler beaming must break left/right symmetry"
        );
        // Stronger side should exceed dimmer side by at least 35%
        let (hi, lo) = if left_sum > right_sum {
            (left_sum, right_sum)
        } else {
            (right_sum, left_sum)
        };
        assert!(
            hi * 100 > lo * 135,
            "expected >35% Doppler asymmetry, got hi={hi} lo={lo}"
        );
    }

    #[test]
    fn pure_rust_png_encoder_emits_valid_signature_and_chunks() {
        let rgba = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let bytes = encode_rgba_png(2, 2, &rgba).expect("PNG encoding should succeed");
        assert_eq!(&bytes[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(&bytes[12..16], b"IHDR");
        assert!(bytes.windows(4).any(|w| w == b"IDAT"));
        assert_eq!(&bytes[bytes.len() - 8..bytes.len() - 4], b"IEND");
    }

    #[test]
    fn wasm_c_abi_handle_lifecycle_and_equatorial_trace() {
        let pts = sample_equatorial_geodesic(3.2, 80);
        assert!(pts.len() > 10);

        // SAFETY: Exercise the exact C-ABI lifecycle exported to WebAssembly
        unsafe {
            let handle = eh_create(32, 24);
            assert!(!handle.is_null());
            eh_render(handle, 18.0, 0.22, 0.0, 0.0, 1.0, 1.4, 7);
            assert_eq!(eh_pixels_len(handle), 32 * 24 * 4);
            assert!(!eh_pixels_ptr(handle).is_null());
            let count = eh_trace_equatorial(handle, 2.8, 64);
            assert!(count > 8);
            assert!(!eh_ray_ptr(handle).is_null());
            eh_destroy(handle);
        }
    }
}
