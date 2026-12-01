```bash
curl -fsSL https://raw.githubusercontent.com/Realdhiru/fray/main/install.sh | sh
```

For Windows PowerShell:
```powershell
iwr -useb https://raw.githubusercontent.com/Realdhiru/fray/main/install.ps1 | iex
```

---

<div align="center">

<img src="assets/logo.svg" alt="fray logo" width="680" />

<br/><br/>

[![CI](https://img.shields.io/github/actions/workflow/status/Realdhiru/fray/ci.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI)](https://github.com/Realdhiru/fray/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-39D3ED?style=for-the-badge)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Rust-Pure%20Engine-40E08F?style=for-the-badge&logo=rust&logoColor=white)](Cargo.toml)
[![Platforms](https://img.shields.io/badge/Platform-Linux%20%7C%20macOS%20%7C%20Windows-AD80FC?style=for-the-badge)](#installation--packaging)
[![Zero Cloud](https://img.shields.io/badge/Privacy-100%25%20Local%20%E2%80%A2%20Zero%20Cloud-FABE41?style=for-the-badge)](#architecture)

<br/>

**Separate every instrument individually. Mix in real time with your mouse. 100% local in pure Rust.**

<br/>

<img src="assets/fray-demo.gif" alt="fray showcase motion demo" width="850" />

**[Watch Full 1080p 60fps Showcase Video (with synchronized multi-stem audio)](assets/fray-showcase.mp4)**

</div>

---

## Why `fray`?

Most audio splitters lock you into confusing presets (*"Karaoke mode"*, *"Instrumental mode"*, *"Cleanup mode"*) or ship gigabytes of Python dependencies.

`fray` takes a cleaner approach:
1. **Drop in any song** — paste a YouTube/SoundCloud URL (`Ctrl+V`), type a song title to search (`no. no. no. NAOKO GUSHIMA`), or pick a local file (`FLAC`, `WAV`, `MP3`, `M4A`, `OGG`, `MP4`, `MKV`).
2. **Extract every instrument simultaneously** into **6 individual stems**:
   - **Vocals** • **Drums** • **Bass** • **Guitar** • **Piano** • **Other**
3. **Mix interactively in the Studio Mixer** — click **Mute**, **Solo**, drag **0%–200%** volume faders, scroll with your mouse wheel, click the waveform to seek, and toggle **A/B** against the original track.
4. **Save whatever you want** — export isolated individual stems **and/or your exact live `custom_mix`** straight to `~/Downloads/fray/`.

No cloud. No accounts. No telemetry. No Python runtime.

---

## Studio Mixer Preview

<div align="center">
  <img src="assets/fray-mixer-still.png" alt="fray Mouse-First Multi-Instrument Studio Mixer" width="850" />
</div>

- **Mouse-First Controls**: Click any top nav tab, button, engine selector, checkbox, Mute/Solo toggle, volume slider, or waveform timestamp.
- **Standard Keyboard Ready**: Also responds cleanly to `Arrow` keys, `Tab`, `Space`, `Enter`, `Esc`, and `Ctrl+V` — no Vim keybindings required.
- **High-Contrast Transparent Theme**: Strictly uses standard ANSI colors (`Color::Reset` + `Modifier::DIM`, rounded borders) so text stays crisp over transparent terminals and Wallust themes.

---

## Flow

```text
  [ Home ] ──► [ Probe ] ──► [ Options ] ──► [ Run ] ──► [ Studio Mixer ] ──► [ Save ]
  Song Title    Metadata      Choose Model   Live Chunk   Mute / Solo / 0–200%  Isolated Stems
  URL (Ctrl+V)  yt-dlp Fetch  & Hardware     Inference    Clickable Seekbar     + custom_mix
  File Browser  44.1k Resamp  OpenVINO/CUDA  Resumable    A/B vs Original       FLAC/WAV/MP3
```

Launch interactively with `fray`, or skip Home with `fray "<url, song title, or file path>"`.

---

## Verified Neural Models (`registry/registry.json`)

Models download on demand with resumable HTTP Range transfers and SHA-256 verification.

| Engine ID | Stems Produced | Architecture | Size | License |
| :--- | :--- | :--- | :---: | :---: |
| **`htdemucs-6s`** *(Default)* | `vocals`, `drums`, `bass`, `guitar`, `piano`, `other` | HTDemucs 6-Stem (`mix -> stems`) | 130 MB | MIT |
| **`bs-roformer-sw-6stem`** *(Studio)* | `vocals`, `drums`, `bass`, `guitar`, `piano`, `other` | BS-Roformer 6-Stem (Rust STFT/iSTFT outside ONNX) | 336 MB | MIT |
| **`htdemucs-4stem`** *(Compact)* | `vocals`, `drums`, `bass`, `other` | HTDemucs 4-Stem (`mix -> stems`) | 157 MB | MIT |

---

## Architecture

- **Pure-Rust DSP & Audio Stack**:
  - **STFT / iSTFT**: `rustfft` outside the ONNX graph with periodic Hann windows and reflection padding matching PyTorch bit-for-bit.
  - **Resampling**: `rubato` high-precision sinc resampling (`44.1 kHz` neural inference alignment).
  - **Decode**: `symphonia` (pure Rust FLAC, WAV, MP3, AAC/M4A, ALAC, OGG) with optional `ffmpeg` fallback for WebM Opus & video remux.
  - **Playback**: `cpal` lock-free stereo multitrack mixer with real-time per-stem gain, mute, solo, and A/B switching.
  - **Encode**: `flacenc` (lossless FLAC), `hound` (24-bit & 32-bit float WAV), `mp3lame-encoder` (320 kbps CBR MP3), plus `_fray_audit.json` forensic sidecar.
- **Hardware Acceleration (`ort`)**: Auto-detects **Intel OpenVINO**, **NVIDIA CUDA**, **AMD MIGraphX**, **Apple CoreML**, or **Windows DirectML**, always falling back cleanly to multi-threaded CPU (`with_memory_pattern(false)` for low laptop RAM usage).
- **Standalone `yt-dlp`**: Fetched and self-updated independently inside `~/.local/share/fray/bin/`, enabling instant URL downloads and song-title searches (`ytsearch1:`) without requiring system-wide Python or polluting system packages.

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/KEYS.md`](docs/KEYS.md), and [`docs/TUI_AND_STYLING.md`](docs/TUI_AND_STYLING.md).

---

## Headless CLI Usage

```bash
# Separate any song title or URL into 6 individual stems in ~/Downloads/fray/
fray run "no. no. no. NAOKO GUSHIMA"

# Use the Studio BS-Roformer 6-stem engine with 24-bit WAV output
fray run "https://youtu.be/..." --engine bs-roformer-6s --preset studio --format wav24

# Fast 30-second trial preview emitting JSON progress lines
fray run song.flac --trial --json

# System diagnostics & hardware benchmark
fray doctor
fray bench

# Offline model management
fray models list
fray models download htdemucs-6s
fray models verify htdemucs-6s

# Self-update & clean uninstall
fray update
fray uninstall --keep-models
```

---

## Installation & Packaging

### One-Liner (Linux & macOS)
```sh
curl -fsSL https://raw.githubusercontent.com/Realdhiru/fray/main/install.sh | sh
```

### Nix Flake
```bash
nix profile install github:Realdhiru/fray
# Or run ephemerally:
nix run github:Realdhiru/fray
```

### Homebrew (macOS & Linux)
```bash
brew install Realdhiru/fray/fray
```

### Arch Linux (AUR)
```bash
paru -S fray-bin
```

### Build from Source
```bash
git clone https://github.com/Realdhiru/fray.git
cd fray
make release
sudo make install
```

---

## Contributing & Security

- Contributions welcome — see [`CONTRIBUTING.md`](CONTRIBUTING.md).
- Vulnerability disclosures & verification guarantees — see [`SECURITY.md`](SECURITY.md).
- Release notes — see [`CHANGELOG.md`](CHANGELOG.md).

## License

Licensed under the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)).  
Third-party crate and upstream ONNX model attributions are audited in [`THIRD_PARTY_LICENSES`](THIRD_PARTY_LICENSES).
