//! High quality sinc audio resampling using `rubato`.
//!
//! Converts between arbitrary sample rates (e.g., 48kHz, 96kHz, 44.1kHz)
//! while preserving stereo imaging, phase, and dynamic range.

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{
    Async, FixedAsync, Resampler, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ResampleError {
    #[error("Resampler initialization failed: {0}")]
    InitFailed(String),
    #[error("Resampling processing failed: {0}")]
    ProcessFailed(String),
    #[error("Invalid channel configuration: expected at least 1 channel")]
    EmptyAudio,
}

/// Resample multi-channel audio from `from_rate` to `to_rate`.
/// Audio shape: [channels][samples]
pub fn resample_audio(
    audio: &[Vec<f32>],
    from_rate: u32,
    to_rate: u32,
) -> Result<Vec<Vec<f32>>, ResampleError> {
    if audio.is_empty() || audio[0].is_empty() {
        return Err(ResampleError::EmptyAudio);
    }

    if from_rate == to_rate {
        return Ok(audio.to_vec());
    }

    let channels = audio.len();
    let num_samples = audio[0].len();

    // Interleave planar audio
    let mut interleaved = Vec::with_capacity(num_samples * channels);
    for i in 0..num_samples {
        for ch in 0..channels {
            interleaved.push(audio[ch][i]);
        }
    }

    let ratio = to_rate as f64 / from_rate as f64;
    let chunk_size = 1024.min(num_samples);

    let params = SincInterpolationParameters {
        sinc_len: 64,
        f_cutoff: Some(0.95),
        interpolation: SincInterpolationType::Cubic,
        oversampling_factor: 128,
        window: WindowFunction::BlackmanHarris2,
    };

    let mut resampler = Async::<f32>::new_sinc(
        ratio,
        1.1,
        &params,
        chunk_size,
        channels,
        FixedAsync::Input,
    )
    .map_err(|e| ResampleError::InitFailed(e.to_string()))?;

    let estimated_out_samples = ((num_samples as f64) * ratio).ceil() as usize + 2048;
    let mut out_interleaved = Vec::with_capacity(estimated_out_samples * channels);

    let mut offset = 0;
    let mut temp_out = vec![0.0f32; (chunk_size as f64 * ratio * 1.5).ceil() as usize * channels + 512];

    while offset < num_samples {
        let current_chunk_size = chunk_size.min(num_samples - offset);
        let in_slice = &interleaved[offset * channels..(offset + current_chunk_size) * channels];

        let mut actual_in = in_slice.to_vec();
        if current_chunk_size < chunk_size {
            actual_in.resize(chunk_size * channels, 0.0);
        }

        let in_adapter = InterleavedSlice::new(&actual_in, channels, chunk_size)
            .map_err(|e| ResampleError::ProcessFailed(e.to_string()))?;
        let temp_len = temp_out.len();
        let mut out_adapter = InterleavedSlice::new_mut(
            &mut temp_out,
            channels,
            temp_len / channels,
        )
        .map_err(|e| ResampleError::ProcessFailed(e.to_string()))?;

        let (_, out_frames) = resampler
            .process_into_buffer(&in_adapter, &mut out_adapter, None)
            .map_err(|e| ResampleError::ProcessFailed(e.to_string()))?;

        let written_samples = out_frames * channels;
        if current_chunk_size < chunk_size {
            // Trim proportional to valid input frames
            let valid_out_frames = ((current_chunk_size as f64) * ratio).round() as usize;
            out_interleaved.extend_from_slice(&temp_out[..valid_out_frames * channels]);
        } else {
            out_interleaved.extend_from_slice(&temp_out[..written_samples]);
        }

        offset += current_chunk_size;
    }

    // De-interleave to planar audio
    let total_out_frames = out_interleaved.len() / channels;
    let mut out_planar = vec![vec![0.0f32; total_out_frames]; channels];
    for f in 0..total_out_frames {
        for ch in 0..channels {
            out_planar[ch][f] = out_interleaved[f * channels + ch];
        }
    }

    Ok(out_planar)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resampling_ratio_length() {
        let channels = 2;
        let in_rate = 48000;
        let out_rate = 44100;
        let duration_secs = 0.5f32;
        let in_samples = (in_rate as f32 * duration_secs) as usize;

        let input = vec![vec![0.5f32; in_samples]; channels];
        let resampled = resample_audio(&input, in_rate, out_rate).expect("Resampling succeeded");

        assert_eq!(resampled.len(), channels);
        let expected_samples = (out_rate as f32 * duration_secs) as usize;
        let diff = (resampled[0].len() as isize - expected_samples as isize).abs();
        assert!(diff <= 150, "Sample length difference too large: diff={}", diff);
    }
}
