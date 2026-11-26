# Fray TUI Architecture, Animation & Styling Standard

This document details the architectural principles, terminal layout mechanics, animation loops, and color contrast guarantees implemented in the `fray` Terminal User Interface.

---

## 1. Responsive Centered Layout Clamping

### The Problem
On modern Linux desktop environments running tiled Wayland compositors (such as Hyprland) on 1080p, 1440p, or 4K ultra-wide displays, a naive full-screen TUI stretches content across 160–240 columns. This produces massive horizontal voids, overextended input boxes (e.g. 200-column text fields for 40-character URLs), and awkward peripheral eye strain.

### The Solution
`fray` implements an automatic proportional clamping system across all screens (`Home`, `Probe`, `Options`, `Run`, `Preview`, `Save`, `Doctor`, `Models`, `Settings`):

```rust
let content_width = if area.width > 116 {
    104
} else if area.width > 90 {
    area.width.saturating_sub(6)
} else {
    area.width
};

let h_offset = (area.width.saturating_sub(content_width)) / 2;
let content_area = Rect::new(area.x + h_offset, area.y, content_width, area.height);
```

- **Width Clamping (104 columns):** On displays wider than 116 columns, the viewport is horizontally centered with an optimal line length of 104 columns. This matches professional DAW interfaces (Ableton Live, Bitwig) and terminal tools (OpenCode, Neovim).
- **Graceful Degradation:** On laptop screens or split tiles (80–116 columns), padding contracts dynamically to preserve dense card visibility.
- **Compact Input Heights:** Rather than sprawling 5-to-8 row boxes, input bars are clamped to a clean 3-row height (`BorderType::Rounded`) with internal single-line scrolling.

---

## 2. High-Contrast & Transparent Wallpaper Safety

### The Invariant
Many terminal emulators (Alacritty, Kitty, WezTerm, Foot) use translucent or blurred backgrounds displaying desktop wallpapers. Standard `Color::DarkGray` or hardcoded RGB hex dark palettes turn pitch-black or wash out against dark anime/cyberpunk wallpapers.

### Design Standards:
1. **Never use `Color::DarkGray` for readable text:** Dimmed and secondary labels strictly use `Color::Reset` with `Modifier::DIM`. This allows the terminal emulator's native foreground color (e.g., Wallust dynamic theme or system font) to show with natural 50% opacity, maintaining a contrast ratio $\ge 4.5:1$ on any wallpaper.
2. **Standard ANSI 16-color Palette:** Fray relies strictly on standard ANSI colors (`Cyan`, `Green`, `Yellow`, `Red`, `White`, `Reset`). It never forces hardcoded 24-bit hex RGB values that clash with user color themes.
3. **`NO_COLOR` Compliance:** When the `NO_COLOR` environment variable is set, styling drops to plain monochrome text with standard typographic modifiers (`BOLD`, `DIM`).

---

## 3. Real-Time Frame Animation Pipeline

Rather than blocking on disk I/O, network requests, or ONNX inference forward passes, `fray` decouples the TUI rendering loop from computation threads.

```
┌────────────────────────────────────────────────────────┐
│                   Main TUI Event Loop                  │
│   50ms Event Polling (`crossterm::event::poll`)        │
│   Tick Counter (`tick = tick.wrapping_add(1)`)         │
└──────────────────┬─────────────────▲───────────────────┘
                   │                 │
         Worker Message (IPC)  Crossbeam Channel
                   │                 │
┌──────────────────▼─────────────────┴───────────────────┐
│              Background Processing Worker              │
│   * Audio Decode & Resample (Symphonia + Rubato)       │
│   * yt-dlp Remote Extraction (Async Process)           │
│   * STFT Overlap-Add & Neural Inference (ONNX)         │
└────────────────────────────────────────────────────────┘
```

### Visual Animation Components:
1. **Dynamic Audio Visualizer (`♫ [ ▂▃▅▆▇█▇▆▅▃▂ ]`):** A 13-frame cyclic amplitude wave calculated mathematically from the tick counter:
   ```rust
   let spectrum_chars = [' ', '▂', '▃', '▄', '▅', '▆', '▇', '█', '▇', '▆', '▅', '▄', '▃'];
   let idx = (tick / 2 + i * 2) % spectrum_chars.len();
   ```
2. **Braille Loading Spinner (`⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏`):** Smooth 10-frame braille rotation during `yt-dlp` stream extraction, codec probing, and chunk inference.
3. **Pulsing Cursor:** An animated `█` cursor that blinks smoothly at 1 Hz intervals during idle text input without causing terminal flicker.
4. **Solid Block Progress Waves (`[████████░░░░░░░░] 52%`):** High-density unicode block characters (`█` and `░`) replacing ASCII `===` brackets for precision progress bars.
