#!/usr/bin/env python3
"""
Render a 1920x1080 60fps showcase motion video (MP4 with synchronized multi-stem audio),
an optimized GitHub README demo GIF, and a hero Studio Mixer PNG for fray.
"""

import math
import os
import struct
import subprocess
import tempfile
import wave
from pathlib import Path

import cairo
import numpy as np

WIDTH = 1920
HEIGHT = 1080
FPS = 60
DURATION = 18.0
TOTAL_FRAMES = int(WIDTH * 0 + FPS * DURATION)
SAMPLE_RATE = 44100

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
ASSETS.mkdir(parents=True, exist_ok=True)

FONT_MONO = "JetBrainsMono Nerd Font"
FONT_SANS = "DejaVu Sans"

# Color palette (obsidian + neon cyan/emerald/amber/violet accents)
BG = (0.039, 0.055, 0.078)        # #0A0E14
PANEL = (0.067, 0.090, 0.129)     # #111721
CARD = (0.086, 0.114, 0.161)      # #161D29
BORDER = (0.176, 0.231, 0.314)    # #2D3B50
CYAN = (0.224, 0.827, 0.929)      # #39D3ED
GREEN = (0.251, 0.878, 0.561)     # #40E08F
AMBER = (0.980, 0.745, 0.255)     # #FABE41
RED = (0.957, 0.341, 0.388)       # #F45763
VIOLET = (0.678, 0.502, 0.988)    # #AD80FC
SKY = (0.380, 0.686, 0.996)       # #61AFFE
TEXT = (0.925, 0.945, 0.976)      # #ECF1F9
MUTED = (0.545, 0.612, 0.706)     # #8B9CB4

STEMS = [
    ("Vocals", CYAN),
    ("Drums", AMBER),
    ("Bass", GREEN),
    ("Guitar", VIOLET),
    ("Piano", SKY),
    ("Other", MUTED),
]


def clamp(v, lo=0.0, hi=1.0):
    return max(lo, min(hi, v))


def smoothstep(t):
    t = clamp(t)
    return t * t * (3.0 - 2.0 * t)


def ease_out_cubic(t):
    t = clamp(t)
    return 1.0 - (1.0 - t) ** 3


def ease_in_out_cubic(t):
    t = clamp(t)
    if t < 0.5:
        return 4.0 * t * t * t
    return 1.0 - ((-2.0 * t + 2.0) ** 3) / 2.0


def rounded_rect(ctx, x, y, w, h, r):
    r = min(r, w / 2.0, h / 2.0)
    ctx.new_sub_path()
    ctx.arc(x + w - r, y + r, r, -math.pi / 2, 0)
    ctx.arc(x + w - r, y + h - r, r, 0, math.pi / 2)
    ctx.arc(x + r, y + h - r, r, math.pi / 2, math.pi)
    ctx.arc(x + r, y + r, r, math.pi, 3 * math.pi / 2)
    ctx.close_path()


def draw_glow(ctx, cx, cy, radius, color, alpha=0.18):
    pat = cairo.RadialGradient(cx, cy, 0, cx, cy, radius)
    pat.add_color_stop_rgba(0.0, color[0], color[1], color[2], alpha)
    pat.add_color_stop_rgba(1.0, color[0], color[1], color[2], 0.0)
    ctx.set_source(pat)
    ctx.arc(cx, cy, radius, 0, 2 * math.pi)
    ctx.fill()


def draw_text(ctx, text, x, y, size=24, color=TEXT, font=FONT_SANS, bold=False, align="left", alpha=1.0):
    ctx.save()
    weight = cairo.FONT_WEIGHT_BOLD if bold else cairo.FONT_WEIGHT_NORMAL
    ctx.select_font_face(font, cairo.FONT_SLANT_NORMAL, weight)
    ctx.set_font_size(size)
    ext = ctx.text_extents(text)
    dx = x
    if align == "center":
        dx = x - ext.width / 2.0 - ext.x_bearing
    elif align == "right":
        dx = x - ext.width - ext.x_bearing
    ctx.set_source_rgba(color[0], color[1], color[2], alpha)
    ctx.move_to(dx, y)
    ctx.show_text(text)
    ctx.restore()
    return ext.width


def draw_pill_button(ctx, x, y, w, h, label, bg_color, fg_color, border_color=None, font_size=20, alpha=1.0):
    ctx.save()
    rounded_rect(ctx, x, y, w, h, 10)
    ctx.set_source_rgba(bg_color[0], bg_color[1], bg_color[2], alpha)
    ctx.fill_preserve()
    if border_color:
        ctx.set_source_rgba(border_color[0], border_color[1], border_color[2], alpha)
        ctx.set_line_width(2.0)
        ctx.stroke()
    else:
        ctx.new_path()
    draw_text(ctx, label, x + w / 2.0, y + h / 2.0 + font_size * 0.35, size=font_size, color=fg_color, font=FONT_MONO, bold=True, align="center", alpha=alpha)
    ctx.restore()


def draw_cursor(ctx, x, y, click_pulse=0.0):
    ctx.save()
    if click_pulse > 0.0:
        r = 12.0 + (1.0 - click_pulse) * 34.0
        ctx.set_source_rgba(CYAN[0], CYAN[1], CYAN[2], click_pulse * 0.85)
        ctx.set_line_width(3.0)
        ctx.arc(x, y, r, 0, 2 * math.pi)
        ctx.stroke()

    # Crisp arrow pointer
    pts = [(0, 0), (0, 26), (7, 20), (13, 31), (17, 29), (11, 18), (20, 18)]
    ctx.move_to(x + pts[0][0], y + pts[0][1])
    for px, py in pts[1:]:
        ctx.line_to(x + px, y + py)
    ctx.close_path()
    ctx.set_source_rgba(1.0, 1.0, 1.0, 0.98)
    ctx.fill_preserve()
    ctx.set_source_rgba(0.05, 0.07, 0.1, 0.95)
    ctx.set_line_width(2.2)
    ctx.stroke()
    ctx.restore()


