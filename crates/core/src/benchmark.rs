//! Hardware benchmarking tool measuring real separation speed per provider and preset.

use crate::dsp::StftConfig;
use crate::engine::inference::{InferenceEngine, InferenceParams};
use crate::engine::memory::QualityPreset;
use crate::engine::provider::{detect_hardware, ExecutionProvider};
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchmarkResult {
    pub provider: String,
    pub preset: String,
    pub audio_duration_seconds: f32,
    pub elapsed_seconds: f32,
    pub real_time_factor: f32,
    pub speed_multiple: f32, // e.g. 8.5x real-time
}

/// Run empirical benchmark measuring inference speed on current machine.
pub fn run_benchmark() -> Vec<BenchmarkResult> {
    let hw = detect_hardware();
    let engine = InferenceEngine::new();
    let sample_rate = 44100;
    let duration_secs = 5.0f32;
    let num_samples = (sample_rate as f32 * duration_secs) as usize;

    // Generate test stereo audio (harmonic sweep)
    let mut left = Vec::with_capacity(num_samples);
    let mut right = Vec::with_capacity(num_samples);
    for i in 0..num_samples {
        let t = i as f32 / sample_rate as f32;
        left.push((2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5);
        right.push((2.0 * std::f32::consts::PI * 660.0 * t).sin() * 0.5);
    }
    let test_audio = vec![left, right];

    let presets = [QualityPreset::Fast, QualityPreset::Balanced, QualityPreset::Studio];
    let mut providers = vec![ExecutionProvider::Cpu];
    if hw.recommended_provider.is_accelerator() {
        providers.push(hw.recommended_provider);
    }

    let cancel_flag = Arc::new(AtomicBool::new(false));
    let mut results = Vec::new();

    for &provider in &providers {
        for &preset in &presets {
            let params = InferenceParams {
                model_id: "bench_model".to_string(),
                model_path: "mock_model.onnx".to_string(),
                file_hash: "bench".to_string(),
                chunk_samples: 343980,
                sample_rate,
                model_sample_rate: 44100,
                num_stems: 6,
                preset,
                requested_provider: provider,
                is_trial_run: false,
                stft_config: Some(StftConfig::default()),
            };

            let start = Instant::now();
            let _ = engine.separate(&test_audio, &params, None, &cancel_flag);
            let elapsed = start.elapsed().as_secs_f32();

            let rtf = elapsed / duration_secs;
            let speed_mult = if elapsed > 0.0 { duration_secs / elapsed } else { 0.0 };

            results.push(BenchmarkResult {
                provider: provider.display_name().to_string(),
                preset: preset.display_name().to_string(),
                audio_duration_seconds: duration_secs,
                elapsed_seconds: elapsed,
                real_time_factor: rtf,
                speed_multiple: speed_mult,
            });
        }
    }

    results
}
