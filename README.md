```sh
curl -fsSL https://raw.githubusercontent.com/Realdhiru/fray/main/install.sh | sh
```

```powershell
iwr -useb https://raw.githubusercontent.com/Realdhiru/fray/main/install.ps1 | iex
```

---

# fray

[![CI](https://img.shields.io/github/actions/workflow/status/Realdhiru/fray/ci.yml?branch=main&style=flat-square&color=18181b&labelColor=09090b&label=ci)](https://github.com/Realdhiru/fray/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-GPL--3.0--or--later-18181b?style=flat-square&labelColor=09090b)](LICENSE)
[![Release](https://img.shields.io/github/v/tag/Realdhiru/fray?style=flat-square&color=18181b&labelColor=09090b&label=version)](https://github.com/Realdhiru/fray/releases)

Local 6-stem AI music separation and multitrack studio mixer in the terminal. Written in Rust, running ONNX Runtime with zero cloud dependencies and no Python runtime.

<img src="assets/studio-mixer.png" alt="fray Studio Mixer" width="880" />

---

## Overview

Instead of locking you into preset modes (*karaoke*, *instrumental*, *acapella*), `fray` separates every instrument simultaneously so you can control each track independently:

- **Input**: Local audio/video (`FLAC`, `WAV`, `MP3`, `M4A`, `OGG`, `MP4`, `MKV`), YouTube/SoundCloud URLs (`Ctrl+V`), or plain song titles (`"no. no. no. NAOKO GUSHIMA"`).
- **6-Stem Separation**: Extracts `vocals`, `drums`, `bass`, `guitar`, `piano`, and `other`.
- **Mouse-First Mixer**: Clickable `Mute`, `Solo`, `0%–200%` volume faders, scroll-wheel fine control, click-to-seek waveform, and instant `A/B` toggle against the original mix. Standard `Arrow`, `Tab`, `Space`, `Enter`, and `Esc` keys also work everywhere.
- **Export**: Save isolated stems and/or your live `custom_mix` as `FLAC`, `24-bit WAV`, `32-bit float WAV`, or `320k MP3` to `~/Downloads/fray/`.

---

## Models

Weights are downloaded on demand and verified against pinned SHA-256 digests (`registry/registry.json`).

| Model ID | Stems | Inference Contract | Size | License |
| :--- | :--- | :--- | :---: | :--- |
| `htdemucs-6s` *(default)* | `vocals`, `drums`, `bass`, `guitar`, `piano`, `other` | Waveform (`mix -> stems`) | 130 MB | MIT |
| `bs-roformer-sw-6stem` | `vocals`, `drums`, `bass`, `guitar`, `piano`, `other` | Dual-STFT (`rustfft` outside ONNX) | 336 MB | MIT |
| `htdemucs-4stem` | `vocals`, `drums`, `bass`, `other` | Waveform (`mix -> stems`) | 157 MB | MIT |

---

## CLI Usage

```sh
# Launch interactive TUI
fray

# Jump straight into probe & separation
fray "no. no. no. NAOKO GUSHIMA"

# Headless separation into ~/Downloads/fray/
fray run "https://youtu.be/..."
fray run track.flac --engine bs-roformer-6s --preset studio --format wav24
fray run track.mp3 --trial --json

# Hardware diagnostics, benchmark & model cache
fray doctor
fray bench
fray models list
fray models download htdemucs-6s

# Update & uninstall
fray update
fray uninstall --keep-models
```

---

## Packaging

- **Nix Flake**: `nix profile install github:Realdhiru/fray` or `nix run github:Realdhiru/fray`
- **Homebrew**: `brew install Realdhiru/fray/fray`
- **AUR**: `paru -S fray-bin`
- **From source**: `git clone https://github.com/Realdhiru/fray.git && cd fray && make release`

---

## Architecture

See [`docs/architecture.md`](docs/architecture.md) for STFT/iSTFT DSP details, ONNX execution providers (`OpenVINO`, `CUDA`, `CoreML`, `DirectML`, `MIGraphX`, `CPU`), and adding models.

## License

`GPL-3.0-or-later` — see [`LICENSE`](LICENSE) and [`THIRD_PARTY_LICENSES`](THIRD_PARTY_LICENSES).
