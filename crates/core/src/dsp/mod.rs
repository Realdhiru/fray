//! Digital Signal Processing (DSP) for fray.
//!
//! Provides STFT, iSTFT, windowing functions, overlap-add, and spectrogram operations
//! executed entirely in Rust with `rustfft` outside the ONNX graph.
//! Guarantees numerical parity and perfect reconstruction.

use num_complex::Complex32;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

pub mod analysis;
pub mod resample;

/// Configuration for Short-Time Fourier Transform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StftConfig {
    pub n_fft: usize,
    pub hop_length: usize,
    pub win_length: usize,
    pub center: bool,
    pub periodic_window: bool,
}

impl Default for StftConfig {
    fn default() -> Self {
        Self {
            n_fft: 2048,
            hop_length: 441,
            win_length: 2048,
            center: true,
            periodic_window: true,
        }
    }
}

/// A 2D multi-channel complex spectrogram: [channels, time_frames, freq_bins]
#[derive(Debug, Clone)]
pub struct ComplexSpectrogram {
    pub channels: usize,
    pub frames: usize,
    pub freq_bins: usize,
    /// Stored flattened: [channel * (frames * freq_bins) + frame * freq_bins + bin]
    pub data: Vec<Complex32>,
}

impl ComplexSpectrogram {
    pub fn new(channels: usize, frames: usize, freq_bins: usize) -> Self {
        Self {
            channels,
            frames,
            freq_bins,
            data: vec![Complex32::new(0.0, 0.0); channels * frames * freq_bins],
        }
    }

    #[inline]
    pub fn get(&self, ch: usize, frame: usize, bin: usize) -> Complex32 {
        self.data[ch * (self.frames * self.freq_bins) + frame * self.freq_bins + bin]
    }

    #[inline]
    pub fn set(&mut self, ch: usize, frame: usize, bin: usize, val: Complex32) {
        self.data[ch * (self.frames * self.freq_bins) + frame * self.freq_bins + bin] = val;
    }

    /// Convert to planar real/imag ndarray representation:
    /// shape: [batch=1, channels * 2, freq_bins, time_frames]
    /// Channel layout: [ch0_real, ch0_imag, ch1_real, ch1_imag, ...]
    pub fn to_planar_real_imag(&self) -> Vec<f32> {
        let mut out = vec![0.0f32; self.channels * 2 * self.freq_bins * self.frames];
        for ch in 0..self.channels {
            let real_offset = (ch * 2) * self.freq_bins * self.frames;
            let imag_offset = (ch * 2 + 1) * self.freq_bins * self.frames;
            for f in 0..self.frames {
                for b in 0..self.freq_bins {
                    let c = self.get(ch, f, b);
                    let idx = b * self.frames + f;
                    out[real_offset + idx] = c.re;
                    out[imag_offset + idx] = c.im;
                }
            }
        }
        out
    }

    /// Construct from planar real/imag output:
    /// shape: [channels * 2, freq_bins, time_frames]
    pub fn from_planar_real_imag(
        data: &[f32],
        channels: usize,
        frames: usize,
        freq_bins: usize,
    ) -> Self {
        let mut spec = Self::new(channels, frames, freq_bins);
        for ch in 0..channels {
            let real_offset = (ch * 2) * freq_bins * frames;
            let imag_offset = (ch * 2 + 1) * freq_bins * frames;
            for f in 0..frames {
                for b in 0..freq_bins {
                    let idx = b * frames + f;
                    let re = data[real_offset + idx];
                    let im = data[imag_offset + idx];
                    spec.set(ch, f, b, Complex32::new(re, im));
                }
            }
        }
        spec
    }
}

/// DSP Processor maintaining FFT plans and precomputed window vectors.
pub struct DspProcessor {
    config: StftConfig,
    window: Vec<f32>,
    fft_forward: Arc<dyn Fft<f32>>,
    fft_inverse: Arc<dyn Fft<f32>>,
}

impl DspProcessor {
    pub fn new(config: StftConfig) -> Self {
        let mut planner = FftPlanner::new();
        let fft_forward = planner.plan_fft_forward(config.n_fft);
        let fft_inverse = planner.plan_fft_inverse(config.n_fft);

        let window = hann_window(config.win_length, config.periodic_window);

        Self {
            config,
            window,
            fft_forward,
            fft_inverse,
        }
    }

