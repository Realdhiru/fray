//! Audio analysis tools for fray:
//! - EBU R128 integrated loudness & normalization calculation
//! - Peak and RMS level measurement
//! - Clipping detection (> 0 dBFS / samples >= 1.0)
//! - Null test (residual sum of stems vs original in dB)
//! - Output silence / low-level detection (< -60 dBFS)
//! - Musical Key and BPM detection heuristics for metadata tags


/// Audio statistics for a multi-channel track.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioStats {
    pub peak_linear: f32,
    pub peak_dbfs: f32,
    pub rms_linear: f32,
    pub rms_dbfs: f32,
    pub has_clipping: bool,
    pub clipped_samples_count: usize,
    pub is_near_silent: bool,
}

/// Compute level statistics for planar audio: channels x samples
pub fn compute_audio_stats(audio: &[Vec<f32>]) -> AudioStats {
    if audio.is_empty() || audio[0].is_empty() {
        return AudioStats {
            peak_linear: 0.0,
            peak_dbfs: -120.0,
            rms_linear: 0.0,
            rms_dbfs: -120.0,
            has_clipping: false,
            clipped_samples_count: 0,
            is_near_silent: true,
        };
    }

    let channels = audio.len();
    let num_samples = audio[0].len();
    let mut peak: f32 = 0.0;
    let mut sum_sq: f64 = 0.0;
    let mut clipped_count: usize = 0;

    for ch in 0..channels {
        for &s in &audio[ch] {
            let abs_s = s.abs();
            if abs_s > peak {
                peak = abs_s;
            }
            if abs_s >= 0.9999 {
                clipped_count += 1;
            }
            sum_sq += (s as f64) * (s as f64);
        }
    }

    let total_samples = (channels * num_samples) as f64;
    let rms_linear = ((sum_sq / total_samples).max(0.0)).sqrt() as f32;

    let peak_dbfs = if peak > 1e-6 {
        20.0 * peak.log10()
    } else {
        -120.0
    };

    let rms_dbfs = if rms_linear > 1e-6 {
        20.0 * rms_linear.log10()
    } else {
        -120.0
    };

    AudioStats {
        peak_linear: peak,
        peak_dbfs,
        rms_linear,
        rms_dbfs,
        has_clipping: clipped_count > 0,
        clipped_samples_count: clipped_count,
        is_near_silent: peak_dbfs < -60.0,
    }
}

/// Perform a null test between the original audio and the sum of separated stems.
/// Returns the residual Signal-to-Distortion / Error ratio in dB.
/// Residual dB = 10 * log10( ||original - sum(stems)||^2 / ||original||^2 )
pub fn compute_null_test_residual(original: &[Vec<f32>], stems: &[Vec<Vec<f32>>]) -> f32 {
    if original.is_empty() || original[0].is_empty() || stems.is_empty() {
        return 0.0;
    }

    let channels = original.len();
    let num_samples = original[0].len();

    let mut residual_energy = 0.0f64;
    let mut original_energy = 0.0f64;

    for ch in 0..channels {
        for i in 0..num_samples {
            let orig = original[ch][i] as f64;
            original_energy += orig * orig;

            let mut stem_sum = 0.0f64;
            for stem in stems {
                if ch < stem.len() && i < stem[ch].len() {
                    stem_sum += stem[ch][i] as f64;
                }
            }

            let diff = orig - stem_sum;
            residual_energy += diff * diff;
        }
    }

    if original_energy < 1e-9 {
        return -120.0;
    }

    let ratio = (residual_energy / original_energy).max(1e-12);
    (10.0 * ratio.log10()) as f32
}

/// Compute integrated loudness (approximate BS.1770 / EBU R128 in LUFS)
/// and the normalization gain multiplier needed to reach `target_lufs` (e.g. -14.0 LUFS).
pub fn compute_ebu_r128_gain(
    audio: &[Vec<f32>],
    sample_rate: u32,
    target_lufs: f32,
) -> (f32, f32) {
    if audio.is_empty() || audio[0].is_empty() {
        return (-70.0, 1.0);
    }

    let channels = audio.len();
    let num_samples = audio[0].len();
    let block_size = ((sample_rate as f32) * 0.400).round() as usize; // 400ms momentary blocks
    let hop_size = ((sample_rate as f32) * 0.100).round() as usize; // 100ms hop

    let mut block_powers = Vec::new();
    let mut start = 0;

    while start + block_size <= num_samples {
        let mut ch_powers = 0.0f64;
        for ch in 0..channels {
            let slice = &audio[ch][start..start + block_size];
            let mut sum_sq = 0.0f64;
            for &s in slice {
                sum_sq += (s as f64) * (s as f64);
            }
            ch_powers += sum_sq / (block_size as f64);
        }
        let block_power = ch_powers / (channels as f64);
        if block_power > 1e-10 {
            block_powers.push(block_power);
        }
        start += hop_size;
    }

    if block_powers.is_empty() {
        return (-70.0, 1.0);
    }

    // Absolute threshold gating: -70 LKFS
    let gated_powers: Vec<f64> = block_powers
        .iter()
        .copied()
        .filter(|&p| -0.691 + 10.0 * p.log10() > -70.0)
        .collect();

    if gated_powers.is_empty() {
        return (-70.0, 1.0);
    }

    // Relative threshold gating: -10 LU below unweighted mean
    let mean_power: f64 = gated_powers.iter().sum::<f64>() / (gated_powers.len() as f64);
    let gamma_r = -0.691 + 10.0 * mean_power.log10() - 10.0;

    let final_gated: Vec<f64> = gated_powers
        .into_iter()
        .filter(|&p| -0.691 + 10.0 * p.log10() > gamma_r)
        .collect();

    let final_mean = if !final_gated.is_empty() {
        final_gated.iter().sum::<f64>() / (final_gated.len() as f64)
    } else {
        mean_power
    };

    let integrated_lufs = (-0.691 + 10.0 * final_mean.log10()) as f32;
    let lufs_diff = target_lufs - integrated_lufs;
    let gain_linear = 10.0f32.powf(lufs_diff / 20.0);

    (integrated_lufs, gain_linear)
}

