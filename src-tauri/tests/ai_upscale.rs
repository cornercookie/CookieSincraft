//! Real-ESRGAN AI upscaling (task #7) against the real bundled sidecar in
//! `src-tauri/binaries/` (run `node scripts/fetch-realesrgan.mjs` first; skipped when
//! it is missing). In Linux Docker the GPU is Mesa lavapipe (software Vulkan), so
//! speed here says nothing about a real GPU; these tests check the contract: output
//! size, aspect, transparency, progress, cancel, missing files and the no-Vulkan error.

#[path = "../src/ai.rs"]
#[allow(dead_code)]
mod ai;
#[path = "../src/ai_ncnn.rs"]
#[allow(dead_code)]
mod ai_ncnn;
#[path = "../src/cpu.rs"]
#[allow(dead_code)]
mod cpu;
#[path = "../src/upscaler.rs"]
#[allow(dead_code)]
mod upscaler;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ai::AiUpscaler;
use ai_ncnn::{AiError, AiModel, AiOptions, NcnnSidecar};
use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};
use upscaler::{Algorithm, Backend, JobStatus, UpscaleControl, UpscaleError, UpscaleJob, Upscaler};

/// The bundled sidecar for this host, or `None` (test skipped) when not fetched.
fn sidecar() -> Option<NcnnSidecar> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("binaries");
    let name = if cfg!(windows) {
        "realesrgan-ncnn-vulkan-x86_64-pc-windows-msvc.exe"
    } else {
        "realesrgan-ncnn-vulkan-x86_64-unknown-linux-gnu"
    };
    let exe = dir.join(name);
    if !exe.is_file() {
        eprintln!("[ai] {} missing: run node scripts/fetch-realesrgan.mjs; skipped", exe.display());
        return None;
    }
    Some(NcnnSidecar { exe, models_dir: dir.join(ai::MODELS_DIR) })
}

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("cookiesincraft-ai-test-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn job(algorithm: Algorithm, w: u32, h: u32) -> UpscaleJob {
    UpscaleJob {
        id: "ai-test".into(),
        input_path: PathBuf::from("in.png"),
        output_path: PathBuf::from("out.png"),
        backend: Backend::Ai,
        algorithm,
        target_width: w,
        target_height: h,
        jpeg_quality: None,
        status: JobStatus::Running,
    }
}

fn pattern(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x * 2) as u8, (y * 3) as u8, if (x / 4) % 2 == 0 { 30 } else { 220 }, 255])
    })
}

