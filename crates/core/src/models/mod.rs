//! Models registry, recipes, downloads, and lifecycle management.

pub mod manager;
pub mod registry;

pub use manager::{DownloadProgress, ModelManager, ModelManagerError};
pub use registry::{ModelEntry, ModelRegistry, PipelineRecipe, BUNDLED_REGISTRY_JSON};