    pub fn config(&self) -> &StftConfig {
        &self.config
    }

    /// Compute forward STFT for multi-channel audio: channels x samples
    pub fn stft(&self, audio: &[Vec<f32>]) -> ComplexSpectrogram {
        let channels = audio.len();
        if channels == 0 || audio[0].is_empty() {
            return ComplexSpectrogram::new(0, 0, 0);
        }

        let orig_len = audio[0].len();
        let pad = if self.config.center {
            self.config.n_fft / 2
        } else {
            0
        };

        // Pad audio
        let padded_channels: Vec<Vec<f32>> = audio
            .iter()
            .map(|ch| reflect_pad(ch, pad, pad))
            .collect();

        let padded_len = padded_channels[0].len();
        let num_frames = if padded_len >= self.config.win_length {
            (padded_len - self.config.win_length) / self.config.hop_length + 1
        } else {
            0
        };

        let freq_bins = self.config.n_fft / 2 + 1;
        let mut spec = ComplexSpectrogram::new(channels, num_frames, freq_bins);

        let mut scratch = vec![Complex32::new(0.0, 0.0); self.config.n_fft];

        for ch in 0..channels {
            let ch_data = &padded_channels[ch];
            for frame_idx in 0..num_frames {
                let start = frame_idx * self.config.hop_length;
                let end = start + self.config.win_length;
                let slice = &ch_data[start..end];

                // Windowing + zero padding up to n_fft
                for i in 0..self.config.n_fft {
                    if i < self.config.win_length {
                        scratch[i] = Complex32::new(slice[i] * self.window[i], 0.0);
                    } else {
                        scratch[i] = Complex32::new(0.0, 0.0);
                    }
                }

                // Forward FFT
                self.fft_forward.process(&mut scratch);

                // Copy first N/2 + 1 bins
                for bin in 0..freq_bins {
                    spec.set(ch, frame_idx, bin, scratch[bin]);
                }
            }
        }

        let _ = orig_len;
        spec
    }

    /// Compute inverse STFT for multi-channel complex spectrogram back to audio.
    pub fn istft(&self, spec: &ComplexSpectrogram, target_length: Option<usize>) -> Vec<Vec<f32>> {
        let channels = spec.channels;
        let num_frames = spec.frames;
        let freq_bins = spec.freq_bins;
        if channels == 0 || num_frames == 0 {
            return vec![];
        }

        let pad = if self.config.center {
            self.config.n_fft / 2
        } else {
            0
        };

        let total_output_len = (num_frames - 1) * self.config.hop_length + self.config.win_length;
        let norm_factor = 1.0 / (self.config.n_fft as f32);

        let mut output = vec![vec![0.0f32; total_output_len]; channels];
        let mut window_sum = vec![0.0f32; total_output_len];

        // Accumulate window squares for overlap-add normalization
        for frame_idx in 0..num_frames {
            let start = frame_idx * self.config.hop_length;
            for i in 0..self.config.win_length {
                window_sum[start + i] += self.window[i] * self.window[i];
            }
        }

        let mut scratch = vec![Complex32::new(0.0, 0.0); self.config.n_fft];

        for ch in 0..channels {
            let out_ch = &mut output[ch];
            for frame_idx in 0..num_frames {
                let start = frame_idx * self.config.hop_length;

                // Reconstruct full Hermitian symmetric spectrum
                for bin in 0..freq_bins {
                    scratch[bin] = spec.get(ch, frame_idx, bin);
                }
                for bin in freq_bins..self.config.n_fft {
                    let mirrored_bin = self.config.n_fft - bin;
                    scratch[bin] = scratch[mirrored_bin].conj();
                }

                // Inverse FFT
                self.fft_inverse.process(&mut scratch);

                // Overlap-add windowed real part
                for i in 0..self.config.win_length {
                    out_ch[start + i] += scratch[i].re * self.window[i] * norm_factor;
                }
            }

            // Normalize by window sum
            for i in 0..total_output_len {
                if window_sum[i] > 1e-7 {
                    out_ch[i] /= window_sum[i];
                }
            }
        }

        // Trim center padding and slice to target_length
        let mut trimmed_output = Vec::with_capacity(channels);
        for ch in 0..channels {
            let ch_data = &output[ch];
            let start = pad.min(ch_data.len());
            let end = if let Some(target_len) = target_length {
                (start + target_len).min(ch_data.len())
            } else if ch_data.len() > 2 * pad {
                ch_data.len() - pad
            } else {
                ch_data.len()
            };

            let mut final_vec = ch_data[start..end].to_vec();
            if let Some(target_len) = target_length {
                if final_vec.len() < target_len {
                    final_vec.resize(target_len, 0.0);
                }
            }
            trimmed_output.push(final_vec);
        }

        trimmed_output
    }
}

