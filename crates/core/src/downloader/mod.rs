//! External tool managers for standalone yt-dlp and optional ffmpeg.

pub mod ffmpeg;
pub mod ytdlp;

pub use ffmpeg::FfmpegManager;
pub use ytdlp::{YtDlpError, YtDlpManager};
