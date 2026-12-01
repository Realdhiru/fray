# Changelog

All notable changes to `fray` are documented in this file.

## [0.1.0] - 2026-12-01

### Added
- **6-Stem Full Instrument Separation (`htdemucs-6s`, `bs-roformer-sw-6stem`, `htdemucs-4stem`)**:
  - Real neural ONNX Runtime execution across **Vocals, Drums, Bass, Guitar, Piano, and Other**.
  - Supports both waveform multi-stem models (`mix` -> `stems`) and dual-STFT Roformer graphs (`spec_real`/`spec_imag`) using pure-Rust `rustfft` outside the ONNX graph.
  - Automatic high-precision sinc resampling (`rubato`) to 44.1 kHz when processing 48 kHz+ inputs.
- **Mouse-First Studio Mixer (`crates/tui`)**:
  - Full terminal mouse capture (click, drag, scroll wheel, hover highlights) alongside standard keyboard navigation (`Arrow` keys, `Tab`, `Space`, `Enter`, `Esc`).
  - Independent `Mute`, `Solo`, and `0%–200%` volume sliders with live VU peak meters for every separated instrument.
  - Clickable & draggable waveform seekbar and instant `A/B` toggle against the original track.
- **Flexible Export & Custom Mix**:
  - Export isolated stems and/or your live **`custom_mix`** balance directly to `~/Downloads/fray/` in FLAC, 24-bit WAV, 32-bit float WAV, or 320k MP3.
  - Forensic `_fray_audit.json` sidecar metadata logging model hashes, licenses, hardware provider, and null-test residual.
- **URL, Song Search & Local File Support**:
  - Accepts local media paths, YouTube/SoundCloud URLs, or plain song title search queries via auto-managed standalone `yt-dlp`, with `Ctrl+V` / `Shift+Insert` clipboard paste.
- **Hardware Acceleration & Cross-Platform Packaging**:
  - Auto-selects Intel OpenVINO, NVIDIA CUDA, AMD MIGraphX, Apple CoreML, or Windows DirectML with zero-crash fallback to CPU.
  - POSIX `install.sh`, PowerShell `install.ps1`, Nix `flake.nix`, Homebrew formula, AUR PKGBUILD, and GitHub Actions CI/Release workflows.
