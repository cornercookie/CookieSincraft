//! Prototype (docs/[#6]評估Real-ESRGAN-AI超解析): Real-ESRGAN AI upscaling through the
//! official `realesrgan-ncnn-vulkan` executable, run as a Tauri sidecar process.
//!
//! NOT wired into the app yet: no IPC command, no UI, not listed in `main.rs`. It is
//! compiled only by `tests/ai_ncnn_prototype.rs` (via `#[path]`) so the evaluation
//! can exercise the real binary in Docker (Mesa lavapipe software Vulkan).
//!
//! Why a sidecar: the executable bundles ncnn + Vulkan compute kernels (~6.2 MB on
//! Windows), already handles tiling, VRAM-based tile size and fp16, and runs on
//! NVIDIA / AMD / Intel GPUs. The cost is a child process and no CPU path: when no
//! Vulkan device exists it prints `invalid gpu device` and exits 255, so callers
//! must fall back to the existing GPU/CPU algorithms.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Real-ESRGAN models shipped with realesrgan-ncnn-vulkan (BSD-3-Clause weights).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiModel {
    /// `realesr-animevideov3` (SRVGGNetCompact): 1.2 MB, fast, anime / line art. x2/x3/x4.
    AnimeVideoV3,
    /// `realesrgan-x4plus-anime` (RRDBNet 6 blocks): 8.9 MB, anime illustrations. x4 only.
    X4PlusAnime,
    /// `realesrgan-x4plus` (RRDBNet 23 blocks): 33 MB, photos. x4 only.
    X4Plus,
}

impl AiModel {
    /// Model name passed to `-n` (matches `models/<name>.param|.bin`).
    pub fn ncnn_name(self) -> &'static str {
        match self {
            AiModel::AnimeVideoV3 => "realesr-animevideov3",
            AiModel::X4PlusAnime => "realesrgan-x4plus-anime",
            AiModel::X4Plus => "realesrgan-x4plus",
        }
    }

    /// Native scale factors the model supports.
    pub fn scales(self) -> &'static [u32] {
        match self {
            AiModel::AnimeVideoV3 => &[2, 3, 4],
            AiModel::X4PlusAnime | AiModel::X4Plus => &[4],
        }
    }
}

/// Errors from the sidecar.
#[derive(Debug)]
pub enum AiError {
    /// Executable or model files are missing.
    NotInstalled(String),
    /// No usable Vulkan GPU (`invalid gpu device` / `vkCreateInstance failed`).
    NoVulkanDevice,
    /// Requested scale is not supported by the model.
    UnsupportedScale(u32),
    /// The user cancelled; the child process was killed.
    Cancelled,
    /// Any other failure (exit code + last stderr lines).
    Failed(String),
}

impl std::fmt::Display for AiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AiError::NotInstalled(m) => write!(f, "AI model not installed: {m}"),
            AiError::NoVulkanDevice => write!(f, "no Vulkan GPU available for AI upscaling"),
            AiError::UnsupportedScale(s) => write!(f, "scale {s}x not supported by this model"),
            AiError::Cancelled => write!(f, "cancelled"),
            AiError::Failed(m) => write!(f, "AI upscaling failed: {m}"),
        }
    }
}

impl std::error::Error for AiError {}

/// Location of the sidecar executable and its `models/` directory.
#[derive(Debug, Clone)]
pub struct NcnnSidecar {
    pub exe: PathBuf,
    pub models_dir: PathBuf,
}

/// Per-job options.
#[derive(Debug, Clone, Default)]
pub struct AiOptions {
    /// `-g`: GPU index; `None` = executable's default (auto).
    pub gpu_id: Option<u32>,
    /// `-t`: tile size; `None`/0 = auto from free VRAM. Smaller = less VRAM, slower.
    pub tile: Option<u32>,
    /// `-x`: test-time augmentation (8x slower, slightly cleaner).
    pub tta: bool,
}

/// Parse a progress line such as `37.50%` into 0.0..=1.0.
pub fn parse_progress(line: &str) -> Option<f32> {
    let t = line.trim();
    let num = t.strip_suffix('%')?;
    num.trim()
        .parse::<f32>()
        .ok()
        .map(|p| (p / 100.0).clamp(0.0, 1.0))
}

