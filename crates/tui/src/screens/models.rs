//! Models screen: model registry manager, download on demand, hash checks,
//! offline mode toggle, and license / attribution inspector.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Widget},
};

use fray_core::models::manager::ModelManager;
use fray_core::models::registry::ModelRegistry;

use crate::theme::Theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelsAction {
    None,
    Close,
}

pub struct ModelsScreen {
    pub registry: ModelRegistry,
    pub manager: ModelManager,
    pub selected_idx: usize,
    pub offline_mode: bool,
    pub status_msg: Option<String>,
}

impl ModelsScreen {
    pub fn new() -> Self {
        let registry = ModelRegistry::load_local();
        let manager = ModelManager::new(false);
        Self {
            registry,
            manager,
            selected_idx: 0,
            offline_mode: false,
            status_msg: None,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> ModelsAction {
        let model_count = self.registry.models.len();

        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected_idx > 0 {
                    self.selected_idx -= 1;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.selected_idx + 1 < model_count {
                    self.selected_idx += 1;
                }
            }
            KeyCode::Char('d') => {
                if let Some(entry) = self.registry.models.get(self.selected_idx).cloned() {
                    self.status_msg = Some(format!("Downloading model '{}'...", entry.id));
                    match self.manager.ensure_model(&entry, None) {
                        Ok(path) => {
                            self.status_msg = Some(format!("Downloaded & verified: {}", path.display()));
                        }
                        Err(e) => {
                            self.status_msg = Some(format!("Download failed: {}", e));
                        }
                    }
                }
            }
            KeyCode::Char('x') => {
                if let Some(entry) = self.registry.models.get(self.selected_idx) {
                    match self.manager.delete_model(entry) {
                        Ok(()) => {
                            self.status_msg = Some(format!("Deleted model '{}' from disk.", entry.id));
                        }
                        Err(e) => {
                            self.status_msg = Some(format!("Error deleting model: {}", e));
                        }
                    }
                }
            }
            KeyCode::Char('v') => {
                if let Some(entry) = self.registry.models.get(self.selected_idx) {
                    match self.manager.verify_model_hash(entry) {
                        Ok(true) => {
                            self.status_msg = Some(format!("Model '{}' SHA-256 verified successfully.", entry.id));
                        }
                        Ok(false) => {
                            self.status_msg = Some(format!("Model '{}' SHA-256 verification failed!", entry.id));
                        }
                        Err(e) => {
                            self.status_msg = Some(format!("Model '{}' error: {}", entry.id, e));
                        }
                    }
                }
            }
            KeyCode::Char('o') => {
                self.offline_mode = !self.offline_mode;
                self.manager = ModelManager::new(self.offline_mode);
                let state_str = if self.offline_mode { "ENABLED" } else { "DISABLED" };
                self.status_msg = Some(format!("Offline mode {}.", state_str));
            }
            KeyCode::Esc | KeyCode::Char('m') | KeyCode::Char('q') => {
                return ModelsAction::Close;
            }
            _ => {}
        }

        ModelsAction::None
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        // Responsively center and clamp width
        let content_width = if area.width > 120 {
            110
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
                Constraint::Min(10),   // Split: Model list (left) & Model details (right)
                Constraint::Length(3), // Status message
                Constraint::Length(3), // Footer
            ])
            .split(content_area);

        // Header
        let offline_str = if self.offline_mode { " [OFFLINE MODE]" } else { "" };
        let disk_usage_mb = self.manager.total_disk_usage_bytes() / (1024 * 1024);
        let header_p = Paragraph::new(format!("MODELS // Local Model Manager{} (Disk Usage: {} MB)", offline_str, disk_usage_mb))
            .style(theme.header());
        header_p.render(chunks[0], buf);

        // Split center area
        let main_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(chunks[1]);

        // Left: Model List
        let list_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" Available Registry Models ");

        let items: Vec<ListItem> = self
            .registry
            .models
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let is_sel = i == self.selected_idx;
                let downloaded = self.manager.is_model_installed(m);
                let status_icon = if downloaded { "[INSTALLED]" } else { "[AVAILABLE]" };
                let size_mb = m.size_bytes / (1024 * 1024);

                let line = format!("{:<12} {:<24} {:>4} MB  {}", status_icon, m.name, size_mb, m.speed_tier);
                let style = if is_sel {
                    theme.highlight()
                } else if downloaded {
                    theme.text()
                } else {
                    theme.dim()
                };

                ListItem::new(line).style(style)
            })
            .collect();

        let list = List::new(items).block(list_block);
        list.render(main_chunks[0], buf);

        // Right: Model Details
        let details_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_unfocused())
            .title(" Model Specs & Attribution ");

        let details_content = if let Some(m) = self.registry.models.get(self.selected_idx) {
            let downloaded = self.manager.is_model_installed(m);
            vec![
                format!("  ID:           {}", m.id),
                format!("  Name:         {}", m.name),
                format!("  Architecture: {}", m.architecture),
                format!("  Quality Tier: {}", m.quality_tier),
                format!("  Speed Tier:   {}", m.speed_tier),
                format!("  Precision:    {}", m.quantization),
                format!("  Sample Rate:  {} Hz", m.sample_rate),
                format!("  Chunk Size:   {} samples", m.chunk_size),
                format!("  Target Stems: {}", m.stems.join(", ")),
                format!("  Peak RAM:     ~{} MB", m.peak_ram_mb),
                format!("  Status:       {}", if downloaded { "Downloaded locally" } else { "Not downloaded" }),
                "".to_string(),
                format!("  License:      {}", m.license),
                format!("  Attribution:  {}", m.attribution),
            ].join("\n")
        } else {
            "No model selected.".to_string()
        };

        let details_p = Paragraph::new(details_content)
            .style(theme.text())
            .block(details_block);
        details_p.render(main_chunks[1], buf);

        // Status bar
        let status_text = self.status_msg.as_deref().unwrap_or("Select a model to inspect, download, or verify.");
        let status_p = Paragraph::new(status_text).style(theme.subheader());
        status_p.render(chunks[2], buf);

        // Footer
        let footer_text = "[Up/Down] Select | [d] Download | [x] Delete | [v] Verify Hash | [o] Toggle Offline | [Esc/q] Close";
        let footer_p = Paragraph::new(footer_text).style(theme.dim());
        footer_p.render(chunks[3], buf);
    }
}