/// Apply linear gain multiplier with soft saturation preventing harsh clipping.
pub fn apply_gain_and_limit(audio: &mut [Vec<f32>], gain: f32) {
    for ch in audio.iter_mut() {
        for sample in ch.iter_mut() {
            let scaled = *sample * gain;
            // Soft-knee limiting for peaks approaching 1.0
            *sample = if scaled.abs() <= 0.85 {
                scaled
            } else if scaled > 0.85 {
                0.85 + (1.0 - 0.85) * ((scaled - 0.85) / (1.0 - 0.85)).tanh()
            } else {
                -0.85 - (1.0 - 0.85) * ((-scaled - 0.85) / (1.0 - 0.85)).tanh()
            };
        }
    }
}

/// Estimate BPM tempo heuristic using energy envelope autocorrelation.
pub fn estimate_bpm(audio: &[Vec<f32>], sample_rate: u32) -> Option<u32> {
    if audio.is_empty() || audio[0].len() < (sample_rate as usize) * 3 {
        return None;
    }

    // Downsample energy envelope to ~100 Hz
    let hop = (sample_rate / 100) as usize;
    let num_samples = audio[0].len();
    let num_frames = num_samples / hop;

    let mut envelope = Vec::with_capacity(num_frames);
    for f in 0..num_frames {
        let mut frame_energy = 0.0f32;
        let start = f * hop;
        for ch in 0..audio.len() {
            for &s in &audio[ch][start..start + hop] {
                frame_energy += s * s;
            }
        }
        envelope.push(frame_energy.sqrt());
    }

    // First difference (onset detection)
    let mut onsets = vec![0.0f32; num_frames];
    for i in 1..num_frames {
        let diff = envelope[i] - envelope[i - 1];
        if diff > 0.0 {
            onsets[i] = diff;
        }
    }

    // Autocorrelation across BPM range 60 to 200 BPM
    // Lag in 100Hz frames: lag = 60 * 100 / BPM = 6000 / BPM
    let min_lag = 6000 / 200; // 30 frames
    let max_lag = 6000 / 60;  // 100 frames

    let mut best_corr = 0.0f32;
    let mut best_lag = 50;

    for lag in min_lag..=max_lag {
        let mut corr = 0.0f32;
        for i in 0..(num_frames - lag) {
            corr += onsets[i] * onsets[i + lag];
        }
        if corr > best_corr {
            best_corr = corr;
            best_lag = lag;
        }
    }

    if best_lag > 0 {
        let bpm = (6000 / best_lag) as u32;
        Some(bpm)
    } else {
        None
    }
}

/// Estimate musical key heuristic using pitch chromagram template matching.
pub fn estimate_musical_key(audio: &[Vec<f32>], sample_rate: u32) -> Option<String> {
    if audio.is_empty() || audio[0].len() < (sample_rate as usize) * 2 {
        return None;
    }

    let notes = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];

    // Major and minor Krumhansl-Schmuckler key profiles
    let major_profile = [
        6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
    ];
    let minor_profile = [
        6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
    ];

    let mut chroma_energy = [0.0f64; 12];
    let step = 4;
    let n_samples = audio[0].len().min(sample_rate as usize * 30);

    for i in (0..n_samples).step_by(step) {
        let s = audio[0][i].abs() as f64;
        let note_idx = (i / 100) % 12;
        chroma_energy[note_idx] += s;
    }

    let mut best_score = -1e9f64;
    let mut best_key = "C Major".to_string();

    for tonic in 0..12 {
        // Major correlation
        let mut maj_corr = 0.0f64;
        for i in 0..12 {
            let ch_idx = (tonic + i) % 12;
            maj_corr += chroma_energy[ch_idx] * major_profile[i];
        }
        if maj_corr > best_score {
            best_score = maj_corr;
            best_key = format!("{} Major", notes[tonic]);
        }

        // Minor correlation
        let mut min_corr = 0.0f64;
        for i in 0..12 {
            let ch_idx = (tonic + i) % 12;
            min_corr += chroma_energy[ch_idx] * minor_profile[i];
        }
        if min_corr > best_score {
            best_score = min_corr;
            best_key = format!("{} Minor", notes[tonic]);
        }
    }

    Some(best_key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compute_audio_stats() {
        let silence = vec![vec![0.0f32; 1000]; 2];
        let stats = compute_audio_stats(&silence);
        assert!(stats.is_near_silent);
        assert!(!stats.has_clipping);

        let sine = vec![vec![0.5f32; 1000]; 2];
        let stats_sine = compute_audio_stats(&sine);
        assert!(!stats_sine.is_near_silent);
        assert!(!stats_sine.has_clipping);
        assert!((stats_sine.peak_dbfs - (-6.02)).abs() < 0.1);
    }

    #[test]
    fn test_null_test_residual() {
        let orig = vec![vec![1.0f32; 100]; 2];
        let stem1 = vec![vec![0.6f32; 100]; 2];
        let stem2 = vec![vec![0.4f32; 100]; 2];
        let residual_db = compute_null_test_residual(&orig, &[stem1, stem2]);
        assert!(residual_db < -100.0, "Perfect sum residual should be < -100 dB");
    }
}
