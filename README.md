```sh
curl -fsSL https://raw.githubusercontent.com/Realdhiru/fray/main/install.sh | sh
```

```powershell
iwr -useb https://raw.githubusercontent.com/Realdhiru/fray/main/install.ps1 | iex
```

---

<div align="center">

<h1>fray</h1>

<p><strong>Local 6-stem AI music separation and multitrack mixer in your terminal.</strong></p>

<p>
  <a href="https://github.com/Realdhiru/fray/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Realdhiru/fray/ci.yml?branch=main&style=flat&label=ci" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-4c566a?style=flat" alt="License" /></a>
  <img src="https://img.shields.io/badge/rust-single%20binary-4c566a?style=flat" alt="Rust Single Binary" />
  <img src="https://img.shields.io/badge/platforms-linux%20%7C%20macos%20%7C%20windows-4c566a?style=flat" alt="Platforms" />
</p>

<br />

<img src="assets/showcase.webp" alt="fray interactive 6-stem studio mixer demo" width="900" />

</div>

---

`fray` is a single Rust binary (`ratatui` + `crossterm` + `ort`) that splits any local audio/video file, YouTube URL, or song search into six independent studio stems — **Vocals, Drums, Bass, Guitar, Piano, and Other** — with zero Python at runtime, zero cloud calls, and automatic hardware acceleration.

## Architecture Highlights

- **Pure-Rust DSP Engine**: Decoding (`symphonia`), polyphase sinc resampling to 44.1 kHz (`rubato`), raised-cosine STFT/iSTFT (`rustfft`) kept outside the ONNX graph, real-time mixer playback (`cpal`), and 24-bit FLAC / WAV / 320k MP3 encoding all execute natively in Rust.
- **Hardware Acceleration + CPU Fallback**: Automatically selects `OpenVINO` (Intel), `CUDA` (NVIDIA), `MIGraphX` (AMD), `CoreML` (macOS), or `DirectML` (Windows), dynamically loads provider libraries on demand, and falls back to CPU cleanly if an accelerator fails.
- **Mouse-First Studio Mixer**: Full terminal mouse capture (`click`, `drag`, `scroll wheel`) alongside standard `Arrow`/`Tab`/`Space`/`Enter` navigation. Every instrument gets an individual `Mute`, `Solo`, `0%–200%` gain fader, live VU peak meter, clickable waveform seekbar, and `A/B` original comparison.
- **Self-Managed Media Pipeline**: Standalone `yt-dlp` binary fetched and daily auto-updated into `fray`'s data directory, optional static `ffmpeg` fallback for Opus/remuxing, and resumable SHA-256 verified ONNX model downloads from Hugging Face.

---

## Models

Models download on demand on first use with resumable caching and SHA-256 verification.

| ID | Architecture | Stems | Precision | Size | License |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `htdemucs-6s` *(default)* | HTDemucs 6-Stem | `drums`, `bass`, `other`, `vocals`, `guitar`, `piano` | FP16 | 130 MB | MIT |
| `bs-roformer-sw-6stem` | Band-Split Roformer | `bass`, `drums`, `other`, `vocals`, `guitar`, `piano` | FP16 | 336 MB | MIT |
| `htdemucs-4stem` | HTDemucs 4-Stem | `drums`, `bass`, `other`, `vocals` | FP16 | 158 MB | MIT |

---

## Workflow & Controls

`Home` → `Probe` → `Options` → `Run` → `Studio Mixer` → `Export`

Exports save cleanly to `~/Downloads/fray/<track_name>/` (each individual stem plus your live **`custom_mix`** balance and a `_fray_audit.json` sidecar containing model checksums, provider telemetry, and null-test residual).

| Input | Action |
| :--- | :--- |
| **Mouse Click / Drag** | Mute (`M`), Solo (`S`), adjust `0%–200%` stem sliders, scrub waveform, click buttons |
| **Scroll Wheel** | Fine-tune hovered stem fader (`±5%`) or navigate file lists |
| **`Space`** / **`Tab`** | Play / Pause audio · Toggle `A/B` (Live Mix vs Original) |
| **`Left` / `Right`** | Seek `±5s` or nudge focused slider |
| **`Ctrl+V` / `Shift+Insert`** | Paste URL or file path directly into Home input |

---

## CLI Usage

```sh
# Launch full-screen interactive studio TUI
fray

# Jump straight into probing a URL, local media file, or song search
fray "naoko gushima no no no"
fray https://www.youtube.com/watch?v=...
fray ~/Music/track.flac

# Diagnostics, hardware throughput benchmark, models & updates
fray doctor
fray bench
fray models list
fray update
fray uninstall          # add --keep-models to preserve downloaded weights
```

## Package Managers & Source Builds

| Method | Command |
| :--- | :--- |
| **Nix Flake** | `nix run github:Realdhiru/fray` |
| **Homebrew** | `brew install --formula packaging/homebrew/fray.rb` |
| **Arch Linux (AUR)** | `cd packaging/aur && makepkg -si` |
| **From Source** | `cargo build --release --bin fray` |

## License

Licensed under **GPL-3.0-or-later** ([`LICENSE`](LICENSE)). ONNX weights carry upstream open licenses (`MIT`); third-party Rust crate licenses are documented in [`THIRD_PARTY_LICENSES`](THIRD_PARTY_LICENSES).
