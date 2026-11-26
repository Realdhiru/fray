//! Audio encoding for fray:
//! - Pure Rust FLAC encoding (`flacenc`)
//! - WAV 24-bit PCM & 32-bit float (`hound`)
//! - MP3 320k CBR (`mp3lame-encoder`)
//! - Sidecar JSON audit export metadata
//! - Video remuxing with audio replacement (via external ffmpeg)

use flacenc::bitsink::MemSink;
use flacenc::component::BitRepr;
use flacenc::error::Verify;
use hound::{WavSpec, WavWriter};
use mp3lame_encoder::{Bitrate, Builder as LameBuilder, DualPcm, Quality};
use serde::{Deserialize, Serialize};
use std::mem::MaybeUninit;
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EncodeError {
    #[error("I/O error during export: {0}")]
    Io(#[from] std::io::Error),
    #[error("WAV encoding error: {0}")]
    Wav(#[from] hound::Error),
    #[error("FLAC encoding error: {0}")]
    Flac(String),
    #[error("MP3 encoding error: {0}")]
    Mp3(String),
    #[error("Video remux error: {0}")]
    Remux(String),
}

/// Target audio output format options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputFormat {
    Flac,
    Wav24,
    Wav32Float,
    Mp3_320,
}

impl OutputFormat {
    pub fn extension(&self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::Wav24 | Self::Wav32Float => "wav",
            Self::Mp3_320 => "mp3",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Flac => "FLAC (Lossless 24-bit)",
            Self::Wav24 => "WAV (24-bit PCM)",
            Self::Wav32Float => "WAV (32-bit Float)",
            Self::Mp3_320 => "MP3 (320 kbps CBR)",
        }
    }
}

/// Sidecar JSON audit metadata recording source, models, settings, and metrics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SidecarMetadata {
    pub fray_version: String,
    pub timestamp_utc: String,
    pub source_path: String,
    pub source_sha256: String,
    pub pipeline_mode: String,
    pub quality_preset: String,
    pub provider_used: String,
    pub models: Vec<ModelAuditInfo>,
    pub residual_null_db: Option<f32>,
    pub integrated_lufs: Option<f32>,
    pub stems_exported: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelAuditInfo {
    pub id: String,
    pub name: String,
    pub architecture: String,
    pub sha256: String,
    pub license: String,
}

/// Encode multi-channel planar audio to target format and write to disk.
pub fn encode_audio_file<P: AsRef<Path>>(
    path: P,
    audio: &[Vec<f32>],
    sample_rate: u32,
    format: OutputFormat,
) -> Result<(), EncodeError> {
    let p = path.as_ref();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }

    match format {
        OutputFormat::Wav24 => encode_wav_24(p, audio, sample_rate),
        OutputFormat::Wav32Float => encode_wav_32f(p, audio, sample_rate),
        OutputFormat::Flac => encode_flac(p, audio, sample_rate),
        OutputFormat::Mp3_320 => encode_mp3_320(p, audio, sample_rate),
    }
}

fn encode_wav_24(path: &Path, audio: &[Vec<f32>], sample_rate: u32) -> Result<(), EncodeError> {
    let channels = audio.len() as u16;
    let spec = WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 24,
        sample_format: hound::SampleFormat::Int,
    };

    let mut writer = WavWriter::create(path, spec)?;
    let num_samples = if !audio.is_empty() { audio[0].len() } else { 0 };

    for i in 0..num_samples {
        for ch in 0..audio.len() {
            let clamped = audio[ch][i].clamp(-1.0, 1.0);
            let val = (clamped * 8388607.0).round() as i32;
            writer.write_sample(val)?;
        }
    }

    writer.finalize()?;
    Ok(())
}

fn encode_wav_32f(path: &Path, audio: &[Vec<f32>], sample_rate: u32) -> Result<(), EncodeError> {
    let channels = audio.len() as u16;
    let spec = WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };

    let mut writer = WavWriter::create(path, spec)?;
    let num_samples = if !audio.is_empty() { audio[0].len() } else { 0 };

    for i in 0..num_samples {
        for ch in 0..audio.len() {
            writer.write_sample(audio[ch][i])?;
        }
    }

    writer.finalize()?;
    Ok(())
}

