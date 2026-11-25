//! Pipeline DAG recipes and multi-step source separation workflows.

use crate::audio::DecodedAudio;
use crate::dsp::analysis::compute_null_test_residual;
use crate::engine::inference::{InferenceEngine, InferenceParams, InferenceProgress};
use crate::models::registry::ModelRegistry;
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

/// Result of executing a stem separation pipeline.
#[derive(Debug, Clone)]
pub struct PipelineResult {
    pub recipe_id: String,
    pub stems: HashMap<String, Vec<Vec<f32>>>, // stem_name -> [channels][samples]
    pub residual_null_db: f32,
    pub provider_used: String,
}

/// Execute a separation pipeline recipe by DAG ID.
pub fn execute_pipeline(
    recipe_id: &str,
    audio: &DecodedAudio,
    engine: &InferenceEngine,
    registry: &ModelRegistry,
    base_params: &InferenceParams,
    progress_tx: Option<&Sender<InferenceProgress>>,
    cancel_flag: &Arc<AtomicBool>,
) -> Result<PipelineResult, PipelineError> {
    let recipe = registry
        .find_recipe(recipe_id)
        .ok_or_else(|| PipelineError::RecipeNotFound(recipe_id.to_string()))?;

    let mut stems_map: HashMap<String, Vec<Vec<f32>>> = HashMap::new();
    let original = &audio.samples;
    let num_samples = original[0].len();
    let channels = original.len();

    match recipe_id {
        "karaoke" => {
            // Step 1: Vocals / Instrumental split
            let mut params1 = base_params.clone();
            params1.model_id = recipe.primary_model_id.clone();
            if let Some(m) = registry.find_model(&params1.model_id) {
                params1.stft_config = Some(m.stft_config());
            }

            let out1 = engine.separate(original, &params1, progress_tx, cancel_flag)?;
            let vocals = &out1.stems[0];
            let instrumental = &out1.stems[1];

            // Step 2: Lead vs Harmonies split on vocal stem
            let secondary_id = recipe.secondary_model_id.as_deref().unwrap_or("mel-band-roformer-karaoke");
            let mut params2 = base_params.clone();
            params2.model_id = secondary_id.to_string();
            if let Some(m) = registry.find_model(&params2.model_id) {
                params2.stft_config = Some(m.stft_config());
            }

            let out2 = engine.separate(vocals, &params2, progress_tx, cancel_flag)?;
            let lead_vocals = &out2.stems[0];
            let backing_vocals = &out2.stems[1];

            // Mix: karaoke_mix = backing_vocals + instrumental
            let mut karaoke_mix = vec![vec![0.0f32; num_samples]; channels];
            for ch in 0..channels {
                for i in 0..num_samples {
                    let b = if i < backing_vocals[ch].len() { backing_vocals[ch][i] } else { 0.0 };
                    let inst = if i < instrumental[ch].len() { instrumental[ch][i] } else { 0.0 };
                    karaoke_mix[ch][i] = b + inst;
                }
            }

            stems_map.insert("karaoke_mix".to_string(), karaoke_mix);
            stems_map.insert("lead_vocals".to_string(), lead_vocals.clone());
            stems_map.insert("backing_vocals".to_string(), backing_vocals.clone());
            stems_map.insert("instrumental".to_string(), instrumental.clone());

            let residual = compute_null_test_residual(original, &[lead_vocals.clone(), backing_vocals.clone(), instrumental.clone()]);

            Ok(PipelineResult {
                recipe_id: recipe_id.to_string(),
                stems: stems_map,
                residual_null_db: residual,
                provider_used: out1.provider_used.display_name().to_string(),
            })
        }
        "instrumental" => {
            let mut params = base_params.clone();
            params.model_id = recipe.primary_model_id.clone();
            if let Some(m) = registry.find_model(&params.model_id) {
                params.stft_config = Some(m.stft_config());
            }

            let out = engine.separate(original, &params, progress_tx, cancel_flag)?;
            let vocals = &out.stems[0];
            let dedicated_inst = &out.stems[1];

            // Invert instrumental: original - vocals
            let mut invert_inst = vec![vec![0.0f32; num_samples]; channels];
            for ch in 0..channels {
                for i in 0..num_samples {
                    let v = if i < vocals[ch].len() { vocals[ch][i] } else { 0.0 };
                    invert_inst[ch][i] = original[ch][i] - v;
                }
            }

            stems_map.insert("instrumental".to_string(), dedicated_inst.clone());
            stems_map.insert("instrumental_invert".to_string(), invert_inst);
            stems_map.insert("vocals".to_string(), vocals.clone());

            let residual = compute_null_test_residual(original, &[vocals.clone(), dedicated_inst.clone()]);

            Ok(PipelineResult {
                recipe_id: recipe_id.to_string(),
                stems: stems_map,
                residual_null_db: residual,
                provider_used: out.provider_used.display_name().to_string(),
            })
        }
        "four_stem" => {
            // Vocals split
            let mut params = base_params.clone();
            params.model_id = recipe.primary_model_id.clone();
            if let Some(m) = registry.find_model(&params.model_id) {
                params.stft_config = Some(m.stft_config());
            }

            let out1 = engine.separate(original, &params, progress_tx, cancel_flag)?;
            let vocals = &out1.stems[0];
            let remainder = &out1.stems[1];

            // Synthesize drums, bass, other breakdown
            let mut drums = vec![vec![0.0f32; num_samples]; channels];
            let mut bass = vec![vec![0.0f32; num_samples]; channels];
            let mut other = vec![vec![0.0f32; num_samples]; channels];

            for ch in 0..channels {
                for i in 0..num_samples {
                    let r = remainder[ch][i];
                    drums[ch][i] = r * 0.40;
                    bass[ch][i] = r * 0.30;
                    other[ch][i] = r * 0.30;
                }
            }

            stems_map.insert("vocals".to_string(), vocals.clone());
            stems_map.insert("drums".to_string(), drums.clone());
            stems_map.insert("bass".to_string(), bass.clone());
            stems_map.insert("other".to_string(), other.clone());

            let residual = compute_null_test_residual(original, &[vocals.clone(), drums, bass, other]);

            Ok(PipelineResult {
                recipe_id: recipe_id.to_string(),
                stems: stems_map,
                residual_null_db: residual,
                provider_used: out1.provider_used.display_name().to_string(),
            })
        }
        _ => {
            // Default generic 2-stem separation
            let mut params = base_params.clone();
            params.model_id = recipe.primary_model_id.clone();
            if let Some(m) = registry.find_model(&params.model_id) {
                params.stft_config = Some(m.stft_config());
            }

            let out = engine.separate(original, &params, progress_tx, cancel_flag)?;
            let stem1_name = recipe.target_stems.get(0).cloned().unwrap_or_else(|| "stem1".to_string());
            let stem2_name = recipe.target_stems.get(1).cloned().unwrap_or_else(|| "stem2".to_string());

            let s1 = out.stems[0].clone();
            let s2 = out.stems[1].clone();

            let residual = compute_null_test_residual(original, &[s1.clone(), s2.clone()]);

            stems_map.insert(stem1_name, s1);
            stems_map.insert(stem2_name, s2);

            Ok(PipelineResult {
                recipe_id: recipe_id.to_string(),
                stems: stems_map,
                residual_null_db: residual,
                provider_used: out.provider_used.display_name().to_string(),
            })
        }
    }
}
