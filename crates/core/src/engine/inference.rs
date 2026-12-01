//! Audio chunk streaming inference engine with ONNX Runtime, overlap-add, and resumability.

use super::cache::ChunkCache;
use super::memory::QualityPreset;
use super::provider::ExecutionProvider;
use crate::dsp::resample::resample_audio;
use crate::dsp::{ComplexSpectrogram, DspProcessor, StftConfig};
use crossbeam_channel::Sender;
use ndarray::{Array3, Array4};
use num_complex::Complex32;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum InferenceError {
    #[error("ONNX Runtime error: {0}")]
    Ort(String),
    #[error("I/O error during inference: {0}")]
    Io(#[from] std::io::Error),
    #[error("Inference was cancelled by user")]
    Cancelled,
    #[error("Audio input is empty")]
    EmptyInput,
    #[error("Audio resampling error: {0}")]
    Resample(String),
}

/// Progress notification message emitted during inference stages.
#[derive(Debug, Clone, serde::Serialize)]
pub struct InferenceProgress {
    pub stage: String,
    pub current_chunk: usize,
    pub total_chunks: usize,
    pub progress_ratio: f32,
    pub elapsed_seconds: f32,
    pub eta_seconds: f32,
    pub active_provider: String,
    pub ram_usage_mb: u64,
}

/// Parameters configuring inference execution.
#[derive(Debug, Clone)]
pub struct InferenceParams {
    pub model_id: String,
    pub model_path: String,
    pub file_hash: String,
    pub chunk_samples: usize,
    pub sample_rate: u32,
    pub model_sample_rate: u32,
    pub num_stems: usize,
    pub preset: QualityPreset,
    pub requested_provider: ExecutionProvider,
    pub is_trial_run: bool,
    pub stft_config: Option<StftConfig>,
}

impl Default for InferenceParams {
    fn default() -> Self {
        Self {
            model_id: "htdemucs-6s".to_string(),
            model_path: "".to_string(),
            file_hash: "".to_string(),
            chunk_samples: 343980,
            sample_rate: 44100,
            model_sample_rate: 44100,
            num_stems: 6,
            preset: QualityPreset::Balanced,
            requested_provider: ExecutionProvider::Cpu,
            is_trial_run: false,
            stft_config: Some(StftConfig::default()),
        }
    }
}

/// Separated stems output from inference.
#[derive(Debug, Clone)]
pub struct InferenceOutput {
    /// Vector of separated audio stems: [stems][channels][samples]
    pub stems: Vec<Vec<Vec<f32>>>,
    pub provider_used: ExecutionProvider,
}

/// Core inference runner.
pub struct InferenceEngine {
    cache: ChunkCache,
}

impl InferenceEngine {
    pub fn new() -> Self {
        Self {
            cache: ChunkCache::new(),
        }
    }

    /// Run stem separation inference on stereo audio.
    pub fn separate(
        &self,
        audio: &[Vec<f32>],
        params: &InferenceParams,
        progress_tx: Option<&Sender<InferenceProgress>>,
        cancel_flag: &Arc<AtomicBool>,
    ) -> Result<InferenceOutput, InferenceError> {
        if audio.is_empty() || audio[0].is_empty() {
            return Err(InferenceError::EmptyInput);
        }

        let start_time = Instant::now();
        let channels = 2;

        // Ensure dual-channel stereo at original sample rate
        let mut orig_stereo: Vec<Vec<f32>> = vec![
            audio[0].clone(),
            if audio.len() > 1 { audio[1].clone() } else { audio[0].clone() },
        ];

        // Handle 30-second trial run before resampling
        if params.is_trial_run {
            let trial_len = (params.sample_rate as usize) * 30;
            if orig_stereo[0].len() > trial_len {
                let offset = (orig_stereo[0].len() - trial_len) / 3;
                orig_stereo[0] = orig_stereo[0][offset..offset + trial_len].to_vec();
                orig_stereo[1] = orig_stereo[1][offset..offset + trial_len].to_vec();
            }
        }

        let original_len = orig_stereo[0].len();
        let target_sr = params.model_sample_rate.max(8000);
        let needs_resample = params.sample_rate != target_sr;

        let working_audio = if needs_resample {
            resample_audio(&orig_stereo, params.sample_rate, target_sr)
                .map_err(|e| InferenceError::Resample(e.to_string()))?
        } else {
            orig_stereo
        };

        let total_samples = working_audio[0].len();
        let chunk_size = params.chunk_samples.max(1024);
        let overlap = params.preset.overlap_ratio().clamp(0.05, 0.75);
        let hop_size = (((chunk_size as f32) * (1.0 - overlap)).round() as usize).max(1);
        let fade_len = chunk_size.saturating_sub(hop_size);

        // Compute number of chunks
        let total_chunks = if total_samples > chunk_size {
            ((total_samples - chunk_size) as f32 / hop_size as f32).ceil() as usize + 1
        } else {
            1
        };

        let settings_sig = format!("{}_{}_{}_{}", params.preset.id(), params.chunk_samples, overlap, params.num_stems);
        let cache_key = ChunkCache::compute_key(&params.file_hash, &params.model_id, &settings_sig);

        // Try initializing ONNX session with requested provider, falling back to CPU if failed
        let (mut session, active_provider) =
            create_session(&params.model_path, params.requested_provider)?;

        let dsp = params.stft_config.clone().map(DspProcessor::new);
        let num_stems = params.num_stems.max(2);

        let mut stem_accumulators: Vec<Vec<Vec<f32>>> =
            vec![vec![vec![0.0f32; total_samples]; channels]; num_stems];
        let mut norm_buffer = vec![0.0f32; total_samples];

        let mut sys = sysinfo::System::new();
        let pid = sysinfo::get_current_pid().ok();

        for chunk_idx in 0..total_chunks {
            if cancel_flag.load(Ordering::SeqCst) {
                return Err(InferenceError::Cancelled);
            }

            let start_sample = chunk_idx * hop_size;
            let end_sample = (start_sample + chunk_size).min(total_samples);
            let valid_len = end_sample - start_sample;

            // Extract chunk with zero padding if shorter than chunk_size
            let mut chunk_audio = vec![vec![0.0f32; chunk_size]; channels];
            for ch in 0..channels {
                let slice = &working_audio[ch][start_sample..end_sample];
                chunk_audio[ch][..slice.len()].copy_from_slice(slice);
            }

            // Check cache or run inference
            let chunk_stems = if self.cache.has_chunk(&cache_key, chunk_idx) {
                match self.cache.load_chunk(&cache_key, chunk_idx) {
                    Ok(c) if c.len() == num_stems => c,
                    _ => run_model_chunk(
                        &mut session,
                        &chunk_audio,
                        dsp.as_ref(),
                        num_stems,
                    )?,
                }
            } else {
                let computed = run_model_chunk(
                    &mut session,
                    &chunk_audio,
                    dsp.as_ref(),
                    num_stems,
                )?;
                let _ = self.cache.save_chunk(&cache_key, chunk_idx, &computed);
                computed
            };

            // Boundary-preserving raised-cosine overlap-add window
            let is_first = chunk_idx == 0;
            let is_last = chunk_idx + 1 == total_chunks;
            for i in 0..valid_len {
                let mut w = 1.0f32;
                if !is_first && fade_len > 0 && i < fade_len {
                    let t = i as f32 / fade_len as f32;
                    w = 0.5 * (1.0 - (std::f32::consts::PI * t).cos());
                } else if !is_last && fade_len > 0 && valid_len > fade_len && i >= valid_len - fade_len {
                    let t = (valid_len - 1 - i) as f32 / fade_len as f32;
                    w = 0.5 * (1.0 - (std::f32::consts::PI * t).cos());
                }

                for stem_i in 0..num_stems.min(chunk_stems.len()) {
                    for ch in 0..channels {
                        let sample_val = if i < chunk_stems[stem_i][ch].len() {
                            chunk_stems[stem_i][ch][i]
                        } else {
                            0.0
                        };
                        stem_accumulators[stem_i][ch][start_sample + i] += sample_val * w;
                    }
                }
                norm_buffer[start_sample + i] += w;
            }

            // Emit progress
            if let Some(tx) = progress_tx {
                let elapsed = start_time.elapsed().as_secs_f32();
                let completed = chunk_idx + 1;
                let ratio = (completed as f32) / (total_chunks as f32);
                let eta = if ratio > 0.05 {
                    (elapsed / ratio) * (1.0 - ratio)
                } else {
                    0.0
                };

                let ram_mb = if let Some(p) = pid {
                    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[p]), true);
                    sys.process(p).map(|proc| proc.memory() / (1024 * 1024)).unwrap_or(0)
                } else {
                    0
                };

                let _ = tx.send(InferenceProgress {
                    stage: format!("Separating {} Stems", num_stems),
                    current_chunk: completed,
                    total_chunks,
                    progress_ratio: ratio,
                    elapsed_seconds: elapsed,
                    eta_seconds: eta,
                    active_provider: active_provider.display_name().to_string(),
                    ram_usage_mb: ram_mb,
                });
            }
        }

        // Normalize overlap-add
        for stem_i in 0..num_stems {
            for ch in 0..channels {
                for i in 0..total_samples {
                    if norm_buffer[i] > 1e-6 {
                        stem_accumulators[stem_i][ch][i] /= norm_buffer[i];
                    }
                }
            }
        }

        // Resample stems back to source sample rate if source != 44100 Hz
        let final_stems = if needs_resample {
            let mut resampled = Vec::with_capacity(num_stems);
            for stem in &stem_accumulators {
                let mut rs = resample_audio(stem, target_sr, params.sample_rate)
                    .map_err(|e| InferenceError::Resample(e.to_string()))?;
                for ch_vec in &mut rs {
                    ch_vec.resize(original_len, 0.0);
                }
                resampled.push(rs);
            }
            resampled
        } else {
            stem_accumulators
        };

        self.cache.cleanup_run(&cache_key);

        Ok(InferenceOutput {
            stems: final_stems,
            provider_used: active_provider,
        })
    }
}

