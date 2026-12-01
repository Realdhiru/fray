//! Options screen: separator engine, overlap quality, hardware device, and trial excerpt,
//! with mouse-clickable buttons & rows (no mode presets).

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::MediaProbe;
use fray_core::engine::memory::{compute_budget, InferenceBudget, QualityPreset};
use fray_core::engine::provider::{detect_hardware, ExecutionProvider, HardwareProfile};
use fray_core::models::registry::ModelRegistry;

use crate::theme::Theme;
use crate::widgets::ui::{draw_button, rect_contains, HitMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingRow {
    Engine,
    Preset,
    Provider,
    TrialRun,
    RemuxVideo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionsAction {
    None,
    StartRun {
        model_id: String,
        preset: QualityPreset,
        provider: ExecutionProvider,
        trial_run: bool,
        remux_video: bool,
    },
    Back,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OptionsHit {
    Row(SettingRow),
    Prev(SettingRow),
    Next(SettingRow),
    Back,
    Start,
}

pub struct OptionsScreen {
    pub probe: MediaProbe,
    pub hw_profile: HardwareProfile,
    pub budget: InferenceBudget,
    pub selected_row: SettingRow,
    pub available_models: Vec<(String, String, Vec<String>)>,
    pub model_idx: usize,
    pub preset: QualityPreset,
    pub provider: ExecutionProvider,
    pub trial_run: bool,
    pub remux_video: bool,
    pub auto_preset: QualityPreset,
    pub hover_pos: Option<(u16, u16)>,
    hits: HitMap<OptionsHit>,
}

impl OptionsScreen {
    pub fn new(probe: MediaProbe, initial_model_id: Option<&str>) -> Self {
        let hw_profile = detect_hardware();
        let budget = compute_budget(&hw_profile, true);
        let auto_preset = budget.recommended_preset;
        let is_video = probe.is_video_container;

        let registry = ModelRegistry::load_local();
        let available_models: Vec<(String, String, Vec<String>)> = registry
            .models
            .iter()
            .map(|m| (m.id.clone(), m.name.clone(), m.stems.clone()))
            .collect();

        let model_idx = initial_model_id
            .and_then(|id| available_models.iter().position(|m| m.0 == id))
            .unwrap_or(0);

        Self {
            probe,
            hw_profile: hw_profile.clone(),
            budget,
            selected_row: SettingRow::Engine,
            available_models,
            model_idx,
            preset: auto_preset,
            provider: hw_profile.recommended_provider,
            trial_run: false,
            remux_video: is_video,
            auto_preset,
            hover_pos: None,
            hits: HitMap::new(),
        }
    }

    pub fn selected_model_id(&self) -> String {
        self.available_models
            .get(self.model_idx)
            .map(|m| m.0.clone())
            .unwrap_or_else(|| "htdemucs-6s".to_string())
    }

    pub fn selected_model_name(&self) -> &str {
        self.available_models
            .get(self.model_idx)
            .map(|m| m.1.as_str())
            .unwrap_or("HTDemucs 6-Stem")
    }

    pub fn selected_model_stems(&self) -> &[String] {
        self.available_models
            .get(self.model_idx)
            .map(|m| m.2.as_slice())
            .unwrap_or(&[])
    }

    fn emit_start(&self) -> OptionsAction {
        OptionsAction::StartRun {
            model_id: self.selected_model_id(),
            preset: self.preset,
            provider: self.provider,
            trial_run: self.trial_run,
            remux_video: self.remux_video,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> OptionsAction {
        match key.code {
            KeyCode::Up => {
                self.selected_row = match self.selected_row {
                    SettingRow::Engine => SettingRow::RemuxVideo,
                    SettingRow::Preset => SettingRow::Engine,
                    SettingRow::Provider => SettingRow::Preset,
                    SettingRow::TrialRun => SettingRow::Provider,
                    SettingRow::RemuxVideo => SettingRow::TrialRun,
                };
            }
            KeyCode::Down | KeyCode::Tab => {
                self.selected_row = match self.selected_row {
                    SettingRow::Engine => SettingRow::Preset,
                    SettingRow::Preset => SettingRow::Provider,
                    SettingRow::Provider => SettingRow::TrialRun,
                    SettingRow::TrialRun => SettingRow::RemuxVideo,
                    SettingRow::RemuxVideo => SettingRow::Engine,
                };
            }
            KeyCode::Left => {
                self.cycle_prev(self.selected_row);
            }
            KeyCode::Right | KeyCode::Char(' ') => {
                self.cycle_next(self.selected_row);
            }
            KeyCode::Enter => {
                return self.emit_start();
            }
            KeyCode::Esc => {
                return OptionsAction::Back;
            }
            _ => {}
        }
        OptionsAction::None
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> OptionsAction {
        self.hover_pos = Some((mouse.column, mouse.row));
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                match hit {
                    OptionsHit::Row(row) => {
                        self.selected_row = row;
                        if matches!(row, SettingRow::TrialRun | SettingRow::RemuxVideo) {
                            self.cycle_next(row);
                        }
                    }
                    OptionsHit::Prev(row) => {
                        self.selected_row = row;
                        self.cycle_prev(row);
                    }
                    OptionsHit::Next(row) => {
                        self.selected_row = row;
                        self.cycle_next(row);
                    }
                    OptionsHit::Back => return OptionsAction::Back,
                    OptionsHit::Start => return self.emit_start(),
                }
            }
        }
        OptionsAction::None
    }

    fn cycle_next(&mut self, row: SettingRow) {
        match row {
            SettingRow::Engine => {
                if !self.available_models.is_empty() {
                    self.model_idx = (self.model_idx + 1) % self.available_models.len();
                }
            }
            SettingRow::Preset => {
                self.preset = match self.preset {
                    QualityPreset::Fast => QualityPreset::Balanced,
                    QualityPreset::Balanced => QualityPreset::Studio,
                    QualityPreset::Studio => QualityPreset::Fast,
                };
            }
            SettingRow::Provider => {
                let providers = [
                    ExecutionProvider::Cpu,
                    ExecutionProvider::OpenVino,
                    ExecutionProvider::Cuda,
                    ExecutionProvider::Migraphx,
                    ExecutionProvider::CoreMl,
                    ExecutionProvider::DirectMl,
                ];
                let idx = providers.iter().position(|p| *p == self.provider).unwrap_or(0);
                self.provider = providers[(idx + 1) % providers.len()];
            }
            SettingRow::TrialRun => {
                self.trial_run = !self.trial_run;
            }
            SettingRow::RemuxVideo => {
                if self.probe.is_video_container {
                    self.remux_video = !self.remux_video;
                }
            }
        }
    }

    fn cycle_prev(&mut self, row: SettingRow) {
        match row {
            SettingRow::Engine => {
                if !self.available_models.is_empty() {
                    self.model_idx = if self.model_idx == 0 {
                        self.available_models.len() - 1
                    } else {
                        self.model_idx - 1
                    };
                }
            }
            SettingRow::Preset => {
                self.preset = match self.preset {
                    QualityPreset::Fast => QualityPreset::Studio,
                    QualityPreset::Balanced => QualityPreset::Fast,
                    QualityPreset::Studio => QualityPreset::Balanced,
                };
            }
            SettingRow::Provider => {
                let providers = [
                    ExecutionProvider::Cpu,
                    ExecutionProvider::OpenVino,
                    ExecutionProvider::Cuda,
                    ExecutionProvider::Migraphx,
                    ExecutionProvider::CoreMl,
                    ExecutionProvider::DirectMl,
                ];
                let idx = providers.iter().position(|p| *p == self.provider).unwrap_or(0);
                self.provider = if idx == 0 {
                    providers[providers.len() - 1]
                } else {
                    providers[idx - 1]
                };
            }
            SettingRow::TrialRun => {
                self.trial_run = !self.trial_run;
            }
            SettingRow::RemuxVideo => {
                if self.probe.is_video_container {
                    self.remux_video = !self.remux_video;
                }
            }
        }
    }

    fn is_hovered(&self, rect: Rect) -> bool {
        self.hover_pos
            .map(|(c, r)| rect_contains(rect, c, r))
            .unwrap_or(false)
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.hits.clear();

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
                Constraint::Length(2), // Header
                Constraint::Min(14),   // Settings Card
                Constraint::Length(2), // Action Buttons
                Constraint::Length(2), // Footer
            ])
            .split(content_area);

        Paragraph::new("OPTIONS // Separation Setup (Extracts Every Instrument Individually)")
            .style(theme.header())
            .render(chunks[0], buf);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" Click [<] [>] or Checkboxes to Configure ");
        let inner = block.inner(chunks[1]);
        block.render(chunks[1], buf);

        let max_r = inner.x + inner.width;
        let mut y = inner.y + 1;

        // Helper to draw a cycle row
        let render_cycle_row = |buf: &mut Buffer,
                                y_pos: u16,
                                row: SettingRow,
                                label: &str,
                                value: &str,
                                subtitle: Option<String>| {
            let sel = self.selected_row == row;
            let row_rect = Rect::new(inner.x, y_pos, inner.width, 1);
            let hovered_row = self.is_hovered(row_rect);
            let marker = if sel { "❯" } else { " " };
            let label_style = if sel || hovered_row {
                theme.highlight()
            } else {
                theme.text()
            };
            buf.set_string(
                inner.x + 1,
                y_pos,
                format!("{} {:<20}", marker, label),
                label_style,
            );
            self.hits.push(row_rect, OptionsHit::Row(row));

            let mut vx = inner.x + 24;
            let prev_est = Rect::new(vx, y_pos, 3, 1);
            let r_prev = draw_button(
                buf,
                vx,
                y_pos,
                max_r,
                "<",
                theme.button(false, false, self.is_hovered(prev_est)),
            );
            self.hits.push(r_prev, OptionsHit::Prev(row));
            vx = r_prev.x + r_prev.width + 1;

            let val_span_w = (max_r.saturating_sub(vx + 6)).min(value.chars().count() as u16 + 1);
            let val_clip: String = value.chars().take(val_span_w as usize).collect();
            buf.set_string(vx, y_pos, &val_clip, theme.subheader());
            vx += val_clip.chars().count() as u16 + 1;

            let next_est = Rect::new(vx, y_pos, 3, 1);
            let r_next = draw_button(
                buf,
                vx,
                y_pos,
                max_r,
                ">",
                theme.button(false, false, self.is_hovered(next_est)),
            );
            self.hits.push(r_next, OptionsHit::Next(row));

            if let Some(sub) = subtitle {
                buf.set_string(inner.x + 24, y_pos + 1, sub, theme.dim());
            }
        };

        // 1. Engine
        let stems_joined = self.selected_model_stems().join(" • ");
        render_cycle_row(
            buf,
            y,
            SettingRow::Engine,
            "Separator Model:",
            self.selected_model_name(),
            Some(format!("Separated Stems: {}", stems_joined)),
        );
        y += 3;

        // 2. Quality Preset
        let auto_note = if self.preset == self.auto_preset {
            " (Auto)"
        } else {
            ""
        };
        let preset_val = format!("{}{}", self.preset.display_name(), auto_note);
        render_cycle_row(buf, y, SettingRow::Preset, "Overlap Quality:", &preset_val, None);
        y += 2;

        // 3. Provider
        render_cycle_row(
            buf,
            y,
            SettingRow::Provider,
            "Compute Device:",
            self.provider.display_name(),
            None,
        );
        y += 2;

        // 4. Trial Run Checkbox
        {
            let row_rect = Rect::new(inner.x, y, inner.width, 1);
            let sel = self.selected_row == SettingRow::TrialRun || self.is_hovered(row_rect);
            let marker = if self.selected_row == SettingRow::TrialRun { "❯" } else { " " };
            let box_str = if self.trial_run { "[✓]" } else { "[ ]" };
            let text = format!(
                "{} {:<20} {} Separate 30-second quick preview excerpt",
                marker, "Quick Excerpt:", box_str
            );
            Paragraph::new(Line::from(Span::styled(
                text,
                if sel { theme.selected() } else { theme.text() },
            )))
            .render(row_rect, buf);
            self.hits.push(row_rect, OptionsHit::Row(SettingRow::TrialRun));
        }
        y += 2;

        // 5. Video Remux Checkbox
        {
            let row_rect = Rect::new(inner.x, y, inner.width, 1);
            let sel = self.selected_row == SettingRow::RemuxVideo || self.is_hovered(row_rect);
            let marker = if self.selected_row == SettingRow::RemuxVideo { "❯" } else { " " };
            let status = if !self.probe.is_video_container {
                "[N/A] Source is audio-only".to_string()
            } else if self.remux_video {
                "[✓] Remux separated audio back into original video".to_string()
            } else {
                "[ ] Export audio stems only".to_string()
            };
            let text = format!("{} {:<20} {}", marker, "Video Remux:", status);
            Paragraph::new(Line::from(Span::styled(
                text,
                if sel { theme.selected() } else { theme.text() },
            )))
            .render(row_rect, buf);
            self.hits.push(row_rect, OptionsHit::Row(SettingRow::RemuxVideo));
        }
        y += 2;

        // Estimate footer inside box
        if y + 1 < inner.y + inner.height {
            let duration = if self.trial_run {
                30.0f64.min(self.probe.duration_seconds)
            } else {
                self.probe.duration_seconds
            };
            let rtf_approx = match self.preset {
                QualityPreset::Fast => 1.5,
                QualityPreset::Balanced => 3.0,
                QualityPreset::Studio => 5.5,
            };
            let est_seconds = (duration / rtf_approx).round() as u64;
            let est_ram = self.budget.estimated_peak_ram_mb;
            buf.set_string(
                inner.x + 2,
                y,
                format!(
                    "Estimated Runtime: ~{:02}:{:02}  │  Peak RAM Budget: ~{} MB",
                    est_seconds / 60,
                    est_seconds % 60,
                    est_ram
                ),
                theme.dim(),
            );
        }

        // Action Buttons Row
        let act = chunks[2];
        let act_max = act.x + act.width;
        let mut bx = act.x + 1;

        let b_est = Rect::new(bx, act.y, 10, 1);
        let r_back = draw_button(
            buf,
            bx,
            act.y,
            act_max,
            "← Back",
            theme.button(false, false, self.is_hovered(b_est)),
        );
        self.hits.push(r_back, OptionsHit::Back);
        bx = r_back.x + r_back.width + 2;

        let s_label = "▶ Start Separation →";
        let s_est = Rect::new(bx, act.y, s_label.chars().count() as u16 + 2, 1);
        let r_start = draw_button(
            buf,
            bx,
            act.y,
            act_max,
            s_label,
            theme.button(false, true, self.is_hovered(s_est)),
        );
        self.hits.push(r_start, OptionsHit::Start);

        Paragraph::new(
            " Click buttons or use [↑/↓] Select  │  [←/→/Space] Change  │  [Enter] Start  │  [Esc] Back",
        )
        .style(theme.dim())
        .render(chunks[3], buf);
    }
}
