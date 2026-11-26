//! Model registry schema, parser, offline fallback, and recipe declarations.

use crate::dsp::StftConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const BUNDLED_REGISTRY_JSON: &str = include_str!("../../../../registry/registry.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRegistry {
    pub version: u32,
    pub updated_at: String,
    pub registry_hash: String,
    pub models: Vec<ModelEntry>,
    pub recipes: Vec<PipelineRecipe>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
    pub architecture: String,
    pub version: String,
    pub stems: Vec<String>,
    pub quality_tier: String,
    pub speed_tier: String,
    pub quantization: String,
    pub sample_rate: u32,
    pub chunk_size: usize,
    pub stft_n_fft: usize,
    pub stft_hop_length: usize,
    pub stft_win_length: usize,
    pub peak_ram_mb: usize,
    pub size_bytes: u64,
    pub sha256: String,
    pub url: String,
    pub license: String,
    pub author: String,
    pub attribution: String,
    pub supported_providers: Vec<String>,
}

impl ModelEntry {
    pub fn stft_config(&self) -> StftConfig {
        StftConfig {
            n_fft: self.stft_n_fft,
            hop_length: self.stft_hop_length,
            win_length: self.stft_win_length,
            center: true,
            periodic_window: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineRecipe {
    pub id: String,
    pub name: String,
    pub description: String,
    pub default_preset: String,
    pub primary_model_id: String,
    pub secondary_model_id: Option<String>,
    pub fallback_single_step_model_id: Option<String>,
    pub target_stems: Vec<String>,
}

impl ModelRegistry {
    /// Load the model registry:
    /// 1. Tries user cached registry file in XDG data dir.
    /// 2. If missing or corrupted, falls back to the embedded bundled registry.
    pub fn load_local() -> Self {
        if let Some(cached_path) = Self::cached_registry_path() {
            if cached_path.exists() {
                if let Ok(content) = fs::read_to_string(&cached_path) {
                    if let Ok(reg) = serde_json::from_str::<ModelRegistry>(&content) {
                        return reg;
                    }
                }
            }
        }

        // Bundled fallback
        serde_json::from_str::<ModelRegistry>(BUNDLED_REGISTRY_JSON)
            .expect("Embedded registry.json must always be valid JSON")
    }

    /// Fetch latest registry over network and update local cache if changed.
    pub fn update_remote(registry_url: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let response = ureq::get(registry_url)
            .call()?
            .into_body()
            .read_to_string()?;

        let registry = serde_json::from_str::<ModelRegistry>(&response)?;

        if let Some(cache_path) = Self::cached_registry_path() {
            if let Some(parent) = cache_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(cache_path, &response);
        }

        Ok(registry)
    }

    pub fn cached_registry_path() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join("fray").join("registry.json"))
    }

    pub fn find_model(&self, id: &str) -> Option<&ModelEntry> {
        let norm_id = id.replace('_', "-");
        self.models.iter().find(|m| {
            m.id == id || m.id == norm_id || m.id.replace('_', "-") == norm_id
        })
    }

    pub fn find_recipe(&self, id: &str) -> Option<&PipelineRecipe> {
        let norm_id = id.replace('_', "-");
        self.recipes.iter().find(|r| {
            r.id == id || r.id == norm_id || r.id.replace('_', "-") == norm_id
        })
    }
}