fn find_onnxruntime_dylib() -> Option<PathBuf> {
    if let Some(d) = dirs::data_dir() {
        let name = if cfg!(target_os = "windows") {
            "onnxruntime.dll"
        } else if cfg!(target_os = "macos") {
            "libonnxruntime.dylib"
        } else {
            "libonnxruntime.so"
        };
        let p = d.join("fray").join("lib").join(name);
        if p.exists() {
            return Some(p);
        }
    }

    if let Ok(ld) = std::env::var("LD_LIBRARY_PATH") {
        for dir in ld.split(':') {
            let candidate = Path::new(dir).join("libonnxruntime.so");
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }

    for dir in &["/usr/lib", "/usr/local/lib", "/lib64", "/usr/lib64"] {
        let candidate = Path::new(dir).join("libonnxruntime.so");
        if candidate.exists() {
            return Some(candidate);
        }
    }

    None
}

fn init_ort_env() -> Result<ort::environment::Environment, InferenceError> {
    if let Some(dylib_path) = find_onnxruntime_dylib() {
        if let Ok(builder) = ort::init_from(&dylib_path) {
            return builder
                .with_name("fray")
                .build()
                .map_err(|e| InferenceError::Ort(e.to_string()));
        }
    }

    let res = std::panic::catch_unwind(|| ort::init().with_name("fray").build());

    match res {
        Ok(Ok(env)) => Ok(env),
        Ok(Err(e)) => Err(InferenceError::Ort(e.to_string())),
        Err(_) => Err(InferenceError::Ort(
            "ONNX Runtime library (libonnxruntime.so) could not be loaded.".to_string(),
        )),
    }
}

fn is_mock_model(model_path: &str) -> bool {
    model_path.is_empty() || model_path == "mock_model.onnx"
}

fn create_session(
    model_path: &str,
    provider: ExecutionProvider,
) -> Result<(Option<Session>, ExecutionProvider), InferenceError> {
    if is_mock_model(model_path) {
        return Ok((None, ExecutionProvider::Cpu));
    }

    if !Path::new(model_path).exists() {
        return Err(InferenceError::Ort(format!(
            "Model file does not exist: {}",
            model_path
        )));
    }

    let env = init_ort_env()?;
    let physical_cores = num_cpus_physical().max(2);
    let threads = physical_cores.saturating_sub(1).max(2);

    // Attempt requested accelerator provider first
    if provider.is_accelerator() {
        let ep_dispatch = match provider {
            ExecutionProvider::OpenVino => Some(ort::ep::OpenVINO::default().build()),
            ExecutionProvider::Cuda => Some(ort::ep::CUDA::default().build()),
            ExecutionProvider::Migraphx => Some(ort::ep::MIGraphX::default().build()),
            ExecutionProvider::CoreMl => Some(ort::ep::CoreML::default().build()),
            ExecutionProvider::DirectMl => Some(ort::ep::DirectML::default().build()),
            ExecutionProvider::Cpu => None,
        };

        if let Some(ep) = ep_dispatch {
            let accel_res = (|| -> ort::Result<Session> {
                let mut builder = Session::builder(&env)?
                    .with_optimization_level(GraphOptimizationLevel::Level3)?
                    .with_memory_pattern(false)?
                    .with_intra_threads(threads)?
                    .with_execution_providers([ep])?;
                builder.commit_from_file(model_path)
            })();
            if let Ok(sess) = accel_res {
                return Ok((Some(sess), provider));
            }
        }
        tracing::warn!("Accelerator {:?} unavailable in ONNX Runtime binary. Falling back to CPU.", provider);
    }

    // CPU fallback
    let mut builder = Session::builder(&env)
        .map_err(|e| InferenceError::Ort(e.to_string()))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| InferenceError::Ort(e.to_string()))?
        .with_memory_pattern(false)
        .map_err(|e| InferenceError::Ort(e.to_string()))?
        .with_intra_threads(threads)
        .map_err(|e| InferenceError::Ort(e.to_string()))?;

    let session = builder
        .commit_from_file(model_path)
        .map_err(|e| InferenceError::Ort(e.to_string()))?;

    Ok((Some(session), ExecutionProvider::Cpu))
}

