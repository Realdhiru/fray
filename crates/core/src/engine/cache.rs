//! Resumable chunk-granularity result caching keyed by (file_hash + model_id + settings).

use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;

pub struct ChunkCache {
    cache_dir: PathBuf,
}

impl ChunkCache {
    pub fn new() -> Self {
        let base = dirs::cache_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("fray")
            .join("chunks");
        let _ = fs::create_dir_all(&base);
        Self { cache_dir: base }
    }

    /// Compute unique run cache key.
    pub fn compute_key(file_hash: &str, model_id: &str, settings_signature: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(file_hash.as_bytes());
        hasher.update(b":");
        hasher.update(model_id.as_bytes());
        hasher.update(b":");
        hasher.update(settings_signature.as_bytes());
        hex::encode(hasher.finalize())
    }

    pub fn run_dir(&self, key: &str) -> PathBuf {
        let dir = self.cache_dir.join(key);
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// Check if a specific chunk is already cached.
    pub fn has_chunk(&self, key: &str, chunk_idx: usize) -> bool {
        self.chunk_path(key, chunk_idx).exists()
    }

    pub fn chunk_path(&self, key: &str, chunk_idx: usize) -> PathBuf {
        self.run_dir(key).join(format!("chunk_{:06}.bin", chunk_idx))
    }

    /// Save processed stems for a single chunk: [stems][channels][samples]
    pub fn save_chunk(
        &self,
        key: &str,
        chunk_idx: usize,
        stems_data: &[Vec<Vec<f32>>],
    ) -> std::io::Result<()> {
        let path = self.chunk_path(key, chunk_idx);
        let mut file = File::create(path)?;

        let num_stems = stems_data.len() as u32;
        file.write_all(&num_stems.to_le_bytes())?;

        for stem in stems_data {
            let num_channels = stem.len() as u32;
            file.write_all(&num_channels.to_le_bytes())?;
            for ch in stem {
                let num_samples = ch.len() as u32;
                file.write_all(&num_samples.to_le_bytes())?;
                for &val in ch {
                    file.write_all(&val.to_le_bytes())?;
                }
            }
        }
        file.flush()?;
        Ok(())
    }

    /// Load processed stems for a single chunk if cached.
    pub fn load_chunk(
        &self,
        key: &str,
        chunk_idx: usize,
    ) -> std::io::Result<Vec<Vec<Vec<f32>>>> {
        let path = self.chunk_path(key, chunk_idx);
        let mut file = File::open(path)?;

        let mut buf4 = [0u8; 4];
        file.read_exact(&mut buf4)?;
        let num_stems = u32::from_le_bytes(buf4) as usize;

        let mut stems = Vec::with_capacity(num_stems);
        for _ in 0..num_stems {
            file.read_exact(&mut buf4)?;
            let num_channels = u32::from_le_bytes(buf4) as usize;
            let mut channels = Vec::with_capacity(num_channels);

            for _ in 0..num_channels {
                file.read_exact(&mut buf4)?;
                let num_samples = u32::from_le_bytes(buf4) as usize;
                let mut samples = Vec::with_capacity(num_samples);
                for _ in 0..num_samples {
                    file.read_exact(&mut buf4)?;
                    samples.push(f32::from_le_bytes(buf4));
                }
                channels.push(samples);
            }
            stems.push(channels);
        }

        Ok(stems)
    }

    /// Clean up cached chunks for a completed run.
    pub fn cleanup_run(&self, key: &str) {
        let dir = self.run_dir(key);
        let _ = fs::remove_dir_all(dir);
    }
}
