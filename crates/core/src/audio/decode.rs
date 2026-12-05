//! Pure Rust audio decoding using `symphonia` with optional `ffmpeg` fallback.

use std::fs::File;
use std::path::Path;
use std::process::Command;
use symphonia::core::audio::{Audio, GenericAudioBufferRef};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use thiserror::Error;

/// Human-readable codec name (e.g. "FLAC"), falling back to the raw id.
fn codec_label(id: symphonia::core::codecs::audio::AudioCodecId) -> String {
    symphonia::default::get_codecs()
        .get_audio_decoder(id)
        .map(|d| d.codec.info.long_name.to_string())
        .unwrap_or_else(|| format!("{id:?}"))
}

#[derive(Debug, Error)]
pub enum DecodeError {
    #[error("File I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Format detection / demuxing failed: {0}")]
    Demux(String),
    #[error("No supported audio track found in file")]
    NoAudioTrack,
    #[error("Audio decode error: {0}")]
    Decode(String),
    #[error("Unsupported channel layout: {0} channels")]
    UnsupportedChannels(usize),
}

/// Metadata probe extracted from audio/video file.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MediaProbe {
    pub file_path: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub duration_seconds: f64,
    pub sample_rate: u32,
    pub channels: usize,
    pub codec_name: String,
    pub bitrate_kbps: Option<u32>,
    pub is_video_container: bool,
    pub file_size_bytes: u64,
}

/// Decoded multi-channel planar audio.
#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub probe: MediaProbe,
    /// [channels][samples]
    pub samples: Vec<Vec<f32>>,
}

/// Probe media metadata without full decode.
pub fn probe_file<P: AsRef<Path>>(path: P) -> Result<MediaProbe, DecodeError> {
    let p = path.as_ref();
    let file = File::open(p)?;
    let file_size_bytes = file.metadata()?.len();
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
        hint.with_extension(ext);
    }

    let is_video = match p.extension().and_then(|s| s.to_str()).map(|s| s.to_lowercase()) {
        Some(ext) if ext == "mp4" || ext == "mkv" || ext == "webm" || ext == "mov" || ext == "avi" => true,
        _ => false,
    };

    let mut reader = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| DecodeError::Demux(e.to_string()))?;

    let track = reader
        .default_track(TrackType::Audio)
        .ok_or(DecodeError::NoAudioTrack)?;

    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(DecodeError::NoAudioTrack)?;
    let sample_rate = params.sample_rate.unwrap_or(44100);
    let channels = params.channels.as_ref().map(|c| c.count()).unwrap_or(2);
    let codec_name = codec_label(params.codec);

    let duration_seconds = if let Some(n_frames) = track.num_frames {
        (n_frames as f64) / (sample_rate as f64)
    } else {
        0.0
    };

    let mut title = None;
    let mut artist = None;

    if let Some(metadata) = reader.metadata().current() {
        for tag in &metadata.media.tags {
            let key = tag.std.as_ref().map(|k| format!("{:?}", k)).unwrap_or_else(|| tag.raw.key.clone()).to_lowercase();
            if key.contains("title") {
                title = Some(tag.raw.value.to_string());
            } else if key.contains("artist") {
                artist = Some(tag.raw.value.to_string());
            }
        }
    }

    let bitrate_kbps = if duration_seconds > 0.0 {
        Some(((file_size_bytes * 8) as f64 / duration_seconds / 1000.0) as u32)
    } else {
        None
    };

    Ok(MediaProbe {
        file_path: p.to_string_lossy().to_string(),
        title,
        artist,
        duration_seconds,
        sample_rate,
        channels,
        codec_name,
        bitrate_kbps,
        is_video_container: is_video,
        file_size_bytes,
    })
}

/// Decode an entire audio file into planar float32 audio.
pub fn decode_audio_file<P: AsRef<Path>>(path: P) -> Result<DecodedAudio, DecodeError> {
    let p = path.as_ref();

    match decode_with_symphonia(p) {
        Ok(decoded) => Ok(decoded),
        Err(err) => {
            tracing::warn!("Symphonia decode failed for {:?}: {}. Falling back to ffmpeg.", p, err);
            decode_with_ffmpeg_fallback(p)
        }
    }
}