def draw_terminal_chrome(ctx, x, y, w, h, title, alpha=1.0):
    ctx.save()
    # Soft drop shadow
    rounded_rect(ctx, x + 8, y + 14, w, h, 18)
    ctx.set_source_rgba(0.0, 0.0, 0.0, 0.45 * alpha)
    ctx.fill()

    # Window background
    rounded_rect(ctx, x, y, w, h, 18)
    ctx.set_source_rgba(PANEL[0], PANEL[1], PANEL[2], 0.96 * alpha)
    ctx.fill_preserve()
    ctx.set_source_rgba(BORDER[0], BORDER[1], BORDER[2], 0.9 * alpha)
    ctx.set_line_width(2.0)
    ctx.stroke()

    # Titlebar strip
    ctx.save()
    rounded_rect(ctx, x, y, w, 50, 18)
    ctx.clip()
    ctx.rectangle(x, y, w, 50)
    ctx.set_source_rgba(CARD[0], CARD[1], CARD[2], alpha)
    ctx.fill()
    ctx.restore()

    # Window traffic lights
    for idx, col in enumerate([(0.95, 0.37, 0.35), (0.98, 0.74, 0.25), (0.25, 0.85, 0.48)]):
        ctx.set_source_rgba(col[0], col[1], col[2], alpha)
        ctx.arc(x + 28 + idx * 24, y + 25, 7.5, 0, 2 * math.pi)
        ctx.fill()

    draw_text(ctx, title, x + w / 2.0, y + 32, size=18, color=MUTED, font=FONT_MONO, bold=False, align="center", alpha=alpha)
    ctx.restore()


def draw_background(ctx, t):
    ctx.set_source_rgb(*BG)
    ctx.rectangle(0, 0, WIDTH, HEIGHT)
    ctx.fill()

    # Subtle animated ambient radial glows
    ox = math.sin(t * 0.4) * 120
    oy = math.cos(t * 0.3) * 80
    draw_glow(ctx, 480 + ox, 300 + oy, 620, CYAN, 0.08)
    draw_glow(ctx, 1460 - ox, 780 - oy, 640, VIOLET, 0.08)

    # Subtle dot grid
    ctx.set_source_rgba(0.35, 0.45, 0.60, 0.09)
    for gx in range(48, WIDTH, 48):
        for gy in range(48, HEIGHT, 48):
            ctx.arc(gx, gy, 1.4, 0, 2 * math.pi)
            ctx.fill()


