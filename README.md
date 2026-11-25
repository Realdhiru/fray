```bash
curl -fsSL https://raw.githubusercontent.com/Realdhiru/fray/main/install.sh | sh
```

For Windows PowerShell:
```powershell
iwr -useb https://raw.githubusercontent.com/Realdhiru/fray/main/install.ps1 | iex
```

---

# Fray

> **AI music stem separation in pure terminal aesthetics. Zero cloud, 100% local.**

`fray` is a production-grade, single-binary terminal application and CLI for state-of-the-art neural music stem separation. Built entirely in Rust, it delivers studio-quality vocal isolation, karaoke harmony extraction, drum/bass/instrument stems, and de-reverberation directly on your machine.

No cloud. No subscriptions. No telemetry. No Python at runtime.

---

## TUI Pipeline Flow

```text
┌─────────────────────────────────────────────────────────────────────────────┐
│ FRAY TUI ARCHITECTURE                                                       │
│                                                                             │
│  [ Home ] ───► [ Probe ] ───► [ Options ] ───► [ Run ] ───► [ Preview ] ──► │
│  Paste URL     Inspect Codec   Select DAG       Live Chunk    Real-time      │
│  File Browser  Bitrate & Dur   Pick Hardware    Inference     Mixer & A/B    │
│  Recents       Channels & V/A  Set Preset & ETA Chunks Cached Seek & Gain    │
│                                                                 │           │
│                                                                 ▼           │
│                                                            [ Save ]         │
│                                                            Lossless FLAC    │
│                                                            24-bit/32f WAV   │
│                                                            320k CBR MP3     │
│                                                            Video Remux      │
└─────────────────────────────────────────────────────────────────────────────┘
```

The user simply types `fray` and a full-screen TUI launches in the alternate screen buffer (like opencode), restoring the terminal cleanly on exit or crash. Passing an argument (`fray <url-or-path>`) jumps straight into the Probe & Options flow.

---

## Key Capabilities

- **Zero Cloud Invariant:** Everything runs locally on your machine. No accounts, no data leaves your device.
- **Pure Rust DSP Outside ONNX:** Short-Time Fourier Transforms (STFT) and Inverse STFT (iSTFT) are executed in pure Rust with `rustfft` and Hann-windowed energy synthesis normalization. The neural core alone is exported to ONNX, guaranteeing exact mathematical parity (> 80 dB SNR) and preventing cross-platform ONNX STFT crashes.
- **Universal Hardware Acceleration:** Auto-detects host compute hardware:
  - **Intel CPU / iGPU / NPU:** Intel OpenVINO Execution Provider.
  - **NVIDIA GPU:** CUDA Execution Provider.
  - **Apple Silicon:** CoreML Neural Engine (ANE) Execution Provider.
  - **AMD GPU:** MIGraphX Execution Provider.
  - **Windows:** DirectML Execution Provider.
  - **Fallback:** Pure CPU inference always available.
- **Dynamic Provider Loading:** Base binary is lightweight (~25 MB). Hardware-specific libraries and model weights are downloaded on demand with cryptographic SHA-256 validation.
- **Pure Rust Audio Stack:**
  - Decode: `symphonia` (pure Rust FLAC, WAV, MP3, AAC, ALAC, OGG).
  - Encode: `flacenc` (bit-perfect FLAC), `hound` (24-bit PCM & 32-bit Float WAV), `mp3lame-encoder` (320 kbps CBR MP3).
  - Playback: `cpal` real-time multitrack mixer with per-stem mute, solo, gain, and instant A/B reference toggling.
- **Smart Remote Downloads:** External standalone `yt-dlp` runs in fray's data dir, preferring m4a/aac streams so symphonia can decode directly without external ffmpeg.
- **Potato Mode:** Auto-tunes batch sizes and overlap for older hardware. Runs comfortably on dual-core CPUs with 4 GB RAM.

---

## Realistic Separation Models & DAG Recipes

Fray is registry-driven via a cacheable `registry.json` separate from app releases. Impossible stems are never faked.

| Pipeline Recipe | Stems Produced | Primary Architecture | Description |
| :--- | :--- | :--- | :--- |
| **Karaoke** | Lead Vocals, Backing Harmonies, Instrumental | Mel-Band Roformer | Cascade: splits vocals, isolates lead vs backing harmonies, recombines harmonies with instrumental |
| **Instrumental** | Instrumental, Vocals | BS-Roformer / Mel-Band | A/B blend slider between dedicated model and spectral cancellation |
| **4-Stem** | Vocals, Drums, Bass, Other | HTDemucs v4 | Industry standard 4-track isolation |
| **Acapella** | Dry Vocals, Ambient Reverb | Mel-Band Roformer | Lead vocal isolation with optional de-reverb stage |
| **Solo / Mute** | Solo Stem (Guitar / Piano), Remainder | MDX23C / Roformer | Solo an instrument or mute it out of the mix |
| **Cleanup** | Clean Audio, Noise Bleed | Mel-Band Roformer | Denoise, de-reverb, and speech clarity enhancement |

---

## Headless CLI Usage

Fray provides a full non-interactive CLI for batch automation and scripting:

```bash
# Separate YouTube track into karaoke stems with Fast preset
fray run "https://youtu.be/..." --mode karaoke --preset fast --format flac --out ./output

# Batch process local audio emitting JSON lines progress for piping
fray run song.wav --mode four_stem --preset studio --format wav24 --json

# Run system diagnostic inspection
fray doctor

# Benchmark local hardware throughput across providers
fray bench

# Manage offline model weights
fray models list
fray models download mel_band_roformer_karaoke
fray models verify mel_band_roformer_karaoke

# Self update
fray update
```

---

## Installation & Packaging

### Homebrew (macOS & Linux)
```bash
brew install Realdhiru/fray/fray
```

### Arch Linux (AUR)
```bash
paru -S fray-bin
```

### Nix Flake
```bash
nix run github:Realdhiru/fray -- <input>
```

### Build from Source
```bash
git clone https://github.com/Realdhiru/fray.git
cd fray
make release
sudo make install
```

---

## Keyboard Shortcuts

Press `?` anywhere inside fray for the interactive keybinding modal. See [`docs/KEYS.md`](docs/KEYS.md) for the exhaustive cheatsheet.

---

## License

This project is licensed under the **GNU General Public License v3.0 or later** ([`LICENSE`](LICENSE)).

Third-party crate licenses, model weights attributions, and compatibility audits are detailed in [`THIRD_PARTY_LICENSES`](THIRD_PARTY_LICENSES).
