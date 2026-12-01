# Fray Architectural Deep Dive

This document details the engineering decisions, neural ONNX contracts, DSP pipeline, and hardware acceleration architecture powering `fray`.

---

## 1. Zero-Cloud Local-First Invariant

`fray` operates with zero cloud servers, zero accounts, and zero telemetry:
- Every neural inference pass runs locally on your CPU, iGPU, NPU, or discrete GPU.
- Media URLs and song search queries are fetched directly by standalone `yt-dlp` into `~/.cache/fray/downloads/`.
- With offline mode enabled in the Models manager, `fray` runs completely disconnected using locally cached weights.

---

## 2. Unified 6-Stem Neural Contracts (Waveform & Pure-Rust STFT)

`fray` inspects each loaded ONNX graph (`session.inputs()` / `session.outputs()`) dynamically and supports two production multi-stem contracts without Python runtime dependencies:

1. **Waveform Multi-Stem (`htdemucs-6s`, `htdemucs-4stem`)**:
   - Feeds stereo time-domain chunks `mix: [1, 2, 343980]` (`f32` @ 44.1 kHz).
   - Extracts `stems: [1, N, 2, 343980]` directly (`drums, bass, other, vocals, guitar, piano`).
2. **Dual-STFT Spectral Multi-Stem Outside ONNX (`bs-roformer-sw-6stem`)**:
   - Computes Hann-windowed STFT (`n_fft=2048, hop=512, center=true`) in pure Rust (`rustfft`).
   - Feeds `spec_real` and `spec_imag` (`[1, 2, 1025, 345]`).
   - Extracts `out_spec_real` and `out_spec_imag` (`[1, 6, 2, 1025, 345]`) and runs pure-Rust overlap-add iSTFT per instrument (`bass, drums, other, vocals, guitar, piano`).

If an input file's sample rate differs from the model's `44100 Hz`, `fray` automatically performs high-precision sinc resampling via `rubato` before inference and resamples separated stems back so original reference A/B switching remains phase-aligned.

---

## 3. Execution Providers & Safe CPU Fallback

At startup, `fray` probes host hardware and selects an ONNX Runtime execution provider:
- **Intel CPU / iGPU / NPU:** Intel OpenVINO EP
- **NVIDIA GPU:** CUDA EP
- **Apple Silicon:** CoreML EP
- **AMD GPU:** MIGraphX EP
- **Windows:** DirectML EP
- **Baseline Fallback:** Multi-threaded CPU with memory-pattern optimization disabled (`with_memory_pattern(false)`) to prevent OOM spikes on 8–16 GB laptops.

If an accelerator EP fails to initialize, `fray` automatically falls back to CPU and reports the exact active provider in the UI and `_fray_audit.json`.

---

## 4. Boundary-Safe Overlap-Add & Resumable Chunk Cache

Long tracks are processed in fixed model chunks with configurable overlap (`Fast: 25%`, `Balanced: 33%`, `Studio: 50%`) using boundary-preserving raised-cosine fade windows. Each completed chunk is cached on disk under `(file_hash + model_id + settings_sig)` so interrupted runs resume cleanly.
