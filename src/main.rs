//! Multi-threaded native CLI for `event-horizon-rs`.
//! Renders high-resolution Schwarzschild black hole images to PNG across all CPU cores
//! using `std::thread::scope` with zero external crate dependencies.

use std::env;
use std::fs;
use std::process::ExitCode;
use std::thread;
use std::time::Instant;

use event_horizon::png::encode_rgba_png;
use event_horizon::renderer::{postprocess_hdr_to_rgba, render_hdr_rows, CameraParams};

struct CliConfig {
    width: usize,
    height: usize,
    output: String,
    threads: usize,
    params: CameraParams,
    benchmark: bool,
    smoke_test: bool,
}

fn print_help() {
    println!(
        "event-horizon-rs v1.0.0 — Pure-Rust Schwarzschild Black Hole Ray-Tracer\n\n\
         USAGE:\n  event-horizon [OPTIONS]\n\n\
         OPTIONS:\n  \
           --width <px>        Image width (default: 1280)\n  \
           --height <px>       Image height (default: 720)\n  \
           --output <path>     Output PNG path (default: blackhole.png)\n  \
           --distance <rs>     Camera radius in Schwarzschild radii (default: 18.5)\n  \
           --inclination <deg> Camera elevation angle in degrees (default: 13.0)\n  \
           --azimuth <deg>     Camera azimuth angle in degrees (default: 0.0)\n  \
           --doppler <f>       Relativistic Doppler beaming factor (default: 1.0)\n  \
           --time <t>          Accretion disk swirl timestamp (default: 0.0)\n  \
           --threads <n>       Worker threads (default: all logical cores)\n  \
           --benchmark         Run multi-core ray-tracing throughput benchmark\n  \
           --smoke-test        Fast 160x90 sanity render & PNG verification\n  \
           --help              Print this help message"
    );
}

fn parse_args() -> Result<Option<CliConfig>, String> {
    let default_threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let mut cfg = CliConfig {
        width: 1280,
        height: 720,
        output: String::from("blackhole.png"),
        threads: default_threads,
        params: CameraParams::default(),
        benchmark: false,
        smoke_test: false,
    };

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                print_help();
                return Ok(None);
            }
            "--benchmark" => cfg.benchmark = true,
            "--smoke-test" => {
                cfg.smoke_test = true;
                cfg.width = 160;
                cfg.height = 90;
            }
            "--width" => {
                let v = args.next().ok_or("missing value for --width")?;
                cfg.width = v.parse().map_err(|_| "invalid --width")?;
            }
            "--height" => {
                let v = args.next().ok_or("missing value for --height")?;
                cfg.height = v.parse().map_err(|_| "invalid --height")?;
            }
            "--output" | "-o" => {
                cfg.output = args.next().ok_or("missing value for --output")?;
            }
            "--distance" => {
                let v = args.next().ok_or("missing value for --distance")?;
                cfg.params.distance = v.parse().map_err(|_| "invalid --distance")?;
            }
            "--inclination" => {
                let v = args.next().ok_or("missing value for --inclination")?;
                let deg: f64 = v.parse().map_err(|_| "invalid --inclination")?;
                cfg.params.inclination_rad = deg.to_radians();
            }
            "--azimuth" => {
                let v = args.next().ok_or("missing value for --azimuth")?;
                let deg: f64 = v.parse().map_err(|_| "invalid --azimuth")?;
                cfg.params.azimuth_rad = deg.to_radians();
            }
            "--doppler" => {
                let v = args.next().ok_or("missing value for --doppler")?;
                cfg.params.doppler_strength = v.parse().map_err(|_| "invalid --doppler")?;
            }
            "--time" => {
                let v = args.next().ok_or("missing value for --time")?;
                cfg.params.time = v.parse().map_err(|_| "invalid --time")?;
            }
            "--threads" => {
                let v = args.next().ok_or("missing value for --threads")?;
                let n: usize = v.parse().map_err(|_| "invalid --threads")?;
                cfg.threads = n.max(1);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    if cfg.width == 0 || cfg.height == 0 {
        return Err(String::from("width and height must be positive"));
    }
    Ok(Some(cfg))
}

fn render_parallel(width: usize, height: usize, threads: usize, params: &CameraParams) -> Vec<u8> {
    let mut hdr = vec![0.0_f32; width * height * 3];
    let worker_count = threads.clamp(1, height);
    let rows_per_chunk = height.div_ceil(worker_count);
    let floats_per_chunk = rows_per_chunk * width * 3;

    thread::scope(|scope| {
        for (chunk_idx, slice) in hdr.chunks_mut(floats_per_chunk).enumerate() {
            let y_start = chunk_idx * rows_per_chunk;
            let y_end = (y_start + rows_per_chunk).min(height);
            scope.spawn(move || {
                render_hdr_rows(width, height, y_start, y_end, params, slice);
            });
        }
    });

    let mut rgba = vec![0u8; width * height * 4];
    postprocess_hdr_to_rgba(width, height, &hdr, params.bloom_enabled, &mut rgba);
    rgba
}

fn main() -> ExitCode {
    let cfg = match parse_args() {
        Ok(Some(c)) => c,
        Ok(None) => return ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            return ExitCode::FAILURE;
        }
    };

    let t0 = Instant::now();
    let rgba = render_parallel(cfg.width, cfg.height, cfg.threads, &cfg.params);
    let elapsed = t0.elapsed().as_secs_f64();
    let rays = (cfg.width * cfg.height) as f64;
    let krays_per_sec = (rays / elapsed.max(1e-6)) / 1000.0;

    if cfg.benchmark || cfg.smoke_test {
        let png = match encode_rgba_png(cfg.width as u32, cfg.height as u32, &rgba) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("PNG encode failed: {e}");
                return ExitCode::FAILURE;
            }
        };
        println!(
            "[OK] Rendered {}x{} ({} threads) in {:.3}s ({:.1} krays/s, PNG {} bytes)",
            cfg.width,
            cfg.height,
            cfg.threads,
            elapsed,
            krays_per_sec,
            png.len()
        );
        return ExitCode::SUCCESS;
    }

    match encode_rgba_png(cfg.width as u32, cfg.height as u32, &rgba)
        .map_err(String::from)
        .and_then(|bytes| fs::write(&cfg.output, bytes).map_err(|e| e.to_string()))
    {
        Ok(()) => {
            println!(
                "Saved {} ({}x{}, {} threads, {:.2}s, {:.1} krays/s)",
                cfg.output, cfg.width, cfg.height, cfg.threads, elapsed, krays_per_sec
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error writing {}: {e}", cfg.output);
            ExitCode::FAILURE
        }
    }
}
