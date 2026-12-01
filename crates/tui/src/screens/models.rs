//! Models screen: registry manager, download on demand, hash verify, delete, and mouse controls.

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Widget},
};

use fray_core::models::manager::ModelManager;
use fray_core::models::registry::ModelRegistry;

use crate::theme::Theme;
use crate::widgets::ui::{draw_button, rect_contains, HitMap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelsAction {
    None,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ModelsHit {
    Row(usize),
    Download,
    Verify,
    Delete,
    ToggleOffline,
    Close,
}

pub struct ModelsScreen {
    pub registry: ModelRegistry,
    pub manager: ModelManager,
    pub selected_idx: usize,
    pub offline_mode: bool,
    pub status_msg: Option<String>,
    pub hover_pos: Option<(u16, u16)>,
    hits: HitMap<ModelsHit>,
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
            hover_pos: None,
            hits: HitMap::new(),
        }
    }

    fn download_selected(&mut self) {
        if let Some(entry) = self.registry.models.get(self.selected_idx).cloned() {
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

    fn delete_selected(&mut self) {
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

    fn verify_selected(&mut self) {
        if let Some(entry) = self.registry.models.get(self.selected_idx) {
            match self.manager.verify_model_hash(entry) {
                Ok(true) => {
                    self.status_msg = Some(format!("Model '{}' SHA-256 verified OK.", entry.id));
                }
                Ok(false) => {
                    self.status_msg = Some(format!("Model '{}' SHA-256 mismatch!", entry.id));
                }
                Err(e) => {
                    self.status_msg = Some(format!("Model '{}' error: {}", entry.id, e));
                }
            }
        }
    }

    fn toggle_offline(&mut self) {
        self.offline_mode = !self.offline_mode;
        self.manager = ModelManager::new(self.offline_mode);
        let state_str = if self.offline_mode { "ENABLED" } else { "DISABLED" };
        self.status_msg = Some(format!("Offline mode {}.", state_str));
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> ModelsAction {
        let model_count = self.registry.models.len();

        match key.code {
            KeyCode::Up => {
                if self.selected_idx > 0 {
                    self.selected_idx -= 1;
                }
            }
            KeyCode::Down => {
                if self.selected_idx + 1 < model_count {
                    self.selected_idx += 1;
                }
            }
            KeyCode::Enter => self.download_selected(),
            KeyCode::Delete => self.delete_selected(),
            KeyCode::Esc => return ModelsAction::Close,
            _ => {}
        }

        ModelsAction::None
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> ModelsAction {
        self.hover_pos = Some((mouse.column, mouse.row));
        let model_count = self.registry.models.len();

        match mouse.kind {
            MouseEventKind::ScrollUp => {
                if self.selected_idx > 0 {
                    self.selected_idx -= 1;
                }
            }
            MouseEventKind::ScrollDown => {
                if self.selected_idx + 1 < model_count {
                    self.selected_idx += 1;
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                    match hit {
                        ModelsHit::Row(idx) => {
                            if idx < model_count {
                                self.selected_idx = idx;
                            }
                        }
                        ModelsHit::Download => self.download_selected(),
                        ModelsHit::Verify => self.verify_selected(),
                        ModelsHit::Delete => self.delete_selected(),
                        ModelsHit::ToggleOffline => self.toggle_offline(),
                        ModelsHit::Close => return ModelsAction::Close,
                    }
                }
            }
            _ => {}
        }
        ModelsAction::None
    }

    fn is_hovered(&self, rect: Rect) -> bool {
        self.hover_pos
            .map(|(c, r)| rect_contains(rect, c, r))
            .unwrap_or(false)
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.hits.clear();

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
                Constraint::Length(2), // Header
                Constraint::Min(10),   // List + Details
                Constraint::Length(2), // Buttons
                Constraint::Length(2), // Status
                Constraint::Length(2), // Footer
            ])
            .split(content_area);

        let offline_str = if self.offline_mode { " [OFFLINE MODE]" } else { "" };
        let disk_usage_mb = self.manager.total_disk_usage_bytes() / (1024 * 1024);
        Paragraph::new(format!(
            "MODELS // Local Model Manager{} (Disk Usage: {} MB)",
            offline_str, disk_usage_mb
        ))
        .style(theme.header())
        .render(chunks[0], buf);

        let main_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(chunks[1]);

        let list_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" Available Registry Models (Click to Select) ");
        let inner_list = list_block.inner(main_chunks[0]);
        list_block.render(main_chunks[0], buf);

        let items: Vec<ListItem> = self
            .registry
            .models
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let is_sel = i == self.selected_idx;
                let downloaded = self.manager.is_model_installed(m);
                let status_icon = if downloaded { "[INSTALLED]" } else { "[REMOTE]   " };
                let size_mb = m.size_bytes / (1024 * 1024);

                let line = format!("{} {:<28} {:>4} MB", status_icon, m.id, size_mb);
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

        List::new(items).render(inner_list, buf);
        for i in 0..self.registry.models.len() {
            let row_y = inner_list.y + i as u16;
            if row_y >= inner_list.y + inner_list.height {
                break;
            }
            self.hits.push(
                Rect::new(inner_list.x, row_y, inner_list.width, 1),
                ModelsHit::Row(i),
            );
        }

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
                format!("  Speed Tier:   {}", m.speed_tier),
                format!("  Precision:    {}", m.quantization),
                format!("  Sample Rate:  {} Hz", m.sample_rate),
                format!("  Stems:        {}", m.stems.join(", ")),
                format!("  Peak RAM:     ~{} MB", m.peak_ram_mb),
                format!(
                    "  Status:       {}",
                    if downloaded { "Downloaded locally" } else { "Not downloaded" }
                ),
                "".to_string(),
                format!("  License:      {}", m.license),
                format!("  Attribution:  {}", m.attribution),
            ]
            .join("\n")
        } else {
            "No model selected.".to_string()
        };

        Paragraph::new(details_content)
            .style(theme.text())
            .block(details_block)
            .render(main_chunks[1], buf);

        // Clickable Action Buttons
        let act = chunks[2];
        let max_r = act.x + act.width;
        let mut bx = act.x + 1;

        let btns = [
            ("← Back", ModelsHit::Close, false, false),
            ("⬇ Download Selected", ModelsHit::Download, true, false),
            ("✓ Verify SHA-256", ModelsHit::Verify, false, false),
            ("🗑 Delete Local", ModelsHit::Delete, false, false),
            (
                if self.offline_mode { "Offline: ON" } else { "Offline: OFF" },
                ModelsHit::ToggleOffline,
                false,
                self.offline_mode,
            ),
        ];
        for (lbl, hit, primary, active) in btns {
            let est = Rect::new(bx, act.y, lbl.chars().count() as u16 + 2, 1);
            let r = draw_button(
                buf,
                bx,
                act.y,
                max_r,
                lbl,
                theme.button(active, primary, self.is_hovered(est)),
            );
            self.hits.push(r, hit);
            bx = r.x + r.width + 1;
        }

        let status_text = self
            .status_msg
            .as_deref()
            .unwrap_or("Click a model or button to download, verify, or remove weights.");
        Paragraph::new(status_text)
            .style(theme.subheader())
            .render(chunks[3], buf);

        Paragraph::new(" Click model & action buttons  │  [↑/↓] Select  │  [Enter] Download  │  [Esc] Close")
            .style(theme.dim())
            .render(chunks[4], buf);
    }
}
