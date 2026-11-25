# Adding New Models to Fray

This document is for maintainers wishing to convert, optimize, and register new neural audio separation models into the fray registry.

---

## 1. Core Principle: STFT Excluded from the Graph

Standard PyTorch models (such as Mel-Band Roformer, BS-Roformer, and MDX23C) embed PyTorch's `torch.stft` and `torch.istft` inside their PyTorch module. Exporting PyTorch's STFT to ONNX generates messy, fragile operators that often crash non-CUDA execution providers or introduce numerical drift.

**In fray, STFT and iSTFT are executed in pure Rust outside the ONNX graph:**
- Forward pass: Rust computes exact Hann-windowed STFT using `rustfft`.
- ONNX Neural Core: Accepts `[batch, channels, freq_bins, time_frames, 2]` complex spectrogram tensors.
- Backward pass: Rust computes synthesis window energy normalization overlap-add iSTFT.

---

## 2. Export Workflow

### Step 1: Install Python dependencies
```bash
cd tools/export
pip install -r requirements.txt
```

### Step 2: Export Model Weights
```bash
python export_roformer.py \
  --checkpoint path/to/model.pt \
  --model-id mel_band_roformer_karaoke \
  --stems 2 \
  --output-dir ../../onnx_models
```

This generates:
- `mel_band_roformer_karaoke.onnx` (FP32 baseline)
- `mel_band_roformer_karaoke_fp16.onnx` (FP16 half-precision)
- SHA-256 checksums

### Step 3: Numerical Parity Verification
Run the parity check script against reference test audio:
```bash
python parity_check.py \
  --reference fixtures/ref_vocals.wav \
  --rust-output /tmp/fray_vocals.wav \
  --threshold-db 60.0
```
Parity must exceed **60 dB SNR** before publishing.

### Step 4: Add Entry to `registry/registry.json`
Add the model definition and DAG recipe to `registry/registry.json`:
```json
{
  "id": "mel_band_roformer_karaoke",
  "name": "Mel-Band Roformer Karaoke",
  "architecture": "mel_band_roformer",
  "version": "1.0.0",
  "stems": ["vocals_lead", "backing_harmonies"],
  "quality_tier": "studio",
  "speed_tier": "balanced",
  "quantization": "fp16",
  "sample_rate": 44100,
  "chunk_size": 352800,
  "stft_n_fft": 4096,
  "stft_hop_length": 1024,
  "stft_win_length": 4096,
  "peak_ram_mb": 1800,
  "size_bytes": 167772160,
  "sha256": "4b971a81...",
  "url": "https://github.com/Realdhiru/fray/releases/download/v0.1.0-models/mel_band_roformer_karaoke.onnx",
  "license": "MIT",
  "author": "ZFTurbo / Kimber-Lee",
  "attribution": "Trained on MUSDB18-HQ and custom vocal datasets",
  "supported_providers": ["cpu", "cuda", "openvino", "coreml", "directml"]
}
```

Deploying this updated JSON to the remote registry allows all fray clients worldwide to immediately access the new model without needing a client binary update.
