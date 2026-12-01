# Adding New Models to Fray

This document explains how to convert, verify, and register new neural audio stem separation models in `registry/registry.json`.

---

## 1. Supported ONNX Model Contracts

Fray dynamically inspects each ONNX session's input/output outlets at runtime:

1. **Waveform Multi-Stem (`HTDemucs`)**:
   - Input: `mix` with shape `[1, 2, chunk_samples]` (`f32` @ 44.1 kHz)
   - Output: `stems` with shape `[1, num_stems, 2, chunk_samples]` (`f32`)
2. **Dual-STFT Spectral Multi-Stem Outside ONNX (`BS-Roformer`)**:
   - Rust computes periodic Hann STFT via `rustfft` outside the ONNX graph.
   - Inputs: `spec_real`, `spec_imag` (`[1, 2, freq_bins, frames]`, `f32`)
   - Outputs: `out_spec_real`, `out_spec_imag` (`[1, num_stems, 2, freq_bins, frames]`, `f32`)
   - Rust reconstructs each stem waveform via energy-normalized overlap-add iSTFT.

---

## 2. Export & Parity Workflow (Maintainers Only)

```bash
cd tools/export
pip install -r requirements.txt

python export_roformer.py \
  --checkpoint path/to/model.pt \
  --model-id custom-6stem \
  --stems 6 \
  --output-dir ../../onnx_models

python parity_check.py \
  --reference fixtures/ref_vocals.wav \
  --rust-output /tmp/fray_vocals.wav \
  --threshold-db 60.0
```

---

## 3. Register in `registry/registry.json`

```json
{
  "id": "htdemucs-6s",
  "name": "HTDemucs 6-Stem (Vocals, Drums, Bass, Guitar, Piano, Other)",
  "architecture": "HTDemucs-6s",
  "version": "4.0",
  "stems": ["drums", "bass", "other", "vocals", "guitar", "piano"],
  "quality_tier": "stable",
  "speed_tier": "fast",
  "quantization": "fp16",
  "sample_rate": 44100,
  "chunk_size": 343980,
  "stft_n_fft": 4096,
  "stft_hop_length": 1024,
  "stft_win_length": 4096,
  "peak_ram_mb": 1400,
  "size_bytes": 136428532,
  "sha256": "7ce55792e2231c93fbf92de95f5fd5b3a5e6c89f7db690dfd693e8f1dce56869",
  "url": "https://huggingface.co/adowu/htdemucs-6s-onnx/resolve/main/htdemucs_6s_fp16weights.onnx",
  "license": "MIT",
  "author": "Alexandre Defossez / Meta FAIR (ONNX by adowu)",
  "attribution": "Hybrid Transformer Demucs 6-stem isolating vocals, drums, bass, guitar, piano, and other",
  "supported_providers": ["cpu", "openvino", "cuda", "coreml", "directml", "migraphx"]
}
```
