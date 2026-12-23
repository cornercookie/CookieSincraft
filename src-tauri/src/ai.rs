//! AI upscaler (task #7): Real-ESRGAN through the bundled `realesrgan-ncnn-vulkan`
//! sidecar (`ai_ncnn.rs`).
//!
//! Pipeline for one image:
//! 1. Plan the model pass (`plan`): the anime model runs x2/x3/x4 (smallest factor that
//!    reaches the target), the photo model always x4. When the model output would be
//!    larger than the app's output limits, the input is first shrunk (Lanczos3) so the
//!    model lands on the target size instead.
//! 2. Write the RGB pixels to a private temp PNG, run the sidecar, read the result.
//! 3. Lanczos3 to the exact target size (keeps the aspect rule from `SizeSpec`).
//! 4. Transparency: the model only sees RGB; the alpha channel is resized separately
//!    with Lanczos3 and put back, so transparent PNGs keep their mask.
//!
//! Errors are returned as `UpscaleError`; `commands.rs` turns any non-cancel error into
//! the existing fallback (Anime4K on the GPU for the anime model, CPU Lanczos3 last).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::{DynamicImage, GenericImageView, GrayImage, RgbaImage};

use crate::ai_ncnn::{AiError, AiModel, AiOptions, NcnnSidecar};
use crate::cpu::CpuUpscaler;
use crate::upscaler::{Algorithm, Backend, UpscaleControl, UpscaleError, UpscaleJob, Upscaler};

/// Largest intermediate (model output) side and buffer the AI path will produce.
/// Matches the app's output limits (`commands::validate_dimensions`).
const MAX_SIDE: u64 = 8192;
const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// File name of the sidecar next to the app executable (Tauri strips the target
/// triple when bundling `externalBin`).
pub fn sidecar_file_name() -> &'static str {
    if cfg!(windows) {
        "realesrgan-ncnn-vulkan.exe"
    } else {
        "realesrgan-ncnn-vulkan"
    }
}

/// Model folder name inside the resource directory (see `tauri.conf.json`).
pub const MODELS_DIR: &str = "realesrgan-models";

/// Find the sidecar and models. Tauri places `externalBin` next to the main
/// executable and resources under the resource directory (the install folder on
/// Windows). Falls back to the executable folder for both.
pub fn locate(exe_dir: &Path, resource_dir: Option<&Path>) -> NcnnSidecar {
    let mut exe_dir = exe_dir.to_path_buf();
    // Debug builds only: `cargo test` binaries live in target/<profile>/deps while
    // tauri-build copies the sidecar to target/<profile>/.
    if cfg!(debug_assertions) && !exe_dir.join(sidecar_file_name()).is_file() {
        if let Some(parent) = exe_dir.parent().filter(|p| p.join(sidecar_file_name()).is_file()) {
            exe_dir = parent.to_path_buf();
        }
    }
    let exe_dir = exe_dir.as_path();
    let exe = exe_dir.join(sidecar_file_name());
    let models_dir = resource_dir
        .map(|r| r.join(MODELS_DIR))
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| exe_dir.join(MODELS_DIR));
    NcnnSidecar { exe, models_dir }
}

/// Which model an algorithm maps to.
pub fn model_for(algorithm: Algorithm) -> Option<AiModel> {
    match algorithm {
        Algorithm::RealEsrganAnime => Some(AiModel::AnimeVideoV3),
        Algorithm::RealEsrganPhoto => Some(AiModel::X4Plus),
        _ => None,
    }
}

/// How one image is processed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// Shrink the input to this size before the model (`None` = use as is).
    pub pre: Option<(u32, u32)>,
    /// Model scale factor (2, 3 or 4).
    pub scale: u32,
}

fn fits(w: u64, h: u64) -> bool {
    w <= MAX_SIDE && h <= MAX_SIDE && w * h * 4 <= MAX_BYTES
}

