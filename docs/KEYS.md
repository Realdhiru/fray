# Fray Keyboard Shortcuts Reference

Fray is designed for 100% keyboard-driven operation. No mouse interaction is ever required.

---

## Global Shortcuts (Any Screen)

| Key | Action |
| :--- | :--- |
| `?` | Toggle contextual Help overlay modal |
| `Ctrl+C` | Immediately exit or cancel current process |
| `Esc` | Go back to previous screen or close modal |

---

## Screen 1: Home Screen

| Key | Action |
| :--- | :--- |
| `Enter` | Submit current URL or path to media probe |
| `b` | Toggle integrated file browser modal |
| `c` | Paste detected URL from system clipboard |
| `m` | Open Model Weights Manager |
| `,` | Open Application Settings |
| `d` | Open System Doctor diagnostics |
| `Q` | Open Multi-file Batch Queue |
| `q` | Quit application (when input line is empty) |
| `Left` / `Right` | Move cursor inside input box |
| `Home` / `End` | Jump to beginning/end of input box |
| `Backspace` / `Del` | Delete characters |

### File Browser Mode (Press `b` on Home)
| Key | Action |
| :--- | :--- |
| `Up` / `k` | Move cursor up |
| `Down` / `j` | Move cursor down |
| `Enter` / `Right` / `l` | Open selected directory or select audio file |
| `Backspace` / `Left` / `h`| Navigate to parent directory |
| `Esc` | Close file browser and return to Home input |

---

## Screen 2: Probe Screen

| Key | Action |
| :--- | :--- |
| `Enter` | Proceed to Options configuration |
| `Esc` / `b` | Return to Home screen |

---

## Screen 3: Options Screen

| Key | Action |
| :--- | :--- |
| `Up` / `k` | Move selection to previous setting field |
| `Down` / `j` | Move selection to next setting field |
| `Left` / `h` | Cycle value backward (mode, preset, provider) |
| `Right` / `l` / `Space` | Cycle value forward |
| `t` | Toggle 30-second trial run mode |
| `v` | Toggle video remuxing (if source is video) |
| `Enter` | **START SEPARATION RUN** |
| `Esc` | Return to Probe screen |

---

## Screen 4: Run Screen

| Key | Action |
| :--- | :--- |
| `q` / `Esc` | Cancel separation cleanly (chunks preserved in cache) |
| `Enter` | Proceed to Preview & Mixer (when completed) |

---

## Screen 5: Preview & Mixer Screen

| Key | Action |
| :--- | :--- |
| `Space` | Play / Pause audio playback |
| `Left` / `h` | Seek backward by 5 seconds |
| `Right` / `l` | Seek forward by 5 seconds |
| `Up` / `k` | Select previous stem track |
| `Down` / `j` | Select next stem track |
| `m` | Toggle Mute on selected stem track |
| `s` | Toggle Solo on selected stem track |
| `+` / `=` / `]` | Increase selected stem gain (+1 dB) |
| `-` / `_` / `[` | Decrease selected stem gain (-1 dB) |
| `a` | Instant A/B reference toggle (switch between stems & original) |
| `v` | Decrease karaoke backing vocal volume (-1.5 dB) |
| `b` | Increase karaoke backing vocal volume (+1.5 dB) |
| `g` | Blend instrumental towards dedicated model |
| `x` | Blend instrumental towards spectral invert |
| `r` | Re-run with different model / parameters |
| `Enter` | Proceed to Save & Export screen |
| `Esc` | Return to Options |

---

## Screen 6: Save & Export Screen

| Key | Action |
| :--- | :--- |
| `Up` / `k` | Navigate between export fields |
| `Down` / `j` | Navigate between export fields |
| `Left` / `h` | Cycle export format (FLAC, WAV 24, WAV 32f, MP3 320k) |
| `Right` / `l` | Cycle export format |
| `Space` | Toggle checked stem / toggle setting |
| `n` | Toggle EBU R128 loudness normalization |
| `v` | Toggle video remuxing |
| `m` | Toggle audit sidecar JSON metadata generation |
| `Enter` | **EXPORT STEMS TO DISK** |
| `Esc` | Return to Preview mixer |

---

## Auxiliary Screens: Models, Settings, Doctor, Queue

| Key | Action |
| :--- | :--- |
| `Up` / `Down` | Navigate list items |
| `d` (in Models) | Download selected model weights |
| `x` (in Models) | Delete selected model from disk |
| `v` (in Models) | Verify SHA-256 hash |
| `o` (in Models) | Toggle offline mode |
| `x` (in Queue) | Remove item from batch queue |
| `Esc` / `q` | Close screen and return to previous view |
