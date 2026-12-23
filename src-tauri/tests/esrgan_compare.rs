//! Real-ESRGAN evaluation helper (docs/[#6]評估Real-ESRGAN-AI超解析): upscales every
//! `lr_*.png` / `real_*.jpg` in `$ESR_IN` 4x with the app's current algorithms and
//! writes `<name>__<algo>.png` into `$ESR_OUT`, so they can be compared against the
//! AI model outputs. Skips (passes) when `ESR_IN` is not set, so normal test runs
//! are unaffected. Run via tools/esrgan-eval/run.sh.

use std::path::PathBuf;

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

use crate::cpu::CpuUpscaler;
use crate::gpu::GpuUpscaler;
use crate::upscaler::{Algorithm, Backend, JobStatus, UpscaleJob, Upscaler};

fn job(backend: Backend, algorithm: Algorithm, w: u32, h: u32) -> UpscaleJob {
    UpscaleJob {
        id: "esrgan-compare".into(),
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

#[test]
fn esrgan_compare_current_algorithms() {
    let Ok(input) = std::env::var("ESR_IN") else {
        eprintln!("[esrgan] ESR_IN not set: skipped");
        return;
    };
    let output = PathBuf::from(std::env::var("ESR_OUT").expect("ESR_OUT"));
    std::fs::create_dir_all(&output).unwrap();
    let cpu = CpuUpscaler;
    let gpu = GpuUpscaler::new().ok();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&input)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy().to_string();
            (n.starts_with("lr_") && n.ends_with(".png"))
                || (n.starts_with("real_") && n.ends_with(".jpg"))
        })
        .collect();
    files.sort();
    for f in files {
        let img = image::open(&f).unwrap();
        let (w, h) = (img.width() * 4, img.height() * 4);
        let stem = f.file_stem().unwrap().to_string_lossy().to_string();
        let mut rows: Vec<(&str, image::DynamicImage)> = Vec::new();
        let t = std::time::Instant::now();
        rows.push((
            "lanczos3",
            cpu.upscale(&job(Backend::Cpu, Algorithm::Lanczos3, w, h), &img)
                .unwrap(),
        ));
        eprintln!("[esrgan] {stem} lanczos3 {:?}", t.elapsed());
        if let Some(g) = &gpu {
            for (name, a) in [
                ("fsr", Algorithm::Fsr1_0),
                ("anime4k", Algorithm::Anime4k),
                ("nis", Algorithm::Nis),
            ] {
                let t = std::time::Instant::now();
                match g.upscale(&job(Backend::Gpu, a, w, h), &img) {
                    Ok(o) => {
                        eprintln!("[esrgan] {stem} {name} {:?}", t.elapsed());
                        rows.push((name, o))
                    }
                    Err(e) => eprintln!("[esrgan] {stem} {name} failed: {e}"),
                }
            }
        } else {
            eprintln!("[esrgan] no GPU adapter: GPU algorithms skipped");
        }
        for (name, o) in rows {
            o.to_rgb8()
                .save(output.join(format!("{stem}__{name}.png")))
                .unwrap();
        }
    }
}
