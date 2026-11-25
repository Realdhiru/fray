//! Memory management, budget calculation, and preset auto-tuning.

use super::provider::HardwareProfile;
use serde::{Deserialize, Serialize};

/// Quality preset selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QualityPreset {
    Fast,
    Balanced,
    Studio,
}

impl QualityPreset {
    pub fn id(&self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Balanced => "balanced",
            Self::Studio => "studio",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Fast => "Fast (int8 / fp16, 25% overlap, low RAM)",
            Self::Balanced => "Balanced (fp16 / fp32, 33% overlap, standard)",
            Self::Studio => "Studio (full precision, 50% overlap, maximum detail)",
        }
    }

    pub fn overlap_ratio(&self) -> f32 {
        match self {
            Self::Fast => 0.25,
            Self::Balanced => 0.33,
            Self::Studio => 0.50,
        }
    }
}

/// Dynamic inference budget computed from available host resources.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferenceBudget {
    pub recommended_preset: QualityPreset,
    pub batch_size: usize,
    pub use_fp16: bool,
    pub estimated_peak_ram_mb: usize,
    pub thread_count: usize,
    pub selection_reason: String,
}

/// Compute memory and execution budget for current hardware.
pub fn compute_budget(profile: &HardwareProfile, leave_one_core_free: bool) -> InferenceBudget {
    let threads = if leave_one_core_free && profile.physical_cores > 1 {
        profile.physical_cores - 1
    } else {
        profile.physical_cores
    };

    let avail_mb = profile.available_memory_mb;

    // Potato mode / Low RAM (< 6 GB available):
    if avail_mb < 6000 || profile.physical_cores <= 2 {
        InferenceBudget {
            recommended_preset: QualityPreset::Fast,
            batch_size: 1,
            use_fp16: true,
            estimated_peak_ram_mb: 1800,
            thread_count: threads.max(1),
            selection_reason: format!(
                "Low memory / dual-core budget ({} MB RAM, {} cores). Selected Fast preset for stable completion.",
                avail_mb, profile.physical_cores
            ),
        }
    } else if avail_mb < 14000 {
        // Balanced tier: 6 GB - 14 GB available
        InferenceBudget {
            recommended_preset: QualityPreset::Balanced,
            batch_size: 2,
            use_fp16: true,
            estimated_peak_ram_mb: 3200,
            thread_count: threads,
            selection_reason: format!(
                "Standard budget ({} MB available RAM, {} cores). Balanced preset chosen.",
                avail_mb, profile.physical_cores
            ),
        }
    } else {
        // Studio tier: >= 14 GB available RAM
        InferenceBudget {
            recommended_preset: QualityPreset::Studio,
            batch_size: 4,
            use_fp16: false,
            estimated_peak_ram_mb: 5500,
            thread_count: threads,
            selection_reason: format!(
                "High-performance workstation budget ({} MB available RAM, {} cores). Studio preset enabled.",
                avail_mb, profile.physical_cores
            ),
        }
    }
}