fn num_cpus_physical() -> usize {
    let mut sys = sysinfo::System::new();
    sys.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
    sys.physical_core_count().unwrap_or(4)
}

/// Process a single chunk through the active ONNX model contract or test harness.
fn run_model_chunk(
    session: &mut Option<Session>,
    chunk: &[Vec<f32>],
    dsp: Option<&DspProcessor>,
    num_stems: usize,
) -> Result<Vec<Vec<Vec<f32>>>, InferenceError> {
    let channels = chunk.len();
    let num_samples = chunk[0].len();

    let Some(sess) = session.as_mut() else {
        // Explicit mock/benchmark synthetic separation mode (only when no real ONNX file is loaded)
        return Ok(synthetic_multi_stem_mock(chunk, num_stems));
    };

    let input_names: Vec<String> = sess.inputs().iter().map(|i| i.name().to_string()).collect();
    let output_names: Vec<String> = sess.outputs().iter().map(|o| o.name().to_string()).collect();

    // Contract A: Dual-STFT 6-stem / multi-stem model (spec_real, spec_imag -> out_spec_real, out_spec_imag)
    if input_names.len() == 2
        && input_names.iter().any(|n| n == "spec_real")
        && input_names.iter().any(|n| n == "spec_imag")
    {
        let dsp_proc = dsp.ok_or_else(|| {
            InferenceError::Ort("STFT configuration missing for spectral ONNX model".to_string())
        })?;

        let spec = dsp_proc.stft(chunk);
        let freq_bins = spec.freq_bins;
        let frames = spec.frames;

        let mut real_flat = vec![0.0f32; channels * freq_bins * frames];
        let mut imag_flat = vec![0.0f32; channels * freq_bins * frames];
        for ch in 0..channels {
            for b in 0..freq_bins {
                for f in 0..frames {
                    let c = spec.get(ch, f, b);
                    let idx = ch * (freq_bins * frames) + b * frames + f;
                    real_flat[idx] = c.re;
                    imag_flat[idx] = c.im;
                }
            }
        }

        let real_arr = Array4::from_shape_vec((1, channels, freq_bins, frames), real_flat)
            .map_err(|e| InferenceError::Ort(e.to_string()))?;
        let imag_arr = Array4::from_shape_vec((1, channels, freq_bins, frames), imag_flat)
            .map_err(|e| InferenceError::Ort(e.to_string()))?;

        let t_real = ort::value::Tensor::from_array(real_arr)
            .map_err(|e| InferenceError::Ort(e.to_string()))?;
        let t_imag = ort::value::Tensor::from_array(imag_arr)
            .map_err(|e| InferenceError::Ort(e.to_string()))?;

        let inputs = ort::inputs!["spec_real" => t_real, "spec_imag" => t_imag];
        let outputs = sess.run(inputs).map_err(|e| InferenceError::Ort(e.to_string()))?;

        let (out_shape_r, out_real) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| InferenceError::Ort(e.to_string()))?;
        let (_, out_imag) = outputs[1]
            .try_extract_tensor::<f32>()
            .map_err(|e| InferenceError::Ort(e.to_string()))?;

        // Expected shape: [1, S, C, F, T]
        let actual_stems = if out_shape_r.len() == 5 {
            out_shape_r[1] as usize
        } else {
            num_stems
        };
        let stem_stride = channels * freq_bins * frames;

        let mut out_stems = Vec::with_capacity(actual_stems);
        for s in 0..actual_stems {
            let mut stem_spec = ComplexSpectrogram::new(channels, frames, freq_bins);
            let s_off = s * stem_stride;
            for ch in 0..channels {
                for b in 0..freq_bins {
                    for f in 0..frames {
                        let idx = s_off + ch * (freq_bins * frames) + b * frames + f;
                        stem_spec.set(ch, f, b, Complex32::new(out_real[idx], out_imag[idx]));
                    }
                }
            }
            out_stems.push(dsp_proc.istft(&stem_spec, Some(num_samples)));
        }

        return Ok(out_stems);
    }

    // Contract B: Waveform Multi-Stem (e.g., htdemucs-6s & htdemucs-4stem: mix [1, 2, N] -> stems [1, S, 2, N])
    if input_names.len() == 1 && (input_names[0] == "mix" || output_names.iter().any(|n| n == "stems")) {
        let mut mix_flat = Vec::with_capacity(channels * num_samples);
        for ch in 0..channels {
            mix_flat.extend_from_slice(&chunk[ch]);
        }
        let mix_arr = Array3::from_shape_vec((1, channels, num_samples), mix_flat)
            .map_err(|e| InferenceError::Ort(e.to_string()))?;
        let t_mix = ort::value::Tensor::from_array(mix_arr)
            .map_err(|e| InferenceError::Ort(e.to_string()))?;

        let in_name = input_names[0].clone();
        let inputs = ort::inputs![in_name.as_str() => t_mix];
        let outputs = sess.run(inputs).map_err(|e| InferenceError::Ort(e.to_string()))?;

        let (out_shape, out_data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| InferenceError::Ort(e.to_string()))?;

        // Expected shape: [1, S, 2, num_samples]
        if out_shape.len() != 4 {
            return Err(InferenceError::Ort(format!(
                "Unexpected waveform output rank {}: {:?}",
                out_shape.len(),
                out_shape
            )));
        }

        let actual_stems = out_shape[1] as usize;
        let out_channels = out_shape[2] as usize;
        let out_samples = out_shape[3] as usize;

        let mut stems = Vec::with_capacity(actual_stems);
        for s in 0..actual_stems {
            let mut ch_vecs = Vec::with_capacity(channels);
            for ch in 0..channels {
                let src_ch = ch.min(out_channels.saturating_sub(1));
                let offset = (s * out_channels + src_ch) * out_samples;
                let end = (offset + num_samples.min(out_samples)).min(out_data.len());
                let mut vec_ch = out_data[offset..end].to_vec();
                if vec_ch.len() < num_samples {
                    vec_ch.resize(num_samples, 0.0);
                }
                ch_vecs.push(vec_ch);
            }
            stems.push(ch_vecs);
        }

        return Ok(stems);
    }

    // Contract C: Legacy 4D single-tensor STFT model ([1, 4, F, T] -> [1, 4, F, T])
    if let Some(dsp_proc) = dsp {
        let spec = dsp_proc.stft(chunk);
        let planar_input = spec.to_planar_real_imag();
        let freq_bins = spec.freq_bins;
        let frames = spec.frames;

        let array = Array4::from_shape_vec((1, channels * 2, freq_bins, frames), planar_input)
            .map_err(|e| InferenceError::Ort(e.to_string()))?;
        let tensor = ort::value::Tensor::from_array(array)
            .map_err(|e| InferenceError::Ort(e.to_string()))?;
        let inputs = ort::inputs![tensor];
        let outputs = sess.run(inputs).map_err(|e| InferenceError::Ort(e.to_string()))?;
        let (_, data) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| InferenceError::Ort(e.to_string()))?;

        let out_spec = ComplexSpectrogram::from_planar_real_imag(data, channels, frames, freq_bins);
        let stem1 = dsp_proc.istft(&out_spec, Some(num_samples));
        let mut stem2 = vec![vec![0.0f32; num_samples]; channels];
        for ch in 0..channels {
            for i in 0..num_samples {
                let s1 = if i < stem1[ch].len() { stem1[ch][i] } else { 0.0 };
                stem2[ch][i] = chunk[ch][i] - s1;
            }
        }
        return Ok(vec![stem1, stem2]);
    }

    Err(InferenceError::Ort(format!(
        "Unsupported ONNX model signature: inputs={:?}, outputs={:?}",
        input_names, output_names
    )))
}

/// Explicit test/benchmark mock separation preserving exact sum reconstruction.
fn synthetic_multi_stem_mock(chunk: &[Vec<f32>], num_stems: usize) -> Vec<Vec<Vec<f32>>> {
    let channels = chunk.len();
    let num_samples = chunk[0].len();
    let count = num_stems.max(2);
    let mut stems = vec![vec![vec![0.0f32; num_samples]; channels]; count];

    for i in 0..num_samples {
        let l = chunk[0][i];
        let r = chunk[1][i];
        let mid = (l + r) * 0.5;
        // Stem 0 receives mid-centered signal; remaining stems divide residual evenly so sum == original
        stems[0][0][i] = mid * 0.6;
        stems[0][1][i] = mid * 0.6;

        let rem_l = l - stems[0][0][i];
        let rem_r = r - stems[0][1][i];
        let div = (count - 1) as f32;
        for s in 1..count {
            stems[s][0][i] = rem_l / div;
            stems[s][1][i] = rem_r / div;
        }
    }
    stems
}
