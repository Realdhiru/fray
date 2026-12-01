# Architecture

## Pipeline

```text
Input (File / URL / Search) -> Probe -> Decode (Symphonia) -> Resample (44.1 kHz, Rubato)
  -> Chunked ONNX Inference (OpenVINO / CUDA / CoreML / DirectML / CPU)
  -> Overlap-Add Reconstruction -> CPAL Multitrack Mixer -> FLAC / WAV / MP3 Export
```

## ONNX Contracts

`InferenceEngine` inspects the loaded session outlets dynamically (`crates/core/src/engine/inference.rs`):

1. **Waveform (`htdemucs-6s`, `htdemucs-4stem`)**:
   - Input `mix`: `[1, 2, 343980]` (`f32` @ 44.1 kHz)
   - Output `stems`: `[1, N, 2, 343980]` (`f32`)
2. **Dual-STFT (`bs-roformer-sw-6stem`)**:
   - Forward periodic-Hann STFT (`n_fft=2048, hop_length=512, center=true`) computed in pure Rust (`rustfft`).
   - Inputs `spec_real`, `spec_imag`: `[1, 2, 1025, 345]` (`f32`)
   - Outputs `out_spec_real`, `out_spec_imag`: `[1, 6, 2, 1025, 345]` (`f32`)
   - Overlap-add iSTFT reconstructed per stem in pure Rust.

`SessionBuilder` disables `with_memory_pattern(false)` and bounds intra-op threads to prevent ONNX CPU memory arena spikes on 8–16 GB laptops.

## Controls

- **Mouse**: Full terminal mouse capture (`EnableMouseCapture`) via frame-local `HitMap` regions. Supports clicking buttons, checkboxes, format pills, `Mute`/`Solo`, dragging `0%–200%` sliders and the waveform seekbar, and scroll-wheel volume nudges.
- **Keyboard**: `Arrow` keys, `Tab`, `Space`, `Enter`, `Esc`, `Ctrl+V`, and `?` for the controls overlay.

## Adding Models

Add an entry to `registry/registry.json` declaring `id`, `stems` (in exact model output order), `sample_rate`, `chunk_size`, STFT parameters, `size_bytes`, `sha256`, `url`, and `license`.
