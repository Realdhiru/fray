# TASK: Build "fray", a complete, production-ready terminal app for AI music stem separation

Build the entire product in one pass. No phased delivery, no "v1/v2", no stubs, no TODOs. Choose and verify licenses yourself (project license, model licenses, dependency compatibility) and document them. Before pinning any dependency, model or default, check its current state online (crate versions, ONNX Runtime execution-provider support, model leaderboards on MVSEP and SDX). Do not rely on memory.

## 1. What fray is

The user types `fray` and a full-screen TUI opens in the alternate screen buffer, like opencode. It restores the terminal on exit or crash. The user never passes URLs on the command line, though `fray <url-or-path>` must also work and skip the Home screen.

Flow: **Home → Probe → Options → Run → Preview/Mix → Save.**

Everything runs locally, with no cloud, no accounts and no telemetry. A GPU is never required. CPU is the baseline, and accelerators are optional.

## 2. Hard architecture decisions (already made, don't revisit)

- **Language: Rust. No Python at runtime or for the user.** Python is allowed only in a maintainer-side `tools/export/` folder that converts models to ONNX and publishes them. Users never see it.
- **TUI:** `ratatui` + `crossterm`. Single binary.
- **Inference:** `ort` (ONNX Runtime). Execution providers, auto-selected per machine: CPU (always), OpenVINO (Intel iGPU/CPU), CUDA (NVIDIA), MIGraphX (AMD), CoreML (macOS), DirectML (Windows). There is no Vulkan provider, so don't claim one. The chosen provider must always fall back to CPU if it fails, and the UI must say so.
- **Keep the base binary small.** Provider-specific ONNX Runtime libraries are downloaded on demand to the data dir after hardware detection, with consent and hash checks. The base build is CPU-only. Verify that this load-dynamic approach works with the current `ort` version. If it doesn't, choose the best alternative and document why.
- **DSP in Rust:** STFT/iSTFT with `rustfft` (or equivalent), outside the ONNX graph. Only the neural core is exported to ONNX. This avoids the fragile Roformer STFT export. The Rust pre/post-processing must match the reference implementations numerically. Include tests against reference outputs.
- **Audio decode:** `symphonia`. **Playback:** `cpal`. **Encode:** FLAC (pure Rust), WAV (24-bit and 32-float), MP3 320k (a bundled or pure encoder like LAME via a crate; verify the license), plus optional Opus/AAC only if it is cleanly doable.
- **Downloads:** `yt-dlp` as an external standalone binary. The installer or first run fetches it into fray's data dir, and fray auto-updates it independently (check on launch at most once per day, plus a manual "update" action, and auto-retry with an update if extraction fails). Prefer m4a/AAC audio formats so symphonia can decode without ffmpeg. If the only available format is one symphonia can't decode (e.g. Opus in webm), use ffmpeg.
- **ffmpeg:** optional. It is needed only for undecodable formats, video remux, and thumbnail/metadata embedding. If missing when needed, offer to download a static ffmpeg into the data dir (with consent). Never require a system install.
- **Platforms:** Linux (x86_64, aarch64) and macOS (Apple Silicon, Intel) are first-class. Windows must build and run too (Windows Terminal; handle ConPTY, paths, and the DirectML provider). CI must build and test all three.

## 3. Install experience (critical)

The README's first lines must be one copy-paste command:

```
curl -fsSL https://raw.githubusercontent.com/<user>/fray/main/install.sh | sh
```

- POSIX `sh`, with no bashisms. It detects the OS and architecture, downloads the right release binary, verifies its checksum, installs to `~/.local/bin` (or the platform equivalent), and prints a PATH hint only if needed. It never requires root and never installs Python or Docker. It is idempotent, and `fray uninstall` removes everything it created, with an option to keep models.
- Windows: a PowerShell one-liner `install.ps1` with the same behavior.
- `fray update` does self-update with checksum verification.
- Models download on demand on first use of a feature, with progress, hash verification, resume, and an offline mode. They are never bundled.
- Provide release automation (GitHub Actions) producing static or near-static binaries for all targets, plus checksums. Also provide ready-to-submit packaging files for Homebrew, AUR and a Nix flake.

## 4. Model system (registry-driven, no hardcoded menus)

A remote-hosted but cacheable `registry.json` (signed or hash-pinned, with a bundled fallback copy so the app works offline) lists models. The registry is separate from app releases, so adding a model needs no new app version. Each entry declares:

- id, name, architecture, ONNX file URL(s) and sha256, size
- **outputs** (the stems it produces), e.g. `vocals/instrumental`, `lead/backing`, `drums/bass/other/vocals`, `guitar`, `piano`, `de-reverb`, `denoise`
- chunk length / sample rate / STFT params as trained, and the overlap and batch defaults
- quality tier (`stable` / `experimental`), speed tier (`fast` / `balanced` / `studio`), quantization (fp32/fp16/int8), peak RAM estimate, license + attribution, supported providers

