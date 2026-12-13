# event-horizon-rs

**Zero-Dependency Pure-Rust Schwarzschild Black Hole Relativistic Ray-Tracer** — compiled from one Rust codebase to **both real-time WebAssembly (`wasm32-unknown-unknown`)** and **multi-threaded native binaries (Windows `.exe` / Linux / macOS)**.

[![CI](https://github.com/NPLMSHJTR/event-horizon-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/NPLMSHJTR/event-horizon-rs/actions/workflows/ci.yml)
[![Pages](https://github.com/NPLMSHJTR/event-horizon-rs/actions/workflows/pages.yml/badge.svg)](https://nplmshjtr.github.io/event-horizon-rs/)

**Live Rust + WebAssembly Observatory:** https://nplmshjtr.github.io/event-horizon-rs/

## General Relativity & Rendering Pipeline

- **Exact 3D Schwarzschild Null Geodesics (RK4)**: Integrates $\frac{d^2\vec{r}}{d\lambda^2} = -\frac{3}{2} r_s \frac{|\vec{L}|^2}{r^5}\vec{r}$ with adaptive stepping around the event horizon ($r_s = 1$) and unstable photon sphere ($r = 1.5\,r_s$).
- **Relativistic Accretion Disk**: Keplerian swirling plasma filaments with exact relativistic Doppler beaming and gravitational redshift $g = \frac{\sqrt{1 - r_s/r}}{\gamma(1 - \vec{\beta}\cdot\hat{n})}$, blackbody Planckian color temperature shift, and $I_{\text{obs}} \propto g^4$ flux asymmetry.
- **Gravitationally Lensed Starfield + HDR Bloom + ACES Filmic Tone Mapping**: All computed natively inside Rust.
- **Zero-Dependency Pure-Rust PNG Encoder**: Implements RFC 2083 + RFC 1950 zlib + IEEE CRC-32 + Adler-32 in pure Rust stdlib — no external crates at all (`Cargo.toml` has **0 dependencies**).
- **Dual Compilation**:
  - **WebAssembly**: `cargo build --lib --target wasm32-unknown-unknown --release` produces a tiny standalone `.wasm` module with explicit `Box::into_raw` handle FFI (zero `static mut`, zero JS bundler).
  - **Native Multi-Core CLI**: Uses `std::thread::scope` across all logical CPU cores to render HD / 4K black hole PNGs directly from the terminal.

## Quick Usage (Native CLI)

Download a prebuilt binary from [Releases](https://github.com/NPLMSHJTR/event-horizon-rs/releases) or compile locally:

```bash
cargo build --release --bin event-horizon
./target/release/event-horizon --width 1920 --height 1080 --inclination 13 --output gargantua.png
./target/release/event-horizon --benchmark
```

## Automated Verification (`cargo test` & `clippy -D warnings`)

1. Critical impact parameter capture/escape bracketing around $b_{\text{crit}} = \frac{3\sqrt{3}}{2} r_s \approx 2.598076\,r_s$.
2. Weak-field Einstein gravitational lensing deflection matching $\Delta\theta = \frac{2 r_s}{b} + \frac{15\pi}{16}\frac{r_s^2}{b^2}$.
3. Unstable photon sphere circular trajectory stability at $r = 1.5\,r_s$.
4. Relativistic Doppler beaming left/right brightness asymmetry proof.
5. Pure-Rust PNG chunk & signature validation + WebAssembly C-ABI handle lifecycle test.

## License

MIT — see [LICENSE](LICENSE).