/// Decide the model pass. Returns `None` when the target is not larger than the
/// source (AI is pointless for shrinking; plain Lanczos3 is used).
pub fn plan(model: AiModel, src: (u32, u32), target: (u32, u32)) -> Option<Plan> {
    let (sw, sh) = (src.0.max(1) as f64, src.1.max(1) as f64);
    let factor = (target.0 as f64 / sw).max(target.1 as f64 / sh);
    if factor <= 1.0 + 1e-6 {
        return None;
    }
    let scale = *model
        .scales()
        .iter()
        .find(|&&s| s as f64 + 1e-6 >= factor)
        .unwrap_or(model.scales().last().unwrap());
    let (iw, ih) = (src.0 as u64 * scale as u64, src.1 as u64 * scale as u64);
    let pre = if fits(iw, ih) {
        None
    } else {
        // Shrink so that the model output is (about) the target size.
        let pw = ((target.0 as f64 / scale as f64).ceil() as u32).clamp(1, src.0);
        let ph = ((target.1 as f64 / scale as f64).ceil() as u32).clamp(1, src.1);
        Some((pw, ph))
    };
    Some(Plan { pre, scale })
}

fn lanczos(job: &UpscaleJob, image: &DynamicImage, w: u32, h: u32, control: &UpscaleControl) -> Result<DynamicImage, UpscaleError> {
    if image.dimensions() == (w, h) {
        return Ok(image.clone());
    }
    let mut j = job.clone();
    j.backend = Backend::Cpu;
    j.algorithm = Algorithm::Lanczos3;
    j.target_width = w;
    j.target_height = h;
    CpuUpscaler.upscale_with_control(&j, image, control.clone())
}

