//! Runs the Real-ESRGAN sidecar prototype (`src/ai_ncnn.rs`) against the real
//! `realesrgan-ncnn-vulkan` binary. Skips (passes) unless `ESR_NCNN_DIR` points to an
//! unpacked release (exe + `models/`); see tools/esrgan-eval/run.sh. In Linux Docker
//! the GPU is Mesa lavapipe (software Vulkan), so speed here says nothing about a
//! real GPU; this checks the process contract: output size, progress, cancel, and
//! the no-Vulkan error.

#[path = "../src/ai_ncnn.rs"]
#[allow(dead_code)]
mod ai_ncnn;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ai_ncnn::{AiError, AiModel, AiOptions, NcnnSidecar};

#[test]
fn ncnn_sidecar_contract() {
    let Ok(dir) = std::env::var("ESR_NCNN_DIR") else {
        eprintln!("[ai] ESR_NCNN_DIR not set: skipped");
        return;
    };
    let dir = PathBuf::from(dir);
    let exe = dir.join(if cfg!(windows) {
        "realesrgan-ncnn-vulkan.exe"
    } else {
        "realesrgan-ncnn-vulkan"
    });
    let side = NcnnSidecar {
        exe,
        models_dir: dir.join("models"),
    };
    let tmp = std::env::temp_dir().join("cookiesincraft-ai-test");
    std::fs::create_dir_all(&tmp).unwrap();
    let input = tmp.join("in.png");
    // 96x64 gradient + stripes test input.
    let img = image::RgbImage::from_fn(96, 64, |x, y| {
        image::Rgb([
            (x * 2) as u8,
            (y * 3) as u8,
            if (x / 4) % 2 == 0 { 30 } else { 220 },
        ])
    });
    img.save(&input).unwrap();

    // 1. animevideov3 x2 and x4: output is exactly scale x input, progress reported.
    for scale in [2u32, 4] {
        let out = tmp.join(format!("out_x{scale}.png"));
        let _ = std::fs::remove_file(&out);
        let mut seen = Vec::new();
        side.upscale(
            &input,
            &out,
            AiModel::AnimeVideoV3,
            scale,
            &AiOptions::default(),
            |p| seen.push(p),
            Arc::new(AtomicBool::new(false)),
        )
        .expect("upscale");
        let o = image::open(&out).unwrap();
        assert_eq!((o.width(), o.height()), (96 * scale, 64 * scale));
        assert_eq!(seen.last().copied(), Some(1.0));
        eprintln!(
            "[ai] animevideov3 x{scale} ok, {} progress events",
            seen.len()
        );
    }

    // 2. Unsupported scale is rejected before spawning.
    let e = side
        .upscale(
            &input,
            &tmp.join("x.png"),
            AiModel::X4Plus,
            2,
            &AiOptions::default(),
            |_| {},
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap_err();
    assert!(matches!(e, AiError::UnsupportedScale(2)));

    // 3. Missing model -> NotInstalled.
    let bad = NcnnSidecar {
        exe: side.exe.clone(),
        models_dir: tmp.join("nope"),
    };
    let e = bad
        .upscale(
            &input,
            &tmp.join("x.png"),
            AiModel::AnimeVideoV3,
            4,
            &AiOptions::default(),
            |_| {},
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap_err();
    assert!(matches!(e, AiError::NotInstalled(_)));

    // 4. Cancel kills the (slow, x4plus on software Vulkan) job and leaves no output.
    let big = tmp.join("big.png");
    image::RgbImage::from_fn(400, 300, |x, y| {
        image::Rgb([x as u8, y as u8, (x ^ y) as u8])
    })
    .save(&big)
    .unwrap();
    let out = tmp.join("cancel.png");
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        c2.store(true, Ordering::Relaxed);
    });
    let t = std::time::Instant::now();
    let e = side
        .upscale(
            &big,
            &out,
            AiModel::X4Plus,
            4,
            &AiOptions::default(),
            |_| {},
            cancel,
        )
        .unwrap_err();
    assert!(matches!(e, AiError::Cancelled), "{e}");
    assert!(t.elapsed().as_secs() < 5);
    assert!(!out.exists());
    eprintln!("[ai] cancel ok after {:?}", t.elapsed());

    // 5. No Vulkan driver -> NoVulkanDevice (caller falls back to existing algorithms).
    std::env::set_var("VK_ICD_FILENAMES", "/nonexistent/icd.json");
    let e = side
        .upscale(
            &input,
            &tmp.join("novk.png"),
            AiModel::AnimeVideoV3,
            4,
            &AiOptions::default(),
            |_| {},
            Arc::new(AtomicBool::new(false)),
        )
        .unwrap_err();
    std::env::remove_var("VK_ICD_FILENAMES");
    assert!(matches!(e, AiError::NoVulkanDevice), "{e}");
    eprintln!("[ai] no-vulkan error detected");
}
