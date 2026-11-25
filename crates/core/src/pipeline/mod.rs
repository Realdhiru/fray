//! Pipeline DAG definitions and execution recipes.

pub mod recipes;

pub use recipes::{execute_pipeline, PipelineError, PipelineResult};
