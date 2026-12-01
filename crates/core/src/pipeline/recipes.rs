//! Unified multi-stem separation orchestration.

use crate::audio::DecodedAudio;
use crate::dsp::analysis::compute_null_test_residual;
use crate::engine::inference::{InferenceEngine, InferenceParams, InferenceProgress};
use crate::models::registry::{ModelEntry, ModelRegistry};
use crossbeam_channel::Sender;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error("Inference execution failed: {0}")]
    Inference(#[from] crate::engine::inference::InferenceError),
    #[error("Model not found in registry: {0}")]
    ModelNotFound(String),
    #[error("Pipeline recipe not found: {0}")]
    RecipeNotFound(String),
}

/// Result of executing stem separation.
#[derive(Debug, Clone)]
pub struct PipelineResult {
    pub recipe_id: String,
    pub stems: HashMap<String, Vec<Vec<f32>>>, // stem_name -> [channels][samples]
    pub residual_null_db: f32,
    pub provider_used: String,
}

/// Separate audio directly into all individual instrument & vocal stems declared by `model`.
pub fn execute_full_separation(
    model: &ModelEntry,
    audio: &DecodedAudio,
    engine: &InferenceEngine,
    base_params: &InferenceParams,
    progress_tx: Option<&Sender<InferenceProgress>>,
    cancel_flag: &Arc<AtomicBool>,
) -> Result<PipelineResult, PipelineError> {
    let mut params = base_params.clone();
    params.model_id = model.id.clone();
    params.chunk_samples = model.chunk_size;
    params.model_sample_rate = model.sample_rate;
    params.num_stems = model.stems.len().max(2);
    if params.stft_config.is_none() {
        params.stft_config = Some(model.stft_config());
    }

    let out = engine.separate(&audio.samples, &params, progress_tx, cancel_flag)?;

    let mut stems_map: HashMap<String, Vec<Vec<f32>>> = HashMap::new();
    let mut stem_vecs = Vec::with_capacity(out.stems.len());

    for (idx, samples) in out.stems.into_iter().enumerate() {
        let stem_name = model
            .stems
            .get(idx)
            .cloned()
            .unwrap_or_else(|| format!("stem_{}", idx));
        stem_vecs.push(samples.clone());
        stems_map.insert(stem_name, samples);
    }

    // Compare against matching length (important when --trial is enabled)
    let target_len = stem_vecs.first().and_then(|s| s.first()).map(|v| v.len()).unwrap_or(0);
    let orig_trimmed: Vec<Vec<f32>> = if target_len > 0 && target_len < audio.samples[0].len() {
        let offset = (audio.samples[0].len() - target_len) / 3;
        audio
            .samples
            .iter()
            .map(|ch| ch[offset..offset + target_len].to_vec())
            .collect()
    } else {
        audio.samples.clone()
    };

    let residual = compute_null_test_residual(&orig_trimmed, &stem_vecs);

    Ok(PipelineResult {
        recipe_id: model.id.clone(),
        stems: stems_map,
        residual_null_db: residual,
        provider_used: out.provider_used.display_name().to_string(),
    })
}

/// Execute separation by recipe ID or model ID.
pub fn execute_pipeline(
    recipe_or_model_id: &str,
    audio: &DecodedAudio,
    engine: &InferenceEngine,
    registry: &ModelRegistry,
    base_params: &InferenceParams,
    progress_tx: Option<&Sender<InferenceProgress>>,
    cancel_flag: &Arc<AtomicBool>,
) -> Result<PipelineResult, PipelineError> {
    if let Some(model) = registry.find_model(recipe_or_model_id) {
        return execute_full_separation(model, audio, engine, base_params, progress_tx, cancel_flag);
    }

    let model_id = if let Some(recipe) = registry.find_recipe(recipe_or_model_id) {
        recipe.primary_model_id.as_str()
    } else {
        match recipe_or_model_id {
            "four_stem" | "4stem" => "htdemucs-4stem",
            "studio" | "roformer" | "bs-roformer-sw-6stem" => "bs-roformer-sw-6stem",
            _ => "htdemucs-6s",
        }
    };

    let model = registry
        .find_model(model_id)
        .or_else(|| registry.models.first())
        .ok_or_else(|| PipelineError::ModelNotFound(model_id.to_string()))?;

    let mut res = execute_full_separation(model, audio, engine, base_params, progress_tx, cancel_flag)?;
    res.recipe_id = recipe_or_model_id.to_string();
    Ok(res)
}
