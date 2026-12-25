//! Review probes (2026-12-24 improvement review). Not part of the normal test run:
//! every probe returns early unless `CS_REVIEW_FIX` points at the fixture folder made by
//! `tools/review/make_fixtures.py`. Probes print findings (`[probe] ...`) instead of
//! asserting, so one surprising result does not hide the rest.
//! Run: `CS_REVIEW_FIX=/fix CS_REVIEW_OUT=/out cargo test -p cookie-sincraft review_probe -- --nocapture --test-threads=1`

#[cfg(test)]
mod probes {
    use crate::commands::{
        batch_convert, batch_upscale, compare_crop, load_image_from_base64, upscale, AppState,
        BatchConvertDto, BatchItemDto, BatchProgress, BatchUpscaleDto, ConflictPolicy, SizeSpec,
        UpscaleJobDto, UpscaleProgress,
    };
    use image::GenericImageView;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;
    use tauri::ipc::Channel;
    use tauri::Manager;

    fn env_dir(k: &str) -> Option<PathBuf> {
        std::env::var_os(k).map(PathBuf::from)
    }

    fn app() -> tauri::App {
        let mut context = tauri::generate_context!();
        context.config_mut().app.windows.clear();
        tauri::Builder::default()
            .any_thread()
            .manage(AppState::isolated_for_tests())
            .build(context)
            .expect("build tauri app")
    }

