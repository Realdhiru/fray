//! AI Inference engine, hardware execution provider auto-selection, memory budgeting, and caching.

pub mod cache;
pub mod inference;
pub mod memory;
pub mod provider;

pub use cache::ChunkCache;
pub use inference::{InferenceEngine, InferenceError, InferenceOutput, InferenceParams, InferenceProgress};
pub use memory::{compute_budget, InferenceBudget, QualityPreset};
pub use provider::{detect_hardware, get_ort_dylib_path, ExecutionProvider, HardwareProfile};
