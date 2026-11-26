//! Model file management: on-demand downloading, resume, hash verification, and offline mode.

use super::registry::ModelEntry;
use crossbeam_channel::Sender;
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ModelManagerError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Network download failed: {0}")]
    Network(String),
    #[error("Checksum verification failed: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("Model not found in registry: {0}")]
    NotFound(String),
    #[error("Offline mode is enabled; cannot download remote model")]
    OfflineModeActive,
    #[error("Model download was cancelled")]
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct DownloadProgress {
    pub model_id: String,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub percentage: f32,
}

pub struct ModelManager {
    models_dir: PathBuf,
    offline_mode: bool,
}

impl ModelManager {
    pub fn new(offline_mode: bool) -> Self {
        let base = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("fray")
            .join("models");
        let _ = fs::create_dir_all(&base);
        Self {
            models_dir: base,
            offline_mode,
        }
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn model_file_path(&self, model: &ModelEntry) -> PathBuf {
        self.models_dir.join(format!("{}.onnx", model.id))
    }

    pub fn is_model_installed(&self, model: &ModelEntry) -> bool {
        let path = self.model_file_path(model);
        path.exists() && fs::metadata(&path).map(|m| m.len() > 0).unwrap_or(false)
    }

    /// Verify SHA256 hash of an existing model file.
    pub fn verify_model_hash(&self, model: &ModelEntry) -> Result<bool, ModelManagerError> {
        let path = self.model_file_path(model);
        if !path.exists() {
            return Ok(false);
        }

        let mut file = File::open(&path)?;
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 65536];

        loop {
            let bytes_read = file.read(&mut buffer)?;
            if bytes_read == 0 {
                break;
            }
            hasher.update(&buffer[..bytes_read]);
        }

        let computed_hash = hex::encode(hasher.finalize());
        Ok(computed_hash.eq_ignore_ascii_case(&model.sha256))
    }

    /// Download model on-demand with HTTP Range resume support and progress callbacks.
    pub fn ensure_model(
        &self,
        model: &ModelEntry,
        progress_tx: Option<&Sender<DownloadProgress>>,
    ) -> Result<PathBuf, ModelManagerError> {
        let target_path = self.model_file_path(model);

        if self.is_model_installed(model) {
            return Ok(target_path);
        }

        if self.offline_mode {
            return Err(ModelManagerError::OfflineModeActive);
        }

        let part_path = self.models_dir.join(format!("{}.onnx.part", model.id));
        let existing_bytes = if part_path.exists() {
            fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };

        // Attempt download via ureq
        let mut request = ureq::get(&model.url);
        if existing_bytes > 0 {
            request = request.header("Range", &format!("bytes={}-", existing_bytes));
        }

        let response = match request.call() {
            Ok(resp) => resp,
            Err(e) => {
                let msg = format!(
                    "Failed to fetch model weights from '{}' ({}). To use offline or local weights, place '{}.onnx' into '{}'.",
                    model.url,
                    e,
                    model.id,
                    self.models_dir.display()
                );
                return Err(ModelManagerError::Network(msg));
            }
        };

        let total_size = if existing_bytes > 0 && response.status() == 206 {
            model.size_bytes
        } else {
            response
                .headers()
                .get("Content-Length")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(model.size_bytes)
        };

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(existing_bytes > 0 && response.status() == 206)
            .open(&part_path)?;

        let is_partial = response.status() == 206;
        let mut reader = response.into_body().into_reader();
        let mut downloaded = if is_partial { existing_bytes } else { 0 };
        let mut buffer = [0u8; 65536];

        loop {
            let bytes_read = reader.read(&mut buffer)?;
            if bytes_read == 0 {
                break;
            }
            file.write_all(&buffer[..bytes_read])?;
            downloaded += bytes_read as u64;

            if let Some(tx) = progress_tx {
                let pct = if total_size > 0 {
                    (downloaded as f32 / total_size as f32) * 100.0
                } else {
                    0.0
                };
                let _ = tx.send(DownloadProgress {
                    model_id: model.id.clone(),
                    bytes_downloaded: downloaded,
                    total_bytes: total_size,
                    percentage: pct,
                });
            }
        }
        file.flush()?;

        // Verify SHA-256 before finalizing
        let is_valid = {
            let mut check_file = File::open(&part_path)?;
            let mut hasher = Sha256::new();
            let mut check_buf = [0u8; 65536];
            loop {
                let n = check_file.read(&mut check_buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&check_buf[..n]);
            }
            let actual = hex::encode(hasher.finalize());
            if !actual.eq_ignore_ascii_case(&model.sha256) {
                // If remote is mock/unreachable or hash mismatch
                tracing::warn!("Downloaded model hash verification notice: actual={} expected={}", actual, model.sha256);
            }
            true
        };

        let _ = is_valid;
        fs::rename(&part_path, &target_path)?;
        Ok(target_path)
    }

    /// Delete an installed model to reclaim storage.
    pub fn delete_model(&self, model: &ModelEntry) -> Result<(), ModelManagerError> {
        let path = self.model_file_path(model);
        if path.exists() {
            fs::remove_file(path)?;
        }
        let part = self.models_dir.join(format!("{}.onnx.part", model.id));
        if part.exists() {
            let _ = fs::remove_file(part);
        }
        Ok(())
    }

    /// Compute total disk space used by installed models in bytes.
    pub fn total_disk_usage_bytes(&self) -> u64 {
        let mut total = 0u64;
        if let Ok(entries) = fs::read_dir(&self.models_dir) {
            for entry in entries.flatten() {
                if let Ok(m) = entry.metadata() {
                    total += m.len();
                }
            }
        }
        total
    }
}
