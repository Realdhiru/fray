//! Optional static ffmpeg downloader and locator.

use std::path::PathBuf;
use std::process::Command;

pub struct FfmpegManager {
    bin_dir: PathBuf,
}

impl FfmpegManager {
    pub fn new() -> Self {
        let base = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("fray")
            .join("bin");
        Self { bin_dir: base }
    }

    pub fn binary_path(&self) -> PathBuf {
        let name = if cfg!(target_os = "windows") {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        self.bin_dir.join(name)
    }

    pub fn is_available(&self) -> bool {
        self.locate().is_some()
    }

    pub fn locate(&self) -> Option<PathBuf> {
        let local = self.binary_path();
        if local.exists() {
            return Some(local);
        }

        if let Ok(output) = Command::new("which").arg("ffmpeg").output() {
            if output.status.success() {
                let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path_str.is_empty() {
                    return Some(PathBuf::from(path_str));
                }
            }
        }
        None
    }
}
