//! Optional static ffmpeg downloader and locator.

use std::path::PathBuf;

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

        let bin_name = if cfg!(target_os = "windows") { "ffmpeg.exe" } else { "ffmpeg" };
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(bin_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }
}