    fn channel<T: serde::de::DeserializeOwned + Send + 'static>() -> (Channel<T>, Arc<Mutex<Vec<T>>>) {
        let events = Arc::new(Mutex::new(Vec::<T>::new()));
        let recv = Arc::clone(&events);
        let chan = Channel::<T>::new(move |body| {
            let tauri::ipc::InvokeResponseBody::Json(raw) = body else { panic!("expected JSON") };
            recv.lock().unwrap().push(serde_json::from_str(&raw).unwrap());
            Ok(())
        });
        (chan, events)
    }

    fn rss_mb() -> u64 {
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM")).map(|l| l.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() / 1024))
            .unwrap_or(0)
    }

    fn up(app: &tauri::App, input: &Path, out: &Path, backend: &str, algo: &str, size: SizeSpec) -> Result<crate::commands::UpscaleResultDto, String> {
        let state = app.state::<AppState>();
        state.allow_read(&input.to_string_lossy());
        let (chan, _ev) = channel::<UpscaleProgress>();
        let job = UpscaleJobDto {
            input_path: input.to_string_lossy().into(),
            output_path: out.to_string_lossy().into(),
            backend: backend.into(),
            algorithm: algo.into(),
            target_width: 0,
            target_height: 0,
            jpeg_quality: Some(92),
            overwrite: true,
            size: Some(size),
            conflict: Some(ConflictPolicy::Overwrite),
        };
        tauri::async_runtime::block_on(upscale(job, chan, state.clone(), app.handle().clone()))
    }

    /// Average RGB of semi-transparent edge pixels (ideal: the opaque colour, red).
    fn edge_rgb(path: &Path) -> String {
        let img = image::open(path).unwrap().to_rgba8();
        let (mut n, mut r, mut g, mut b) = (0u64, 0u64, 0u64, 0u64);
        for p in img.pixels() {
            if p[3] > 30 && p[3] < 220 {
                n += 1;
                r += p[0] as u64;
                g += p[1] as u64;
                b += p[2] as u64;
            }
        }
        if n == 0 {
            return "no semi-transparent pixels".into();
        }
        format!("edge px {n}, avg rgb ({}, {}, {})", r / n, g / n, b / n)
    }

    #[test]
    fn review_probe() {
        let (Some(fix), Some(out)) = (env_dir("CS_REVIEW_FIX"), env_dir("CS_REVIEW_OUT")) else {
            eprintln!("review probe skipped (CS_REVIEW_FIX / CS_REVIEW_OUT not set)");
            return;
        };
        std::fs::create_dir_all(&out).unwrap();
        let app = app();
        let state = app.state::<AppState>();
        let p = |m: String| eprintln!("[probe] {m}");
        for d in ["", "meta", "anim"] {
            let dir = if d.is_empty() { out.clone() } else { out.join(d) };
            std::fs::create_dir_all(&dir).unwrap();
            state.allow_write_folder(&dir.to_string_lossy());
        }

        let full = std::env::var_os("CS_REVIEW_SPEED_ONLY").is_none();
        if full {
        // 1. EXIF orientation (stored 60x40, displayed 40x60).
        match up(&app, &fix.join("exif_rot6.jpg"), &out.join("exif_rot6_x2.jpg"), "cpu", "lanczos3", SizeSpec::Scale { factor: 2.0 }) {
            Ok(r) => p(format!("exif orientation=6 upscale x2 -> {}x{} (correct upright would be 80x120)", r.width, r.height)),
            Err(e) => p(format!("exif upscale error {e}")),
        }
        let c = crate::commands::convert_one(&fix.join("exif_rot6.jpg"), &out, "png", None, ConflictPolicy::Overwrite, None);
        p(format!("exif convert -> {:?}", c.map(|o| o.map(|(_, i)| (i.width, i.height)))));

        // 2. metadata (ICC, DPI) kept? (checked afterwards in Python too)
        for (f, fmt) in [("icc.png", "png"), ("icc.jpg", "jpg")] {
            let _ = std::fs::create_dir_all(out.join("meta"));
            let r = crate::commands::convert_one(&fix.join(f), &out.join("meta"), fmt, Some(95), ConflictPolicy::Rename, None);
            p(format!("metadata convert {f} -> {:?}", r.map(|o| o.map(|(path, _)| path))));
        }
        let _ = up(&app, &fix.join("icc.jpg"), &out.join("meta/icc_up.jpg"), "cpu", "lanczos3", SizeSpec::Scale { factor: 2.0 });

        // 3. animated GIF / WebP
        let _ = std::fs::create_dir_all(out.join("anim"));
        for (f, fmt) in [("anim.gif", "webp"), ("anim.gif", "gif"), ("anim.webp", "gif"), ("anim.webp", "png")] {
            let r = crate::commands::convert_one(&fix.join(f), &out.join("anim"), fmt, None, ConflictPolicy::Rename, None);
            p(format!("animated convert {f} -> {fmt}: {:?}", r.map(|o| o.map(|(path, _)| path))));
        }
        let _ = up(&app, &fix.join("anim.gif"), &out.join("anim/anim_up.gif"), "cpu", "lanczos3", SizeSpec::Scale { factor: 2.0 });

        // 4. transparent edges (premultiplied alpha?)
        for (backend, algo) in [("cpu", "lanczos3"), ("cpu", "bilinear"), ("gpu", "anime4k"), ("gpu", "fsr1_0"), ("gpu", "nis"), ("ai", "realesrgan-anime")] {
            let o = out.join(format!("disc_{backend}_{algo}.png"));
            match up(&app, &fix.join("disc_rgba.png"), &o, backend, algo, SizeSpec::Scale { factor: 4.0 }) {
                Ok(r) => p(format!("transparent disc x4 {backend}/{algo} fallback={} : {}", r.used_fallback, edge_rgb(&o))),
                Err(e) => p(format!("transparent disc {backend}/{algo} error {e}")),
            }
        }

        // 5. 16-bit PNG
        if let Ok(r) = up(&app, &fix.join("gray16.png"), &out.join("gray16_x2.png"), "cpu", "lanczos3", SizeSpec::Scale { factor: 2.0 }) {
            let img = image::open(&out.join("gray16_x2.png")).unwrap();
            p(format!("16-bit gray PNG x2 -> {}x{} color {:?}", r.width, r.height, img.color()));
        }

        // 6. CMYK JPEG
        match crate::converter::Converter::load_image(&fix.join("cmyk.jpg")) {
            Ok(img) => p(format!("CMYK jpeg decodes as {:?}, pixel {:?} (PIL says ~[255,55,55])", img.color(), img.get_pixel(5, 5))),
            Err(e) => p(format!("CMYK jpeg error {e}")),
        }

        // 7. drag-drop path: is the dropped JPEG re-encoded?
        {
            use base64::Engine;
            let bytes = std::fs::read(fix.join("photo.jpg")).unwrap();
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            match load_image_from_base64(b64, "photo.jpg".into(), state.clone()) {
                Ok(r) => {
                    let tmp = std::fs::read(&r.temp_path).unwrap();
                    let a = image::load_from_memory(&bytes).unwrap().to_rgb8();
                    let b = image::open(&r.temp_path).unwrap().to_rgb8();
                    let mse: f64 = a.as_raw().iter().zip(b.as_raw()).map(|(x, y)| (*x as f64 - *y as f64).powi(2)).sum::<f64>() / a.as_raw().len() as f64;
                    let psnr = 10.0 * (255.0f64 * 255.0 / mse.max(1e-9)).log10();
                    std::fs::copy(&r.temp_path, out.join("dropped_temp_copy.jpg")).unwrap();
                    p(format!("drag-drop jpeg: original {} bytes, temp copy {} bytes, identical={}, PSNR vs original {psnr:.1} dB", bytes.len(), tmp.len(), tmp == bytes));
                }
                Err(e) => p(format!("drag-drop error {e}")),
            }
        }

        // 8. Unicode path + AI sidecar with a Chinese TEMP folder
        {
            let dir = fix.join("中文 資料夾 #1");
            let src = dir.join("圖片 (測試)＆😀.png");
            let o = out.join("中文輸出 #1");
            std::fs::create_dir_all(&o).unwrap();
            state.allow_write_folder(&o.to_string_lossy());
            let r = up(&app, &src, &o.join("圖片 (測試)＆😀_x2.png"), "cpu", "lanczos3", SizeSpec::Scale { factor: 2.0 });
            p(format!("unicode path cpu: {:?}", r.map(|r| (r.width, r.height))));
            let tmp = std::env::temp_dir().join("暫存 使用者 王小明");
            std::fs::create_dir_all(&tmp).unwrap();
            let old = std::env::var_os("TMPDIR");
            std::env::set_var("TMPDIR", &tmp);
            let r = up(&app, &src, &o.join("圖片_ai.png"), "ai", "realesrgan-anime", SizeSpec::Scale { factor: 2.0 });
            match old { Some(v) => std::env::set_var("TMPDIR", v), None => std::env::remove_var("TMPDIR") }
            p(format!("unicode path + chinese TMPDIR AI: {:?}", r.map(|r| (r.width, r.height, r.used_fallback, r.fallback_reason))));
        }

        // 9. batch convert: recursive folder into one output folder (name collisions)
        {
            let (files, _) = crate::commands::scan_images(&fix.join("collide"), true);
            for f in &files { state.allow_read(&f.path); }
            let o = out.join("collide_out");
            std::fs::create_dir_all(&o).unwrap();
            state.allow_write_folder(&o.to_string_lossy());
            let (chan, ev) = channel::<BatchProgress>();
            let dto = BatchConvertDto { items: files.iter().map(|f| f.path.clone()).collect(), format: "jpg".into(), quality: Some(85), output_folder: Some(o.to_string_lossy().into()), conflict: ConflictPolicy::Rename, source_root: None };
            tauri::async_runtime::block_on(batch_convert(dto, chan, state.clone())).unwrap();
            let mut names: Vec<_> = std::fs::read_dir(&o).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            names.sort();
            p(format!("recursive a/same.png + b/same.png into one folder -> {names:?} (events {})", ev.lock().unwrap().len()));
        }

        }
        // 10. batch convert speed: 200 x 1920px JPEG -> WebP q85
        {
            let (files, _) = crate::commands::scan_images(&fix.join("batch200"), false);
            for f in &files { state.allow_read(&f.path); }
            let o = out.join("batch200_webp");
            std::fs::create_dir_all(&o).unwrap();
            state.allow_write_folder(&o.to_string_lossy());
            let (chan, ev) = channel::<BatchProgress>();
            let t = Instant::now();
            let dto = BatchConvertDto { items: files.iter().map(|f| f.path.clone()).collect(), format: "webp".into(), quality: Some(85), output_folder: Some(o.to_string_lossy().into()), conflict: ConflictPolicy::Overwrite, source_root: None };
            tauri::async_runtime::block_on(batch_convert(dto, chan, state.clone())).unwrap();
            let secs = t.elapsed().as_secs_f64();
            p(format!("batch convert 200 x {:?} jpg -> webp q85: {secs:.1} s ({:.2} s/item), last event {:?}", files.first().map(|f| (f.width, f.height)), secs / 200.0, ev.lock().unwrap().last().map(|e| serde_json::to_string(e).unwrap())));
            let o = out.join("batch200_jpg");
            std::fs::create_dir_all(&o).unwrap();
            state.allow_write_folder(&o.to_string_lossy());
            let (chan, _) = channel::<BatchProgress>();
            let t = Instant::now();
            let dto = BatchConvertDto { items: files.iter().take(50).map(|f| f.path.clone()).collect(), format: "png".into(), quality: None, output_folder: Some(o.to_string_lossy().into()), conflict: ConflictPolicy::Overwrite, source_root: None };
            tauri::async_runtime::block_on(batch_convert(dto, chan, state.clone())).unwrap();
            p(format!("batch convert 50 jpg -> png: {:.1} s", t.elapsed().as_secs_f64()));
        }

        // 11. GPU init cost per item
        {
            let mut times = vec![];
            for _ in 0..3 {
                let t = Instant::now();
                let ok = crate::gpu::GpuUpscaler::new().is_ok();
                times.push(format!("{:.0}ms ok={ok}", t.elapsed().as_secs_f64() * 1000.0));
            }
            p(format!("GpuUpscaler::new() x3 (created once per image, also in batch): {times:?}"));
        }

        // 12. big photo: CPU Lanczos3 6000px -> x1.3, memory, then compare_crop latency
        {
            let src = fix.join("big_6000.jpg");
            let o = out.join("big_x1.3.png");
            let t = Instant::now();
            let r = up(&app, &src, &o, "cpu", "lanczos3", SizeSpec::Scale { factor: 1.3 });
            p(format!("big 6000px jpg x1.3 -> {:?} in {:.1} s, peak RSS {} MB", r.as_ref().map(|r| (r.width, r.height, r.output_bytes)), t.elapsed().as_secs_f64(), rss_mb()));
            if r.is_ok() {
                state.allow_read(&o.to_string_lossy());
                let t = Instant::now();
                let c = tauri::async_runtime::block_on(compare_crop(src.to_string_lossy().into(), o.to_string_lossy().into(), 0.3, 0.3, 360, state.clone()));
                p(format!("compare_crop on big output: {:.2} s per click ok={}", t.elapsed().as_secs_f64(), c.is_ok()));
            }
            let t = Instant::now();
            let r = up(&app, &src, &out.join("big_x1.3.jpg"), "gpu", "fsr1_0", SizeSpec::Scale { factor: 1.3 });
            p(format!("big 6000px GPU FSR x1.3 -> {:?} in {:.1} s, peak RSS {} MB", r.map(|r| (r.width, r.height, r.used_fallback, r.fallback_reason)), t.elapsed().as_secs_f64(), rss_mb()));
        }

        if full {
        // 13. AI speed on a mid image (lavapipe = software Vulkan, so only relative)
        {
            let src = fix.join("photo.jpg");
            let algos: &[&str] = if std::env::var_os("CS_REVIEW_SKIP_AI_PHOTO").is_some() { &["realesrgan-anime"] } else { &["realesrgan-anime", "realesrgan-photo"] };
            for &algo in algos {
                let t = Instant::now();
                let r = up(&app, &src, &out.join(format!("photo_{algo}.png")), "ai", algo, SizeSpec::Scale { factor: 2.0 });
                p(format!("AI {algo} x2 on photo.jpg: {:?} in {:.1} s", r.map(|r| (r.width, r.height, r.used_fallback)), t.elapsed().as_secs_f64()));
            }
        }

        // 14. batch AI without Vulkan: is the fallback visible per item?
        {
            let src = fix.join("disc_rgba.png");
            let src2 = fix.join("exif_rot6.jpg");
            state.allow_read(&src.to_string_lossy());
            state.allow_read(&src2.to_string_lossy());
            std::env::set_var("VK_ICD_FILENAMES", "/nonexistent/icd.json");
            let (chan, ev) = channel::<BatchProgress>();
            let dto = BatchUpscaleDto {
                items: vec![
                    BatchItemDto { input_path: src.to_string_lossy().into(), output_path: Some(out.join("nofb1.png").to_string_lossy().into()) },
                    BatchItemDto { input_path: src2.to_string_lossy().into(), output_path: Some(out.join("nofb2.jpg").to_string_lossy().into()) },
                ],
                backend: "ai".into(), algorithm: "realesrgan-anime".into(), keep_aspect_ratio: false, target_width: 0, target_height: 0, quality: Some(90),
                size: Some(SizeSpec::Scale { factor: 2.0 }), conflict: ConflictPolicy::Overwrite,
            };
            let t = Instant::now();
            tauri::async_runtime::block_on(batch_upscale(dto, chan, state.clone(), app.handle().clone())).unwrap();
            std::env::remove_var("VK_ICD_FILENAMES");
            for e in ev.lock().unwrap().iter() { p(format!("batch AI no-Vulkan event: {}", serde_json::to_string(e).unwrap())); }
            p(format!("batch AI no-Vulkan took {:.1} s", t.elapsed().as_secs_f64()));
        }

        // 15. cancel mid-batch (CPU Lanczos x4 on 1920px images)
        {
            let (files, _) = crate::commands::scan_images(&fix.join("batch200"), false);
            let o = out.join("cancel");
            std::fs::create_dir_all(&o).unwrap();
            state.allow_write_folder(&o.to_string_lossy());
            let items: Vec<_> = files.iter().take(12).map(|f| BatchItemDto { input_path: f.path.clone(), output_path: Some(o.join(format!("{}_x4.png", f.name)).to_string_lossy().into()) }).collect();
            let (chan, ev) = channel::<BatchProgress>();
            let dto = BatchUpscaleDto { items, backend: "cpu".into(), algorithm: "lanczos3".into(), keep_aspect_ratio: false, target_width: 0, target_height: 0, quality: None, size: Some(SizeSpec::Scale { factor: 4.0 }), conflict: ConflictPolicy::Overwrite };
            let ev2 = Arc::clone(&ev);
            let handle = app.handle().clone();
            let canceller = std::thread::spawn(move || {
                let t = Instant::now();
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    let id = ev2.lock().unwrap().iter().find_map(|e| match e { BatchProgress::Started { batch_id, .. } => Some(batch_id.clone()), _ => None });
                    let done = ev2.lock().unwrap().iter().filter(|e| matches!(e, BatchProgress::ItemCompleted { .. })).count();
                    if let (Some(id), true) = (id, done >= 2) {
                        let _ = handle.state::<AppState>().cancel_job(&id);
                        return t.elapsed();
                    }
                    if t.elapsed().as_secs() > 300 { return t.elapsed(); }
                }
            });
            let t = Instant::now();
            tauri::async_runtime::block_on(batch_upscale(dto, chan, state.clone(), app.handle().clone())).unwrap();
            let total = t.elapsed();
            let at = canceller.join().unwrap();
            let left: Vec<_> = std::fs::read_dir(&o).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            let tags: Vec<String> = ev.lock().unwrap().iter().map(|e| serde_json::to_value(e).unwrap()["event"].as_str().unwrap().to_string()).collect();
            p(format!("cancel after 2 items at {:.1}s, batch returned at {:.1}s; files left {} (part files {}); events {tags:?}", at.as_secs_f64(), total.as_secs_f64(), left.len(), left.iter().filter(|n| n.ends_with(".part")).count()));
        }

        // 16. output on a FAT/exFAT volume (hard-link publish), when mounted by the runner
        if let Some(vfat) = env_dir("CS_REVIEW_VFAT") {
            let r = crate::commands::convert_one(&fix.join("photo.jpg"), &vfat, "png", None, ConflictPolicy::Rename, None);
            p(format!("convert onto vfat (no overwrite, hard-link publish): {:?}", r.map(|o| o.map(|(p, _)| p))));
            let r = crate::commands::convert_one(&fix.join("photo.jpg"), &vfat, "webp", Some(80), ConflictPolicy::Overwrite, None);
            p(format!("convert onto vfat (overwrite, rename publish): {:?}", r.map(|o| o.map(|(p, _)| p))));
        }
        }
    }

    /// Does the daily log file actually receive anything? (`AppState::new` drops the
    /// tracing-appender WorkerGuard right away.)
    #[test]
    fn review_probe_logging() {
        if std::env::var_os("CS_REVIEW_FIX").is_none() {
            return;
        }
        let _state = AppState::new();
        tracing::warn!("review probe log line");
        std::thread::sleep(std::time::Duration::from_millis(800));
        let dir = dirs::data_dir().unwrap().join("CookieSincraft").join("logs");
        let mut found = vec![];
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            found.push(format!("{} ({} bytes, has line: {})", e.file_name().to_string_lossy(), text.len(), text.contains("review probe log line")));
        }
        eprintln!("[probe] log dir {dir:?}: {found:?}");
    }
}
