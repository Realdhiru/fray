//! Settings screen: mouse-clickable preferences for threading, provider, quality, and output dir.

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::encode::OutputFormat;
use fray_core::engine::memory::QualityPreset;
use fray_core::engine::provider::ExecutionProvider;

use crate::theme::Theme;
use crate::widgets::ui::{draw_button, rect_contains, HitMap};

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

#[derive(Debug, Clone, PartialEq, Eq)]
enum SettingsHit {
    Row(SettingsField),
    Back,
}

pub struct SettingsScreen {
    pub selected_field: SettingsField,
    pub leave_one_core_free: bool,
    pub default_provider: ExecutionProvider,
    pub default_preset: QualityPreset,
    pub default_format: OutputFormat,
    pub default_out_dir: String,
    pub saved_status: Option<String>,
    pub hover_pos: Option<(u16, u16)>,
    hits: HitMap<SettingsHit>,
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
            hover_pos: None,
            hits: HitMap::new(),
        }
    }

    fn cycle_field(&mut self, field: SettingsField) {
        match field {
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
                self.saved_status = Some(format!(
                    "Default provider: {}",
                    self.default_provider.display_name()
                ));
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

    pub fn handle_key(&mut self, key: KeyEvent) -> SettingsAction {
        match key.code {
            KeyCode::Up => {
                self.selected_field = match self.selected_field {
                    SettingsField::LeaveOneCoreFree => SettingsField::DefaultOutputDir,
                    SettingsField::DefaultProvider => SettingsField::LeaveOneCoreFree,
                    SettingsField::DefaultPreset => SettingsField::DefaultProvider,
                    SettingsField::DefaultFormat => SettingsField::DefaultPreset,
                    SettingsField::DefaultOutputDir => SettingsField::DefaultFormat,
                };
            }
            KeyCode::Down | KeyCode::Tab => {
                self.selected_field = match self.selected_field {
                    SettingsField::LeaveOneCoreFree => SettingsField::DefaultProvider,
                    SettingsField::DefaultProvider => SettingsField::DefaultPreset,
                    SettingsField::DefaultPreset => SettingsField::DefaultFormat,
                    SettingsField::DefaultFormat => SettingsField::DefaultOutputDir,
                    SettingsField::DefaultOutputDir => SettingsField::LeaveOneCoreFree,
                };
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') => {
                self.cycle_field(self.selected_field);
            }
            KeyCode::Esc => return SettingsAction::Close,
            _ => {}
        }

        SettingsAction::None
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> SettingsAction {
        self.hover_pos = Some((mouse.column, mouse.row));
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                match hit {
                    SettingsHit::Row(field) => {
                        self.selected_field = field;
                        self.cycle_field(field);
                    }
                    SettingsHit::Back => return SettingsAction::Close,
                }
            }
        }
        SettingsAction::None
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
                Constraint::Min(12),   // Settings
                Constraint::Length(2), // Buttons
                Constraint::Length(2), // Status
                Constraint::Length(2), // Footer
            ])
            .split(content_area);

        Paragraph::new("SETTINGS // Application Preferences")
            .style(theme.header())
            .render(chunks[0], buf);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" Click Any Setting to Toggle or Cycle ");
        let inner = block.inner(chunks[1]);
        block.render(chunks[1], buf);

        let rows = [
            (
                SettingsField::LeaveOneCoreFree,
                "CPU Concurrency:",
                if self.leave_one_core_free {
                    "[✓] Leave 1 physical core free for desktop responsiveness"
                } else {
                    "[ ] Use 100% of available CPU cores"
                }
                .to_string(),
            ),
            (
                SettingsField::DefaultProvider,
                "Default Provider:",
                format!("[< {} >]", self.default_provider.display_name()),
            ),
            (
                SettingsField::DefaultPreset,
                "Default Preset:",
                format!("[< {} >]", self.default_preset.display_name()),
            ),
            (
                SettingsField::DefaultFormat,
                "Default Format:",
                format!("[< {} >]", self.default_format.display_name()),
            ),
            (
                SettingsField::DefaultOutputDir,
                "Output Folder:",
                self.default_out_dir.clone(),
            ),
        ];

        for (i, (field, label, val)) in rows.into_iter().enumerate() {
            let y = inner.y + 1 + (i as u16) * 2;
            if y >= inner.y + inner.height {
                break;
            }
            let r_rect = Rect::new(inner.x + 1, y, inner.width.saturating_sub(2), 1);
            let sel = self.selected_field == field || self.is_hovered(r_rect);
            let marker = if self.selected_field == field { "❯" } else { " " };
            buf.set_string(
                r_rect.x,
                y,
                format!("{} {:<19} {}", marker, label, val),
                if sel { theme.selected() } else { theme.text() },
            );
            self.hits.push(r_rect, SettingsHit::Row(field));
        }

        let act = chunks[2];
        let r_back = draw_button(
            buf,
            act.x + 1,
            act.y,
            act.x + act.width,
            "← Back",
            theme.button(false, false, self.is_hovered(Rect::new(act.x + 1, act.y, 10, 1))),
        );
        self.hits.push(r_back, SettingsHit::Back);

        let status_text = self
            .saved_status
            .as_deref()
            .unwrap_or("Click any row to change preference.");
        Paragraph::new(status_text)
            .style(theme.subheader())
            .render(chunks[3], buf);

        Paragraph::new(" Click row to toggle/cycle  │  [↑/↓] Select  │  [Space/Enter] Change  │  [Esc] Back")
            .style(theme.dim())
            .render(chunks[4], buf);
    }
}