def generate_soundtrack(wav_path: Path):
    """Synthesize an 18-second royalty-free 6-stem soundtrack where Vocals mute & Bass boosts in Scene 4."""
    n = int(SAMPLE_RATE * DURATION)
    t = np.linspace(0.0, DURATION, n, endpoint=False)

    bpm = 112.0
    beat_pos = t * (bpm / 60.0)
    beat_frac = beat_pos % 1.0
    step = np.floor(beat_pos * 2.0).astype(int)

    # 1. Drums (kick on beats, crisp hi-hat on 8ths)
    kick_env = np.exp(-beat_frac * 14.0)
    kick_freq = 48.0 + 110.0 * np.exp(-beat_frac * 28.0)
    kick = np.sin(2.0 * np.pi * np.cumsum(kick_freq) / SAMPLE_RATE) * kick_env * 0.42
    rng = np.random.default_rng(42)
    hat_frac = (beat_pos * 2.0) % 1.0
    hat = rng.normal(0.0, 1.0, n) * np.exp(-hat_frac * 32.0) * 0.07
    drums = kick + hat

    # 2. Bass (warm sub groove)
    bass_notes = [55.0, 55.0, 65.41, 73.42, 49.0, 49.0, 61.74, 65.41]
    bass_f = np.array([bass_notes[(s // 2) % len(bass_notes)] for s in step])
    bass = np.sin(2.0 * np.pi * np.cumsum(bass_f) / SAMPLE_RATE) * 0.30
    bass += 0.08 * np.sin(4.0 * np.pi * np.cumsum(bass_f) / SAMPLE_RATE)

    # 3. Piano (warm Rhodes electric piano chords)
    chords = [
        [220.0, 261.63, 329.63, 392.0],
        [196.0, 246.94, 293.66, 349.23],
        [174.61, 220.0, 261.63, 329.63],
        [164.81, 196.0, 246.94, 293.66],
    ]
    bar = np.floor(beat_pos / 4.0).astype(int) % len(chords)
    piano = np.zeros(n)
    bar_env = np.exp(-((beat_pos % 4.0) * 0.7))
    for k in range(4):
        f_arr = np.array([chords[b][k] for b in bar])
        piano += np.sin(2.0 * np.pi * np.cumsum(f_arr) / SAMPLE_RATE) * 0.075 * bar_env

    # 4. Guitar (plucked arpeggio)
    arp_notes = [440.0, 523.25, 659.25, 523.25, 392.0, 493.88, 587.33, 493.88]
    arp_f = np.array([arp_notes[s % len(arp_notes)] for s in step])
    arp_env = np.exp(-hat_frac * 8.0)
    guitar = (np.sin(2.0 * np.pi * np.cumsum(arp_f) / SAMPLE_RATE) * 0.7 +
              0.3 * np.sin(4.0 * np.pi * np.cumsum(arp_f) / SAMPLE_RATE)) * arp_env * 0.14

    # 5. Vocals proxy (ethereal formant harmonic lead)
    v_notes = [659.25, 587.33, 523.25, 587.33, 493.88, 523.25, 587.33, 440.0]
    v_f = np.array([v_notes[(s // 4) % len(v_notes)] for s in step])
    vib = 1.0 + 0.004 * np.sin(2.0 * np.pi * 5.2 * t)
    vocals = (np.sin(2.0 * np.pi * np.cumsum(v_f * vib) / SAMPLE_RATE) * 0.15 +
              np.sin(4.0 * np.pi * np.cumsum(v_f * vib) / SAMPLE_RATE) * 0.05)

    # 6. Other (ambient shimmer)
    other = np.sin(2.0 * np.pi * 880.0 * t) * 0.03 * (0.5 + 0.5 * np.sin(2.0 * np.pi * 0.25 * t))

    # Dynamic scene mixing matching Studio Mixer animation in Scene 4 (9.8s - 14.8s)!
    # At t = 11.2s, user clicks Mute on Vocals -> vocal gain fades 1.0 -> 0.0
    # At t = 12.6s, user drags Bass slider to 145% -> bass gain rises 1.0 -> 1.45
    # At t = 14.0s, user clicks Reset All -> restores balanced mix
    voc_gain = np.ones(n)
    bass_gain = np.ones(n)
    for idx in range(n):
        sec = t[idx]
        if 11.2 <= sec < 14.0:
            voc_gain[idx] = max(0.0, 1.0 - (sec - 11.2) / 0.12)
        elif 14.0 <= sec:
            voc_gain[idx] = min(1.0, (sec - 14.0) / 0.15)
        if 12.6 <= sec < 14.0:
            bass_gain[idx] = 1.0 + 0.45 * clamp((sec - 12.6) / 0.45)
        elif 14.0 <= sec:
            bass_gain[idx] = 1.45 - 0.45 * clamp((sec - 14.0) / 0.15)

    mix_l = drums + bass * bass_gain + piano * 0.95 + guitar * 1.05 + vocals * voc_gain + other
    mix_r = drums + bass * bass_gain + piano * 1.05 + guitar * 0.85 + vocals * voc_gain + other

    # Fade in & out cleanly
    fade_in = clamp_arr = np.minimum(1.0, t / 0.35)
    fade_out = np.minimum(1.0, (DURATION - t) / 0.6)
    env = fade_in * fade_out
    mix_l = np.clip(mix_l * env * 0.82, -0.98, 0.98)
    mix_r = np.clip(mix_r * env * 0.82, -0.98, 0.98)

    pcm = np.empty(n * 2, dtype=np.int16)
    pcm[0::2] = (mix_l * 32767.0).astype(np.int16)
    pcm[1::2] = (mix_r * 32767.0).astype(np.int16)

    with wave.open(str(wav_path), "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SAMPLE_RATE)
        wf.writeframes(pcm.tobytes())


def render_scene_1(ctx, t):
    """0.0 - 3.0s: Kinetic FRAY intro + live animated spectrum wave."""
    p = ease_out_cubic(t / 1.1)
    fade_out = 1.0 - smoothstep((t - 2.55) / 0.45)

    # Central glowing spectrum wave
    cx, cy = WIDTH / 2.0, HEIGHT / 2.0 - 95
    draw_glow(ctx, cx, cy, 420, CYAN, 0.16 * fade_out)

    n_bars = 44
    bar_w = 12
    gap = 10
    total_w = n_bars * bar_w + (n_bars - 1) * gap
    start_x = cx - total_w / 2.0
    for i in range(n_bars):
        dist = abs(i - n_bars / 2.0) / (n_bars / 2.0)
        amp = (1.0 - 0.65 * dist) * (0.45 + 0.55 * abs(math.sin(t * 4.5 + i * 0.35))) * p
        bh = max(8.0, amp * 135.0)
        col = CYAN if i % 2 == 0 else GREEN
        rounded_rect(ctx, start_x + i * (bar_w + gap), cy - bh / 2.0 - 110, bar_w, bh, 6)
        ctx.set_source_rgba(col[0], col[1], col[2], 0.88 * fade_out)
        ctx.fill()

    y_off = (1.0 - p) * 28.0
    draw_text(ctx, "FRAY", cx, cy + 75 + y_off, size=132, color=TEXT, font=FONT_MONO, bold=True, align="center", alpha=p * fade_out)
    sub_p = ease_out_cubic((t - 0.35) / 0.8)
    draw_text(ctx, "AI MUSIC STEM SEPARATION IN YOUR TERMINAL", cx, cy + 148 + (1.0 - sub_p) * 18.0, size=30, color=CYAN, font=FONT_MONO, bold=True, align="center", alpha=sub_p * fade_out)
    tag_p = ease_out_cubic((t - 0.70) / 0.8)
    draw_text(ctx, "100% Local  •  Zero Cloud  •  Pure Rust + ONNX Runtime", cx, cy + 206, size=24, color=MUTED, font=FONT_SANS, bold=False, align="center", alpha=tag_p * fade_out)


def render_scene_2(ctx, t):
    """3.0 - 6.2s: Song search / URL paste + clickable buttons."""
    lt = t - 3.0
    enter = ease_out_cubic(lt / 0.5)
    exit_a = 1.0 - smoothstep((lt - 2.75) / 0.45)
    alpha = enter * exit_a

    wx, wy, ww, wh = 160, 110 + (1.0 - enter) * 30, 1600, 860
    draw_terminal_chrome(ctx, wx, wy, ww, wh, "fray  —  ~/Downloads/fray", alpha=alpha)

    # Top header inside terminal
    bars = "".join("▂▃▄▅▆▇█▇▆▅▄▃"[int(t * 14 + i) % 12] for i in range(10))
    draw_text(ctx, f"FRAY // Multi-Instrument Stem Studio   ♫ [ {bars} ]", wx + 42, wy + 100, size=24, color=CYAN, font=FONT_MONO, bold=True, alpha=alpha)
    for idx, lbl in enumerate(["Models", "Settings", "Doctor", "Quit"]):
        draw_pill_button(ctx, wx + ww - 500 + idx * 116, wy + 74, 106, 36, lbl, CARD, CYAN, BORDER, font_size=16, alpha=alpha)

    # Typed text animation
    query = "no. no. no. NAOKO GUSHIMA"
    typed_len = int(clamp((lt - 0.35) / 1.1) * len(query))
    shown_q = query[:typed_len]
    caret = "█" if int(lt * 3) % 2 == 0 else "▏"

    # Input box
    rounded_rect(ctx, wx + 42, wy + 145, ww - 84, 88, 12)
    ctx.set_source_rgba(CARD[0], CARD[1], CARD[2], alpha)
    ctx.fill_preserve()
    ctx.set_source_rgba(CYAN[0], CYAN[1], CYAN[2], alpha)
    ctx.set_line_width(2.5)
    ctx.stroke()
    draw_text(ctx, "❯ Song Name, YouTube/SoundCloud URL, or Local File", wx + 66, wy + 138, size=17, color=CYAN, font=FONT_MONO, bold=True, alpha=alpha)
    draw_text(ctx, f"❯ {shown_q}{caret}", wx + 68, wy + 200, size=26, color=TEXT, font=FONT_MONO, bold=False, alpha=alpha)

    # Buttons row under input
    btn_hovered = lt > 1.75
    click_t = clamp((lt - 1.95) / 0.35)
    pulse = (1.0 - click_t) if 1.95 <= lt <= 2.35 else 0.0

    draw_pill_button(ctx, wx + 42, wy + 258, 250, 48, "Paste (Ctrl+V)", CARD, CYAN, BORDER, font_size=18, alpha=alpha)
    draw_pill_button(ctx, wx + 312, wy + 258, 230, 48, "Browse Files", CARD, CYAN, BORDER, font_size=18, alpha=alpha)
    draw_pill_button(
        ctx,
        wx + 562,
        wy + 258,
        360,
        48,
        "▶ Separate Instruments →",
        GREEN if btn_hovered else CYAN,
        BG,
        None,
        font_size=19,
        alpha=alpha,
    )

    # Engine card + info card
    rounded_rect(ctx, wx + 42, wy + 340, 740, 440, 14)
    ctx.set_source_rgba(CARD[0], CARD[1], CARD[2], 0.9 * alpha)
    ctx.fill_preserve()
    ctx.set_source_rgba(BORDER[0], BORDER[1], BORDER[2], alpha)
    ctx.set_line_width(1.6)
    ctx.stroke()
    draw_text(ctx, "Separation Engine (Click to Select)", wx + 66, wy + 382, size=20, color=TEXT, font=FONT_MONO, bold=True, alpha=alpha)

    engines = [
        ("● HTDemucs 6-Stem (Recommended • 136 MB)", "Stems: Vocals, Drums, Bass, Guitar, Piano, Other", True),
        ("○ BS-Roformer SW 6-Stem (Studio • 336 MB)", "Stems: Vocals, Drums, Bass, Guitar, Piano, Other", False),
        ("○ HTDemucs 4-Stem (Compact • 166 MB)", "Stems: Vocals, Drums, Bass, Other", False),
    ]
    for i, (etitle, esub, sel) in enumerate(engines):
        ey = wy + 438 + i * 105
        if sel:
            rounded_rect(ctx, wx + 62, ey - 32, 700, 82, 10)
            ctx.set_source_rgba(CYAN[0], CYAN[1], CYAN[2], 0.14 * alpha)
            ctx.fill_preserve()
            ctx.set_source_rgba(CYAN[0], CYAN[1], CYAN[2], 0.7 * alpha)
            ctx.set_line_width(1.5)
            ctx.stroke()
        draw_text(ctx, etitle, wx + 82, ey, size=20, color=CYAN if sel else TEXT, font=FONT_MONO, bold=sel, alpha=alpha)
        draw_text(ctx, esub, wx + 106, ey + 32, size=17, color=AMBER if sel else MUTED, font=FONT_SANS, alpha=alpha)

    rounded_rect(ctx, wx + 812, wy + 340, 746, 440, 14)
    ctx.set_source_rgba(CARD[0], CARD[1], CARD[2], 0.9 * alpha)
    ctx.fill_preserve()
    ctx.set_source_rgba(BORDER[0], BORDER[1], BORDER[2], alpha)
    ctx.set_line_width(1.6)
    ctx.stroke()
    draw_text(ctx, "No Rigid Presets — Pure Stem Control", wx + 840, wy + 382, size=20, color=TEXT, font=FONT_MONO, bold=True, alpha=alpha)
    bullets = [
        "• Separates ALL instruments simultaneously",
        "• Control each stem's volume (0% – 200%)",
        "• One-click Mute / Solo per instrument",
        "• Clickable waveform seek & A/B Original toggle",
        "• Export isolated FLAC / WAV / MP3 stems",
        "  OR export your exact live Custom Mix",
        "• Hardware: Intel OpenVINO • CUDA • CoreML • CPU",
    ]
    for i, b in enumerate(bullets):
        draw_text(ctx, b, wx + 840, wy + 440 + i * 44, size=19, color=TEXT if i < 6 else GREEN, font=FONT_SANS, alpha=alpha)

    # Animated mouse moving to Separate Instruments button
    mp = ease_in_out_cubic((lt - 1.2) / 0.65)
    mx = wx + 1150 + (wx + 740 - (wx + 1150)) * mp
    my = wy + 600 + (wy + 282 - (wy + 600)) * mp
    if lt > 1.0:
        draw_cursor(ctx, mx, my, click_pulse=pulse)


def render_scene_3(ctx, t):
    """6.2 - 9.8s: 1-to-6 Neural Stem Split Visualization."""
    lt = t - 6.2
    enter = ease_out_cubic(lt / 0.45)
    exit_a = 1.0 - smoothstep((lt - 3.15) / 0.45)
    alpha = enter * exit_a

    draw_text(ctx, "NEURAL 6-STEM SEPARATION", WIDTH / 2.0, 118, size=44, color=TEXT, font=FONT_MONO, bold=True, align="center", alpha=alpha)
    draw_text(ctx, "HTDemucs 6-Stem  •  BS-Roformer SW 6-Stem (Pure Rust STFT + ONNX Runtime)", WIDTH / 2.0, 162, size=22, color=CYAN, font=FONT_SANS, align="center", alpha=alpha)

    # Left: Input stereo mix box + animated waveform
    ix, iy, iw, ih = 110, 410, 400, 260
    rounded_rect(ctx, ix, iy, iw, ih, 18)
    ctx.set_source_rgba(CARD[0], CARD[1], CARD[2], alpha)
    ctx.fill_preserve()
    ctx.set_source_rgba(CYAN[0], CYAN[1], CYAN[2], alpha)
    ctx.set_line_width(2.5)
    ctx.stroke()
    draw_text(ctx, "INPUT STEREO MIX", ix + iw / 2.0, iy + 46, size=20, color=CYAN, font=FONT_MONO, bold=True, align="center", alpha=alpha)
    draw_text(ctx, "44.1 kHz • 2ch • yt-dlp / Local", ix + iw / 2.0, iy + 78, size=16, color=MUTED, font=FONT_SANS, align="center", alpha=alpha)

    for k in range(36):
        bx = ix + 34 + k * 9.3
        bh = 20 + 68 * abs(math.sin(t * 7.0 + k * 0.45)) * abs(math.cos(k * 0.2))
        rounded_rect(ctx, bx, iy + 165 - bh / 2.0, 6, bh, 3)
        ctx.set_source_rgba(TEXT[0], TEXT[1], TEXT[2], 0.85 * alpha)
        ctx.fill()

    # Center ONNX Core node
    cx, cy = 735, 540
    draw_glow(ctx, cx, cy, 180, CYAN, 0.22 * alpha)
    rounded_rect(ctx, cx - 125, cy - 80, 250, 160, 22)
    ctx.set_source_rgba(PANEL[0], PANEL[1], PANEL[2], alpha)
    ctx.fill_preserve()
    ctx.set_source_rgba(GREEN[0], GREEN[1], GREEN[2], alpha)
    ctx.set_line_width(3.0)
    ctx.stroke()
    draw_text(ctx, "ONNX CORE", cx, cy - 12, size=24, color=GREEN, font=FONT_MONO, bold=True, align="center", alpha=alpha)
    chunk_n = min(6, int(lt / 0.45) + 1)
    draw_text(ctx, f"Chunk {chunk_n}/6  •  OpenVINO", cx, cy + 28, size=17, color=TEXT, font=FONT_MONO, align="center", alpha=alpha)

    # Connector input -> core
    ctx.set_source_rgba(CYAN[0], CYAN[1], CYAN[2], 0.8 * alpha)
    ctx.set_line_width(4.0)
    ctx.move_to(ix + iw, cy)
    ctx.line_to(cx - 125, cy)
    ctx.stroke()

    # Right: 6 isolated stem tracks expanding cleanly
    rx, rw, rh = 1040, 760, 102
    split_prog = ease_out_cubic((lt - 0.25) / 0.9)
    for i, (sname, scol) in enumerate(STEMS):
        target_y = 205 + i * 118
        sy = cy + (target_y + rh / 2.0 - cy) * split_prog - rh / 2.0

        # Curved ribbon from center core to stem track
        ctx.set_source_rgba(scol[0], scol[1], scol[2], 0.65 * split_prog * alpha)
        ctx.set_line_width(3.5)
        ctx.move_to(cx + 125, cy)
        ctx.curve_to(cx + 260, cy, rx - 140, sy + rh / 2.0, rx, sy + rh / 2.0)
        ctx.stroke()

        rounded_rect(ctx, rx, sy, rw, rh, 14)
        ctx.set_source_rgba(CARD[0], CARD[1], CARD[2], alpha * split_prog)
        ctx.fill_preserve()
        ctx.set_source_rgba(scol[0], scol[1], scol[2], 0.85 * alpha * split_prog)
        ctx.set_line_width(2.0)
        ctx.stroke()

        draw_text(ctx, sname.upper(), rx + 26, sy + 40, size=22, color=scol, font=FONT_MONO, bold=True, alpha=alpha * split_prog)
        draw_text(ctx, "Isolated Stem", rx + 26, sy + 72, size=15, color=MUTED, font=FONT_SANS, alpha=alpha * split_prog)

        # Unique animated waveform per stem
        for k in range(52):
            bx = rx + 210 + k * 10
            bh = 10 + 52 * abs(math.sin(t * (5.0 + i * 0.9) + k * (0.3 + i * 0.11)))
            rounded_rect(ctx, bx, sy + rh / 2.0 - bh / 2.0, 6, bh, 3)
            ctx.set_source_rgba(scol[0], scol[1], scol[2], 0.85 * alpha * split_prog)
            ctx.fill()

    # Bottom progress bar
    pct = clamp(lt / 2.7)
    rounded_rect(ctx, 260, 955, 1400, 22, 11)
    ctx.set_source_rgba(CARD[0], CARD[1], CARD[2], alpha)
    ctx.fill()
    if pct > 0.01:
        rounded_rect(ctx, 260, 955, 1400 * pct, 22, 11)
        ctx.set_source_rgba(GREEN[0], GREEN[1], GREEN[2], alpha)
        ctx.fill()
    draw_text(ctx, f"Separating All 6 Instruments...  {int(pct * 100)}%", WIDTH / 2.0, 1012, size=20, color=TEXT, font=FONT_MONO, bold=True, align="center", alpha=alpha)


def render_scene_4(ctx, t, export_still=False):
    """9.8 - 14.8s: Mouse-First Multi-Instrument Studio Mixer (Hero Feature)."""
    lt = t - 9.8
    if export_still:
        enter = 1.0
        exit_a = 1.0
        lt = 3.2
    else:
        enter = ease_out_cubic(lt / 0.45)
        exit_a = 1.0 - smoothstep((lt - 4.55) / 0.45)
    alpha = enter * exit_a

    wx, wy, ww, wh = 120, 72 + (1.0 - enter) * 24, 1680, 936
    draw_terminal_chrome(ctx, wx, wy, ww, wh, "fray  —  Studio Mixer (6 Separated Instruments)", alpha=alpha)

    vocals_muted = lt >= 1.4 and lt < 4.2
    bass_gain = 1.0 + (0.45 * clamp((lt - 2.8) / 0.45) if lt < 4.2 else 0.0)
    if lt >= 4.2:
        bass_gain = 1.45 - 0.45 * clamp((lt - 4.2) / 0.2)

    bars = "".join("▂▃▄▅▆▇█▇▆▅▄▃"[int(t * 15 + i) % 12] for i in range(6))
    draw_text(
        ctx,
        f"STUDIO MIXER // ▶ PLAYING [ {bars} ]  │  Listening: YOUR CUSTOM STEM MIX",
        wx + 42,
        wy + 98,
        size=24,
        color=CYAN,
        font=FONT_MONO,
        bold=True,
        alpha=alpha,
    )

    # Waveform seekbar card
    rounded_rect(ctx, wx + 42, wy + 124, ww - 84, 128, 12)
    ctx.set_source_rgba(CARD[0], CARD[1], CARD[2], alpha)
    ctx.fill_preserve()
    ctx.set_source_rgba(BORDER[0], BORDER[1], BORDER[2], alpha)
    ctx.set_line_width(1.6)
    ctx.stroke()

    playhead = clamp(0.18 + lt * 0.09, 0.0, 0.92)
    n_wave = 128
    for k in range(n_wave):
        px = wx + 66 + k * 12.1
        env = 0.28 + 0.72 * abs(math.sin(k * 0.21) * math.cos(k * 0.09))
        bh = 12.0 + env * 72.0
        col = CYAN if (k / n_wave) <= playhead else MUTED
        rounded_rect(ctx, px, wy + 188 - bh / 2.0, 7, bh, 3)
        ctx.set_source_rgba(col[0], col[1], col[2], 0.85 * alpha)
        ctx.fill()
    ph_x = wx + 66 + playhead * (n_wave * 12.1)
    ctx.set_source_rgba(AMBER[0], AMBER[1], AMBER[2], alpha)
    ctx.set_line_width(3.0)
    ctx.move_to(ph_x, wy + 136)
    ctx.line_to(ph_x, wy + 240)
    ctx.stroke()
    draw_text(ctx, "Click Waveform to Seek  •  01:14 / 05:40", wx + 66, wy + 144, size=15, color=TEXT, font=FONT_MONO, alpha=alpha)

    # Transport Bar
    ty = wy + 268
    draw_pill_button(ctx, wx + 42, ty, 150, 42, "|| Pause", AMBER, BG, None, font_size=17, alpha=alpha)
    draw_pill_button(ctx, wx + 206, ty, 118, 42, "<< -5s", CARD, CYAN, BORDER, font_size=17, alpha=alpha)
    draw_pill_button(ctx, wx + 336, ty, 118, 42, ">> +5s", CARD, CYAN, BORDER, font_size=17, alpha=alpha)
    draw_pill_button(ctx, wx + 474, ty, 240, 42, "A/B: Compare Original", CARD, CYAN, BORDER, font_size=16, alpha=alpha)
    draw_pill_button(ctx, wx + 734, ty, 200, 42, "Reset All 100%", CARD, CYAN, BORDER, font_size=16, alpha=alpha)

    # Mixer Panel
    mx, my, mw, mh = wx + 42, wy + 328, ww - 84, 510
    rounded_rect(ctx, mx, my, mw, mh, 14)
    ctx.set_source_rgba(CARD[0], CARD[1], CARD[2], alpha)
    ctx.fill_preserve()
    ctx.set_source_rgba(CYAN[0], CYAN[1], CYAN[2], 0.75 * alpha)
    ctx.set_line_width(2.0)
    ctx.stroke()
    draw_text(ctx, "Individual Instruments (Click Mute / Solo / Volume Bar or Scroll Wheel)", mx + 22, my + 34, size=18, color=CYAN, font=FONT_MONO, bold=True, alpha=alpha)

    mute_btn_center = (mx + 255, my + 82)
    bass_slider_target = (mx + 790, my + 82 + 2 * 74)

    for i, (sname, scol) in enumerate(STEMS):
        ry = my + 60 + i * 74
        is_muted = (i == 0 and vocals_muted)
        gain = bass_gain if i == 2 else 1.0
        selected = (i == 0 and lt < 2.2) or (i == 2 and lt >= 2.2)

        if selected:
            rounded_rect(ctx, mx + 14, ry - 6, mw - 28, 58, 10)
            ctx.set_source_rgba(CYAN[0], CYAN[1], CYAN[2], 0.08 * alpha)
            ctx.fill()

        marker = "❯" if selected else " "
        draw_text(ctx, f"{marker} {sname}", mx + 26, ry + 30, size=22, color=scol if not is_muted else MUTED, font=FONT_MONO, bold=True, alpha=alpha)

        # Mute button
        draw_pill_button(
            ctx,
            mx + 205,
            ry + 4,
            106,
            38,
            "MUTED" if is_muted else "Mute",
            RED if is_muted else PANEL,
            BG if is_muted else TEXT,
            None if is_muted else BORDER,
            font_size=16,
            alpha=alpha,
        )
        # Solo button
        draw_pill_button(ctx, mx + 324, ry + 4, 96, 38, "Solo", PANEL, CYAN, BORDER, font_size=16, alpha=alpha)

        # [-] Slider [+]
        draw_pill_button(ctx, mx + 444, ry + 4, 44, 38, "-", PANEL, CYAN, BORDER, font_size=18, alpha=alpha)
        sx, sw = mx + 502, 400
        rounded_rect(ctx, sx, ry + 13, sw, 20, 10)
        ctx.set_source_rgba(PANEL[0], PANEL[1], PANEL[2], alpha)
        ctx.fill()
        fill_w = sw * (gain / 2.0)
        bar_col = MUTED if is_muted else (AMBER if gain > 1.02 else CYAN)
        rounded_rect(ctx, sx, ry + 13, fill_w, 20, 10)
        ctx.set_source_rgba(bar_col[0], bar_col[1], bar_col[2], alpha)
        ctx.fill()
        # Slider thumb knob
        ctx.set_source_rgba(TEXT[0], TEXT[1], TEXT[2], alpha)
        ctx.arc(sx + fill_w, ry + 23, 12, 0, 2 * math.pi)
        ctx.fill()
        draw_pill_button(ctx, sx + sw + 14, ry + 4, 44, 38, "+", PANEL, CYAN, BORDER, font_size=18, alpha=alpha)

        # % and dB readout
        pct_i = int(round(gain * 100))
        db_val = 20.0 * math.log10(max(gain, 1e-4))
        draw_text(ctx, f"{pct_i:>3}%  {db_val:+4.1f} dB", sx + sw + 78, ry + 30, size=19, color=TEXT if not is_muted else MUTED, font=FONT_MONO, alpha=alpha)

        # Live VU peak meter
        vx = sx + sw + 265
        level = 0.0 if is_muted else (0.35 + 0.55 * abs(math.sin(t * (7.0 + i * 1.3) + i))) * min(gain, 1.3)
        n_seg = 18
        lit = int(clamp(level) * n_seg)
        for s in range(n_seg):
            seg_col = RED if s > 15 else (AMBER if s > 11 else GREEN)
            rounded_rect(ctx, vx + s * 14, ry + 12, 10, 22, 3)
            if s < lit:
                ctx.set_source_rgba(seg_col[0], seg_col[1], seg_col[2], alpha)
            else:
                ctx.set_source_rgba(BORDER[0], BORDER[1], BORDER[2], 0.35 * alpha)
            ctx.fill()

    # Bottom export button
    draw_pill_button(ctx, wx + 42, wy + 858, 175, 44, "← Options", CARD, CYAN, BORDER, font_size=17, alpha=alpha)
    draw_pill_button(ctx, wx + 236, wy + 858, 390, 44, "Export Stems / Custom Mix →", GREEN, BG, None, font_size=18, alpha=alpha)

    if not export_still:
        # Animated mouse cursor clicking Vocals Mute at 1.4s then dragging Bass slider at 2.8s!
        if lt < 1.8:
            p1 = ease_in_out_cubic(lt / 1.1)
            cx = (mx + 700) + (mute_btn_center[0] - (mx + 700)) * p1
            cy = (my + 260) + (mute_btn_center[1] - (my + 260)) * p1
            pulse = (1.0 - (lt - 1.35) / 0.35) if 1.35 <= lt <= 1.7 else 0.0
        else:
            p2 = ease_in_out_cubic((lt - 1.8) / 0.8)
            drag = clamp((lt - 2.8) / 0.45)
            target_x = mx + 702 + drag * 90.0
            cx = mute_btn_center[0] + (target_x - mute_btn_center[0]) * p2
            cy = mute_btn_center[1] + (bass_slider_target[1] - mute_btn_center[1]) * p2
            pulse = (1.0 - (lt - 2.75) / 0.25) if 2.75 <= lt <= 3.0 else 0.0
        draw_cursor(ctx, cx, cy, click_pulse=clamp(pulse))


def render_scene_5(ctx, t):
    """14.8 - 18.0s: Install one-liner, cross-platform support, and GitHub showcase finale."""
    lt = t - 14.8
    enter = ease_out_cubic(lt / 0.55)
    draw_glow(ctx, WIDTH / 2.0, HEIGHT / 2.0 - 40, 520, CYAN, 0.14 * enter)

    draw_text(ctx, "FRAY", WIDTH / 2.0, 240, size=104, color=TEXT, font=FONT_MONO, bold=True, align="center", alpha=enter)
    draw_text(ctx, "Single Binary  •  Pure Rust  •  GPL-3.0-or-later", WIDTH / 2.0, 304, size=26, color=CYAN, font=FONT_SANS, bold=True, align="center", alpha=enter)

    # Feature pills row
    pills = [
        ("Linux • macOS • Windows", CYAN),
        ("OpenVINO • CUDA • CoreML • DirectML", GREEN),
        ("FLAC • WAV 24/32f • MP3 320k", AMBER),
    ]
    px = 210
    for plabel, pcol in pills:
        draw_pill_button(ctx, px, 368, 480, 56, plabel, CARD, pcol, pcol, font_size=18, alpha=enter)
        px += 510

    # Copy-paste install command box
    bx, by, bw, bh = 230, 495, 1460, 150
    rounded_rect(ctx, bx, by, bw, bh, 16)
    ctx.set_source_rgba(PANEL[0], PANEL[1], PANEL[2], enter)
    ctx.fill_preserve()
    ctx.set_source_rgba(GREEN[0], GREEN[1], GREEN[2], enter)
    ctx.set_line_width(2.5)
    ctx.stroke()
    draw_text(ctx, "INSTALL IN ONE COMMAND", bx + 32, by + 42, size=17, color=GREEN, font=FONT_MONO, bold=True, alpha=enter)
    draw_text(ctx, "$ curl -fsSL https://raw.githubusercontent.com/Realdhiru/fray/main/install.sh | sh", bx + 32, by + 104, size=25, color=TEXT, font=FONT_MONO, bold=True, alpha=enter)

    draw_text(ctx, "github.com/Realdhiru/fray", WIDTH / 2.0, 770, size=38, color=CYAN, font=FONT_MONO, bold=True, align="center", alpha=enter)
    draw_text(ctx, "Also available via Nix Flake, Homebrew, and AUR", WIDTH / 2.0, 825, size=22, color=MUTED, font=FONT_SANS, align="center", alpha=enter)


def render_frame_surface(surface, t):
    ctx = cairo.Context(surface)
    draw_background(ctx, t)

    if t < 3.1:
        render_scene_1(ctx, t)
    if 2.9 <= t < 6.3:
        render_scene_2(ctx, t)
    if 6.1 <= t < 9.9:
        render_scene_3(ctx, t)
    if 9.7 <= t < 14.9:
        render_scene_4(ctx, t)
    if t >= 14.7:
        render_scene_5(ctx, t)


def main():
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        wav_path = tmp / "soundtrack.wav"
        print("Synthesizing synchronized multi-stem soundtrack...")
        generate_soundtrack(wav_path)

        # Render Hero Still PNG (Studio Mixer scene)
        still_surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, WIDTH, HEIGHT)
        still_ctx = cairo.Context(still_surface)
        draw_background(still_ctx, 12.8)
        render_scene_4(still_ctx, 12.8, export_still=True)
        still_png = ASSETS / "fray-mixer-still.png"
        still_surface.write_to_png(str(still_png))
        print(f"Saved {still_png}")

        # Stream 1080p 60fps BGRA frames directly to ffmpeg
        mp4_path = ASSETS / "fray-showcase.mp4"
        ffmpeg_cmd = [
            "ffmpeg",
            "-y",
            "-f", "rawvideo",
            "-vcodec", "rawvideo",
            "-pix_fmt", "bgra",
            "-s", f"{WIDTH}x{HEIGHT}",
            "-r", str(FPS),
            "-i", "-",
            "-i", str(wav_path),
            "-c:v", "libx264",
            "-preset", "medium",
            "-crf", "20",
            "-pix_fmt", "yuv420p",
            "-c:a", "aac",
            "-b:a", "192k",
            "-shortest",
            "-movflags", "+faststart",
            str(mp4_path),
        ]
        print(f"Rendering {TOTAL_FRAMES} frames ({DURATION}s @ {FPS}fps) -> {mp4_path}...")
        proc = subprocess.Popen(ffmpeg_cmd, stdin=subprocess.PIPE)
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, WIDTH, HEIGHT)

        for frame_idx in range(TOTAL_FRAMES):
            t = frame_idx / float(FPS)
            render_frame_surface(surface, t)
            surface.flush()
            proc.stdin.write(surface.get_data())

        proc.stdin.close()
        ret = proc.wait()
        if ret != 0:
            raise RuntimeError(f"ffmpeg MP4 render failed with code {ret}")
        print(f"Saved {mp4_path} ({mp4_path.stat().st_size / (1024*1024):.2f} MB)")

        # Generate crisp two-pass optimized GitHub README GIF (854x480 @ 15fps, <8MB for fast GitHub rendering)
        gif_path = ASSETS / "fray-demo.gif"
        palette_path = tmp / "palette.png"
        subprocess.run(
            [
                "ffmpeg", "-y", "-i", str(mp4_path),
                "-vf", "fps=15,scale=854:-1:flags=lanczos,palettegen=max_colors=128:stats_mode=diff",
                str(palette_path),
            ],
            check=True,
        )
        subprocess.run(
            [
                "ffmpeg", "-y", "-i", str(mp4_path), "-i", str(palette_path),
                "-lavfi", "fps=15,scale=854:-1:flags=lanczos[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=3",
                str(gif_path),
            ],
            check=True,
        )
        print(f"Saved {gif_path} ({gif_path.stat().st_size / (1024*1024):.2f} MB)")


if __name__ == "__main__":
    main()
