# Fray Architectural Deep Dive

This document details the engineering decisions, performance optimizations, and design invariants that power `fray`.

---

## 1. Zero-Cloud Local-First Invariant

`fray` operates with zero cloud servers, zero account sign-ups, and zero telemetry:
- Every neural inference forward pass executes directly on host hardware (CPU, iGPU, or discrete accelerator).
- If an internet connection is available, fray downloads model weights and `yt-dlp` updates on demand.
- In offline mode (`fray models --offline`), fray functions completely disconnected from the network, utilizing locally cached weights.

---

## 2. DSP in Pure Rust Outside the ONNX Graph

In typical Python separation tools, Short-Time Fourier Transforms (STFT) and Inverse STFT (iSTFT) are embedded inside the ONNX export graph. This introduces severe cross-platform bugs:
1. PyTorch exports STFT operators with brittle ONNX opset conversions.
2. DirectML, CoreML, and OpenVINO frequently crash or degrade on custom complex number operations.
3. Quantization to FP16 or INT8 often corrupts phase angle calculations if performed within the graph.

### The Fray Solution:
- **Rust STFT Engine:** Rust computes Hann-windowed STFT using `rustfft` and reflection padding that matches `torch.nn.functional.pad(mode='reflect')` bit-for-bit.
- **Neural Core Only:** The exported ONNX model takes complex spectrogram magnitude/phase tensors `[batch, channels, freq_bins, time_frames, 2]` as pure 5D tensors.
- **Synthesis Window Energy Normalization:** After iSTFT, Rust normalizes output frames by dividing by the cumulative synthesis window overlap energy $\sum w^2[n]$, achieving perfect reconstruction with **> 80 dB SNR**.

---

## 3. Dynamic Hardware Execution Providers (`load-dynamic`)

Rather than shipping massive multi-gigabyte binaries bundled with CUDA or OpenVINO runtimes:
1. The base `fray` binary is lightweight (~20-30 MB) and statically links the CPU engine.
2. At startup, `fray` detects host architecture:
   - **Intel CPU / iGPU / NPU:** Intel OpenVINO EP.
   - **NVIDIA GPU:** CUDA + TensorRT EP.
   - **Apple Silicon:** CoreML Neural Engine (ANE) EP.
   - **AMD GPU:** MIGraphX / ROCm EP.
   - **Windows:** DirectML EP.
3. If an accelerator fails or encounters an Out-Of-Memory (OOM) condition, fray automatically catches the fault, halves the chunk batch size, falls back cleanly to the CPU baseline, and notifies the user in the UI.

---

## 4. Chunk-Streaming Overlap-Add Inference

Songs can range from 2 minutes to over an hour. Loading entire audio files into GPU VRAM causes immediate out-of-memory crashes.

- **Fixed Chunk Length:** Fray keeps each model's native trained chunk size (typically 352,800 samples / 8.0s at 44.1 kHz).
- **Hann Overlap-Add:**
  - `Fast` preset: 25% overlap (faster processing, low RAM).
  - `Balanced` preset: 33% overlap (standard DAW quality).
  - `Studio` preset: 50% overlap (maximum boundary reconstruction).
- **Resumable Chunk Granularity:** Chunks are cached to disk keyed by `(file_hash + model_id + settings_sig)`. If a user cancels separation (`q` / `Esc`), partial progress is preserved and can resume instantly.

---

## 5. Memory Budgeting & "Potato Mode"

On launch, fray probes free host memory:
- Intel iGPUs share unified system RAM: fray budgets against available RAM, not imaginary VRAM.
- If free memory is `< 4 GB` (e.g. older dual-core laptops), fray auto-selects **Potato Mode** (`Fast` tier, INT8 quantization, 25% overlap, single worker thread) with honest ETAs.
- The user can toggle `"Leave 1 CPU core free"` in Settings to prevent OS lockups while running intensive multi-core CPU separations.
