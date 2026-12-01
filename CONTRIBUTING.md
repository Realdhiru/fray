# Contributing to `fray`

Thank you for helping make local, open-source music stem separation faster and cleaner.

## Architecture Principles

1. **Zero Cloud & Zero Python Runtime**: All user-facing audio decoding, STFT/iSTFT DSP, ONNX inference, playback, and encoding must remain 100% local in pure Rust (`crates/`).
2. **Mouse-First + Standard Keyboard UX**: All TUI screens should remain responsive on terminal resize, support direct mouse clicks/drags/scrolls via `HitMap`, avoid invisible contrast colors (`DarkGray`), and keep standard navigation (`Arrows`, `Tab`, `Space`, `Enter`, `Esc`) intuitive.
3. **Verify Real ONNX Contracts & Licenses**: Every model added to `registry/registry.json` must declare exact tensor shapes, SHA-256 checksums, upstream URLs, and OSI/compatible license metadata. See [`docs/ADDING_MODELS.md`](docs/ADDING_MODELS.md).

## Development Setup

### Standard Rust Toolchain
```bash
# Linux (Debian/Ubuntu) requires ALSA and OpenSSL headers
sudo apt-get install -y libasound2-dev libssl-dev pkg-config

cargo test --workspace
cargo build --release
```

### Nix Flake / Nix Shell
```bash
nix develop   # or nix-shell shell.nix
cargo test --workspace
```

## Submitting Pull Requests
1. Run `cargo test --workspace` and ensure all DSP, pipeline, and TUI tests pass.
2. Update relevant docs (`README.md`, `CHANGELOG.md`, `docs/`) if user-facing behavior changes.
3. All contributions are licensed under **GPL-3.0-or-later** ([`LICENSE`](LICENSE)).