fn decode_with_symphonia(path: &Path) -> Result<DecodedAudio, DecodeError> {
    let file = File::open(path)?;
    let file_size_bytes = file.metadata()?.len();
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        hint.with_extension(ext);
    }

    let is_video = match path.extension().and_then(|s| s.to_str()).map(|s| s.to_lowercase()) {
        Some(ext) if ext == "mp4" || ext == "mkv" || ext == "webm" || ext == "mov" || ext == "avi" => true,
        _ => false,
    };

    let mut reader = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| DecodeError::Demux(e.to_string()))?;

    let track = reader
        .default_track(TrackType::Audio)
        .ok_or(DecodeError::NoAudioTrack)?;

    let track_id = track.id;
    let audio_params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(DecodeError::NoAudioTrack)?.clone();
    let sample_rate = audio_params.sample_rate.unwrap_or(44100);
    let channels = audio_params.channels.as_ref().map(|c| c.count()).unwrap_or(2);

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&audio_params, &AudioDecoderOptions::default())
        .map_err(|e| DecodeError::Decode(e.to_string()))?;

    let mut channel_data: Vec<Vec<f32>> = vec![Vec::new(); channels.max(2)];
    let mut title = None;
    let mut artist = None;

    if let Some(metadata) = reader.metadata().current() {
        for tag in &metadata.media.tags {
            let key = tag.std.as_ref().map(|k| format!("{:?}", k)).unwrap_or_else(|| tag.raw.key.clone()).to_lowercase();
            if key.contains("title") {
                title = Some(tag.raw.value.to_string());
            } else if key.contains("artist") {
                artist = Some(tag.raw.value.to_string());
            }
        }
    }

    loop {
        let packet = match reader.next_packet() {
            Ok(Some(pkt)) => pkt,
            Ok(None) => break,
            Err(SymphoniaError::IoError(ref e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(SymphoniaError::ResetRequired) => continue,
            Err(e) => return Err(DecodeError::Demux(e.to_string())),
        };

        if packet.track_id != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(buf) => buf,
            Err(SymphoniaError::DecodeError(msg)) => {
                tracing::warn!("Non-fatal packet decode warning: {}", msg);
                continue;
            }
            Err(e) => return Err(DecodeError::Decode(e.to_string())),
        };

        match decoded {
            GenericAudioBufferRef::F32(buf) => {
                let ch_count = buf.spec().channels().count();
                for ch in 0..ch_count {
                    if ch < channel_data.len() {
                        if let Some(plane) = buf.plane(ch) {
                            channel_data[ch].extend_from_slice(plane);
                        }
                    }
                }
            }
            GenericAudioBufferRef::S16(buf) => {
                let ch_count = buf.spec().channels().count();
                for ch in 0..ch_count {
                    if ch < channel_data.len() {
                        if let Some(plane) = buf.plane(ch) {
                            for &s in plane {
                                channel_data[ch].push(s as f32 / 32768.0);
                            }
                        }
                    }
                }
            }
            GenericAudioBufferRef::S32(buf) => {
                let ch_count = buf.spec().channels().count();
                for ch in 0..ch_count {
                    if ch < channel_data.len() {
                        if let Some(plane) = buf.plane(ch) {
                            for &s in plane {
                                channel_data[ch].push(s as f32 / 2147483648.0);
                            }
                        }
                    }
                }
            }
            GenericAudioBufferRef::U8(buf) => {
                let ch_count = buf.spec().channels().count();
                for ch in 0..ch_count {
                    if ch < channel_data.len() {
                        if let Some(plane) = buf.plane(ch) {
                            for &s in plane {
                                channel_data[ch].push((s as f32 - 128.0) / 128.0);
                            }
                        }
                    }
                }
            }
            GenericAudioBufferRef::F64(buf) => {
                let ch_count = buf.spec().channels().count();
                for ch in 0..ch_count {
                    if ch < channel_data.len() {
                        if let Some(plane) = buf.plane(ch) {
                            for &s in plane {
                                channel_data[ch].push(s as f32);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if channels == 1 && channel_data.len() >= 2 {
        channel_data[1] = channel_data[0].clone();
    }
    channel_data.truncate(2);

    let num_samples = if !channel_data.is_empty() {
        channel_data[0].len()
    } else {
        0
    };

    let duration_seconds = (num_samples as f64) / (sample_rate as f64);
    let bitrate_kbps = if duration_seconds > 0.0 {
        Some(((file_size_bytes * 8) as f64 / duration_seconds / 1000.0) as u32)
    } else {
        None
    };

    let probe = MediaProbe {
        file_path: path.to_string_lossy().to_string(),
        title,
        artist,
        duration_seconds,
        sample_rate,
        channels: 2,
        codec_name: codec_label(audio_params.codec),
        bitrate_kbps,
        is_video_container: is_video,
        file_size_bytes,
    };

    Ok(DecodedAudio {
        probe,
        samples: channel_data,
    })
}

fn decode_with_ffmpeg_fallback(path: &Path) -> Result<DecodedAudio, DecodeError> {
    let sample_rate = 44100;
    let channels = 2;

    let output = Command::new("ffmpeg")
        .args([
            "-v", "error",
            "-i", path.to_str().unwrap_or(""),
            "-f", "f32le",
            "-acodec", "pcm_f32le",
            "-ac", &channels.to_string(),
            "-ar", &sample_rate.to_string(),
            "-",
        ])
        .output()
        .map_err(|e| DecodeError::Decode(format!("ffmpeg invocation failed: {}", e)))?;

    if !output.status.success() {
        return Err(DecodeError::Decode(format!(
            "ffmpeg error: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    let bytes = output.stdout;
    let num_floats = bytes.len() / 4;
    let frames = num_floats / channels;

    let mut channel_data = vec![vec![0.0f32; frames]; channels];
    for f in 0..frames {
        for ch in 0..channels {
            let offset = (f * channels + ch) * 4;
            if offset + 4 <= bytes.len() {
                let sample_bytes = [
                    bytes[offset],
                    bytes[offset + 1],
                    bytes[offset + 2],
                    bytes[offset + 3],
                ];
                channel_data[ch][f] = f32::from_le_bytes(sample_bytes);
            }
        }
    }

    let duration_seconds = (frames as f64) / (sample_rate as f64);
    let probe = MediaProbe {
        file_path: path.to_string_lossy().to_string(),
        title: path.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string()),
        artist: None,
        duration_seconds,
        sample_rate,
        channels: 2,
        codec_name: "PCM f32 (ffmpeg)".to_string(),
        bitrate_kbps: None,
        is_video_container: false,
        file_size_bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
    };

    Ok(DecodedAudio {
        probe,
        samples: channel_data,
    })
}
