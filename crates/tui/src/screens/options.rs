//! Options screen: smart pipeline selection, hardware provider, quality tier, and trial run.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::MediaProbe;
use fray_core::engine::memory::{compute_budget, InferenceBudget, QualityPreset};
use fray_core::engine::provider::{detect_hardware, ExecutionProvider, HardwareProfile};

use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineMode {
    Karaoke,
    Instrumental,
    FourStem,
    Acapella,
    SoloMute,
    Cleanup,
}

impl PipelineMode {
    pub fn all() -> &'static [PipelineMode] {
        &[
            PipelineMode::Karaoke,
            PipelineMode::Instrumental,
            PipelineMode::FourStem,
            PipelineMode::Acapella,
            PipelineMode::SoloMute,
            PipelineMode::Cleanup,
        ]
    }

    pub fn id(&self) -> &'static str {
        match self {
            PipelineMode::Karaoke => "karaoke",
            PipelineMode::Instrumental => "instrumental",
            PipelineMode::FourStem => "four_stem",
            PipelineMode::Acapella => "acapella",
            PipelineMode::SoloMute => "solo_mute",
            PipelineMode::Cleanup => "cleanup",
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            PipelineMode::Karaoke => "Karaoke (Harmonies Kept, Lead Removed)",
            PipelineMode::Instrumental => "Instrumental (Clean Dedicated / Invert Blend)",
            PipelineMode::FourStem => "4-Stem (Vocals, Drums, Bass, Other)",
            PipelineMode::Acapella => "Acapella (Lead Vocal Alone + Optional De-reverb)",
            PipelineMode::SoloMute => "Solo / Mute (Guitar, Bass, Piano, Drums)",
            PipelineMode::Cleanup => "Cleanup (De-reverb, Denoise, Spoken-word)",
        }
    }

    pub fn stems(&self) -> &'static [&'static str] {
        match self {
            PipelineMode::Karaoke => &["vocals_lead", "backing_harmonies", "instrumental"],
            PipelineMode::Instrumental => &["instrumental", "vocals"],
            PipelineMode::FourStem => &["vocals", "drums", "bass", "other"],
            PipelineMode::Acapella => &["vocals_dry", "reverb_ambient"],
            PipelineMode::SoloMute => &["solo_stem", "mute_mix"],
            PipelineMode::Cleanup => &["cleaned_vocal", "noise_bleed"],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingRow {
    Mode,
    Preset,
    Provider,
    TrialRun,
    RemuxVideo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OptionsAction {
    None,
    StartRun {
        mode: PipelineMode,
        preset: QualityPreset,
        provider: ExecutionProvider,
        trial_run: bool,
        remux_video: bool,
    },
    Back,
}

pub struct OptionsScreen {
    pub probe: MediaProbe,
    pub hw_profile: HardwareProfile,
    pub budget: InferenceBudget,
    pub selected_row: SettingRow,
    pub mode: PipelineMode,
    pub preset: QualityPreset,
    pub provider: ExecutionProvider,
    pub trial_run: bool,
    pub remux_video: bool,
    pub auto_preset: QualityPreset,
}

impl OptionsScreen {
    pub fn new(probe: MediaProbe) -> Self {
        let hw_profile = detect_hardware();
        let budget = compute_budget(&hw_profile, true);
        let auto_preset = budget.recommended_preset;
        let is_video = probe.is_video_container;

        Self {
            probe,
            hw_profile: hw_profile.clone(),
            budget,
            selected_row: SettingRow::Mode,
            mode: PipelineMode::Karaoke,
            preset: auto_preset,
            provider: hw_profile.recommended_provider,
            trial_run: false,
            remux_video: is_video,
            auto_preset,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> OptionsAction {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected_row = match self.selected_row {
                    SettingRow::Mode => SettingRow::RemuxVideo,
                    SettingRow::Preset => SettingRow::Mode,
                    SettingRow::Provider => SettingRow::Preset,
                    SettingRow::TrialRun => SettingRow::Provider,
                    SettingRow::RemuxVideo => SettingRow::TrialRun,
                };
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected_row = match self.selected_row {
                    SettingRow::Mode => SettingRow::Preset,
                    SettingRow::Preset => SettingRow::Provider,
                    SettingRow::Provider => SettingRow::TrialRun,
                    SettingRow::TrialRun => SettingRow::RemuxVideo,
                    SettingRow::RemuxVideo => SettingRow::Mode,
                };
            }
            KeyCode::Left | KeyCode::Char('h') => {
                self.cycle_prev();
            }
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => {
                self.cycle_next();
            }
            KeyCode::Char('t') => {
                self.trial_run = !self.trial_run;
            }
            KeyCode::Enter => {
                return OptionsAction::StartRun {
                    mode: self.mode,
                    preset: self.preset,
                    provider: self.provider,
                    trial_run: self.trial_run,
                    remux_video: self.remux_video,
                };
            }
            KeyCode::Esc => {
                return OptionsAction::Back;
            }
            _ => {}
        }
        OptionsAction::None
    }

    fn cycle_next(&mut self) {
        match self.selected_row {
            SettingRow::Mode => {
                let modes = PipelineMode::all();
                let idx = modes.iter().position(|m| *m == self.mode).unwrap_or(0);
                self.mode = modes[(idx + 1) % modes.len()];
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

    fn cycle_prev(&mut self) {
        match self.selected_row {
            SettingRow::Mode => {
                let modes = PipelineMode::all();
                let idx = modes.iter().position(|m| *m == self.mode).unwrap_or(0);
                self.mode = if idx == 0 { modes[modes.len() - 1] } else { modes[idx - 1] };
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
                self.provider = if idx == 0 { providers[providers.len() - 1] } else { providers[idx - 1] };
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

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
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
                Constraint::Min(12),   // Options configuration
                Constraint::Length(3), // Footer keybinds
            ])
            .split(content_area);

        // Header
        let header_p = Paragraph::new("OPTIONS // Pipeline Configuration")
            .style(theme.header());
        header_p.render(chunks[0], buf);

        // Content
        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" Separation Settings ");

        let mut lines = Vec::new();

        // 1. Pipeline Mode
        let mode_sel = if self.selected_row == SettingRow::Mode { "❯" } else { " " };
        lines.push(format!(" {} Pipeline Mode:     [< {} >]", mode_sel, self.mode.name()));

        let stems_str = self.mode.stems().join(", ");
        lines.push(format!("     Target Stems:      {}", stems_str));
        lines.push("".to_string());

        // 2. Quality Preset
        let preset_sel = if self.selected_row == SettingRow::Preset { "❯" } else { " " };
        let auto_note = if self.preset == self.auto_preset {
            " (Auto-Selected for Detected Hardware)"
        } else {
            ""
        };
        let preset_name = self.preset.display_name();
        lines.push(format!(" {} Quality Preset:    [< {} >]{}", preset_sel, preset_name, auto_note));
        lines.push("".to_string());

        // 3. Provider
        let prov_sel = if self.selected_row == SettingRow::Provider { "❯" } else { " " };
        let prov_name = self.provider.display_name();
        lines.push(format!(" {} Compute Provider:  [< {} >]", prov_sel, prov_name));
        lines.push("".to_string());

        // 4. 30-Second Trial Run
        let trial_sel = if self.selected_row == SettingRow::TrialRun { "❯" } else { " " };
        let trial_val = if self.trial_run { "[X] Enabled (30s excerpt preview)" } else { "[ ] Disabled (Full audio duration)" };
        lines.push(format!(" {} Trial Run (30s):   {}  (Hotkey: 't')", trial_sel, trial_val));
        lines.push("".to_string());

        // 5. Video Remux
        let remux_sel = if self.selected_row == SettingRow::RemuxVideo { "❯" } else { " " };
        let remux_val = if !self.probe.is_video_container {
            "[N/A - Source is audio only]"
        } else if self.remux_video {
            "[X] Enabled (Remux separated audio into original video)"
        } else {
            "[ ] Disabled (Export audio stems only)"
        };
        lines.push(format!(" {} Video Remux:       {}", remux_sel, remux_val));
        lines.push("".to_string());

        // Hardware & ETA estimate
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

        lines.push("  ─────────────────────────────────────────────────────────────".to_string());
        lines.push(format!("  Estimated Processing Time: ~{:02}:{:02}  |  RAM Budget: ~{} MB", est_seconds / 60, est_seconds % 60, est_ram));

        let p = Paragraph::new(lines.join("\n"))
            .style(theme.text())
            .block(block);
        p.render(chunks[1], buf);

        // Footer
        let footer_text = "  [↑/↓] Select Field  •  [←/→/Space] Change Value  •  [t] Toggle Trial  •  [Enter] START RUN  •  [Esc] Back";
        let footer_p = Paragraph::new(footer_text).style(theme.dim());
        footer_p.render(chunks[2], buf);
    }
}