The TUI shows only options that exist in the installed or available registry. Experimental models are labeled. Impossible things are hidden, not faked.

**What is realistically available. Encode this honestly, and verify before pinning defaults:**

- Reliable: vocals, instrumental, drums, bass, lead vs. backing vocals, de-reverb, denoise.
- Decent: guitar.
- Weak or variable: piano.
- Not reliably available as dedicated separators: flute/woodwinds, synth, ambience. They are not the same instrument (piano is keys, synth is electronic, ambience is pads/reverb/noise/crowd). Without a dedicated model they fall into the "Other" remainder. Expose them only if a registry model genuinely provides them. Never fake them with EQ.
- Anything not separated is offered as **"Remainder / Other"**, so stems always sum back to the original.

**Pipelines, registry-defined as recipes (a pipeline is a DAG of model steps plus mix operations):**

1. **Karaoke (lead removed, harmonies kept):** cascade. (a) vocals/instrumental split, (b) lead/backing split with a Mel-Band-Roformer-class karaoke model on the vocal stem, (c) mix backing vocals + instrumental. Offer the option to run the karaoke model directly on the full mix as a faster alternative.
2. **Instrumental:** two methods, A/B-able in preview. (i) dedicated instrumental model (cleaner), (ii) invert: mix minus vocals (fuller, more residue). Add a blend slider between them.
3. **4-Stem:** vocals, drums, bass, other. Best-of pipeline: vocals from a Roformer-class model, then a Demucs-class model on the remainder. Optional drum sub-split (kick/snare/hats) if a model exists.
4. **Acapella:** lead vocal alone, with optional de-reverb and denoise steps.
5. **Instrument solo/mute:** every stem a registry model offers (guitar, piano, etc.), as solo or mute (mute = mix of everything else).
6. **Cleanup tools:** de-reverb, denoise, speech/vocal-only for spoken content.

**Quality presets:** Fast (small, int8/fp16 models), Balanced, Studio (best model, 2-pass or ensemble). **Auto-select** the default preset from detected hardware (CPU core count, RAM, iGPU/dGPU) and say why. "Potato mode" must work: an old dual-core CPU with 4 GB RAM should be able to finish a song with the Fast tier and an honest ETA.

## 5. Inference engineering

- Stream audio in chunks. Never load a whole song into the model.
- Keep the model's trained chunk length. Reduce batch size and overlap first, never the chunk length (quality would drop).
- Hann-windowed overlap-add, 25–50% overlap (50% for Studio, 25% for Fast).
- Probe free memory at start and pick batch size and fp16 automatically.
- On OOM or provider error: halve the batch, retry, then fall back to CPU, and tell the user.
- Intel iGPU shares system RAM: handle that by budgeting against system RAM, not "VRAM".
- Internal processing is f32. Never clip when summing. Preserve the source sample rate. Resample only where a model demands it, and use a high-quality resampler (`rubato`).
- Cache results keyed by (file hash + model id + settings), and make runs resumable at chunk granularity.
- Run inference on worker threads. The UI thread must never block, and the UI must stay responsive at all times.
- **30-second trial run:** a mode that runs only a representative 30 s excerpt, so users can compare models fast. It is highly visible in the Options screen.
- Multi-threading uses the physical-core count, with a setting to leave a core free for battery/thermal friendliness.

## 6. Screens (one task per screen, no modal nested deeper than one level)