fn looks_like_no_vulkan(stderr: &str) -> bool {
    stderr.contains("invalid gpu device") || stderr.contains("vkCreateInstance failed")
}

impl NcnnSidecar {
    /// Check that the executable and the model's `.param` / `.bin` exist.
    pub fn check_installed(&self, model: AiModel, scale: u32) -> Result<(), AiError> {
        if !self.exe.is_file() {
            return Err(AiError::NotInstalled(self.exe.display().to_string()));
        }
        let stem = match model {
            AiModel::AnimeVideoV3 => format!("{}-x{scale}", model.ncnn_name()),
            _ => model.ncnn_name().to_string(),
        };
        for ext in ["param", "bin"] {
            let p = self.models_dir.join(format!("{stem}.{ext}"));
            if !p.is_file() {
                return Err(AiError::NotInstalled(p.display().to_string()));
            }
        }
        Ok(())
    }

    /// Upscale `input` into `output` (PNG) by `scale`. `progress` gets 0.0..=1.0.
    /// Setting `cancel` kills the child process within ~100 ms.
    pub fn upscale(
        &self,
        input: &Path,
        output: &Path,
        model: AiModel,
        scale: u32,
        opts: &AiOptions,
        mut progress: impl FnMut(f32),
        cancel: Arc<AtomicBool>,
    ) -> Result<(), AiError> {
        if !model.scales().contains(&scale) {
            return Err(AiError::UnsupportedScale(scale));
        }
        self.check_installed(model, scale)?;
        let mut cmd = Command::new(&self.exe);
        cmd.arg("-i")
            .arg(input)
            .arg("-o")
            .arg(output)
            .arg("-n")
            .arg(model.ncnn_name())
            .arg("-s")
            .arg(scale.to_string())
            .arg("-m")
            .arg(&self.models_dir)
            .arg("-f")
            .arg("png")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        if let Some(g) = opts.gpu_id {
            cmd.arg("-g").arg(g.to_string());
        }
        if let Some(t) = opts.tile.filter(|t| *t > 0) {
            cmd.arg("-t").arg(t.to_string());
        }
        if opts.tta {
            cmd.arg("-x");
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| AiError::NotInstalled(e.to_string()))?;
        let mut stderr = child.stderr.take().expect("piped stderr");
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let reader = std::thread::spawn(move || {
            let mut buf = [0u8; 512];
            let mut line = String::new();
            let mut all = String::new();
            while let Ok(n) = stderr.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    if b == b'\n' || b == b'\r' {
                        if !line.is_empty() {
                            let _ = tx.send(line.clone());
                            all.push_str(&line);
                            all.push('\n');
                            line.clear();
                        }
                    } else {
                        line.push(b as char);
                    }
                }
            }
            if !line.is_empty() {
                all.push_str(&line);
            }
            all
        });
        let status = loop {
            while let Ok(l) = rx.try_recv() {
                if let Some(p) = parse_progress(&l) {
                    progress(p);
                }
            }
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(output);
                return Err(AiError::Cancelled);
            }
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                Err(e) => return Err(AiError::Failed(e.to_string())),
            }
        };
        let log = reader.join().unwrap_or_default();
        if looks_like_no_vulkan(&log) {
            return Err(AiError::NoVulkanDevice);
        }
        if !status.success() || !output.is_file() {
            let tail: Vec<&str> = log.lines().rev().take(3).collect();
            return Err(AiError::Failed(format!(
                "exit {:?}: {}",
                status.code(),
                tail.join(" | ")
            )));
        }
        progress(1.0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_parse() {
        assert_eq!(parse_progress("37.50%"), Some(0.375));
        assert_eq!(parse_progress("100.00%\r"), Some(1.0));
        assert_eq!(parse_progress("[0 llvmpipe]  queueC=0[1]"), None);
    }

    #[test]
    fn no_vulkan_detection() {
        assert!(looks_like_no_vulkan(
            "vkCreateInstance failed -9\ninvalid gpu device"
        ));
        assert!(!looks_like_no_vulkan("0.00%\n100.00%"));
    }

    #[test]
    fn scales_are_checked() {
        assert!(AiModel::AnimeVideoV3.scales().contains(&2));
        assert!(!AiModel::X4Plus.scales().contains(&2));
    }
}
