//! Pipeline separation tests on synthetic audio fixtures.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use fray_core::audio::decode::{DecodedAudio, MediaProbe};
use fray_core::engine::inference::{InferenceEngine, InferenceParams};
use fray_core::engine::memory::QualityPreset;
use fray_core::engine::provider::ExecutionProvider;
use fray_core::models::registry::ModelRegistry;
use fray_core::pipeline::recipes::execute_pipeline;

fn create_synthetic_audio(duration_secs: f64, sample_rate: u32) -> DecodedAudio {
    let total_samples = (duration_secs * sample_rate as f64).round() as usize;
    let mut left = vec![0.0f32; total_samples];
    let mut right = vec![0.0f32; total_samples];

    for i in 0..total_samples {
        let t = i as f32 / sample_rate as f32;
        let vocal = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.4;
        let drum = (2.0 * std::f32::consts::PI * 80.0 * t).sin() * 0.3;
        let inst_l = (2.0 * std::f32::consts::PI * 1200.0 * t).sin() * 0.2;
        let inst_r = (2.0 * std::f32::consts::PI * 1200.0 * t + 1.0).sin() * 0.2;

        left[i] = vocal + drum + inst_l;
        right[i] = vocal + drum + inst_r;
    }

    DecodedAudio {
        probe: MediaProbe {
            file_path: "synthetic_test.wav".to_string(),
            title: Some("Synthetic Test Audio".to_string()),
            artist: Some("Fray Test Harness".to_string()),
            duration_seconds: duration_secs,
            sample_rate,
            channels: 2,
            codec_name: "pcm_f32le".to_string(),
            bitrate_kbps: Some(1411),
            is_video_container: false,
            file_size_bytes: (total_samples * 2 * 4) as u64,
        },
        samples: vec![left, right],
    }
}

#[test]
fn test_six_stem_full_separation_execution() {
    let audio = create_synthetic_audio(1.0, 44100);
    let registry = ModelRegistry::load_local();
    let engine = InferenceEngine::new();
    let cancel = Arc::new(AtomicBool::new(false));

    let params = InferenceParams {
        model_id: "htdemucs-6s".to_string(),
        model_path: "mock_model.onnx".to_string(),
        file_hash: "synth_hash".to_string(),
        chunk_samples: 44100,
        sample_rate: 44100,
        model_sample_rate: 44100,
        num_stems: 6,
        preset: QualityPreset::Fast,
        requested_provider: ExecutionProvider::Cpu,
        is_trial_run: true,
        stft_config: None,
    };

    let result = execute_pipeline("htdemucs-6s", &audio, &engine, &registry, &params, None, &cancel)
        .expect("6-stem pipeline execution failed");

    assert_eq!(result.stems.len(), 6);
    for stem in ["vocals", "drums", "bass", "guitar", "piano", "other"] {
        assert!(result.stems.contains_key(stem), "Missing stem {}", stem);
        assert_eq!(result.stems[stem][0].len(), audio.samples[0].len());
    }
}

#[test]
fn test_four_stem_pipeline_execution() {
    let audio = create_synthetic_audio(1.0, 44100);
    let registry = ModelRegistry::load_local();
    let engine = InferenceEngine::new();
    let cancel = Arc::new(AtomicBool::new(false));

    let params = InferenceParams {
        model_id: "htdemucs-4stem".to_string(),
        model_path: "mock_model.onnx".to_string(),
        file_hash: "synth_hash".to_string(),
        chunk_samples: 44100,
        sample_rate: 44100,
        model_sample_rate: 44100,
        num_stems: 4,
        preset: QualityPreset::Fast,
        requested_provider: ExecutionProvider::Cpu,
        is_trial_run: true,
        stft_config: None,
    };

    let result = execute_pipeline("four_stem", &audio, &engine, &registry, &params, None, &cancel)
        .expect("4-stem pipeline execution failed");

    assert_eq!(result.recipe_id, "four_stem");
    assert!(result.stems.contains_key("vocals"));
    assert!(result.stems.contains_key("drums"));
    assert!(result.stems.contains_key("bass"));
    assert!(result.stems.contains_key("other"));
}
