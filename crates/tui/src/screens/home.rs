//! Home screen: input prompt, paste handling, recent history, file browser, clipboard detection.

use std::fs;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, Borders, List, ListItem, Paragraph, Widget},
};

use crate::theme::Theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeAction {
    None,
    Submit(String),
    OpenModels,
    OpenSettings,
    OpenDoctor,
    OpenQueue,
    Quit,
}

pub struct HomeScreen {
    pub input: String,
    pub cursor_idx: usize,
    pub recent_files: Vec<String>,
    pub selected_recent: Option<usize>,
    pub browser_active: bool,
    pub browser_dir: PathBuf,
    pub browser_entries: Vec<PathBuf>,
    pub browser_selected: usize,
    pub clipboard_hint: Option<String>,
}

impl HomeScreen {
    pub fn new() -> Self {
        let current_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut screen = Self {
            input: String::new(),
            cursor_idx: 0,
            recent_files: Vec::new(),
            selected_recent: None,
            browser_active: false,
            browser_dir: current_dir,
            browser_entries: Vec::new(),
            browser_selected: 0,
            clipboard_hint: None,
        };
        screen.refresh_browser();
        screen.check_clipboard();
        screen
    }

    pub fn with_initial_input(mut self, input: String) -> Self {
        self.input = sanitize_input(&input);
        self.cursor_idx = self.input.len();
        self
    }

    pub fn check_clipboard(&mut self) {
        if let Ok(mut clipboard) = arboard::Clipboard::new() {
            if let Ok(text) = clipboard.get_text() {
                let trimmed = text.trim();
                if trimmed.starts_with("http://")
                    || trimmed.starts_with("https://")
                    || trimmed.starts_with("www.")
                {
                    self.clipboard_hint = Some(trimmed.to_string());
                } else {
                    self.clipboard_hint = None;
                }
            }
        }
    }

    pub fn refresh_browser(&mut self) {
        self.browser_entries.clear();
        if let Ok(entries) = fs::read_dir(&self.browser_dir) {
            let mut list: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|de| de.path()))
                .filter(|p| {
                    if let Some(file_name) = p.file_name().and_then(|n| n.to_str()) {
                        !file_name.starts_with('.')
                    } else {
                        false
                    }
                })
                .collect();

            list.sort_by(|a, b| {
                let a_is_dir = a.is_dir();
                let b_is_dir = b.is_dir();
                if a_is_dir && !b_is_dir {
                    std::cmp::Ordering::Less
                } else if !a_is_dir && b_is_dir {
                    std::cmp::Ordering::Greater
                } else {
                    a.file_name().cmp(&b.file_name())
                }
            });