/// True when the image has an alpha channel that is not fully opaque.
fn has_transparency(image: &DynamicImage) -> bool {
    image.color().has_alpha() && image.to_rgba8().pixels().any(|p| p.0[3] != 255)
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Private per-job temp folder under `%TEMP%/cookiesincraft/` (cleaned on drop and by
/// the app's stale-temp cleanup at startup).
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Result<Self, UpscaleError> {
        let dir = std::env::temp_dir().join("cookiesincraft").join(format!(
            "ai-{}-{}",
            std::process::id(),
            TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).map_err(|e| UpscaleError::Io(e.to_string()))?;
        Ok(Self(dir))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Real-ESRGAN upscaler (`Backend::Ai`).
pub struct AiUpscaler {
    pub sidecar: NcnnSidecar,
    pub options: AiOptions,
}

impl AiUpscaler {
    pub fn new(sidecar: NcnnSidecar) -> Self {
        Self { sidecar, options: AiOptions::default() }
    }
}

fn map_ai_error(e: AiError) -> UpscaleError {
    match e {
        AiError::Cancelled => UpscaleError::Cancelled("job cancelled during AI upscale".into()),
        AiError::NoVulkanDevice => UpscaleError::BackendUnavailable(
            "找不到可用的 Vulkan 顯示卡，無法執行 AI 放大".into(),
        ),
        AiError::NotInstalled(m) => {
            UpscaleError::BackendUnavailable(format!("AI 放大元件未安裝：{m}"))
        }
        AiError::UnsupportedScale(s) => {
            UpscaleError::UnsupportedAlgorithm(format!("AI 模型不支援 {s} 倍"))
        }
        AiError::Failed(m) => UpscaleError::Unknown(format!("AI 放大失敗：{m}")),
    }
}

impl Upscaler for AiUpscaler {
    fn upscale(&self, job: &UpscaleJob, image: &DynamicImage) -> Result<DynamicImage, UpscaleError> {
        self.upscale_with_control(job, image, UpscaleControl::none())
    }

    fn supports_backend(&self, backend: Backend) -> bool {
        matches!(backend, Backend::Ai)
    }

    fn fallback_available(&self) -> bool {
        true
    }

    fn upscale_with_control(
        &self,
        job: &UpscaleJob,
        image: &DynamicImage,
        control: UpscaleControl,
    ) -> Result<DynamicImage, UpscaleError> {
        let model = model_for(job.algorithm).ok_or_else(|| {
            UpscaleError::UnsupportedAlgorithm(format!(
                "AI upscaler does not support algorithm {:?}",
                job.algorithm
            ))
        })?;
        let (tw, th) = (job.target_width, job.target_height);
        let Some(plan) = plan(model, image.dimensions(), (tw, th)) else {
            // Not an enlargement: AI adds nothing.
            return lanczos(job, image, tw, th, &control);
        };
        if control.is_cancelled() {
            return Err(UpscaleError::Cancelled("job cancelled before AI upscale".into()));
        }

        let src = match plan.pre {
            Some((w, h)) => lanczos(job, image, w, h, &control)?,
            None => image.clone(),
        };
        let transparent = has_transparency(&src);

        let tmp = TempDir::new()?;
        let input = tmp.0.join("in.png");
        let output = tmp.0.join("out.png");
        DynamicImage::ImageRgb8(src.to_rgb8())
            .save(&input)
            .map_err(|e| UpscaleError::Io(format!("AI temp write: {e}")))?;

        let mut last = None;
        let progress = |p: f32| {
            let _ = control.report_progress((p * 1000.0) as usize, 1000, &mut last);
        };
        self.sidecar
            .upscale(&input, &output, model, plan.scale, &self.options, progress, control.cancel.clone())
            .map_err(map_ai_error)?;

        let ai = image::open(&output).map_err(|e| UpscaleError::Decode(format!("AI output: {e}")))?;
        let expected = (src.width() * plan.scale, src.height() * plan.scale);
        if ai.dimensions() != expected {
            return Err(UpscaleError::Unknown(format!(
                "AI output is {:?}, expected {:?}",
                ai.dimensions(),
                expected
            )));
        }
        let rgb = lanczos(job, &ai, tw, th, &control)?;
        if !transparent {
            return Ok(DynamicImage::ImageRgb8(rgb.to_rgb8()));
        }
        // Resize the alpha mask separately and recombine.
        let alpha: GrayImage = GrayImage::from_fn(src.width(), src.height(), |x, y| {
            image::Luma([src.get_pixel(x, y).0[3]])
        });
        let alpha_up = lanczos(job, &DynamicImage::ImageLuma8(alpha), tw, th, &control)?.to_luma8();
        let rgb = rgb.to_rgb8();
        let out = RgbaImage::from_fn(tw, th, |x, y| {
            let c = rgb.get_pixel(x, y).0;
            image::Rgba([c[0], c[1], c[2], alpha_up.get_pixel(x, y).0[0]])
        });
        Ok(DynamicImage::ImageRgba8(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anime_picks_smallest_scale_that_reaches_target() {
        let m = AiModel::AnimeVideoV3;
        assert_eq!(plan(m, (100, 50), (150, 75)).unwrap().scale, 2);
        assert_eq!(plan(m, (100, 50), (200, 100)).unwrap().scale, 2);
        assert_eq!(plan(m, (100, 50), (250, 125)).unwrap().scale, 3);
        assert_eq!(plan(m, (100, 50), (400, 200)).unwrap().scale, 4);
        // Beyond 4x: model x4, then Lanczos3 for the rest.
        assert_eq!(plan(m, (100, 50), (800, 400)).unwrap().scale, 4);
    }

    #[test]
    fn photo_is_always_x4_and_shrinking_skips_ai() {
        assert_eq!(plan(AiModel::X4Plus, (100, 50), (150, 75)).unwrap().scale, 4);
        assert!(plan(AiModel::X4Plus, (100, 50), (100, 50)).is_none());
        assert!(plan(AiModel::X4Plus, (100, 50), (50, 25)).is_none());
    }

    #[test]
    fn oversized_intermediate_shrinks_input_first() {
        // 4000x3000 photo to 6000x4500: x4 would be 16000x12000, too big.
        let p = plan(AiModel::X4Plus, (4000, 3000), (6000, 4500)).unwrap();
        assert_eq!(p.scale, 4);
        assert_eq!(p.pre, Some((1500, 1125)));
        // Small images run the model on the original pixels.
        assert_eq!(plan(AiModel::X4Plus, (1000, 750), (2000, 1500)).unwrap().pre, None);
    }

    #[test]
    fn locate_prefers_resource_dir_models() {
        let base = std::env::temp_dir().join(format!("cs-ai-locate-{}", std::process::id()));
        let res = base.join("res");
        std::fs::create_dir_all(res.join(MODELS_DIR)).unwrap();
        let s = locate(&base, Some(&res));
        assert_eq!(s.models_dir, res.join(MODELS_DIR));
        assert_eq!(s.exe, base.join(sidecar_file_name()));
        let s = locate(&base, Some(&base.join("missing")));
        assert_eq!(s.models_dir, base.join(MODELS_DIR));
        let _ = std::fs::remove_dir_all(&base);
    }
}