/// Compute Hann window coefficients.
pub fn hann_window(length: usize, periodic: bool) -> Vec<f32> {
    if length == 0 {
        return vec![];
    }
    if length == 1 {
        return vec![1.0];
    }

    let denom = if periodic {
        length as f64
    } else {
        (length - 1) as f64
    };

    let pi = std::f64::consts::PI;
    (0..length)
        .map(|n| {
            let v = 0.5 * (1.0 - (2.0 * pi * (n as f64) / denom).cos());
            v as f32
        })
        .collect()
}

/// Reflective audio padding matching `torch.nn.functional.pad(mode='reflect')`
pub fn reflect_pad(audio: &[f32], pad_left: usize, pad_right: usize) -> Vec<f32> {
    let n = audio.len();
    if n == 0 {
        return vec![0.0; pad_left + pad_right];
    }
    if n == 1 {
        return vec![audio[0]; pad_left + 1 + pad_right];
    }

    let mut out = Vec::with_capacity(pad_left + n + pad_right);

    // Left reflection: x[1..=pad_left].rev()
    for i in (1..=pad_left).rev() {
        let idx = (i) % (2 * (n - 1));
        let reflected_idx = if idx < n { idx } else { 2 * (n - 1) - idx };
        out.push(audio[reflected_idx]);
    }

    // Original signal
    out.extend_from_slice(audio);

    // Right reflection: x[n - 1 - pad_right .. n - 1].rev()
    for i in 1..=pad_right {
        let idx = (n - 1 + i) % (2 * (n - 1));
        let reflected_idx = if idx < n { idx } else { 2 * (n - 1) - idx };
        out.push(audio[reflected_idx]);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_perfect_reconstruction_null_residual() {
        let sample_rate = 44100.0f32;
        let duration_secs = 1.0f32;
        let num_samples = (sample_rate * duration_secs) as usize;

        // Generate synthetic stereo audio: 440 Hz Left, 880 Hz Right + harmonics
        let mut left = Vec::with_capacity(num_samples);
        let mut right = Vec::with_capacity(num_samples);
        for i in 0..num_samples {
            let t = (i as f32) / sample_rate;
            let val_l = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5
                + (2.0 * std::f32::consts::PI * 880.0 * t).sin() * 0.25;
            let val_r = (2.0 * std::f32::consts::PI * 330.0 * t).sin() * 0.4
                + (2.0 * std::f32::consts::PI * 660.0 * t).sin() * 0.2;
            left.push(val_l);
            right.push(val_r);
        }
        let original = vec![left, right];

        let config = StftConfig {
            n_fft: 2048,
            hop_length: 512,
            win_length: 2048,
            center: true,
            periodic_window: true,
        };

        let dsp = DspProcessor::new(config);
        let spec = dsp.stft(&original);
        let reconstructed = dsp.istft(&spec, Some(num_samples));

        assert_eq!(reconstructed.len(), 2);
        assert_eq!(reconstructed[0].len(), num_samples);
        assert_eq!(reconstructed[1].len(), num_samples);

        // Measure residual difference
        for ch in 0..2 {
            let mut diff_energy = 0.0f64;
            let mut orig_energy = 0.0f64;
            for i in 0..num_samples {
                let diff = (original[ch][i] - reconstructed[ch][i]) as f64;
                diff_energy += diff * diff;
                orig_energy += (original[ch][i] as f64) * (original[ch][i] as f64);
            }
            let snr = 10.0 * (orig_energy / (diff_energy + 1e-12)).log10();
            assert!(snr > 80.0, "Reconstruction SNR for channel {} was {:.2} dB (< 80 dB)", ch, snr);
        }
    }
}