            self.browser_entries = list;
            self.browser_selected = self.browser_selected.min(self.browser_entries.len().saturating_sub(1));
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> HomeAction {
        if self.browser_active {
            match key.code {
                KeyCode::Esc => {
                    self.browser_active = false;
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    if self.browser_selected > 0 {
                        self.browser_selected -= 1;
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if self.browser_selected + 1 < self.browser_entries.len() {
                        self.browser_selected += 1;
                    }
                }
                KeyCode::Backspace | KeyCode::Left | KeyCode::Char('h') => {
                    if let Some(parent) = self.browser_dir.parent() {
                        self.browser_dir = parent.to_path_buf();
                        self.browser_selected = 0;
                        self.refresh_browser();
                    }
                }
                KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                    if let Some(entry) = self.browser_entries.get(self.browser_selected).cloned() {
                        if entry.is_dir() {
                            self.browser_dir = entry;
                            self.browser_selected = 0;
                            self.refresh_browser();
                        } else {
                            self.input = entry.to_string_lossy().to_string();
                            self.cursor_idx = self.input.len();
                            self.browser_active = false;
                            return HomeAction::Submit(self.input.clone());
                        }
                    }
                }
                _ => {}
            }
            return HomeAction::None;
        }

        // Global shortcuts from Home
        match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                HomeAction::Quit
            }
            KeyCode::Char('q') if self.input.is_empty() => HomeAction::Quit,
            KeyCode::Char('m') if self.input.is_empty() => HomeAction::OpenModels,
            KeyCode::Char(',') if self.input.is_empty() => HomeAction::OpenSettings,
            KeyCode::Char('d') if self.input.is_empty() => HomeAction::OpenDoctor,
            KeyCode::Char('Q') if self.input.is_empty() => HomeAction::OpenQueue,
            KeyCode::Char('b') if self.input.is_empty() => {
                self.browser_active = true;
                self.refresh_browser();
                HomeAction::None
            }
            KeyCode::Char('c') if self.input.is_empty() && self.clipboard_hint.is_some() => {
                if let Some(ref url) = self.clipboard_hint {
                    self.input = url.clone();
                    self.cursor_idx = self.input.len();
                }
                HomeAction::None
            }
            KeyCode::Enter => {
                if !self.input.trim().is_empty() {
                    let sanitized = sanitize_input(&self.input);
                    HomeAction::Submit(sanitized)
                } else {
                    HomeAction::None
                }
            }
            KeyCode::Char(c) => {
                self.input.insert(self.cursor_idx, c);
                self.cursor_idx += 1;
                HomeAction::None
            }
            KeyCode::Backspace => {
                if self.cursor_idx > 0 {
                    self.cursor_idx -= 1;
                    self.input.remove(self.cursor_idx);
                }
                HomeAction::None
            }
            KeyCode::Delete => {
                if self.cursor_idx < self.input.len() {
                    self.input.remove(self.cursor_idx);
                }
                HomeAction::None
            }
            KeyCode::Left => {
                if self.cursor_idx > 0 {
                    self.cursor_idx -= 1;
                }
                HomeAction::None
            }
            KeyCode::Right => {
                if self.cursor_idx < self.input.len() {
                    self.cursor_idx += 1;
                }
                HomeAction::None
            }
            KeyCode::Home => {
                self.cursor_idx = 0;
                HomeAction::None
            }
            KeyCode::End => {
                self.cursor_idx = self.input.len();
                HomeAction::None
            }
            _ => HomeAction::None,
        }
    }

    pub fn handle_paste(&mut self, text: &str) {
        let cleaned = sanitize_input(text);
        self.input.insert_str(self.cursor_idx, &cleaned);
        self.cursor_idx += cleaned.len();
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Header title banner
                Constraint::Length(5), // Input box
                Constraint::Min(8),    // Center area (browser or recent items + instructions)
                Constraint::Length(3), // Status / keybindings footer
            ])
            .split(area);

        // Header
        let title_p = Paragraph::new("FRAY // AI Music Stem Separation")
            .style(theme.header());
        title_p.render(chunks[0], buf);

        // Input Box
        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_style(if self.browser_active {
                theme.border_unfocused()
            } else {
                theme.border_focused()
            })
            .title(" Enter Audio/Video File Path or Remote URL (YouTube, SoundCloud, Direct link) ");

        let mut display_input = self.input.clone();
        if !self.browser_active {
            // Render cursor
            if self.cursor_idx <= display_input.len() {
                display_input.insert(self.cursor_idx, '█');
            }
        }

        let input_p = Paragraph::new(display_input)
            .style(theme.text())
            .block(input_block);
        input_p.render(chunks[1], buf);

        // Center Area: File Browser or Recents & Tips
        if self.browser_active {
            let browser_block = Block::default()
                .borders(Borders::ALL)
                .border_style(theme.border_focused())
                .title(format!(" File Browser: {} ", self.browser_dir.display()));

            let items: Vec<ListItem> = self
                .browser_entries
                .iter()
                .enumerate()
                .map(|(i, path)| {
                    let is_dir = path.is_dir();
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
                    let prefix = if is_dir { "[DIR]  " } else { "       " };
                    let style = if i == self.browser_selected {
                        theme.highlight()
                    } else if is_dir {
                        theme.subheader()
                    } else {
                        theme.text()
                    };
                    ListItem::new(format!("{}{}", prefix, name)).style(style)
                })
                .collect();

            let list = List::new(items).block(browser_block);
            list.render(chunks[2], buf);
        } else {
            let sub_chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(chunks[2]);

            // Left: Recent Items
            let recent_block = Block::default()
                .borders(Borders::ALL)
                .border_style(theme.border_unfocused())
                .title(" Recent Files ");

            let recent_content = if self.recent_files.is_empty() {
                "No recent files processed yet.\nDrag-and-drop a file or paste a URL above."
            } else {
                "Recent items list..."
            };

            let recent_p = Paragraph::new(recent_content)
                .style(theme.dim())
                .block(recent_block);
            recent_p.render(sub_chunks[0], buf);

            // Right: Information & Detected Clipboard
            let tips_block = Block::default()
                .borders(Borders::ALL)
                .border_style(theme.border_unfocused())
                .title(" Capabilities & Engine ");

            let mut tips = vec![
                "Supported Sources:".to_string(),
                "  * Local audio: FLAC, WAV, MP3, AAC/M4A, OGG, ALAC".to_string(),
                "  * Local video: MP4, MKV, WebM (with audio remux)".to_string(),
                "  * Remote URLs: YouTube, SoundCloud, Bandcamp, HTTP/HTTPS".to_string(),
                "".to_string(),
                "Inference Engine:".to_string(),
                "  * Zero cloud: runs 100% locally on your machine".to_string(),
                "  * Pure Rust DSP: STFT/iSTFT with exact Hann synthesis windowing".to_string(),
                "  * Dynamic ONNX Runtime with automatic hardware acceleration".to_string(),
            ];

            if let Some(ref clip) = self.clipboard_hint {
                tips.push("".to_string());
                tips.push(format!("[c] Paste detected clipboard URL: {}", clip));
            }

            let tips_p = Paragraph::new(tips.join("\n"))
                .style(theme.text())
                .block(tips_block);
            tips_p.render(sub_chunks[1], buf);
        }

        // Footer / Keybindings
        let footer_text = if self.browser_active {
            "[Up/Down, j/k] Navigate | [Enter/l] Open/Select | [Back/h] Parent Dir | [Esc] Close Browser"
        } else {
            "[Enter] Probe & Continue | [b] File Browser | [m] Models | [,] Settings | [d] Doctor | [q] Quit"
        };

        let footer_p = Paragraph::new(footer_text).style(theme.dim());
        footer_p.render(chunks[3], buf);
    }
}

/// Sanitize pasted strings: strip file:// prefix, terminal escaping backslashes, and quotes
pub fn sanitize_input(input: &str) -> String {
    let mut s = input.trim().to_string();

    // Strip leading file://
    if s.starts_with("file://") {
        s = s[7..].to_string();
    }

    // Strip wrapping single or double quotes
    if (s.starts_with('\'') && s.ends_with('\'')) || (s.starts_with('"') && s.ends_with('"')) {
        if s.len() >= 2 {
            s = s[1..s.len() - 1].to_string();
        }
    }

    // Unescape escaped spaces like "My\ Song.wav"
    s = s.replace("\\ ", " ");

    s.trim().to_string()
}