fn encode_flac(path: &Path, audio: &[Vec<f32>], sample_rate: u32) -> Result<(), EncodeError> {
    let channels = audio.len();
    let num_samples = if !audio.is_empty() { audio[0].len() } else { 0 };

    // Convert f32 planar to 24-bit i32 interleaved
    let bits_per_sample = 24;
    let mut interleaved_i32 = Vec::with_capacity(num_samples * channels);
    for i in 0..num_samples {
        for ch in 0..channels {
            let clamped = audio[ch][i].clamp(-1.0, 1.0);
            let val = (clamped * 8388607.0).round() as i32;
            interleaved_i32.push(val);
        }
    }

    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|e| EncodeError::Flac(format!("Invalid flac configuration: {:?}", e)))?;

    let source = flacenc::source::MemSource::from_samples(
        &interleaved_i32,
        channels,
        bits_per_sample,
        sample_rate as usize,
    );

    let flac_stream = flacenc::encode_with_fixed_block_size(
        &config,
        source,
        4096,
    )
    .map_err(|e| EncodeError::Flac(format!("flacenc error: {:?}", e)))?;

    let mut sink = MemSink::<u8>::new();
    flac_stream.write(&mut sink)
        .map_err(|e| EncodeError::Flac(format!("FLAC write error: {:?}", e)))?;

    std::fs::write(path, sink.as_slice())?;
    Ok(())
}

fn encode_mp3_320(path: &Path, audio: &[Vec<f32>], sample_rate: u32) -> Result<(), EncodeError> {
    let channels = audio.len();
    let num_samples = if !audio.is_empty() { audio[0].len() } else { 0 };

    let mut builder = LameBuilder::new().ok_or_else(|| EncodeError::Mp3("Failed to create LAME builder".to_string()))?;
    builder
        .set_num_channels(channels as u8)
        .map_err(|e| EncodeError::Mp3(format!("{:?}", e)))?;
    builder
        .set_sample_rate(sample_rate)
        .map_err(|e| EncodeError::Mp3(format!("{:?}", e)))?;
    builder
        .set_brate(Bitrate::Kbps320)
        .map_err(|e| EncodeError::Mp3(format!("{:?}", e)))?;
    builder
        .set_quality(Quality::Best)
        .map_err(|e| EncodeError::Mp3(format!("{:?}", e)))?;

    let mut encoder = builder
        .build()
        .map_err(|e| EncodeError::Mp3(format!("{:?}", e)))?;

    let mut left_i16 = Vec::with_capacity(num_samples);
    let mut right_i16 = Vec::with_capacity(num_samples);

    for i in 0..num_samples {
        let l = (audio[0][i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
        let r = if channels > 1 {
            (audio[1][i].clamp(-1.0, 1.0) * 32767.0).round() as i16
        } else {
            l
        };
        left_i16.push(l);
        right_i16.push(r);
    }

    let input = DualPcm {
        left: &left_i16,
        right: &right_i16,
    };

    let mut mp3_buffer = Vec::new();
    let estimated_size = mp3lame_encoder::max_required_buffer_size(num_samples);
    let mut chunk_buf = vec![MaybeUninit::uninit(); estimated_size];

    let encoded_len = encoder
        .encode(input, &mut chunk_buf)
        .map_err(|e| EncodeError::Mp3(format!("{:?}", e)))?;
    for i in 0..encoded_len {
        mp3_buffer.push(unsafe { chunk_buf[i].assume_init() });
    }

    let flush_len = encoder
        .flush::<mp3lame_encoder::FlushNoGap>(&mut chunk_buf)
        .map_err(|e| EncodeError::Mp3(format!("{:?}", e)))?;
    for i in 0..flush_len {
        mp3_buffer.push(unsafe { chunk_buf[i].assume_init() });
    }

    std::fs::write(path, mp3_buffer)?;
    Ok(())
}

/// Write sidecar JSON audit file next to exported audio.
pub fn write_sidecar_json<P: AsRef<Path>>(
    audio_path: P,
    metadata: &SidecarMetadata,
) -> Result<PathBuf, EncodeError> {
    let p = audio_path.as_ref();
    let sidecar_path = if p.extension().map_or(false, |ext| ext == "json") {
        p.to_path_buf()
    } else {
        p.with_extension(format!("{}.json", p.extension().unwrap_or_default().to_str().unwrap_or("")))
    };
    let json_str = serde_json::to_string_pretty(metadata)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
    std::fs::write(&sidecar_path, json_str)?;
    Ok(sidecar_path)
}

/// Remux exported audio into source video container using external ffmpeg.
pub fn remux_video_with_audio<P1: AsRef<Path>, P2: AsRef<Path>, P3: AsRef<Path>>(
    video_input: P1,
    audio_input: P2,
    output_video: P3,
) -> Result<(), EncodeError> {
    let v_in = video_input.as_ref();
    let a_in = audio_input.as_ref();
    let out = output_video.as_ref();

    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-i", v_in.to_str().unwrap_or(""),
            "-i", a_in.to_str().unwrap_or(""),
            "-c:v", "copy",
            "-c:a", "aac",
            "-b:a", "320k",
            "-map", "0:v:0",
            "-map", "1:a:0",
            "-shortest",
            out.to_str().unwrap_or(""),
        ])
        .status()
        .map_err(|e| EncodeError::Remux(format!("ffmpeg failed to execute: {}", e)))?;

    if !status.success() {
        return Err(EncodeError::Remux(format!("ffmpeg exited with non-zero status: {:?}", status)));
    }

    Ok(())
}
