//! Standalone `yt-dlp` downloader, safe process invocation, and auto-updater.

use std::fs::{self, File};
use std::io::Write;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum YtDlpError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Network download failed: {0}")]
    Network(String),
    #[error("Invalid media URL: {0}")]
    InvalidUrl(String),
    #[error("yt-dlp extraction failed: {0}")]
    ExtractionFailed(String),
}

pub struct YtDlpManager {
    bin_dir: PathBuf,
}

impl YtDlpManager {
    pub fn new() -> Self {
        let base = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("fray")
            .join("bin");
        let _ = fs::create_dir_all(&base);
        Self { bin_dir: base }
    }

    pub fn binary_path(&self) -> PathBuf {
        let name = if cfg!(target_os = "windows") {
            "yt-dlp.exe"
        } else {
            "yt-dlp"
        };
        self.bin_dir.join(name)
    }

    /// Check if yt-dlp is available in fray's data dir or system PATH.
    pub fn locate_ytdlp(&self) -> Option<PathBuf> {
        let local = self.binary_path();
        if local.exists() {
            return Some(local);
        }

        // Check system PATH (cross-platform without external `which` binary)
        let bin_name = if cfg!(target_os = "windows") { "yt-dlp.exe" } else { "yt-dlp" };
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

    /// Download standalone yt-dlp binary into data dir.
    pub fn install_standalone(&self) -> Result<PathBuf, YtDlpError> {
        let url = if cfg!(target_os = "windows") {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
        } else if cfg!(target_os = "macos") {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
        } else if cfg!(target_arch = "aarch64") {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64"
        } else {
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp"
        };

        let response = ureq::get(url)
            .call()
            .map_err(|e| YtDlpError::Network(format!("Failed to download yt-dlp: {}", e)))?;

        let bytes = response
            .into_body()
            .read_to_vec()
            .map_err(|e| YtDlpError::Network(e.to_string()))?;

        let target = self.binary_path();
        let mut file = File::create(&target)?;
        file.write_all(&bytes)?;
        file.flush()?;

        #[cfg(unix)]
        {
            let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o755));
        }

        Ok(target)
    }

    /// Check for yt-dlp self-update if older than 24 hours.
    pub fn maybe_auto_update(&self) {
        let path = self.binary_path();
        if !path.exists() {
            return;
        }

        if let Ok(metadata) = fs::metadata(&path) {
            if let Ok(modified) = metadata.modified() {
                if let Ok(elapsed) = SystemTime::now().duration_since(modified) {
                    if elapsed > Duration::from_secs(86400) {
                        tracing::info!("Checking yt-dlp update (older than 24 hours)...");
                        let _ = Command::new(&path).arg("-U").status();
                    }
                }
            }
        }
    }

    /// Extract audio from URL or search query with safe argument arrays.
    /// Prefers m4a/aac so symphonia can decode pure-Rust without ffmpeg.
    pub fn download_audio(
        &self,
        url_or_query: &str,
        output_dir: &Path,
    ) -> Result<PathBuf, YtDlpError> {
        let trimmed = url_or_query.trim();
        let target = if trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.starts_with("ytsearch") {
            trimmed.to_string()
        } else if !Path::new(trimmed).exists() {
            // Treat song title or text query as YouTube top match search
            format!("ytsearch1:{}", trimmed)
        } else {
            return Err(YtDlpError::InvalidUrl(url_or_query.to_string()));
        };

        let yt_path = match self.locate_ytdlp() {
            Some(p) => p,
            None => self.install_standalone()?,
        };

        let out_template = output_dir.join("%(title).80s-%(id)s.%(ext)s");

        // Format selector: prefer m4a/aac (direct symphonia decode)
        let format_spec = "bestaudio[ext=m4a]/bestaudio/best";

        let mut cmd = Command::new(&yt_path);
        cmd.args([
            "--no-playlist",
            "-f", format_spec,
            "--no-warnings",
            "-o", out_template.to_str().unwrap_or(""),
            "--print", "after_move:filepath",
            &target,
        ]);

        let output = cmd.output().map_err(|e| YtDlpError::ExtractionFailed(e.to_string()))?;

        if !output.status.success() {
            // Auto-retry with self-update if extraction failed
            tracing::warn!("yt-dlp extraction failed. Attempting self-update and retry...");
            let _ = Command::new(&yt_path).arg("-U").status();

            let retry_output = Command::new(&yt_path)
                .args([
                    "--no-playlist",
                    "-f", format_spec,
                    "-o", out_template.to_str().unwrap_or(""),
                    "--print", "after_move:filepath",
                    &target,
                ])
                .output()
                .map_err(|e| YtDlpError::ExtractionFailed(e.to_string()))?;

            if !retry_output.status.success() {
                let err_msg = String::from_utf8_lossy(&retry_output.stderr).to_string();
                return Err(YtDlpError::ExtractionFailed(err_msg));
            }

            let downloaded_file = String::from_utf8_lossy(&retry_output.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .last()
                .unwrap_or("")
                .trim()
                .to_string();
            return Ok(PathBuf::from(downloaded_file));
        }

        let downloaded_file = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .last()
            .unwrap_or("")
            .trim()
            .to_string();
        Ok(PathBuf::from(downloaded_file))
    }
}
