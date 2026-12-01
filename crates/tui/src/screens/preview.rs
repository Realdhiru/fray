//! Preview / Studio Mixer screen: individual instrument control with mouse-clickable
//! Mute, Solo, Volume Sliders (0-200%), clickable Waveform Seekbar, and Transport buttons.

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::playback::{AudioPlayer, MixerTrack};

use crate::theme::Theme;
use crate::widgets::ui::{draw_button, rect_contains, HitMap};
use crate::widgets::waveform::WaveformWidget;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewAction {
    None,
    ProceedToSave,
    Rerun,
    Back,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MixerHit {
    PlayPause,
    SeekBack,
    SeekForward,
    ResetMix,
    ToggleAB,
    Waveform(Rect),
    TrackSelect(usize),
    TrackMute(usize),
    TrackSolo(usize),
    TrackVolDown(usize),
    TrackVolUp(usize),
    TrackSlider(usize, Rect),
    BackOptions,
    GoSave,
}

pub struct PreviewScreen {
    pub stems: Vec<MixerTrack>,
    pub original_track: Option<MixerTrack>,
    pub player: Option<AudioPlayer>,
    pub selected_track: usize,
    pub original_peaks: Vec<f32>,
    pub sample_rate: u32,
    pub loop_points: Option<(f64, f64)>,
    pub hover_pos: Option<(u16, u16)>,
    hits: HitMap<MixerHit>,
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
            loop_points: None,
            hover_pos: None,
            hits: HitMap::new(),
        }
    }

    /// Snapshot live mixer gains, mutes, and solos into owned MixerTracks (for exporting Custom Mix).
    pub fn snapshot_tracks(&self) -> Vec<MixerTrack> {
        if let Some(ref player) = self.player {
            let lock = player.state();
            let state = lock.read();
            return state.tracks.clone();
        }
        self.stems.clone()
    }

    fn adjust_gain(&self, track_idx: usize, delta_lin: f32) {
        if let Some(ref player) = self.player {
            let current = {
                let lock = player.state();
                let state = lock.read();
                state.tracks.get(track_idx).map(|t| t.gain).unwrap_or(1.0)
            };
            let next = (current + delta_lin).clamp(0.0, 2.0);
            player.set_stem_gain(track_idx, next);
        }
    }

    fn set_gain_from_slider(&self, track_idx: usize, slider_rect: Rect, click_col: u16) {
        if slider_rect.width <= 1 {
            return;
        }
        let rel = click_col.saturating_sub(slider_rect.x) as f32;
        let frac = (rel / (slider_rect.width - 1) as f32).clamp(0.0, 1.0);
        // Map slider 0..1 linearly to 0%..200% (0.0 .. 2.0 gain)
        let gain = (frac * 2.0).clamp(0.0, 2.0);
        if let Some(ref player) = self.player {
            player.set_stem_gain(track_idx, gain);
        }
    }

    fn seek_from_waveform(&self, wave_rect: Rect, click_col: u16) {
        if wave_rect.width <= 1 {
            return;
        }
        let rel = click_col.saturating_sub(wave_rect.x) as f64;
        let ratio = (rel / (wave_rect.width - 1) as f64).clamp(0.0, 1.0);
        if let Some(ref player) = self.player {
            player.seek_to_ratio(ratio);
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> PreviewAction {
        match key.code {
            KeyCode::Char(' ') => {
                if let Some(ref player) = self.player {
                    player.toggle_play();
                }
            }
            KeyCode::Up => {
                if self.selected_track > 0 {
                    self.selected_track -= 1;
                }
            }
            KeyCode::Down => {
                if self.selected_track + 1 < self.stems.len() {
                    self.selected_track += 1;
                }
            }
            KeyCode::Left => {
                self.adjust_gain(self.selected_track, -0.10);
            }
            KeyCode::Right => {
                self.adjust_gain(self.selected_track, 0.10);
            }
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.adjust_gain(self.selected_track, 0.10);
            }
            KeyCode::Char('-') | KeyCode::Char('_') => {
                self.adjust_gain(self.selected_track, -0.10);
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

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> PreviewAction {
        self.hover_pos = Some((mouse.column, mouse.row));

        match mouse.kind {
            MouseEventKind::ScrollUp => {
                if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                    if let Some(idx) = hit_track_index(&hit) {
                        self.selected_track = idx;
                        self.adjust_gain(idx, 0.05);
                    }
                }
            }
            MouseEventKind::ScrollDown => {
                if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                    if let Some(idx) = hit_track_index(&hit) {
                        self.selected_track = idx;
                        self.adjust_gain(idx, -0.05);
                    }
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                    match hit {
                        MixerHit::PlayPause => {
                            if let Some(ref player) = self.player {
                                player.toggle_play();
                            }
                        }
                        MixerHit::SeekBack => {
                            if let Some(ref player) = self.player {
                                let (cur, sr) = {
                                    let lock = player.state();
                                    let st = lock.read();
                                    (st.playhead_frame, st.sample_rate)
                                };
                                let secs = cur as f64 / sr.max(1) as f64;
                                player.seek_to_seconds((secs - 5.0).max(0.0));
                            }
                        }
                        MixerHit::SeekForward => {
                            if let Some(ref player) = self.player {
                                let (cur, sr) = {
                                    let lock = player.state();
                                    let st = lock.read();
                                    (st.playhead_frame, st.sample_rate)
                                };
                                let secs = cur as f64 / sr.max(1) as f64;
                                player.seek_to_seconds(secs + 5.0);
                            }
                        }
                        MixerHit::ResetMix => {
                            if let Some(ref player) = self.player {
                                player.reset_all_tracks();
                            }
                        }
                        MixerHit::ToggleAB => {
                            if let Some(ref player) = self.player {
                                player.toggle_ab();
                            }
                        }
                        MixerHit::Waveform(rect) => {
                            self.seek_from_waveform(rect, mouse.column);
                        }
                        MixerHit::TrackSelect(idx) => {
                            self.selected_track = idx;
                        }
                        MixerHit::TrackMute(idx) => {
                            self.selected_track = idx;
                            if let Some(ref player) = self.player {
                                player.toggle_stem_mute(idx);
                            }
                        }
                        MixerHit::TrackSolo(idx) => {
                            self.selected_track = idx;
                            if let Some(ref player) = self.player {
                                player.toggle_stem_solo(idx);
                            }
                        }
                        MixerHit::TrackVolDown(idx) => {
                            self.selected_track = idx;
                            self.adjust_gain(idx, -0.10);
                        }
                        MixerHit::TrackVolUp(idx) => {
                            self.selected_track = idx;
                            self.adjust_gain(idx, 0.10);
                        }
                        MixerHit::TrackSlider(idx, rect) => {
                            self.selected_track = idx;
                            self.set_gain_from_slider(idx, rect, mouse.column);
                        }
                        MixerHit::BackOptions => return PreviewAction::Back,
                        MixerHit::GoSave => return PreviewAction::ProceedToSave,
                    }
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                    match hit {
                        MixerHit::TrackSlider(idx, rect) => {
                            self.selected_track = idx;
                            self.set_gain_from_slider(idx, rect, mouse.column);
                        }
                        MixerHit::Waveform(rect) => {
                            self.seek_from_waveform(rect, mouse.column);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }

        PreviewAction::None
    }

    fn is_hovered(&self, rect: Rect) -> bool {
        self.hover_pos
            .map(|(c, r)| rect_contains(rect, c, r))
            .unwrap_or(false)
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme, tick: usize) {
        self.hits.clear();

        let content_width = if area.width > 124 {
            114
        } else if area.width > 94 {
            area.width.saturating_sub(4)
        } else {
            area.width
        };

        let h_offset = (area.width.saturating_sub(content_width)) / 2;
        let content_area = Rect::new(area.x + h_offset, area.y, content_width, area.height);

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2), // Header & Status
                Constraint::Length(5), // Clickable Waveform Seekbar
                Constraint::Length(2), // Clickable Transport Bar
                Constraint::Min(10),   // Individual Instrument Channels
                Constraint::Length(2), // Bottom Action Buttons
                Constraint::Length(2), // Footer hint
            ])
            .split(content_area);

        let (is_playing, is_ab, cur_frame, total_frames, sample_rate) = if let Some(ref p) = self.player {
            let lock = p.state();
            let state = lock.read();
            (
                state.is_playing,
                state.a_b_listen_original,
                state.playhead_frame,
                state.total_frames,
                state.sample_rate,
            )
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
        let ab_mode = if is_ab {
            "Comparing: ORIGINAL TRACK"
        } else {
            "Listening: YOUR CUSTOM STEM MIX"
        };

        Paragraph::new(format!("STUDIO MIXER // {}  │  {}", play_icon, ab_mode))
            .style(theme.header())
            .render(chunks[0], buf);

        // 1. Clickable Waveform Seekbar
        let cur_time = cur_frame as f64 / sample_rate.max(1) as f64;
        let total_time = total_frames as f64 / sample_rate.max(1) as f64;
        let frac = if total_time > 0.0 {
            cur_time / total_time
        } else {
            0.0
        };
        let time_label = format!(
            " Click Waveform to Seek  •  {:02}:{:02} / {:02}:{:02} ",
            (cur_time as u64) / 60,
            (cur_time as u64) % 60,
            (total_time as u64) / 60,
            (total_time as u64) % 60
        );
        WaveformWidget::new(&self.original_peaks, theme)
            .cursor(Some(frac))
            .loop_region(self.loop_points)
            .label(Some(&time_label))
            .render(chunks[1], buf);
        self.hits.push(chunks[1], MixerHit::Waveform(chunks[1]));

        // 2. Clickable Transport Bar
        let tr = chunks[2];
        let tr_max = tr.x + tr.width;
        let mut tx = tr.x + 1;

        let play_lbl = if is_playing { "❚❚ Pause" } else { "▶ Play" };
        let r_play = draw_button(
            buf,
            tx,
            tr.y,
            tr_max,
            play_lbl,
            theme.button(is_playing, !is_playing, self.is_hovered(Rect::new(tx, tr.y, 10, 1))),
        );
        self.hits.push(r_play, MixerHit::PlayPause);
        tx = r_play.x + r_play.width + 1;

        let r_rew = draw_button(
            buf,
            tx,
            tr.y,
            tr_max,
            "⏪ -5s",
            theme.button(false, false, self.is_hovered(Rect::new(tx, tr.y, 8, 1))),
        );
        self.hits.push(r_rew, MixerHit::SeekBack);
        tx = r_rew.x + r_rew.width + 1;

        let r_fwd = draw_button(
            buf,
            tx,
            tr.y,
            tr_max,
            "⏩ +5s",
            theme.button(false, false, self.is_hovered(Rect::new(tx, tr.y, 8, 1))),
        );
        self.hits.push(r_fwd, MixerHit::SeekForward);
        tx = r_fwd.x + r_fwd.width + 2;

        let ab_lbl = if is_ab {
            "A/B: Original (ON)"
        } else {
            "A/B: Compare Original"
        };
        let r_ab = draw_button(
            buf,
            tx,
            tr.y,
            tr_max,
            ab_lbl,
            theme.button(is_ab, false, self.is_hovered(Rect::new(tx, tr.y, ab_lbl.len() as u16 + 2, 1))),
        );
        self.hits.push(r_ab, MixerHit::ToggleAB);
        tx = r_ab.x + r_ab.width + 2;

        let r_reset = draw_button(
            buf,
            tx,
            tr.y,
            tr_max,
            "↺ Reset All 100%",
            theme.button(false, false, self.is_hovered(Rect::new(tx, tr.y, 17, 1))),
        );
        self.hits.push(r_reset, MixerHit::ResetMix);

        // 3. Individual Instrument Stems Mixer
        let mixer_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" Individual Instruments (Click Mute / Solo / Volume Bar or Scroll Wheel) ");
        let inner = mixer_block.inner(chunks[3]);
        mixer_block.render(chunks[3], buf);

        let track_count = self.stems.len();
        if track_count > 0 && inner.height > 0 {
            let row_h = (inner.height / track_count as u16).max(2);
            for (i, track) in self.stems.iter().enumerate() {
                let y = inner.y + (i as u16) * row_h;
                if y >= inner.y + inner.height {
                    break;
                }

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

                let row_rect = Rect::new(inner.x, y, inner.width, row_h);
                self.hits.push(row_rect, MixerHit::TrackSelect(i));

                let mut cx = inner.x + 1;
                let max_c = inner.x + inner.width;

                // Track Name
                let marker = if is_sel { "❯" } else { " " };
                let nice_name = capitalize_stem(&track.name);
                let name_style = if is_sel {
                    theme.header()
                } else {
                    theme.text()
                };
                buf.set_string(cx, y, format!("{} {:<9}", marker, nice_name), name_style);
                cx += 12;

                // [ Mute ] button
                let mute_lbl = if muted { "MUTED" } else { "Mute" };
                let r_mute = draw_button(
                    buf,
                    cx,
                    y,
                    max_c,
                    mute_lbl,
                    theme.button_danger(muted, self.is_hovered(Rect::new(cx, y, 7, 1))),
                );
                self.hits.push(r_mute, MixerHit::TrackMute(i));
                cx = r_mute.x + r_mute.width + 1;

                // [ Solo ] button
                let solo_lbl = if solo { "SOLO" } else { "Solo" };
                let r_solo = draw_button(
                    buf,
                    cx,
                    y,
                    max_c,
                    solo_lbl,
                    theme.button(solo, false, self.is_hovered(Rect::new(cx, y, 6, 1))),
                );
                self.hits.push(r_solo, MixerHit::TrackSolo(i));
                cx = r_solo.x + r_solo.width + 2;

                // [-] button
                let r_down = draw_button(
                    buf,
                    cx,
                    y,
                    max_c,
                    "-",
                    theme.button(false, false, self.is_hovered(Rect::new(cx, y, 3, 1))),
                );
                self.hits.push(r_down, MixerHit::TrackVolDown(i));
                cx = r_down.x + r_down.width + 1;

                // Interactive Volume Bar [0% .. 200%]
                let slider_w = 24u16.min(max_c.saturating_sub(cx + 26)).max(8);
                let slider_rect = Rect::new(cx, y, slider_w, 1);
                let fill_ratio = (gain / 2.0).clamp(0.0, 1.0);
                let filled = ((fill_ratio * slider_w as f32).round() as u16).min(slider_w);

                let bar_str: String = (0..slider_w)
                    .map(|k| if k < filled { '█' } else { '░' })
                    .collect();
                let bar_style = if muted {
                    theme.dim()
                } else if gain > 1.01 {
                    theme.warning()
                } else {
                    theme.progress_bar()
                };
                buf.set_string(cx, y, bar_str, bar_style);
                self.hits.push(slider_rect, MixerHit::TrackSlider(i, slider_rect));
                cx += slider_w + 1;

                // [+] button
                let r_up = draw_button(
                    buf,
                    cx,
                    y,
                    max_c,
                    "+",
                    theme.button(false, false, self.is_hovered(Rect::new(cx, y, 3, 1))),
                );
                self.hits.push(r_up, MixerHit::TrackVolUp(i));
                cx = r_up.x + r_up.width + 1;

                // Percentage readout + live VU peak bar
                let pct = (gain * 100.0).round() as u32;
                let db_str = if gain <= 0.001 {
                    "-inf dB".to_string()
                } else {
                    format!("{:+4.1}dB", 20.0 * gain.log10())
                };
                buf.set_string(cx, y, format!("{:>3}% {}", pct, db_str), theme.text());
                cx += 13;

                // Compact live peak meter
                if cx + 6 < max_c {
                    let vu_chars = ((peak.clamp(0.0, 1.0) * 8.0).round() as usize).min(8);
                    let vu_bar = format!("{}{}", "▮".repeat(vu_chars), "·".repeat(8 - vu_chars));
                    let vu_style = if peak > 0.9 {
                        theme.meter_clip()
                    } else if peak > 0.5 {
                        theme.meter_warning()
                    } else {
                        theme.meter_safe()
                    };
                    Paragraph::new(Line::from(Span::styled(vu_bar, vu_style)))
                        .render(Rect::new(cx, y, max_c - cx, 1), buf);
                }
            }
        }

        // 4. Bottom Action Row
        let act = chunks[4];
        let act_max = act.x + act.width;
        let mut bx = act.x + 1;

        let r_back = draw_button(
            buf,
            bx,
            act.y,
            act_max,
            "← Options",
            theme.button(false, false, self.is_hovered(Rect::new(bx, act.y, 11, 1))),
        );
        self.hits.push(r_back, MixerHit::BackOptions);
        bx = r_back.x + r_back.width + 2;

        let save_lbl = "💾 Export Stems / Custom Mix →";
        let r_save = draw_button(
            buf,
            bx,
            act.y,
            act_max,
            save_lbl,
            theme.button(false, true, self.is_hovered(Rect::new(bx, act.y, save_lbl.chars().count() as u16 + 2, 1))),
        );
        self.hits.push(r_save, MixerHit::GoSave);

        Paragraph::new(
            " Click Mute / Solo / Sliders / Waveform  •  Scroll wheel changes volume  •  [Space] Play  •  [Enter] Export",
        )
        .style(theme.dim())
        .render(chunks[5], buf);
    }
}

fn hit_track_index(hit: &MixerHit) -> Option<usize> {
    match hit {
        MixerHit::TrackSelect(i)
        | MixerHit::TrackMute(i)
        | MixerHit::TrackSolo(i)
        | MixerHit::TrackVolDown(i)
        | MixerHit::TrackVolUp(i)
        | MixerHit::TrackSlider(i, _) => Some(*i),
        _ => None,
    }
}

fn capitalize_stem(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}
