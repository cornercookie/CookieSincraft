#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::Manager;

#[cfg(test)]
mod batch_test;
#[cfg(test)]
mod review_probe;
mod ai;
mod ai_ncnn;
mod commands;
mod converter;
mod cpu;
mod gpu;
mod settings;
mod upscaler;

use crate::commands::{
    add_recent_file, batch_convert, batch_upscale, cancel_job, check_path_exists, compare_crop,
    convert_image, export_image, load_image, load_image_from_base64, scan_folder, select_image,
    select_input_folder, select_multiple_images, select_output_folder, select_save_path, upscale,
    AppState,
};
use crate::settings::{read_settings, write_settings};

/// Shrink the window to fit the screen's work area (e.g. a 1080p laptop at 150%
/// scaling is only 1280×720 logical, smaller than the default 1360×880) and centre it.
fn fit_to_screen(window: &tauri::WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else { return };
    let scale = monitor.scale_factor();
    let area = monitor.work_area().size.to_logical::<f64>(scale);
    let Ok(size) = window.outer_size() else { return };
    let size = size.to_logical::<f64>(scale);
    let (max_w, max_h) = (area.width * 0.96, area.height * 0.96);
    if size.width > max_w || size.height > max_h {
        let _ = window.set_size(tauri::LogicalSize::new(size.width.min(max_w), size.height.min(max_h)));
    }
    let _ = window.center();
}

fn main() {
    tauri::Builder::default()
        .manage(AppState::new())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                fit_to_screen(&window);
                #[cfg(debug_assertions)]
                window.open_devtools();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            select_image,
            select_multiple_images,
            select_save_path,
            select_output_folder,
            load_image,
            load_image_from_base64,
            upscale,
            cancel_job,
            export_image,
            convert_image,
            read_settings,
            write_settings,
            add_recent_file,
            batch_upscale,
            check_path_exists,
            select_input_folder,
            scan_folder,
            batch_convert,
            compare_crop,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
