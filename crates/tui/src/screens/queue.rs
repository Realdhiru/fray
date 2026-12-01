//! Queue screen: multi-file batch separation queue manager.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Widget},
};

use crate::theme::Theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueAction {
    None,
    ProcessQueue,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStatus {
    Queued,
    Processing,
    Completed,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct QueueJob {
    pub input_path: String,
    pub status: JobStatus,
}

pub struct QueueScreen {
    pub jobs: Vec<QueueJob>,
    pub selected_idx: usize,
}

impl QueueScreen {
    pub fn new() -> Self {
        Self {
            jobs: Vec::new(),
            selected_idx: 0,
        }
    }

    pub fn add_job(&mut self, path: String) {
        self.jobs.push(QueueJob {
            input_path: path,
            status: JobStatus::Queued,
        });
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> QueueAction {
        match key.code {
            KeyCode::Up => {
                if self.selected_idx > 0 {
                    self.selected_idx -= 1;
                }
            }
            KeyCode::Down => {
                if self.selected_idx + 1 < self.jobs.len() {
                    self.selected_idx += 1;
                }
            }
            KeyCode::Delete => {
                if !self.jobs.is_empty() && self.selected_idx < self.jobs.len() {
                    self.jobs.remove(self.selected_idx);
                    if self.selected_idx >= self.jobs.len() && !self.jobs.is_empty() {
                        self.selected_idx = self.jobs.len() - 1;
                    }
                }
            }
            KeyCode::Enter => {
                if !self.jobs.is_empty() {
                    return QueueAction::ProcessQueue;
                }
            }
            KeyCode::Esc => return QueueAction::Close,
            _ => {}
        }

        QueueAction::None
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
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
                Constraint::Length(3),
                Constraint::Min(10),
                Constraint::Length(3),
            ])
            .split(content_area);

        Paragraph::new("QUEUE // Batch Separation Manager")
            .style(theme.header())
            .render(chunks[0], buf);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(format!(" Queued Items ({}) ", self.jobs.len()));

        if self.jobs.is_empty() {
            Paragraph::new("No files in the batch queue.")
                .style(theme.dim())
                .block(block)
                .render(chunks[1], buf);
        } else {
            let items: Vec<ListItem> = self
                .jobs
                .iter()
                .enumerate()
                .map(|(i, job)| {
                    let is_sel = i == self.selected_idx;
                    let status_badge = match &job.status {
                        JobStatus::Queued => "[QUEUED]   ",
                        JobStatus::Processing => "[RUNNING]  ",
                        JobStatus::Completed => "[COMPLETED]",
                        JobStatus::Failed(_) => "[FAILED]   ",
                    };

                    let line = format!("{}  {}", status_badge, job.input_path);
                    let style = if is_sel { theme.highlight() } else { theme.text() };
                    ListItem::new(line).style(style)
                })
                .collect();

            List::new(items).block(block).render(chunks[1], buf);
        }

        Paragraph::new("[↑/↓] Select | [Delete] Remove | [Enter] Process Queue | [Esc] Close")
            .style(theme.dim())
            .render(chunks[2], buf);
    }
}
