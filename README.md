<div align="center">

<h1>fray</h1>

<p><strong>Split any song into six stems, locally, in your terminal.</strong></p>

<p>
  <a href="https://github.com/Realdhiru/fray/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Realdhiru/fray/ci.yml?branch=main&style=flat&label=ci" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-4c566a?style=flat" alt="License" /></a>
  <img src="https://img.shields.io/badge/rust-single%20binary-4c566a?style=flat" alt="Single Rust binary" />
  <img src="https://img.shields.io/badge/platforms-linux%20%7C%20macos%20%7C%20windows-4c566a?style=flat" alt="Platforms" />
</p>

<img src="assets/showcase.webp" alt="fray studio mixer" width="900" />

<p><a href="assets/showcase.mp4">Watch the 20-second showcase (MP4)</a></p>

</div>

---

fray separates a track into **Vocals, Drums, Bass, Guitar, Piano, and Other** using neural networks that run on your machine. Input can be a local file, a YouTube URL, or a song search. Separation runs locally; only URL and search input touches the network, to fetch the audio.

- One Rust binary. No Python or Node at runtime.
- Runs on CPU, or on Intel OpenVINO, NVIDIA CUDA, AMD MIGraphX, Apple CoreML, or Windows DirectML when available. Falls back to CPU if an accelerator fails.
- Studio mixer: mute, solo, 0–200% gain per stem, live meters, waveform seek, A/B against the original.
- Export each stem, or your current mix, as FLAC, WAV, or MP3 to `~/Downloads/fray/`.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/Realdhiru/fray/main/install.sh | sh
```

```powershell
iwr -useb https://raw.githubusercontent.com/Realdhiru/fray/main/install.ps1 | iex
```

| Method | Command |
| :--- | :--- |
| Nix flake | `nix run github:Realdhiru/fray` |
| Homebrew | `brew install --formula packaging/homebrew/fray.rb` |
| Arch (AUR) | `cd packaging/aur && makepkg -si` |
| From source | `cargo build --release --bin fray` |

## Usage

```sh
fray                                  # interactive studio
fray "naoko gushima no no no"         # search and separate
fray https://www.youtube.com/watch?v=...
fray ~/Music/track.flac               # local file
```

Flow: Home → Probe → Options → Run → Studio Mixer → Export.

| Key | Action |
| :--- | :--- |
| `Enter` | Start / confirm |
| `↑` `↓` | Move between tracks |
| `←` `→` | Seek ±5 s, or nudge a slider |
| `Space` | Play / pause |
| `Tab` | Toggle A/B (mix vs original) |
| `Esc` | Back |

Mute, solo, and waveform seek are mouse actions: click the button or the waveform. The scroll wheel adjusts the hovered stem.

Other commands: `fray doctor` (diagnostics), `fray bench` (throughput), `fray models list`, `fray update`, `fray uninstall`.

## Models

Models download on first use, resume if interrupted, and are checked with SHA-256.

| ID | Stems | Size | License |
| :--- | :--- | :--- | :--- |
| `htdemucs-6s` (default) | 6 | 130 MB | MIT |
| `bs-roformer-sw-6stem` | 6 | 336 MB | MIT |
| `htdemucs-4stem` | 4 | 158 MB | MIT |

## Build notes

Linux needs ALSA headers. The Nix dev shell provides everything:

```sh
nix develop --command cargo build --release --bin fray
```

## License

GPL-3.0-or-later. See [`LICENSE`](LICENSE). Model weights are MIT. Third-party crate licenses are in [`THIRD_PARTY_LICENSES`](THIRD_PARTY_LICENSES).
