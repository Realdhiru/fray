//! End-to-end integration test running separation pipeline and exporting audio stems.

use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use fray_core::audio::decode::{probe_file, DecodedAudio};
use fray_core::audio::encode::{encode_audio_file, write_sidecar_json, ModelAuditInfo, OutputFormat, SidecarMetadata};
use fray_core::engine::inference::{InferenceEngine, InferenceParams};
use fray_core::engine::memory::QualityPreset;
use fray_core::engine::provider::ExecutionProvider;
use fray_core::models::registry::ModelRegistry;
use fray_core::pipeline::recipes::execute_pipeline;

#[test]
fn test_end_to_end_separation_and_export() {
    let temp_dir = std::env::temp_dir().join("fray_test_e2e");
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("Failed to create temp dir");

    let input_wav = temp_dir.join("test_input.wav");
    let sample_rate = 44100;
    let duration_secs = 1.0;
    let total_samples = (sample_rate as f32 * duration_secs) as usize;

    // Generate stereo sine wave
    let mut left = vec![0.0f32; total_samples];
    let mut right = vec![0.0f32; total_samples];
    for i in 0..total_samples {
        let t = i as f32 / sample_rate as f32;
        left[i] = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5;
        right[i] = (2.0 * std::f32::consts::PI * 880.0 * t).sin() * 0.5;
    }

    // Write input WAV file
    encode_audio_file(&input_wav, &[left.clone(), right.clone()], sample_rate, OutputFormat::Wav24)
        .expect("Failed to write test WAV file");

    assert!(input_wav.exists());

    // Probe media
    let probe = probe_file(&input_wav).expect("Probe failed");
    assert_eq!(probe.sample_rate, 44100);
    assert_eq!(probe.channels, 2);

    let decoded = DecodedAudio {
        probe,
        samples: vec![left, right],
    };

    // Run separation
    let engine = InferenceEngine::new();
    let registry = ModelRegistry::load_local();
    let cancel = Arc::new(AtomicBool::new(false));

    let params = InferenceParams {
        model_id: "htdemucs-6s".to_string(),
        model_path: "mock_model.onnx".to_string(),
        file_hash: "synth_test_hash".to_string(),
        chunk_samples: 44100,
        sample_rate,
        model_sample_rate: 44100,
        num_stems: 6,
        preset: QualityPreset::Fast,
        requested_provider: ExecutionProvider::Cpu,
        is_trial_run: true,
        stft_config: None,
    };

    let result = execute_pipeline("all_stems", &decoded, &engine, &registry, &params, None, &cancel)
        .expect("Pipeline execution failed");

    // Export stems to FLAC
    let out_dir = temp_dir.join("exported_stems");
    fs::create_dir_all(&out_dir).expect("Failed to create export dir");

    for (name, samples) in &result.stems {
        let stem_path = out_dir.join(format!("track_{}.flac", name));
        encode_audio_file(&stem_path, samples, sample_rate, OutputFormat::Flac)
            .expect("FLAC export failed");
        assert!(stem_path.exists());
        assert!(stem_path.metadata().unwrap().len() > 0);
    }

    // Write audit sidecar JSON
    let sample_stem = out_dir.join("track_vocals.flac");
    let sidecar = SidecarMetadata {
        fray_version: "0.1.0".to_string(),
        timestamp_utc: "1700000000".to_string(),
        source_path: input_wav.to_string_lossy().to_string(),
        source_sha256: "test_sha256".to_string(),
        pipeline_mode: "karaoke".to_string(),
        quality_preset: "fast".to_string(),
        provider_used: "CPU".to_string(),
        models: vec![ModelAuditInfo {
            id: "mel_band_roformer_karaoke".to_string(),
            name: "Mel-Band Roformer Karaoke".to_string(),
            architecture: "mel_band_roformer".to_string(),
            sha256: "mock".to_string(),
            license: "MIT".to_string(),
        }],
        residual_null_db: Some(result.residual_null_db),
        integrated_lufs: Some(-14.0),
        stems_exported: result.stems.keys().cloned().collect(),
    };

    let actual_sidecar = write_sidecar_json(&sample_stem, &sidecar).expect("Sidecar JSON write failed");
    assert!(actual_sidecar.exists());

    // Clean up
    let _ = fs::remove_dir_all(&temp_dir);
}
