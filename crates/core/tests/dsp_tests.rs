//! Integration tests for Fray DSP: STFT/iSTFT, window normalization, and Sinc resampling.

use fray_core::dsp::analysis::{compute_audio_stats, compute_null_test_residual};
use fray_core::dsp::resample::resample_audio;
use fray_core::dsp::{DspProcessor, StftConfig};

#[test]
fn test_stft_istft_perfect_reconstruction_sine_wave() {
    let sample_rate = 44100;
    let duration_secs = 2.0;
    let total_samples = (sample_rate as f32 * duration_secs) as usize;

    // Generate 440 Hz + 1000 Hz stereo sine wave
    let mut signal = vec![vec![0.0f32; total_samples], vec![0.0f32; total_samples]];
    for i in 0..total_samples {
        let t = i as f32 / sample_rate as f32;
        signal[0][i] = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.7;
        signal[1][i] = (2.0 * std::f32::consts::PI * 1000.0 * t).sin() * 0.5;
    }

    let config = StftConfig {
        n_fft: 2048,
        hop_length: 512,
        win_length: 2048,
        center: true,
        periodic_window: true,
    };

    let dsp = DspProcessor::new(config);
    let spec = dsp.stft(&signal);
    let reconstructed = dsp.istft(&spec, Some(total_samples));

    let residual_db = compute_null_test_residual(&signal, &[reconstructed]);
    // Residual dB is 10 * log10(error / signal); -80 dB error corresponds to 80 dB SNR
    assert!(
        residual_db < -75.0,
        "Reconstruction residual was {:.2} dB, expected < -75 dB (SNR > 75 dB)",
        residual_db
    );
}

#[test]
fn test_sinc_resampling_44100_to_48000_roundtrip() {
    let orig_sr: u32 = 44100;
    let target_sr: u32 = 48000;
    let total_samples = (orig_sr as usize) * 1;

    let mut signal = vec![vec![0.0f32; total_samples], vec![0.0f32; total_samples]];
    for i in 0..total_samples {
        let t = i as f32 / orig_sr as f32;
        signal[0][i] = (2.0 * std::f32::consts::PI * 300.0 * t).sin() * 0.8;
        signal[1][i] = (2.0 * std::f32::consts::PI * 600.0 * t).sin() * 0.8;
    }

    let orig_stats = compute_audio_stats(&signal);

    // Upsample 44.1k -> 48k
    let upsampled = resample_audio(&signal, orig_sr, target_sr).expect("Upsample failed");
    let expected_len = (total_samples as f64 * target_sr as f64 / orig_sr as f64).round() as usize;
    assert!((upsampled[0].len() as i64 - expected_len as i64).abs() <= 10);

    // Downsample 48k -> 44.1k
    let downsampled = resample_audio(&upsampled, target_sr, orig_sr).expect("Downsample failed");
    let down_stats = compute_audio_stats(&downsampled);

    // Verify energy and peak preservation through sinc filter
    assert!((orig_stats.rms_linear - down_stats.rms_linear).abs() < 0.05);
    assert!((orig_stats.peak_linear - down_stats.peak_linear).abs() < 0.05);
}

#[test]
fn test_audio_analysis_peak_and_rms() {
    let mut signal = vec![vec![0.0f32; 1000]];
    for (i, sample) in signal[0].iter_mut().enumerate() {
        let t = i as f32 / 1000.0;
        *sample = (2.0 * std::f32::consts::PI * 5.0 * t).sin() * 0.5;
    }

    let stats = compute_audio_stats(&signal);
    assert!((stats.peak_linear - 0.5).abs() < 0.05);
    assert!((stats.rms_linear - (0.5 / 2.0f32.sqrt())).abs() < 0.05);
    assert!(!stats.has_clipping);
}
