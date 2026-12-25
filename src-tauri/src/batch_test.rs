/// GTK (Linux) allows one event loop per process, so every Tauri-app test
/// runs inside this single #[test] with one shared app.
#[cfg(test)]
#[test]
fn tauri_command_flows() {
    let app = folder_flows::app();
    batch_valid_corrupt_valid(&app);
    folder_flows::scan_then_batch_convert_webp_folder_to_png(&app);
    folder_flows::batch_convert_skip_policy_and_lossy_webp(&app);
    folder_flows::batch_upscale_keeps_each_aspect_ratio(&app);
    folder_flows::single_upscale_scale_mode_and_conflict_rename(&app);
    folder_flows::ai_upscale_single_batch_and_fallback(&app);
    folder_flows::review_fixes_2026_12(&app);
}

#[cfg(test)]
fn batch_valid_corrupt_valid(app: &tauri::App) {
    use crate::commands::{batch_upscale, AppState, BatchItemDto, BatchProgress, BatchUpscaleDto};
    use std::sync::{Arc, Mutex};
    use tauri::ipc::Channel;
    use tauri::Manager;
    let tmp = std::env::temp_dir().join("cookiesincraft_batch");
    let temp_dir = tmp.join(format!("{}_{}", std::process::id(), fastrand::u64(..)));
    std::fs::create_dir_all(&temp_dir).expect("failed to create temp dir");
    let valid_png1 = temp_dir.join("valid1.png");
    let valid_png2 = temp_dir.join("valid2.png");
    {
        let img1 = image::RgbaImage::from_pixel(1, 1, image::Rgba([255u8, 0, 0, 255]));
        img1.save(&valid_png1).expect("png write infallible");
    }
    {
        let img2 = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 255, 0, 255]));
        img2.save(&valid_png2).expect("png write infallible");
    }
    let corrupt_png = temp_dir.join("corrupt.png");
    std::fs::write(&corrupt_png, b"not a png file at all!!!").expect("write failed");
    let state = app.state::<AppState>();
    state.allow_read(valid_png1.to_str().unwrap());
    state.allow_read(valid_png2.to_str().unwrap());
    state.allow_read(corrupt_png.to_str().unwrap());
    let events = Arc::new(Mutex::new(Vec::<BatchProgress>::new()));
    let recv = Arc::clone(&events);
    let chan = Channel::<BatchProgress>::new(move |body| {
        let tauri::ipc::InvokeResponseBody::Json(raw) = body else {
            panic!("expected JSON")
        };
        let progress: BatchProgress = serde_json::from_str(&raw).unwrap();
        recv.lock().unwrap().push(progress);
        Ok(())
    });
    let dto = BatchUpscaleDto {
        items: vec![
            BatchItemDto {
                input_path: valid_png1.to_str().unwrap().to_string(),
                output_path: Some(
                    valid_png1
                        .with_extension("upscaled.png")
                        .to_str()
                        .unwrap()
                        .to_string(),
                ),
            },
            BatchItemDto {
                input_path: corrupt_png.to_str().unwrap().to_string(),
                output_path: Some(
                    corrupt_png
                        .with_extension("upscaled.png")
                        .to_str()
                        .unwrap()
                        .to_string(),
                ),
            },
            BatchItemDto {
                input_path: valid_png2.to_str().unwrap().to_string(),
                output_path: Some(
                    valid_png2
                        .with_extension("upscaled.png")
                        .to_str()
                        .unwrap()
                        .to_string(),
                ),
            },
        ],
        backend: "cpu".to_string(),
        algorithm: "nearest".to_string(),
        keep_aspect_ratio: false,
        target_width: 5,
        target_height: 3,
        quality: None,
        size: None,
        conflict: Default::default(),
    };
    let result = tauri::async_runtime::block_on(batch_upscale(
        dto,
        chan,
        app.state::<AppState>().clone(),
        app.handle().clone(),
    ));
    let result_dto = result.expect("batch_upscale should return Ok");
    assert_eq!(result_dto.total, 3);
    let event_seq = events.lock().unwrap();
    let tags: Vec<&str> = event_seq
        .iter()
        .map(|v| match v {
            BatchProgress::Started { .. } => "Started",
            BatchProgress::Progress { .. } => "Progress",
            BatchProgress::ItemCompleted { .. } => "ItemCompleted",
            BatchProgress::ItemFailed { .. } => "ItemFailed",
            BatchProgress::Completed { .. } => "Completed",
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(
        tags,
        vec![
            "Started",
            "Progress",
            "ItemCompleted",
            "Progress",
            "ItemFailed",
            "Progress",
            "ItemCompleted",
            "Completed"
        ]
    );
    let successes: usize = event_seq
        .iter()
        .filter_map(|v| match v {
            BatchProgress::Completed { successes, .. } => Some(*successes),
            _ => None,
        })
        .sum();
    let failures: usize = event_seq
        .iter()
        .filter_map(|v| match v {
            BatchProgress::Completed { failures, .. } => Some(*failures),
            _ => None,
        })
        .sum();
    assert_eq!(successes, 2);
    assert_eq!(failures, 1);
    assert_eq!(successes + failures, result_dto.total);
    let out1_path = valid_png1.with_extension("upscaled.png");
    let out2_path = valid_png2.with_extension("upscaled.png");
    let corrupt_out_path = corrupt_png.with_extension("upscaled.png");
    assert!(
        out1_path.exists() && out2_path.exists(),
        "2 valid outputs should exist"
    );
    assert!(
        !corrupt_out_path.exists(),
        "corrupt output should not exist"
    );
    let out1_img = image::open(&out1_path).expect("failed to open").to_rgba8();
    let out2_img = image::open(&out2_path).expect("failed to open").to_rgba8();
    assert_eq!(out1_img.dimensions(), (5, 3));
    assert_eq!(out2_img.dimensions(), (5, 3));
    assert_eq!(*out1_img.get_pixel(0, 0), image::Rgba([255u8, 0, 0, 255]));
    assert_eq!(*out2_img.get_pixel(0, 0), image::Rgba([0, 255, 0, 255]));
    assert!(
        !state.is_running(&result_dto.batch_id),
        "registry should be removed"
    );
    let _ = std::fs::remove_dir_all(&temp_dir);
}

// ---------------------------------------------------------------------------
// Task #5: folder batch convert / batch upscale / aspect ratio, exercised
// through the real Tauri commands (state, channels, permission checks).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod folder_flows {
    use crate::commands::{
        batch_convert, batch_upscale, compare_regions, scan_folder, upscale, AppState,
        BatchConvertDto, BatchItemDto, BatchProgress, BatchUpscaleDto, ConflictPolicy, SizeSpec,
        UpscaleJobDto, UpscaleProgress,
    };
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use tauri::ipc::Channel;
    use tauri::Manager;

    pub(super) fn app() -> tauri::App {
        let mut context = tauri::generate_context!();
        context.config_mut().app.windows.clear();
        tauri::Builder::default()
            .any_thread()
            .manage(AppState::isolated_for_tests())
            .build(context)
            .expect("build tauri app")
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "cookiesincraft_{name}_{}_{}",
            std::process::id(),
            fastrand::u64(..)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn gradient(w: u32, h: u32) -> image::DynamicImage {
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(w, h, |x, y| {
            image::Rgba([(x * 7 % 256) as u8, (y * 5 % 256) as u8, ((x + y) % 256) as u8, 255])
        }))
    }

    fn save(img: &image::DynamicImage, path: &Path, format: crate::converter::ImageFormat) {
        crate::converter::Converter::save_image(img, path, format, Some(90), true).unwrap();
    }

    fn channel<T: serde::de::DeserializeOwned + Send + 'static>() -> (Channel<T>, Arc<Mutex<Vec<T>>>)
    {
        let events = Arc::new(Mutex::new(Vec::<T>::new()));
        let recv = Arc::clone(&events);
        let chan = Channel::<T>::new(move |body| {
            let tauri::ipc::InvokeResponseBody::Json(raw) = body else {
                panic!("expected JSON")
            };
            recv.lock().unwrap().push(serde_json::from_str(&raw).unwrap());
            Ok(())
        });
        (chan, events)
    }

    pub(super) fn scan_then_batch_convert_webp_folder_to_png(app: &tauri::App) {
        use crate::converter::ImageFormat;
        let dir = temp("scan_convert");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        save(&gradient(40, 30), &dir.join("a.webp"), ImageFormat::WebP);
        save(&gradient(31, 77), &dir.join("b.WEBP"), ImageFormat::WebP);
        save(&gradient(20, 20), &dir.join("c.png"), ImageFormat::Png);
        save(&gradient(12, 9), &dir.join("sub/d.webp"), ImageFormat::WebP);
        std::fs::write(dir.join("notes.txt"), b"not an image").unwrap();
        // An existing a.png must not be replaced (default policy: rename).
        save(&gradient(5, 5), &dir.join("a.png"), ImageFormat::Png);

        let state = app.state::<AppState>();
        let folder = dir.to_string_lossy().to_string();

        // Not picked through the dialog: refused.
        let denied = tauri::async_runtime::block_on(scan_folder(folder.clone(), true, state.clone()));
        assert!(denied.is_err());

        state.allow_read_folder(&folder);
        let flat = tauri::async_runtime::block_on(scan_folder(folder.clone(), false, state.clone()))
            .unwrap();
        assert_eq!(flat.files.len(), 4, "a.webp, a.png, b.WEBP, c.png");
        let all = tauri::async_runtime::block_on(scan_folder(folder.clone(), true, state.clone()))
            .unwrap();
        assert_eq!(all.files.len(), 5);
        let webps: Vec<_> = all.files.iter().filter(|f| f.format == "webp").collect();
        assert_eq!(webps.len(), 3);
        let b = webps.iter().find(|f| f.name == "b.WEBP").unwrap();
        assert_eq!((b.width, b.height), (Some(31), Some(77)));
        assert!(all.files.iter().any(|f| f.relative == "sub/d.webp"));

        // The user excludes sub/d.webp, then converts the rest to PNG.
        let items: Vec<String> = webps
            .iter()
            .filter(|f| f.relative != "sub/d.webp")
            .map(|f| f.path.clone())
            .collect();
        let (chan, events) = channel::<BatchProgress>();
        let dto = BatchConvertDto {
            items,
            format: "png".into(),
            quality: None,
            output_folder: None,
            conflict: ConflictPolicy::Rename,
            source_root: None,
        };
        tauri::async_runtime::block_on(batch_convert(dto, chan, state.clone())).unwrap();
        let ev = events.lock().unwrap();
        let completed: Vec<_> = ev
            .iter()
            .filter_map(|e| match e {
                BatchProgress::ItemCompleted { output_path, info, .. } => {
                    Some((output_path.clone(), info.clone().unwrap()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(completed.len(), 2);
        assert!(matches!(
            ev.last(),
            Some(BatchProgress::Completed { successes: 2, failures: 0, .. })
        ));
        let names: Vec<String> = completed
            .iter()
            .map(|(p, _)| Path::new(p).file_name().unwrap().to_string_lossy().to_string())
            .collect();
        // Each row reports its own file's sizes, not a shared value.
        for (out, info) in completed.iter() {
            assert_eq!(info.output_bytes, std::fs::metadata(out).unwrap().len(), "{out}");
        }
        let a_info = &completed.iter().find(|(p, _)| p.ends_with("a (1).png")).unwrap().1;
        let b_info = &completed.iter().find(|(p, _)| p.ends_with("b.png")).unwrap().1;
        assert_eq!(a_info.input_bytes, std::fs::metadata(dir.join("a.webp")).unwrap().len());
        assert_eq!(b_info.input_bytes, std::fs::metadata(dir.join("b.WEBP")).unwrap().len());
        assert_ne!(a_info.input_bytes, b_info.input_bytes, "different sources, different sizes");
        assert_ne!(a_info.output_bytes, b_info.output_bytes);
        assert!(names.contains(&"a (1).png".to_string()), "{names:?}");
        assert!(names.contains(&"b.png".to_string()), "{names:?}");
        assert_eq!(image::image_dimensions(dir.join("a.png")).unwrap(), (5, 5), "untouched");
        assert_eq!(image::image_dimensions(dir.join("a (1).png")).unwrap(), (40, 30));
        assert_eq!(image::image_dimensions(dir.join("b.png")).unwrap(), (31, 77));
        assert!(!dir.join("sub/d.png").exists(), "excluded file not converted");
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub(super) fn batch_convert_skip_policy_and_lossy_webp(app: &tauri::App) {
        use crate::converter::ImageFormat;
        let dir = temp("convert_skip");
        let out = temp("convert_out");
        save(&gradient(64, 48), &dir.join("p.png"), ImageFormat::Png);
        save(&gradient(64, 48), &dir.join("q.jpg"), ImageFormat::Jpeg);
        save(&gradient(8, 8), &out.join("p.webp"), ImageFormat::WebP);
        let state = app.state::<AppState>();
        let folder = dir.to_string_lossy().to_string();
        state.allow_read_folder(&folder);
        let scan = tauri::async_runtime::block_on(scan_folder(folder, false, state.clone())).unwrap();
        // Output folder must come from the folder picker.
        let (chan, _) = channel::<BatchProgress>();
        let mut dto = BatchConvertDto {
            items: scan.files.iter().map(|f| f.path.clone()).collect(),
            format: "webp".into(),
            quality: Some(80),
            output_folder: Some(out.to_string_lossy().to_string()),
            conflict: ConflictPolicy::Skip,
            source_root: None,
        };
        assert!(tauri::async_runtime::block_on(batch_convert(dto.clone(), chan, state.clone())).is_err());
        state.allow_write_folder(&out.to_string_lossy());
        let (chan, events) = channel::<BatchProgress>();
        dto.items.sort();
        tauri::async_runtime::block_on(batch_convert(dto, chan, state.clone())).unwrap();
        let ev = events.lock().unwrap();
        assert!(ev.iter().any(|e| matches!(e, BatchProgress::ItemSkipped { current, .. } if current.ends_with("p.png"))));
        let q = out.join("q.webp");
        assert!(q.exists());
        let bytes = std::fs::read(&q).unwrap();
        assert_eq!(&bytes[12..16], b"VP8 ", "quality 80 must be lossy VP8, not VP8L");
        assert_eq!(image::image_dimensions(out.join("p.webp")).unwrap(), (8, 8), "skipped file untouched");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&out);
    }

    pub(super) fn batch_upscale_keeps_each_aspect_ratio(app: &tauri::App) {
        use crate::converter::ImageFormat;
        let dir = temp("upscale_ratio");
        let tall = dir.join("tall.png");
        let wide = dir.join("wide.jpg");
        let square = dir.join("square.webp");
        save(&gradient(30, 50), &tall, ImageFormat::Png);
        save(&gradient(64, 16), &wide, ImageFormat::Jpeg);
        save(&gradient(25, 25), &square, ImageFormat::WebP);
        let state = app.state::<AppState>();
        let folder = dir.to_string_lossy().to_string();
        state.allow_read_folder(&folder);
        let scan = tauri::async_runtime::block_on(scan_folder(folder, false, state.clone())).unwrap();
        let items = scan
            .files
            .iter()
            .map(|f| BatchItemDto {
                input_path: f.path.clone(),
                output_path: Some(
                    dir.join(format!("{}_2x.png", Path::new(&f.name).file_stem().unwrap().to_string_lossy()))
                        .to_string_lossy()
                        .to_string(),
                ),
            })
            .collect();
        let (chan, events) = channel::<BatchProgress>();
        let dto = BatchUpscaleDto {
            items,
            backend: "cpu".into(),
            algorithm: "Lanczos3".into(),
            keep_aspect_ratio: false,
            target_width: 0,
            target_height: 0,
            quality: None,
            size: Some(SizeSpec::Scale { factor: 2.0 }),
            conflict: ConflictPolicy::Rename,
        };
        tauri::async_runtime::block_on(batch_upscale(dto, chan, state.clone(), app.handle().clone()))
            .unwrap();
        let ev = events.lock().unwrap();
        assert!(matches!(ev.last(), Some(BatchProgress::Completed { successes: 3, failures: 0, .. })), "{ev:?}");
        assert_eq!(image::image_dimensions(dir.join("tall_2x.png")).unwrap(), (60, 100));
        assert_eq!(image::image_dimensions(dir.join("wide_2x.png")).unwrap(), (128, 32));
        assert_eq!(image::image_dimensions(dir.join("square_2x.png")).unwrap(), (50, 50));
        drop(ev);

        // Long-edge mode on the same files, into a picked output folder.
        let out = temp("upscale_out");
        state.allow_write_folder(&out.to_string_lossy());
        let items = vec![BatchItemDto {
            input_path: tall.to_string_lossy().to_string(),
            output_path: Some(out.join("tall_long.png").to_string_lossy().to_string()),
        }];
        let (chan, _) = channel::<BatchProgress>();
        let dto = BatchUpscaleDto {
            items,
            backend: "cpu".into(),
            algorithm: "Lanczos3".into(),
            keep_aspect_ratio: false,
            target_width: 0,
            target_height: 0,
            quality: None,
            size: Some(SizeSpec::LongEdge { px: 200 }),
            conflict: ConflictPolicy::Rename,
        };
        tauri::async_runtime::block_on(batch_upscale(dto, chan, state.clone(), app.handle().clone()))
            .unwrap();
        assert_eq!(image::image_dimensions(out.join("tall_long.png")).unwrap(), (120, 200));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&out);
    }

    /// Task #7: AI upscale through the real commands and the bundled sidecar
    /// (tauri-build copied it next to the test binary's parent; skipped when
    /// `scripts/fetch-realesrgan.mjs` has not been run).
    pub(super) fn ai_upscale_single_batch_and_fallback(app: &tauri::App) {
        use crate::converter::ImageFormat;
        let exe_dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
        let side = crate::ai::locate(&exe_dir, None);
        if !side.exe.is_file() {
            eprintln!("[ai] sidecar not built next to the test binary: AI flow skipped");
            return;
        }
        let dir = temp("ai");
        let src = dir.join("art.png");
        save(&gradient(40, 30), &src, ImageFormat::Png);
        let state = app.state::<AppState>();
        state.allow_read(&src.to_string_lossy());
        let job = |out: &str, algorithm: &str, size: SizeSpec| UpscaleJobDto {
            input_path: src.to_string_lossy().to_string(),
            output_path: dir.join(out).to_string_lossy().to_string(),
            backend: "ai".into(),
            algorithm: algorithm.into(),
            target_width: 0,
            target_height: 0,
            jpeg_quality: None,
            overwrite: false,
            size: Some(size),
            conflict: Some(ConflictPolicy::Rename),
        };

        // Single image, anime model, 2.5x (model x3 then Lanczos3) -> 100x75, no fallback.
        let (chan, events) = channel::<UpscaleProgress>();
        let r = tauri::async_runtime::block_on(upscale(
            job("art_ai.png", "realesrgan-anime", SizeSpec::Scale { factor: 2.5 }),
            chan,
            state.clone(),
            app.handle().clone(),
        ))
        .unwrap();
        assert_eq!((r.width, r.height), (100, 75));
        assert!(!r.used_fallback, "{:?}", r.fallback_reason);
        assert_eq!(image::image_dimensions(dir.join("art_ai.png")).unwrap(), (100, 75));
        assert!(events.lock().unwrap().iter().any(|e| matches!(e, UpscaleProgress::Completed { .. })));

        // Batch, photo model, long edge 100 for two images.
        let wide = dir.join("wide.jpg");
        save(&gradient(48, 24), &wide, ImageFormat::Jpeg);
        state.allow_read(&wide.to_string_lossy());
        let items = vec![
            BatchItemDto { input_path: src.to_string_lossy().to_string(), output_path: Some(dir.join("b1.png").to_string_lossy().to_string()) },
            BatchItemDto { input_path: wide.to_string_lossy().to_string(), output_path: Some(dir.join("b2.jpg").to_string_lossy().to_string()) },
        ];
        let (chan, events) = channel::<BatchProgress>();
        let dto = BatchUpscaleDto {
            items,
            backend: "ai".into(),
            algorithm: "realesrgan-photo".into(),
            keep_aspect_ratio: false,
            target_width: 0,
            target_height: 0,
            quality: Some(90),
            size: Some(SizeSpec::LongEdge { px: 100 }),
            conflict: ConflictPolicy::Rename,
        };
        tauri::async_runtime::block_on(batch_upscale(dto, chan, state.clone(), app.handle().clone())).unwrap();
        let ev = events.lock().unwrap();
        assert!(matches!(ev.last(), Some(BatchProgress::Completed { successes: 2, failures: 0, .. })), "{ev:?}");
        drop(ev);
        assert_eq!(image::image_dimensions(dir.join("b1.png")).unwrap(), (100, 75));
        assert_eq!(image::image_dimensions(dir.join("b2.jpg")).unwrap(), (100, 50));

        // No Vulkan driver: the anime model falls back (Anime4K or CPU Lanczos3) and says so.
        std::env::set_var("VK_ICD_FILENAMES", "/nonexistent/icd.json");
        let (chan, events) = channel::<UpscaleProgress>();
        let r = tauri::async_runtime::block_on(upscale(
            job("art_fb.png", "realesrgan-anime", SizeSpec::Scale { factor: 2.0 }),
            chan,
            state.clone(),
            app.handle().clone(),
        ));
        std::env::remove_var("VK_ICD_FILENAMES");
        let r = r.unwrap();
        assert!(r.used_fallback);
        let reason = r.fallback_reason.clone().unwrap_or_default();
        assert!(reason.contains("AI 放大無法使用"), "{reason}");
        assert_eq!((r.width, r.height), (80, 60));
        assert!(events.lock().unwrap().iter().any(|e| matches!(e, UpscaleProgress::Progress { stage, .. } if stage.as_str() == "fallback")));
        eprintln!("[ai] fallback reason: {reason}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub(super) fn single_upscale_scale_mode_and_conflict_rename(app: &tauri::App) {
        use crate::converter::ImageFormat;
        let dir = temp("single");
        let src = dir.join("photo.png");
        save(&gradient(40, 30), &src, ImageFormat::Png);
        let out = dir.join("photo_3x.png");
        save(&gradient(2, 2), &out, ImageFormat::Png);
        let state = app.state::<AppState>();
        state.allow_read(&src.to_string_lossy());
        let (chan, events) = channel::<UpscaleProgress>();
        let job = UpscaleJobDto {
            input_path: src.to_string_lossy().to_string(),
            output_path: out.to_string_lossy().to_string(),
            backend: "cpu".into(),
            algorithm: "Lanczos3".into(),
            target_width: 0,
            target_height: 0,
            jpeg_quality: None,
            overwrite: false,
            size: Some(SizeSpec::Scale { factor: 3.0 }),
            conflict: Some(ConflictPolicy::Rename),
        };
        let result = tauri::async_runtime::block_on(upscale(job, chan, state.clone(), app.handle().clone()))
            .unwrap();
        assert_eq!((result.width, result.height), (120, 90));
        assert_eq!((result.source_width, result.source_height), (40, 30));
        assert!(result.output_path.ends_with("photo_3x (1).png"), "{}", result.output_path);
        assert_eq!(image::image_dimensions(&out).unwrap(), (2, 2), "existing file untouched");
        assert!(events.lock().unwrap().iter().any(|e| matches!(e, UpscaleProgress::Completed { .. })));

        // Too large: clear error, nothing written.
        let (chan, _) = channel::<UpscaleProgress>();
        let job = UpscaleJobDto {
            input_path: src.to_string_lossy().to_string(),
            output_path: dir.join("huge.png").to_string_lossy().to_string(),
            backend: "cpu".into(),
            algorithm: "Lanczos3".into(),
            target_width: 0,
            target_height: 0,
            jpeg_quality: None,
            overwrite: false,
            size: Some(SizeSpec::Width { px: 9000 }),
            conflict: Some(ConflictPolicy::Rename),
        };
        let err = tauri::async_runtime::block_on(upscale(job, chan, state.clone(), app.handle().clone()))
            .unwrap_err();
        assert!(err.contains("8192"), "{err}");
        assert!(!dir.join("huge.png").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 2026-12 review fixes through the real commands: folder structure kept for
    /// batch convert and batch upscale, transparent edges keep their colour,
    /// batch reports AI fallback and animated sources.
    pub(super) fn review_fixes_2026_12(app: &tauri::App) {
        use crate::converter::ImageFormat;
        let state = app.state::<AppState>();
        let dir = temp("tree");
        for sub in ["a", "b/c"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
            save(&gradient(20, 10), &dir.join(sub).join("same.png"), ImageFormat::Png);
        }
        state.allow_read_folder(&dir.to_string_lossy());
        let scan = tauri::async_runtime::block_on(scan_folder(dir.to_string_lossy().into(), true, state.clone())).unwrap();
        let out = temp("tree_out");
        state.allow_write_folder(&out.to_string_lossy());
        let (chan, events) = channel::<BatchProgress>();
        let dto = BatchConvertDto {
            items: scan.files.iter().map(|f| f.path.clone()).collect(),
            format: "jpg".into(),
            quality: Some(85),
            output_folder: Some(out.to_string_lossy().into()),
            conflict: ConflictPolicy::Rename,
            source_root: Some(dir.to_string_lossy().into()),
        };
        tauri::async_runtime::block_on(batch_convert(dto, chan, state.clone())).unwrap();
        assert!(matches!(events.lock().unwrap().last(), Some(BatchProgress::Completed { successes: 2, .. })), "{:?}", events.lock().unwrap());
        assert!(out.join("a/same.jpg").is_file());
        assert!(out.join("b/c/same.jpg").is_file());
        assert!(!out.join("same.jpg").exists(), "not flattened");

        // Batch upscale into a not-yet-existing sub-folder of the output folder,
        // with a transparent source: edges must stay red (no dark fringe).
        let disc = dir.join("a").join("disc.png");
        let img = image::RgbaImage::from_fn(32, 32, |x, y| {
            let (dx, dy) = (x as i32 - 16, y as i32 - 16);
            if dx * dx + dy * dy < 100 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 0, 0]) }
        });
        img.save(&disc).unwrap();
        state.allow_read(&disc.to_string_lossy());
        let target = out.join("up").join("a").join("disc_x4.png");
        let (chan, events) = channel::<BatchProgress>();
        let dto = BatchUpscaleDto {
            items: vec![BatchItemDto { input_path: disc.to_string_lossy().into(), output_path: Some(target.to_string_lossy().into()) }],
            backend: "cpu".into(),
            algorithm: "lanczos3".into(),
            keep_aspect_ratio: false,
            target_width: 0,
            target_height: 0,
            quality: None,
            size: Some(SizeSpec::Scale { factor: 4.0 }),
            conflict: ConflictPolicy::Rename,
        };
        tauri::async_runtime::block_on(batch_upscale(dto, chan, state.clone(), app.handle().clone())).unwrap();
        assert!(matches!(events.lock().unwrap().last(), Some(BatchProgress::Completed { successes: 1, .. })), "{:?}", events.lock().unwrap());
        let up = image::open(&target).unwrap().to_rgba8();
        let edge: Vec<_> = up.pixels().filter(|p| p[3] > 30 && p[3] < 220).collect();
        assert!(!edge.is_empty());
        let avg_r = edge.iter().map(|p| p[0] as u32).sum::<u32>() / edge.len() as u32;
        assert!(avg_r > 230, "edge red {avg_r} (dark fringe)");

        // A sub-folder that escapes the output folder is still refused.
        let (chan, events) = channel::<BatchProgress>();
        let dto = BatchUpscaleDto {
            items: vec![BatchItemDto { input_path: disc.to_string_lossy().into(), output_path: Some(out.join("..").join("escape.png").to_string_lossy().into()) }],
            backend: "cpu".into(),
            algorithm: "lanczos3".into(),
            keep_aspect_ratio: false,
            target_width: 0,
            target_height: 0,
            quality: None,
            size: Some(SizeSpec::Scale { factor: 2.0 }),
            conflict: ConflictPolicy::Rename,
        };
        tauri::async_runtime::block_on(batch_upscale(dto, chan, state.clone(), app.handle().clone())).unwrap();
        assert!(events.lock().unwrap().iter().any(|e| matches!(e, BatchProgress::ItemFailed { .. })));

        // Animated GIF: batch convert flags it.
        let gif = dir.join("anim.gif");
        {
            let f = std::fs::File::create(&gif).unwrap();
            let mut enc = image::codecs::gif::GifEncoder::new(f);
            let frames = [[255u8, 0, 0, 255], [0, 255, 0, 255]].map(|c| image::Frame::new(image::RgbaImage::from_pixel(8, 8, image::Rgba(c))));
            enc.encode_frames(frames).unwrap();
        }
        state.allow_read(&gif.to_string_lossy());
        let (chan, events) = channel::<BatchProgress>();
        let dto = BatchConvertDto { items: vec![gif.to_string_lossy().into()], format: "png".into(), quality: None, output_folder: None, conflict: ConflictPolicy::Rename, source_root: None };
        tauri::async_runtime::block_on(batch_convert(dto, chan, state.clone())).unwrap();
        assert!(events.lock().unwrap().iter().any(|e| matches!(e, BatchProgress::ItemCompleted { info: Some(i), .. } if i.animated)), "{:?}", events.lock().unwrap());

        // Batch AI without Vulkan: each item says it fell back.
        let exe_dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
        if crate::ai::locate(&exe_dir, None).exe.is_file() {
            std::env::set_var("VK_ICD_FILENAMES", "/nonexistent/icd.json");
            let (chan, events) = channel::<BatchProgress>();
            let dto = BatchUpscaleDto {
                items: vec![BatchItemDto { input_path: disc.to_string_lossy().into(), output_path: Some(dir.join("a").join("disc_ai.png").to_string_lossy().into()) }],
                backend: "ai".into(),
                algorithm: "realesrgan-anime".into(),
                keep_aspect_ratio: false,
                target_width: 0,
                target_height: 0,
                quality: None,
                size: Some(SizeSpec::Scale { factor: 2.0 }),
                conflict: ConflictPolicy::Rename,
            };
            tauri::async_runtime::block_on(batch_upscale(dto, chan, state.clone(), app.handle().clone())).unwrap();
            std::env::remove_var("VK_ICD_FILENAMES");
            assert!(
                events.lock().unwrap().iter().any(|e| matches!(e, BatchProgress::ItemCompleted { info: Some(i), .. } if i.fallback.as_deref().is_some_and(|f| f.contains("AI")))),
                "{:?}",
                events.lock().unwrap()
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn compare_regions_crop_same_area() {
        let src = gradient(100, 50);
        let out = src.resize_exact(400, 200, image::imageops::FilterType::Nearest);
        let (before, after, x, y, size) = compare_regions(&src, &out, 0.5, 0.5, 80);
        assert_eq!(size, 80);
        assert_eq!((x, y), (160, 60));
        assert_eq!(before.dimensions(), (80, 80));
        assert_eq!(after.dimensions(), (80, 80));
        // Nearest upscale of the same area must match the nearest output crop.
        use image::GenericImageView;
        assert_eq!(before.get_pixel(0, 0), after.get_pixel(0, 0));
        // Edge: crop clamps inside the image.
        let (_, _, x, y, _) = compare_regions(&src, &out, 1.0, 1.0, 80);
        assert_eq!((x, y), (320, 120));
    }
}
