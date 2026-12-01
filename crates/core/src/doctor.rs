//! Diagnostic doctor inspecting host CPU, RAM, GPUs, external tools, and audio playback.

use crate::downloader::{FfmpegManager, YtDlpManager};
use crate::engine::provider::{detect_hardware, HardwareProfile};
use cpal::traits::{DeviceTrait, HostTrait};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub hardware: HardwareProfile,
    pub ytdlp_installed: bool,
    pub ytdlp_path: Option<String>,
    pub ytdlp_version: Option<String>,
    pub ffmpeg_installed: bool,
    pub ffmpeg_path: Option<String>,
    pub ffmpeg_version: Option<String>,
    pub audio_device_name: Option<String>,
    pub audio_device_ok: bool,
    pub actionable_fixes: Vec<String>,
}

/// Run full system diagnostics and generate actionable report.
pub fn run_diagnostics() -> DoctorReport {
    let hardware = detect_hardware();
    let mut fixes = Vec::new();

    // Check yt-dlp
    let yt_mgr = YtDlpManager::new();
    let ytdlp_path_buf = yt_mgr.locate_ytdlp();
    let ytdlp_installed = ytdlp_path_buf.is_some();
    let ytdlp_path = ytdlp_path_buf.as_ref().map(|p| p.to_string_lossy().to_string());

    let ytdlp_version = ytdlp_path_buf.as_ref().and_then(|p| {
        std::process::Command::new(p)
            .arg("--version")
            .output()
            .ok()
            .and_then(|o| if o.status.success() { Some(String::from_utf8_lossy(&o.stdout).trim().to_string()) } else { None })
    });

    if !ytdlp_installed {
        fixes.push("yt-dlp is not in system PATH or ~/.local/share/fray/bin (apps like Parabolic bundle yt-dlp privately). fray automatically downloads standalone yt-dlp on first URL/search input, or run `fray update`.".to_string());
    }

    // Check ffmpeg
    let ff_mgr = FfmpegManager::new();
    let ffmpeg_path_buf = ff_mgr.locate();
    let ffmpeg_installed = ffmpeg_path_buf.is_some();
    let ffmpeg_path = ffmpeg_path_buf.as_ref().map(|p| p.to_string_lossy().to_string());

    let ffmpeg_version = ffmpeg_path_buf.as_ref().and_then(|p| {
        std::process::Command::new(p)
            .arg("-version")
            .output()
            .ok()
            .and_then(|o| {
                if o.status.success() {
                    let first_line = String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string();
                    Some(first_line)
                } else {
                    None
                }
            })
    });

    if !ffmpeg_installed {
        fixes.push("ffmpeg is not detected. Pure-Rust decoders (symphonia) handle FLAC/WAV/MP3/M4A natively. If you plan to remux videos or process WebM Opus, install ffmpeg or allow fray to download a static binary.".to_string());
    }

    // Check audio output device via CPAL
    let host = cpal::default_host();
    let (audio_device_name, audio_device_ok) = match host.default_output_device() {
        Some(dev) => {
            let name = dev.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "Default Audio Device".to_string());
            (Some(name), true)
        }
        None => {
            fixes.push("No active audio output device found. Connect headphones or speakers to enable real-time preview.".to_string());
            (None, false)
        }
    };

    if hardware.available_memory_mb < 3000 {
        fixes.push(format!(
            "Available memory is low ({} MB). fray will automatically operate in Fast potato mode with INT8 quantization to avoid out-of-memory errors.",
            hardware.available_memory_mb
        ));
    }

    DoctorReport {
        hardware,
        ytdlp_installed,
        ytdlp_path,
        ytdlp_version,
        ffmpeg_installed,
        ffmpeg_path,
        ffmpeg_version,
        audio_device_name,
        audio_device_ok,
        actionable_fixes: fixes,
    }
}
