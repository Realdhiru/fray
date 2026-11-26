//! Preview / Live Mixer screen: multitrack mixer, stem gain/mute/solo,
//! A/B reference toggle, waveform seek, and karaoke backing harmony blend slider.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::playback::{AudioPlayer, MixerTrack};

use crate::theme::Theme;
use crate::widgets::meter::LevelMeter;
use crate::widgets::waveform::WaveformWidget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewAction {
    None,
    ProceedToSave,
    Rerun,
    Back,
}

pub struct PreviewScreen {
    pub stems: Vec<MixerTrack>,
    pub original_track: Option<MixerTrack>,
    pub player: Option<AudioPlayer>,
    pub selected_track: usize,
    pub original_peaks: Vec<f32>,
    pub sample_rate: u32,
    pub backing_vocal_gain_db: f32,
    pub invert_blend: f32,
    pub loop_points: Option<(f64, f64)>,
}

impl PreviewScreen {
    pub fn new(
        stems: Vec<MixerTrack>,
        original_track: Option<MixerTrack>,
        sample_rate: u32,
        player: Option<AudioPlayer>,
    ) -> Self {
        let mut original_peaks = Vec::new();
        if let Some(ref orig) = original_track {
            if !orig.samples.is_empty() && !orig.samples[0].is_empty() {
                let ch0 = &orig.samples[0];
                let step = (ch0.len() / 500).max(1);
                for chunk in ch0.chunks(step) {
                    let max_val = chunk.iter().fold(0.0f32, |acc, &x| acc.max(x.abs()));
                    original_peaks.push(max_val);
                }
            }
        }

        Self {
            stems,
            original_track,
            player,
            selected_track: 0,
            original_peaks,
            sample_rate,
            backing_vocal_gain_db: 0.0,
            invert_blend: 0.0,
            loop_points: None,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> PreviewAction {
        match key.code {
            KeyCode::Char(' ') => {
                if let Some(ref player) = self.player {
                    player.toggle_play();
                }
            }
            KeyCode::Left | KeyCode::Char('h') => {
                if let Some(ref player) = self.player {
                    let st = player.state();
                    let (cur_frame, sr) = {
                        let lock = st.read();
                        (lock.playhead_frame, lock.sample_rate)
                    };
                    let cur_secs = cur_frame as f64 / sr as f64;
                    player.seek_to_seconds((cur_secs - 5.0).max(0.0));
                }
            }
            KeyCode::Right | KeyCode::Char('l') => {
                if let Some(ref player) = self.player {
                    let st = player.state();
                    let (cur_frame, sr) = {
                        let lock = st.read();
                        (lock.playhead_frame, lock.sample_rate)
                    };
                    let cur_secs = cur_frame as f64 / sr as f64;
                    player.seek_to_seconds(cur_secs + 5.0);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected_track > 0 {
                    self.selected_track -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selected_track + 1 < self.stems.len() {
                    self.selected_track += 1;
                }
            }
            KeyCode::Char('m') => {
                if let Some(ref player) = self.player {
                    player.toggle_stem_mute(self.selected_track);
                }
            }
            KeyCode::Char('s') => {
                if let Some(ref player) = self.player {
                    player.toggle_stem_solo(self.selected_track);
                }
            }
            KeyCode::Char('+') | KeyCode::Char('=') | KeyCode::Char(']') => {
                if let Some(ref player) = self.player {
                    let current_gain = {
                        let lock = player.state();
                        let state = lock.read();
                        state.tracks.get(self.selected_track).map(|t| t.gain).unwrap_or(1.0)
                    };
                    player.set_stem_gain(self.selected_track, (current_gain * 1.122).min(2.0));
                }
            }
            KeyCode::Char('-') | KeyCode::Char('_') | KeyCode::Char('[') => {
                if let Some(ref player) = self.player {
                    let current_gain = {
                        let lock = player.state();
                        let state = lock.read();
                        state.tracks.get(self.selected_track).map(|t| t.gain).unwrap_or(1.0)
                    };
                    player.set_stem_gain(self.selected_track, (current_gain * 0.891).max(0.0));
                }
            }
            KeyCode::Char('a') => {
                if let Some(ref player) = self.player {
                    player.toggle_ab();
                }
            }
            KeyCode::Char('v') => {
                self.backing_vocal_gain_db = (self.backing_vocal_gain_db - 1.5).max(-24.0);
                if let Some(ref player) = self.player {
                    let lock = player.state();
                    let tracks_len = lock.read().tracks.len();
                    for i in 0..tracks_len {
                        let is_backing = {
                            let r = lock.read();
                            r.tracks[i].name.contains("backing")
                        };
                        if is_backing {
                            let lin = 10.0f32.powf(self.backing_vocal_gain_db / 20.0);
                            player.set_stem_gain(i, lin);
                        }
                    }
                }
            }
            KeyCode::Char('b') => {
                self.backing_vocal_gain_db = (self.backing_vocal_gain_db + 1.5).min(6.0);
                if let Some(ref player) = self.player {
                    let lock = player.state();
                    let tracks_len = lock.read().tracks.len();
                    for i in 0..tracks_len {
                        let is_backing = {
                            let r = lock.read();
                            r.tracks[i].name.contains("backing")
                        };
                        if is_backing {
                            let lin = 10.0f32.powf(self.backing_vocal_gain_db / 20.0);
                            player.set_stem_gain(i, lin);
                        }
                    }
                }
            }
            KeyCode::Char('g') => {
                self.invert_blend = (self.invert_blend - 0.1).max(0.0);
            }
            KeyCode::Char('x') => {
                self.invert_blend = (self.invert_blend + 0.1).min(1.0);
            }
            KeyCode::Char('r') => {
                return PreviewAction::Rerun;
            }
            KeyCode::Enter => {
                return PreviewAction::ProceedToSave;
            }
            KeyCode::Esc => {
                return PreviewAction::Back;
            }
            _ => {}
        }

        PreviewAction::None
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme, tick: usize) {
        // Responsively center and clamp width
        let content_width = if area.width > 116 {
            104
        } else if area.width > 90 {
            area.width.saturating_sub(6)
        } else {
            area.width
        };

        let h_offset = (area.width.saturating_sub(content_width)) / 2;
        let content_area = Rect::new(area.x + h_offset, area.y, content_width, area.height);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Header
                Constraint::Length(6), // Waveform visualizer & seekbar
                Constraint::Min(8),    // Stem track list & level meters
                Constraint::Length(3), // Playback & Mixer status
                Constraint::Length(3), // Footer keybinds
            ])
            .split(content_area);

        // Header & Playback state
        let (is_playing, is_ab, cur_frame, total_frames, sample_rate) = if let Some(ref p) = self.player {
            let lock = p.state();
            let state = lock.read();
            (state.is_playing, state.a_b_listen_original, state.playhead_frame, state.total_frames, state.sample_rate)
        } else {
            (false, false, 0, 1, self.sample_rate)
        };

        let play_icon = if is_playing {
            let spectrum_chars = [' ', '▂', '▃', '▄', '▅', '▆', '▇', '█', '▇', '▆', '▅', '▄', '▃'];
            let mut anim = String::with_capacity(8);
            for i in 0..6 {
                let idx = (tick / 2 + i * 2) % spectrum_chars.len();
                anim.push(spectrum_chars[idx]);
            }
            format!("▶ PLAYING [ {} ]", anim)
        } else {
            "❚❚ PAUSED".to_string()
        };
        let ab_mode = if is_ab { " [A/B: ORIGINAL]" } else { " [A/B: STEM MIX]" };

        let header_str = format!("PREVIEW & MIXER // Status: {} {}", play_icon, ab_mode);
        let header_p = Paragraph::new(header_str).style(theme.header());
        header_p.render(chunks[0], buf);

        // Waveform Visualizer
        let cur_time = cur_frame as f64 / sample_rate.max(1) as f64;
        let total_time = total_frames as f64 / sample_rate.max(1) as f64;
        let frac = if total_time > 0.0 { cur_time / total_time } else { 0.0 };

        let time_label = format!(
            " Time: {:02}:{:02} / {:02}:{:02} ",
            (cur_time as u64) / 60,
            (cur_time as u64) % 60,
            (total_time as u64) / 60,
            (total_time as u64) % 60
        );

        let wave_widget = WaveformWidget::new(&self.original_peaks, theme)
            .cursor(Some(frac))
            .loop_region(self.loop_points)
            .label(Some(&time_label));
        wave_widget.render(chunks[1], buf);

        // Track mixer list
        let mixer_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" Multitrack Stems Mixer ");

        let mixer_inner = mixer_block.inner(chunks[2]);
        mixer_block.render(chunks[2], buf);

        let track_count = self.stems.len();
        if track_count > 0 {
            let row_height = 2.max(mixer_inner.height / track_count as u16);
            for (i, track) in self.stems.iter().enumerate() {
                if (i as u16) * row_height >= mixer_inner.height {
                    break;
                }
                let track_area = Rect::new(
                    mixer_inner.x,
                    mixer_inner.y + (i as u16) * row_height,
                    mixer_inner.width,
                    row_height,
                );

                let is_sel = i == self.selected_track;
                let (gain, muted, solo, peak) = if let Some(ref p) = self.player {
                    let lock = p.state();
                    let st = lock.read();
                    if let Some(t) = st.tracks.get(i) {
                        (t.gain, t.muted, t.solo, t.current_peak)
                    } else {
                        (1.0, false, false, 0.0)
                    }
                } else {
                    (track.gain, track.muted, track.solo, track.current_peak)
                };

                let gain_db = if gain > 0.0001 { 20.0 * gain.log10() } else { -60.0 };
                let peak_db = if peak > 0.00001 { 20.0 * peak.log10() } else { -60.0 };

                let sel_indicator = if is_sel { ">" } else { " " };
                let mute_badge = if muted { "[M]" } else { "[ ]" };
                let solo_badge = if solo { "[S]" } else { "[ ]" };

                let track_label = format!(
                    "{} {:<16} {} {} {:+4.1} dB",
                    sel_indicator, track.name, mute_badge, solo_badge, gain_db
                );

                let meter = LevelMeter::new(&track_label, peak_db, theme);
                meter.render(track_area, buf);
            }
        }

        // Live Controls Status Bar
        let mut controls_text = Vec::new();
        if self.stems.iter().any(|s| s.name.contains("backing")) {
            controls_text.push(format!("Karaoke Harmonies: {:+4.1} dB ([v] / [b])", self.backing_vocal_gain_db));
        }
        if self.stems.iter().any(|s| s.name == "instrumental") {
            let dedicated_pct = ((1.0 - self.invert_blend) * 100.0).round() as u32;
            let invert_pct = (self.invert_blend * 100.0).round() as u32;
            controls_text.push(format!("Instrumental: {}% Ded / {}% Inv ([g] / [x])", dedicated_pct, invert_pct));
        }

        let ctrl_str = if controls_text.is_empty() {
            "Real-time DSP mix active. Adjust track gains, solo vocals or mute drums.".to_string()
        } else {
            controls_text.join("  |  ")
        };

        let ctrl_p = Paragraph::new(ctrl_str).style(theme.subheader());
        ctrl_p.render(chunks[3], buf);

        // Footer
        let footer_text = "[Space] Play/Pause | [Left/Right] Seek +/-5s | [Up/Down] Track | [m] Mute | [s] Solo | [+/-] Gain | [a] A/B | [r] Re-run | [Enter] SAVE";
        let footer_p = Paragraph::new(footer_text).style(theme.dim());
        footer_p.render(chunks[4], buf);
    }
}