#[test]
fn sidecar_contract() {
    let Some(side) = sidecar() else { return };
    let tmp = tmp();
    let input = tmp.join("in.png");
    DynamicImage::ImageRgba8(pattern(96, 64)).to_rgb8().save(&input).unwrap();

    // animevideov3 x2 / x3 / x4: output is exactly scale x input, progress reaches 1.0.
    for scale in [2u32, 3, 4] {
        let out = tmp.join(format!("out_x{scale}.png"));
        let mut seen = Vec::new();
        side.upscale(&input, &out, AiModel::AnimeVideoV3, scale, &AiOptions::default(),
            |p| seen.push(p), Arc::new(AtomicBool::new(false))).expect("upscale");
        let o = image::open(&out).unwrap();
        assert_eq!((o.width(), o.height()), (96 * scale, 64 * scale));
        assert_eq!(seen.last().copied(), Some(1.0));
    }

    // Unsupported scale is rejected before spawning; missing models -> NotInstalled.
    let e = side.upscale(&input, &tmp.join("x.png"), AiModel::X4Plus, 2, &AiOptions::default(),
        |_| {}, Arc::new(AtomicBool::new(false))).unwrap_err();
    assert!(matches!(e, AiError::UnsupportedScale(2)));
    let bad = NcnnSidecar { exe: side.exe.clone(), models_dir: tmp.join("nope") };
    let e = bad.upscale(&input, &tmp.join("x.png"), AiModel::AnimeVideoV3, 4, &AiOptions::default(),
        |_| {}, Arc::new(AtomicBool::new(false))).unwrap_err();
    assert!(matches!(e, AiError::NotInstalled(_)));

    // Cancel kills a slow job (x4plus on software Vulkan) and leaves no output.
    let big = tmp.join("big.png");
    image::RgbImage::from_fn(400, 300, |x, y| image::Rgb([x as u8, y as u8, (x ^ y) as u8])).save(&big).unwrap();
    let out = tmp.join("cancel.png");
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        c2.store(true, Ordering::Relaxed);
    });
    let t = std::time::Instant::now();
    let e = side.upscale(&big, &out, AiModel::X4Plus, 4, &AiOptions::default(), |_| {}, cancel).unwrap_err();
    assert!(matches!(e, AiError::Cancelled), "{e}");
    assert!(t.elapsed().as_secs() < 5);
    assert!(!out.exists());

    // No Vulkan driver -> NoVulkanDevice (commands.rs then falls back).
    std::env::set_var("VK_ICD_FILENAMES", "/nonexistent/icd.json");
    let e = side.upscale(&input, &tmp.join("novk.png"), AiModel::AnimeVideoV3, 4, &AiOptions::default(),
        |_| {}, Arc::new(AtomicBool::new(false))).unwrap_err();
    std::env::remove_var("VK_ICD_FILENAMES");
    assert!(matches!(e, AiError::NoVulkanDevice), "{e}");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn anime_any_size_keeps_aspect_and_transparency() {
    let Some(side) = sidecar() else { return };
    // Left half transparent, right half opaque pattern.
    let mut src = pattern(80, 60);
    for y in 0..60 {
        for x in 0..40 {
            src.put_pixel(x, y, Rgba([255, 0, 0, 0]));
        }
    }
    let ai = AiUpscaler::new(side);
    let progress = Arc::new(Mutex::new(Vec::new()));
    let p2 = progress.clone();
    let control = UpscaleControl {
        cancel: Arc::new(AtomicBool::new(false)),
        on_progress: Some(Arc::new(move |c, t| p2.lock().unwrap().push((c, t)))),
    };
    // 2.5x (non-integer): model x3, then Lanczos3 down to 200x150.
    let out = ai
        .upscale_with_control(&job(Algorithm::RealEsrganAnime, 200, 150), &DynamicImage::ImageRgba8(src), control)
        .expect("ai upscale");
    assert_eq!(out.dimensions(), (200, 150));
    let o = out.to_rgba8();
    assert_eq!(o.get_pixel(20, 75).0[3], 0, "transparent area stays transparent");
    assert_eq!(o.get_pixel(180, 75).0[3], 255, "opaque area stays opaque");
    assert!(progress.lock().unwrap().contains(&(1000, 1000)), "AI progress reached 100%");
}

#[test]
fn photo_model_non_x4_target_and_shrink() {
    let Some(side) = sidecar() else { return };
    let ai = AiUpscaler::new(side);
    let src = DynamicImage::ImageRgba8(pattern(48, 32));
    // 1.5x with the x4-only photo model: x4 then Lanczos3 down; opaque -> RGB output.
    let out = ai.upscale(&job(Algorithm::RealEsrganPhoto, 72, 48), &src).expect("photo");
    assert_eq!(out.dimensions(), (72, 48));
    assert!(!out.color().has_alpha());
    // Shrinking does not need the model at all.
    let out = ai.upscale(&job(Algorithm::RealEsrganPhoto, 24, 16), &src).expect("shrink");
    assert_eq!(out.dimensions(), (24, 16));
}

#[test]
fn missing_sidecar_is_backend_unavailable() {
    let tmp = tmp();
    let ai = AiUpscaler::new(ai::locate(&tmp.join("no-such-dir"), None));
    let e = ai.upscale(&job(Algorithm::RealEsrganAnime, 64, 64), &DynamicImage::ImageRgba8(pattern(16, 16))).unwrap_err();
    assert!(matches!(e, UpscaleError::BackendUnavailable(_)), "{e}");
    // Non-AI algorithms are refused.
    let e = ai.upscale(&job(Algorithm::Lanczos3, 64, 64), &DynamicImage::ImageRgba8(pattern(16, 16))).unwrap_err();
    assert!(matches!(e, UpscaleError::UnsupportedAlgorithm(_)));
}
