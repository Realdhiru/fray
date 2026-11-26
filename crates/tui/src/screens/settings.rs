//! Settings screen: configuration editor for hardware threading, default provider,
//! quality preset, and export directories.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::encode::OutputFormat;
use fray_core::engine::memory::QualityPreset;
use fray_core::engine::provider::ExecutionProvider;

use crate::theme::Theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsAction {
    None,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsField {
    LeaveOneCoreFree,
    DefaultProvider,
    DefaultPreset,
    DefaultFormat,
    DefaultOutputDir,
}

pub struct SettingsScreen {
    pub selected_field: SettingsField,
    pub leave_one_core_free: bool,
    pub default_provider: ExecutionProvider,
    pub default_preset: QualityPreset,
    pub default_format: OutputFormat,
    pub default_out_dir: String,
    pub saved_status: Option<String>,
}

impl SettingsScreen {
    pub fn new() -> Self {
        let default_dir = dirs::download_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join("Downloads"))
            .join("fray")
            .to_string_lossy()
            .to_string();

        Self {
            selected_field: SettingsField::LeaveOneCoreFree,
            leave_one_core_free: true,
            default_provider: ExecutionProvider::Cpu,
            default_preset: QualityPreset::Balanced,
            default_format: OutputFormat::Flac,
            default_out_dir: default_dir,
            saved_status: None,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> SettingsAction {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected_field = match self.selected_field {
                    SettingsField::LeaveOneCoreFree => SettingsField::DefaultOutputDir,
                    SettingsField::DefaultProvider => SettingsField::LeaveOneCoreFree,
                    SettingsField::DefaultPreset => SettingsField::DefaultProvider,
                    SettingsField::DefaultFormat => SettingsField::DefaultPreset,
                    SettingsField::DefaultOutputDir => SettingsField::DefaultFormat,
                };
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected_field = match self.selected_field {
                    SettingsField::LeaveOneCoreFree => SettingsField::DefaultProvider,
                    SettingsField::DefaultProvider => SettingsField::DefaultPreset,
                    SettingsField::DefaultPreset => SettingsField::DefaultFormat,
                    SettingsField::DefaultFormat => SettingsField::DefaultOutputDir,
                    SettingsField::DefaultOutputDir => SettingsField::LeaveOneCoreFree,
                };
            }
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Right | KeyCode::Char('l') | KeyCode::Char(' ') => {
                match self.selected_field {
                    SettingsField::LeaveOneCoreFree => {
                        self.leave_one_core_free = !self.leave_one_core_free;
                        self.saved_status = Some("Updated thread concurrency setting.".to_string());
                    }
                    SettingsField::DefaultProvider => {
                        self.default_provider = match self.default_provider {
                            ExecutionProvider::Cpu => ExecutionProvider::OpenVino,
                            ExecutionProvider::OpenVino => ExecutionProvider::Cuda,
                            ExecutionProvider::Cuda => ExecutionProvider::Migraphx,
                            ExecutionProvider::Migraphx => ExecutionProvider::CoreMl,
                            ExecutionProvider::CoreMl => ExecutionProvider::DirectMl,
                            ExecutionProvider::DirectMl => ExecutionProvider::Cpu,
                        };
                        self.saved_status = Some(format!("Default provider: {}", self.default_provider.display_name()));
                    }
                    SettingsField::DefaultPreset => {
                        self.default_preset = match self.default_preset {
                            QualityPreset::Fast => QualityPreset::Balanced,
                            QualityPreset::Balanced => QualityPreset::Studio,
                            QualityPreset::Studio => QualityPreset::Fast,
                        };
                        self.saved_status = Some("Default preset updated.".to_string());
                    }
                    SettingsField::DefaultFormat => {
                        self.default_format = match self.default_format {
                            OutputFormat::Flac => OutputFormat::Wav24,
                            OutputFormat::Wav24 => OutputFormat::Wav32Float,
                            OutputFormat::Wav32Float => OutputFormat::Mp3_320,
                            OutputFormat::Mp3_320 => OutputFormat::Flac,
                        };
                        self.saved_status = Some("Default audio format updated.".to_string());
                    }
                    SettingsField::DefaultOutputDir => {}
                }
            }
            KeyCode::Esc | KeyCode::Char(',') | KeyCode::Char('q') => {
                return SettingsAction::Close;
            }
            _ => {}
        }

        SettingsAction::None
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
                Constraint::Min(12),   // Settings fields
                Constraint::Length(3), // Status bar
                Constraint::Length(3), // Footer
            ])
            .split(content_area);

        // Header
        let header_p = Paragraph::new("SETTINGS // Application Preferences")
            .style(theme.header());
        header_p.render(chunks[0], buf);

        // Body
        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" System & User Preferences ");

        let mut lines = Vec::new();

        // 1. Threading
        let core_sel = if self.selected_field == SettingsField::LeaveOneCoreFree { ">" } else { " " };
        let core_val = if self.leave_one_core_free {
            "[X] Enabled (Leave 1 physical core free for OS responsiveness)"
        } else {
            "[ ] Disabled (Use 100% of available CPU cores)"
        };
        lines.push(format!(" {} CPU Concurrency:     {}", core_sel, core_val));
        lines.push("".to_string());

        // 2. Default Provider
        let prov_sel = if self.selected_field == SettingsField::DefaultProvider { ">" } else { " " };
        lines.push(format!(" {} Default Provider:    [< {} >]", prov_sel, self.default_provider.display_name()));
        lines.push("".to_string());

        // 3. Default Preset
        let pre_sel = if self.selected_field == SettingsField::DefaultPreset { ">" } else { " " };
        lines.push(format!(" {} Default Preset:      [< {} >]", pre_sel, self.default_preset.display_name()));
        lines.push("".to_string());

        // 4. Default Format
        let fmt_sel = if self.selected_field == SettingsField::DefaultFormat { ">" } else { " " };
        lines.push(format!(" {} Default Format:      [< {} >]", fmt_sel, self.default_format.display_name()));
        lines.push("".to_string());

        // 5. Default Output Dir
        let dir_sel = if self.selected_field == SettingsField::DefaultOutputDir { ">" } else { " " };
        lines.push(format!(" {} Output Directory:    {}", dir_sel, self.default_out_dir));

        let p = Paragraph::new(lines.join("\n"))
            .style(theme.text())
            .block(block);
        p.render(chunks[1], buf);

        // Status bar
        let status_text = self.saved_status.as_deref().unwrap_or("Settings are applied in real-time.");
        let status_p = Paragraph::new(status_text).style(theme.subheader());
        status_p.render(chunks[2], buf);

        // Footer
        let footer_text = "[Up/Down] Select Field | [Left/Right/Space] Toggle / Change Value | [Esc/q] Close";
        let footer_p = Paragraph::new(footer_text).style(theme.dim());
        footer_p.render(chunks[3], buf);
    }
}