1. **Home:** one input line that accepts a pasted URL (bracketed paste) or a file path (drag-and-drop into the terminal arrives as pasted text, so handle quoting and escapes). A file browser is reachable via a key. Show recent items and the queue. Offer a clipboard URL only if one is detected and the user presses a key. Never auto-paste.
2. **Probe:** (yt-dlp metadata or ffprobe-equivalent via symphonia) title, duration, sample rate, channels, codec, source bitrate, audio vs. video. Show real values only.
3. **Options (smart, based on the probe):** the list is generated from the registry plus the probe, not hardcoded. Examples: video input shows "remux result into original video"; a lossy low-bitrate source shows a quality note; a very long file shows a duration/ETA warning; spoken-word content suggests denoise and vocal-only; mono input is handled correctly. Show the mode, the instrument/stem choices from the registry, the quality preset (with the auto-selected one marked), the provider (auto/CPU/…), the trial-run toggle, and the estimated time and RAM.
4. **Run:** live stages (Download → Decode → Inference with chunk progress and ETA → Mix → Encode), memory use, the active provider, and a cancel key. Cancel is clean and resumable.
5. **Preview/Mix (live):** in-memory per-stem mixer using the decoded stems: mute, solo, per-stem gain, A/B against the original, seek, loop region, playback via `cpal`. Changes are instant with no re-render. Show a real waveform or spectrogram drawn with braille/half-block characters, plus per-stem level meters. Tweaks available here: stem gains, backing-vocal level in Karaoke, the invert/dedicated blend in Instrumental, de-reverb/denoise strength where applicable, and key shift and tempo change for karaoke practice (only with a quality time-stretch/pitch-shift implementation; if none is available in Rust, implement via the optional ffmpeg `rubberband` filter and hide the control when it's unavailable). Offer a re-run with a different model without leaving the screen.
6. **Save:** choose format (FLAC / WAV 24-bit / WAV float / MP3 320k), sample rate, output folder (default `~/Music/fray`, remembered), naming template, and which stems or the current mix to export. Options: optional EBU R128 normalization applied to the final mix only (never silently to individual stems), video remux with the new audio, embedding metadata and thumbnail (from the source), BPM and key detection written to tags, and a sidecar JSON per export recording the source, models + hashes, settings and the tool version.
7. **Models:** model manager (download, delete, disk usage, hash verify, offline mode). **Settings:** all preferences. **Doctor:** detects the CPU, RAM, GPU, available providers, yt-dlp/ffmpeg status, audio output device, and prints actionable fixes. Also `fray doctor` on the CLI.
8. **Queue:** batch multiple inputs with one set of options. Failed items don't stop the batch.

Also provide a non-interactive mode for scripting: `fray run <input> --mode karaoke --preset fast --format flac --out DIR --json` (JSON lines progress on stdout). It shares the same core library as the TUI. Structure the code as a `core` library crate (pipeline, models, audio, downloads) and a thin `tui` frontend, so other frontends can be added later.

## 7. TUI quality rules (strict, with no slop)

- Use only the terminal's own ANSI 16-color palette plus bold, dim and reverse. **No hardcoded RGB/hex themes, gradients, emoji, ASCII-art banners, spinners-for-decoration, or decorative widgets.** It must look right in any user's terminal theme, light or dark. Honor `NO_COLOR`.
- Keyboard first. Key hints are always visible in a one-line footer for the current screen. Mouse is optional, never required. A `?` key opens the full key reference. Provide vim-style and arrow-key navigation.
- Real data only: every pixel shows information. Plain box-drawing borders, with ASCII fallback if the locale isn't UTF-8.
- Correct handling of resize (reflow live), a minimum of 80x24 (show a clear "terminal too small" message below that), slow SSH links (minimal redraws, diff-based rendering), tmux/screen, and Windows Terminal.
- Restore the terminal on panic, SIGINT, SIGTERM and SIGHUP (panic hook plus signal handlers). Never leave the terminal in raw mode.
- No input lag: the render loop is event-driven, not a busy loop. Idle CPU use is near 0%.
- All text is concise and plain. Errors say what happened and what to do next. No marketing language in the UI.

## 8. Performance, battery and robustness

- Fast startup (under 100 ms to first paint without network). Do no network calls on startup beyond a background, non-blocking update/registry check that obeys offline mode.
- Release profile: LTO, `codegen-units=1`, `panic=abort` where safe (not in worker code that must recover), and strip symbols. Use SIMD paths for the hot DSP code where available (`rustfft` already does).
- No unbounded memory growth. Test on a 1-hour file.
- Every external process (yt-dlp, ffmpeg) is spawned safely (no shell string interpolation, argument arrays only, URL validated), with timeouts and clean kill on cancel.
- Verify downloads with checksums. Models and runtime libraries load only from fray's data dir.
- Follow XDG on Linux and the proper locations on macOS/Windows for config, cache and data.
- Quality checks built in: a null test (sum of stems vs. original, reported as a dB residual), clipping detection and a warning, and a silence/low-level check on outputs.
- Legal and licensing: show each model's license/attribution in the Models screen and in the sidecar JSON. Include a clear note that the user is responsible for the content they download and for respecting model licenses. Do not make legal claims beyond that.

## 9. Maintainer tooling (the only Python in the repo)

`tools/export/`: scripts that take upstream PyTorch checkpoints, export only the neural core to ONNX (STFT excluded), verify numerical parity against the PyTorch output on test audio, produce fp16 and int8 variants, compute hashes, and emit registry entries. Document the process in `docs/ADDING_MODELS.md`. If a model cannot be exported cleanly, record it as unsupported. Never ship a model that fails the parity check.

## 10. Deliverables

- Complete repo: Cargo workspace (`core`, `tui`, `cli`), `install.sh`, `install.ps1`, CI/release workflows, packaging files, `tools/export/`, the bundled fallback registry, tests (unit tests for DSP and overlap-add, golden tests for pipelines, an integration test on a short fixture file), and docs (`README.md` with the one-line install first, `docs/ARCHITECTURE.md`, `docs/ADDING_MODELS.md`, `docs/KEYS.md`, `LICENSE` and `THIRD_PARTY_LICENSES`).
- Benchmarks: a `fray bench` command that measures real speed per provider and preset on the user's machine, so no speed claims are needed in the docs.
- At the end, give me a report of: what you verified online, which decisions you changed and why, any model or feature you could not make work (with reasons), and exact commands to build, test and release.

Work autonomously. If something in this spec is impossible or outdated, pick the best verified alternative, state it in the report, and continue. Do not stop to ask unless blocked.
