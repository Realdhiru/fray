# Fray Mouse & Keyboard Controls

`fray` is **mouse-first** with clickable buttons, sliders, checkboxes, and seekbars across every screen, while also supporting standard keyboard navigation (`Arrow` keys, `Tab`, `Space`, `Enter`, `Esc`, `Ctrl+V`).

---

## Global Controls
| Control | Action |
| :--- | :--- |
| **Mouse Click** | Click any button, tab, row, checkbox, slider, or waveform |
| `?` | Toggle contextual Controls / Help overlay modal |
| `Esc` | Go back / close modal / cancel |
| `Ctrl+C` | Exit immediately or abort process |

---

## 1. Home Screen
| Control | Action |
| :--- | :--- |
| **Click Top Nav Buttons** | Open `Models`, `Settings`, `Doctor`, `?`, or `Quit` |
| **Type** | Enter local path, remote URL, or plain song title (e.g. `no. no. no. NAOKO GUSHIMA`) |
| `Ctrl+V` / `[ Paste ]` | Paste link, path, or song title from system clipboard |
| `[ Browse Files ]` | Open interactive file browser (click or scroll wheel to pick audio/video) |
| **Click Engine Card** | Select `HTDemucs 6-Stem`, `BS-Roformer SW 6-Stem`, or `HTDemucs 4-Stem` |
| `[ ▶ Separate Instruments → ]` / `Enter` | Probe input media and proceed |

---

## 2. Probe & Options Screens
| Control | Action |
| :--- | :--- |
| `[ < ]` / `[ > ]` or `←` / `→` | Cycle Separator Model, Overlap Quality, or Compute Device |
| **Click Checkbox** / `Space` | Toggle 30-second Quick Excerpt or Video Remux |
| `[ ▶ Start Separation → ]` / `Enter` | Begin local AI stem separation |
| `[ ← Back ]` / `Esc` | Return to previous screen |

---

## 3. Studio Mixer (Preview Screen)
| Control | Action |
| :--- | :--- |
| **Click Waveform** | Seek playback immediately to clicked timestamp |
| `[ ▶ Play ]` / `[ ❚❚ Pause ]` / `Space` | Toggle playback |
| `[ ⏪ -5s ]` / `[ ⏩ +5s ]` | Jump backward / forward 5 seconds |
| `[ A/B: Compare Original ]` | Toggle instantly between your custom stem mix and the original audio |
| `[ ↺ Reset All 100% ]` | Restore all stems to 100% gain, unmuted, unsoloed |
| **Click `[ Mute ]` / `[ Solo ]`** | Mute or solo that individual instrument |
| **Click / Drag Volume Bar** | Set stem volume directly from `0%` to `200%` |
| **Click `[ - ]` / `[ + ]`** / `←` / `→` | Adjust selected stem volume |
| **Mouse Scroll Wheel** | Fine-tune hovered instrument volume (`±5%`) |
| `↑` / `↓` | Select instrument track |
| `[ 💾 Export Stems / Custom Mix → ]` / `Enter` | Open Save & Export screen |

---

## 4. Save & Export Screen
| Control | Action |
| :--- | :--- |
| **Click Format Pill** | Choose `FLAC Lossless`, `WAV 24-bit`, `WAV 32f`, or `MP3 320k` |
| **Click Checkboxes** | Toggle `custom_mix`, individual stems, EBU R128 loudness normalization, Video Remux, or Audit JSON |
| `[ Select All ]` / `[ Select None ]` | Batch check/uncheck stems |
| `[ 💾 Export Selected Files → ]` / `Enter` | Write files to `~/Downloads/fray/` |
