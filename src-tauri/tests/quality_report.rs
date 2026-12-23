//! Quality report: does upscaling really add resolution / detail, and does
//! format conversion really work?
//!
//! Method (no external images, no AI models):
//! 1. Build synthetic ground-truth images with real fine detail.
//! 2. Shrink them 2x / 4x, then upscale back with every algorithm.
//! 3. Compare with the ground truth: PSNR (higher = closer to the real
//!    high-resolution image) and edge sharpness (mean gradient relative to
//!    the ground truth; 1.0 = as sharp as the original).
//! 4. Convert a source through every input x output format pair, decode the
//!    result again and check size, pixels and file size.
//!
//! Run: `cargo test -p cookie-sincraft --test quality_report -- --nocapture`.
//! GPU rows run when a GPU adapter exists (Linux Docker: Mesa lavapipe);
//! otherwise they are reported as skipped. Images are written to
//! `<target>/quality-report/` for visual inspection.

use std::path::PathBuf;

use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};

#[path = "../src/ai.rs"]
#[allow(dead_code)]
mod ai;
#[path = "../src/ai_ncnn.rs"]
#[allow(dead_code)]
mod ai_ncnn;
#[path = "../src/commands.rs"]
#[allow(dead_code)]
mod commands;
#[path = "../src/converter.rs"]
#[allow(dead_code)]
mod converter;
#[path = "../src/cpu.rs"]
#[allow(dead_code)]
mod cpu;
#[path = "../src/gpu.rs"]
#[allow(dead_code)]
mod gpu;
#[path = "../src/settings.rs"]
#[allow(dead_code)]
mod settings;
#[path = "../src/upscaler.rs"]
#[allow(dead_code)]
mod upscaler;

use crate::converter::{Converter, ImageFormat};
use crate::cpu::CpuUpscaler;
use crate::gpu::GpuUpscaler;
use crate::upscaler::{Algorithm, Backend, JobStatus, UpscaleJob, Upscaler};

const W: u32 = 512;
const H: u32 = 384;

fn out_dir() -> PathBuf {
    let base = std::env::var("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target"));
    let dir = base.join("quality-report");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Photo-like ground truth: gradients, fine sine textures of rising
/// frequency, thin lines, small text-like strokes and seeded noise.
fn photo_like() -> RgbaImage {
    let mut rng = fastrand::Rng::with_seed(42);
    let mut img = RgbaImage::new(W, H);
    for y in 0..H {
        for x in 0..W {
            let fx = x as f32 / W as f32;
            let fy = y as f32 / H as f32;
            let freq = 4.0 + fx * 60.0; // detail gets finer to the right
            let tex = ((fx * freq * 6.283).sin() * (fy * 37.0).cos()) * 40.0;
            let r = (90.0 + 120.0 * fx + tex).clamp(0.0, 255.0);
            let g = (60.0 + 140.0 * fy + tex * 0.7).clamp(0.0, 255.0);
            let b = (160.0 - 80.0 * fx + 60.0 * fy - tex * 0.5).clamp(0.0, 255.0);
            let n = rng.i32(-12..=12) as f32;
            img.put_pixel(
                x,
                y,
                Rgba([
                    (r + n).clamp(0.0, 255.0) as u8,
                    (g + n).clamp(0.0, 255.0) as u8,
                    (b + n).clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
    // Thin diagonal lines and "text" strokes.
    for i in 0..12 {
        let x0 = 20 + i * 38;
        for t in 0..140 {
            let x = x0 + t / 3;
            let y = 220 + t;
            if x < W && y < H {
                img.put_pixel(x, y, Rgba([20, 20, 30, 255]));
            }
        }
    }
    for row in 0..4 {
        for col in 0..20 {
            let bx = 20 + col * 23;
            let by = 20 + row * 24;
            for k in 0..14 {
                let on = rng.bool();
                if on {
                    for d in 0..2 {
                        img.put_pixel(bx + k, by + d + (k % 5) * 3, Rgba([250, 250, 240, 255]));
                        img.put_pixel(bx + (k % 6), by + k, Rgba([250, 250, 240, 255]));
                    }
                }
            }
        }
    }
    img
}

/// Anime-like ground truth: flat shaded shapes with dark 2px outlines.
fn anime_like() -> RgbaImage {
    let mut img = RgbaImage::from_pixel(W, H, Rgba([235, 225, 210, 255]));
    let shapes: [(f32, f32, f32, [u8; 3]); 6] = [
        (140.0, 150.0, 90.0, [240, 170, 160]),
        (330.0, 170.0, 120.0, [140, 180, 230]),
        (250.0, 300.0, 60.0, [250, 220, 120]),
        (430.0, 300.0, 50.0, [150, 210, 150]),
        (80.0, 320.0, 40.0, [200, 150, 220]),
        (420.0, 70.0, 45.0, [250, 250, 250]),
    ];
    for y in 0..H {
        for x in 0..W {
            for (cx, cy, r, c) in shapes {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                if d < r - 2.0 {
                    img.put_pixel(x, y, Rgba([c[0], c[1], c[2], 255]));
                } else if d < r {
                    img.put_pixel(x, y, Rgba([30, 25, 35, 255]));
                }
            }
        }
    }
    img
}

fn luma(p: &Rgba<u8>) -> f64 {
    0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64
}

fn psnr(a: &RgbaImage, b: &RgbaImage) -> f64 {
    assert_eq!(a.dimensions(), b.dimensions());
    let mut se = 0.0;
    for (pa, pb) in a.pixels().zip(b.pixels()) {
        let d = luma(pa) - luma(pb);
        se += d * d;
    }
    let mse = se / (a.width() * a.height()) as f64;
    if mse == 0.0 {
        return 99.0;
    }
    10.0 * (255.0 * 255.0 / mse).log10()
}

fn mean_gradient(a: &RgbaImage) -> f64 {
    let mut s = 0.0;
    for y in 0..a.height() - 1 {
        for x in 0..a.width() - 1 {
            let c = luma(a.get_pixel(x, y));
            s += (luma(a.get_pixel(x + 1, y)) - c).abs() + (luma(a.get_pixel(x, y + 1)) - c).abs();
        }
    }
    s / ((a.width() - 1) * (a.height() - 1)) as f64
}

fn job(backend: Backend, algorithm: Algorithm, w: u32, h: u32) -> UpscaleJob {
    UpscaleJob {
        id: "quality".into(),
        input_path: PathBuf::from("in.png"),
        output_path: PathBuf::from("out.png"),
        backend,
        algorithm,
        target_width: w,
        target_height: h,
        jpeg_quality: None,
        status: JobStatus::Running,
    }
}

struct Row {
    image: &'static str,
    factor: u32,
    algo: String,
    psnr: f64,
    sharp: f64,
    size: (u32, u32),
}

#[test]
fn upscale_quality_report() {
    let dir = out_dir();
    let gpu = GpuUpscaler::new().ok();
    if gpu.is_none() {
        eprintln!("[quality] no GPU adapter: GPU rows skipped");
    }
    let cpu_algos = [
        Algorithm::Nearest,
        Algorithm::Bilinear,
        Algorithm::CatmullRom,
        Algorithm::Lanczos3,
    ];
    let gpu_algos = [
        Algorithm::Bilinear,
        Algorithm::Fsr1_0,
        Algorithm::Nis,
        Algorithm::Anime4k,
    ];
    let mut rows: Vec<Row> = Vec::new();

    for (name, gt) in [("photo", photo_like()), ("anime", anime_like())] {
        gt.save(dir.join(format!("{name}_ground_truth.png"))).unwrap();
        let gt_sharp = mean_gradient(&gt);
        for factor in [2u32, 4] {
            let small = image::imageops::resize(
                &gt,
                W / factor,
                H / factor,
                image::imageops::FilterType::Lanczos3,
            );
            small
                .save(dir.join(format!("{name}_small_{factor}x.png")))
                .unwrap();
            let src = DynamicImage::ImageRgba8(small);
            let mut run = |label: String, out: DynamicImage| {
                let rgba = out.to_rgba8();
                // Resolution really increases and the aspect ratio is kept.
                assert_eq!(rgba.dimensions(), (W, H), "{label}: output size");
                rgba.save(dir.join(format!("{name}_{factor}x_{label}.png")))
                    .unwrap();
                rows.push(Row {
                    image: name,
                    factor,
                    psnr: psnr(&gt, &rgba),
                    sharp: mean_gradient(&rgba) / gt_sharp,
                    size: rgba.dimensions(),
                    algo: label,
                });
            };
            for a in cpu_algos {
                let out = CpuUpscaler
                    .upscale(&job(Backend::Cpu, a, W, H), &src)
                    .expect("cpu upscale");
                run(format!("cpu-{a:?}"), out);
            }
            if let Some(g) = &gpu {
                for a in gpu_algos {
                    match g.upscale(&job(Backend::Gpu, a, W, H), &src) {
                        Ok(out) => run(format!("gpu-{a:?}"), out),
                        Err(e) => eprintln!("[quality] gpu-{a:?} failed: {e}"),
                    }
                }
            }
        }
    }

    println!("\n=== Upscale quality (ground truth {W}x{H}) ===");
    println!(
        "{:<6} {:>3} {:<16} {:>9} {:>11} {:>10}",
        "image", "x", "algorithm", "PSNR(dB)", "sharpness", "size"
    );
    for r in &rows {
        println!(
            "{:<6} {:>3} {:<16} {:>9.2} {:>11.2} {:>4}x{}",
            r.image, r.factor, r.algo, r.psnr, r.sharp, r.size.0, r.size.1
        );
    }
    // Interpolation must beat plain pixel repetition on photo content.
    for factor in [2u32, 4] {
        let get = |algo: &str| {
            rows.iter()
                .find(|r| r.image == "photo" && r.factor == factor && r.algo == algo)
                .map(|r| r.psnr)
                .unwrap()
        };
        assert!(
            get("cpu-Lanczos3") > get("cpu-Nearest"),
            "Lanczos3 should be closer to ground truth than Nearest at {factor}x"
        );
    }
    let json: Vec<String> = rows
        .iter()
        .map(|r| {
            format!(
                "{{\"image\":\"{}\",\"factor\":{},\"algo\":\"{}\",\"psnr\":{:.3},\"sharpness\":{:.3}}}",
                r.image, r.factor, r.algo, r.psnr, r.sharp
            )
        })
        .collect();
    std::fs::write(dir.join("upscale.json"), format!("[{}]", json.join(","))).unwrap();
}

#[test]
fn conversion_matrix_report() {
    let dir = out_dir().join("convert");
    std::fs::create_dir_all(&dir).unwrap();
    let src = DynamicImage::ImageRgba8(photo_like());
    let formats = [
        ("png", ImageFormat::Png),
        ("jpg", ImageFormat::Jpeg),
        ("webp", ImageFormat::WebP),
        ("gif", ImageFormat::Gif),
        ("tiff", ImageFormat::Tiff),
        ("bmp", ImageFormat::Bmp),
        ("ico", ImageFormat::Ico),
        ("ppm", ImageFormat::Pnm),
    ];
    println!("\n=== Conversion matrix (source {W}x{H}) ===");
    println!(
        "{:<5} -> {:<5} {:>9} {:>11} {:>9}",
        "from", "to", "size", "bytes", "PSNR(dB)"
    );
    let mut failures = Vec::new();
    for (from_ext, from_fmt) in formats {
        let input = dir.join(format!("source.{from_ext}"));
        Converter::save_image(&src, &input, from_fmt, Some(90), true).unwrap();
        let decoded_in = Converter::load_image(&input).expect("decode source");
        for (to_ext, to_fmt) in formats {
            let out = dir.join(format!("{from_ext}_to.{to_ext}"));
            let result = Converter::save_image(&decoded_in, &out, to_fmt, Some(90), true)
                .map_err(|e| e.to_string())
                .and_then(|_| Converter::load_image(&out).map_err(|e| e.to_string()));
            match result {
                Ok(back) => {
                    let (w, h) = back.dimensions();
                    // ICO caps at 256 px, so anything converted from or to
                    // ICO is 256x192.
                    let expect = if to_ext == "ico" || from_ext == "ico" {
                        (256, 192)
                    } else {
                        (W, H)
                    };
                    if (w, h) != expect {
                        failures.push(format!("{from_ext}->{to_ext}: size {w}x{h}"));
                    }
                    let bytes = std::fs::metadata(&out).unwrap().len();
                    let p = if (w, h) == decoded_in.dimensions() {
                        psnr(&decoded_in.to_rgba8(), &back.to_rgba8())
                    } else {
                        f64::NAN
                    };
                    println!(
                        "{:<5} -> {:<5} {:>4}x{:<4} {:>11} {:>9.2}",
                        from_ext, to_ext, w, h, bytes, p
                    );
                }
                Err(e) => failures.push(format!("{from_ext}->{to_ext}: {e}")),
            }
        }
    }
    assert!(failures.is_empty(), "conversion failures: {failures:#?}");
}
