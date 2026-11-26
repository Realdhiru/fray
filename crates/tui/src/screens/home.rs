//! Home screen: input prompt, paste handling, recent history, file browser, clipboard detection,
//! responsive centering, interactive pipeline DAG selector, and fluid TUI animations.

use std::fs;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Widget},
};

use crate::screens::options::PipelineMode;
use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeFocus {
    Input,
    Pipelines,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeAction {
    None,
    Submit {
        input: String,
        mode: PipelineMode,
    },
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
    pub focus: HomeFocus,
    pub selected_pipeline_idx: usize,
}

/// Retrieve text from system clipboard with cross-platform fallback (Wayland / X11 / arboard)
pub fn get_system_clipboard() -> Option<String> {
    if let Ok(mut cb) = arboard::Clipboard::new() {
        if let Ok(text) = cb.get_text() {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    #[cfg(unix)]
    {
        if let Ok(output) = std::process::Command::new("wl-paste").arg("-n").output() {
            if output.status.success() {
                let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        if let Ok(output) = std::process::Command::new("xclip").args(["-selection", "clipboard", "-o"]).output() {
            if output.status.success() {
                let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
    }
    None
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
            focus: HomeFocus::Input,
            selected_pipeline_idx: 0,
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
        if let Some(text) = get_system_clipboard() {
            self.clipboard_hint = Some(text);
        } else {
            self.clipboard_hint = None;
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
                            return HomeAction::Submit {
                                input: self.input.clone(),
                                mode: PipelineMode::all()[self.selected_pipeline_idx],
                            };
                        }
                    }
                }
                _ => {}
            }
            return HomeAction::None;
        }

        // Global Ctrl+C handler
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return HomeAction::Quit;
        }

        // Global Paste handler: Ctrl+V or Shift+Insert
        if (matches!(key.code, KeyCode::Char('v') | KeyCode::Char('V'))
            && key.modifiers.contains(KeyModifiers::CONTROL))
            || (key.code == KeyCode::Insert && key.modifiers.contains(KeyModifiers::SHIFT))
        {
            if let Some(clip) = get_system_clipboard() {
                self.handle_paste(&clip);
                self.focus = HomeFocus::Input;
            }
            return HomeAction::None;
        }

        // Sub-navigation when Separation Pipelines card is focused
        if self.focus == HomeFocus::Pipelines {
            match key.code {
                KeyCode::Tab | KeyCode::Esc => {
                    self.focus = HomeFocus::Input;
                    return HomeAction::None;
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    if self.selected_pipeline_idx > 0 {
                        self.selected_pipeline_idx -= 1;
                    }
                    return HomeAction::None;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if self.selected_pipeline_idx + 1 < PipelineMode::all().len() {
                        self.selected_pipeline_idx += 1;
                    }
                    return HomeAction::None;
                }
                KeyCode::Char(c @ '1'..='6') => {
                    let idx = (c as usize).saturating_sub('1' as usize);
                    if idx < PipelineMode::all().len() {
                        self.selected_pipeline_idx = idx;
                    }
                    return HomeAction::None;
                }
                KeyCode::Enter => {
                    if !self.input.trim().is_empty() {
                        let sanitized = sanitize_input(&self.input);
                        return HomeAction::Submit {
                            input: sanitized,
                            mode: PipelineMode::all()[self.selected_pipeline_idx],
                        };
                    } else {
                        self.focus = HomeFocus::Input;
                        return HomeAction::None;
                    }
                }
                KeyCode::Char('q') => return HomeAction::Quit,
                KeyCode::Char('m') => return HomeAction::OpenModels,
                KeyCode::Char(',') => return HomeAction::OpenSettings,
                KeyCode::Char('d') => return HomeAction::OpenDoctor,
                KeyCode::Char('b') => {
                    self.browser_active = true;
                    self.refresh_browser();
                    return HomeAction::None;
                }
                _ => {}
            }
        }

        // Focus is HomeFocus::Input
        match key.code {
            KeyCode::Tab => {
                self.focus = HomeFocus::Pipelines;
                HomeAction::None
            }
            KeyCode::Down if self.input.is_empty() => {
                self.focus = HomeFocus::Pipelines;
                HomeAction::None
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
            KeyCode::Char(c @ '1'..='6') if self.input.is_empty() => {
                let idx = (c as usize).saturating_sub('1' as usize);
                if idx < PipelineMode::all().len() {
                    self.selected_pipeline_idx = idx;
                }
                HomeAction::None
            }
            KeyCode::Char('c') if self.input.is_empty() && self.clipboard_hint.is_some() => {
                if let Some(ref text) = self.clipboard_hint {
                    self.input = text.clone();
                    self.cursor_idx = self.input.len();
                }
                HomeAction::None
            }
            KeyCode::Enter => {
                if !self.input.trim().is_empty() {
                    let sanitized = sanitize_input(&self.input);
                    HomeAction::Submit {
                        input: sanitized,
                        mode: PipelineMode::all()[self.selected_pipeline_idx],
                    }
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

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme, tick: usize) {
        // Responsively center and clamp width on ultra-wide terminals to avoid huge empty voids
        let content_width = if area.width > 116 {
            104
        } else if area.width > 90 {
            area.width.saturating_sub(6)
        } else {
            area.width
        };

        let h_offset = (area.width.saturating_sub(content_width)) / 2;
        let content_area = Rect::new(area.x + h_offset, area.y, content_width, area.height);

        // Animated audio spectrum visualizer
        let spectrum_chars = [' ', '▂', '▃', '▄', '▅', '▆', '▇', '█', '▇', '▆', '▅', '▄', '▃'];
        let mut visualizer = String::with_capacity(16);
        for i in 0..12 {
            let idx = (tick / 2 + i * 2) % spectrum_chars.len();
            visualizer.push(spectrum_chars[idx]);
        }

        // Layout
        let show_banner = area.height >= 26;
        let banner_height = if show_banner { 6 } else { 3 };
        let clipboard_height = if self.clipboard_hint.is_some() && !self.browser_active { 3 } else { 0 };

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(banner_height),    // Header / ASCII art
                Constraint::Length(3),                // Compact Input Box (height 3)
                Constraint::Length(clipboard_height), // Optional Clipboard Notification
                Constraint::Min(8),                   // Cards or Browser
                Constraint::Length(3),                // Footer Keybindings
            ])
            .split(content_area);

        // 1. Header Banner
        if show_banner {
            let banner_lines = vec![
                format!("  ███████╗██████╗  █████╗ ██╗   ██╗   ♫ [ {} ]", visualizer),
                "  ██╔════╝██╔══██╗██╔══██╗╚██╗ ██╔╝     AI MUSIC STEM SEPARATION".to_string(),
                "  █████╗  ██████╔╝███████║ ╚████╔╝      100% LOCAL • ZERO CLOUD".to_string(),
                "  ██╔══╝  ██╔══██╗██╔══██║  ╚██╔╝       ACCELERATED DSP IN RUST".to_string(),
                "  ██║     ██║  ██║██║  ██║   ██║  ".to_string(),
                "  ╚═╝     ╚═╝  ╚═╝╚═╝  ╚═╝   ╚═╝  ".to_string(),
            ];
            let banner_p = Paragraph::new(banner_lines.join("\n")).style(theme.header());
            banner_p.render(chunks[0], buf);
        } else {
            let header_text = format!("FRAY // AI Music Stem Separation  ♫ [ {} ]  (100% Local)", visualizer);
            let title_p = Paragraph::new(header_text).style(theme.header());
            title_p.render(chunks[0], buf);
        }

        // 2. Compact Input Box (Height: 3)
        let is_input_focused = !self.browser_active && self.focus == HomeFocus::Input;
        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(if is_input_focused {
                theme.border_focused()
            } else {
                theme.border_unfocused()
            })
            .title(if is_input_focused {
                " ❯ Source Media or Song Title [Ctrl+V to Paste • Tab for Pipeline] "
            } else {
                " Source Media or Song Title [Tab / Click to Focus] "
            });

        let mut inner_input = self.input.clone();
        if is_input_focused {
            if self.cursor_idx <= inner_input.len() {
                // Animated pulse cursor
                let cursor_char = if (tick / 6) % 2 == 0 { '█' } else { '▏' };
                inner_input.insert(self.cursor_idx, cursor_char);
            }
        }

        let input_content = if self.input.is_empty() && !self.browser_active {
            "Type song name (e.g. 'no. no. no. NAOKO GUSHIMA'), paste URL with Ctrl+V, or [b] to browse...".to_string()
        } else {
            inner_input
        };

        let input_style = if self.input.is_empty() && !self.browser_active {
            theme.dim()
        } else {
            theme.text()
        };

        let input_p = Paragraph::new(format!("  ❯ {}", input_content))
            .style(input_style)
            .block(input_block);
        input_p.render(chunks[1], buf);

        // 3. Clipboard Notification (if detected)
        if let Some(ref clip) = self.clipboard_hint {
            if !self.browser_active && clipboard_height > 0 {
                let clip_block = Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(theme.selected())
                    .title(" Clipboard Detected [Press 'c' or Ctrl+V to Use] ");

                let truncated_clip = if clip.len() > 64 {
                    format!("{}...", &clip[..61])
                } else {
                    clip.clone()
                };
                let clip_text = format!(" [c / Ctrl+V] Quick Paste: {}", truncated_clip);
                let clip_p = Paragraph::new(clip_text)
                    .style(theme.text())
                    .block(clip_block);
                clip_p.render(chunks[2], buf);
            }
        }

        // 4. Center Area: File Browser or Interactive Cards
        if self.browser_active {
            let browser_block = Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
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
            list.render(chunks[3], buf);
        } else {
            let sub_chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
                .split(chunks[3]);

            // Left Card: Interactive Separation Pipelines DAG Selector
            let is_pipelines_focused = self.focus == HomeFocus::Pipelines;
            let recipes_block = Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(if is_pipelines_focused {
                    theme.border_focused()
                } else {
                    theme.border_unfocused()
                })
                .title(if is_pipelines_focused {
                    " ❯ Separation DAG Pipelines [Up/Down / 1-6 Select • Tab Input] "
                } else {
                    " Separation DAG Pipelines [Tab to Select • 1-6 Direct] "
                });

            let pipelines = PipelineMode::all();
            let items: Vec<ListItem> = pipelines
                .iter()
                .enumerate()
                .map(|(i, &mode)| {
                    let is_selected = i == self.selected_pipeline_idx;
                    let bullet = if is_selected { "●" } else { "○" };
                    let prefix = if is_pipelines_focused && is_selected {
                        "❯ "
                    } else {
                        "  "
                    };
                    let (desc1, desc2) = match mode {
                        PipelineMode::Karaoke => ("1. Karaoke", "Lead Vocals, Backing Harmonies, Instrumental"),
                        PipelineMode::Instrumental => ("2. Instrumental", "Dedicated vs Invert Cancellation Blend"),
                        PipelineMode::FourStem => ("3. 4-Stem", "Vocals, Drums, Bass, Other Remainder"),
                        PipelineMode::Acapella => ("4. Acapella", "Dry Lead Vocal Alone + Optional De-reverb"),
                        PipelineMode::SoloMute => ("5. Solo / Mute", "Guitar, Piano, Bass Solo or Mute Mix"),
                        PipelineMode::Cleanup => ("6. Cleanup", "De-reverb, Denoise, Spoken-word Clarity"),
                    };

                    let title_style = if is_selected {
                        theme.highlight()
                    } else {
                        theme.text()
                    };
                    let sub_style = if is_selected {
                        theme.selected()
                    } else {
                        theme.dim()
                    };

                    let active_tag = if is_selected { " (Active)" } else { "" };
                    ListItem::new(vec![
                        ratatui::text::Line::from(vec![
                            ratatui::text::Span::styled(format!("{}[{}] {}{}", prefix, bullet, desc1, active_tag), title_style),
                        ]),
                        ratatui::text::Line::from(vec![
                            ratatui::text::Span::styled(format!("      {}", desc2), sub_style),
                        ]),
                    ])
                })
                .collect();

            let list = List::new(items).block(recipes_block);
            list.render(sub_chunks[0], buf);

            // Right Card: System Engine & Capabilities
            let engine_block = Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(theme.border_unfocused())
                .title(" Engine Capabilities & Acceleration ");

            let engine_info = vec![
                "  • Zero Cloud Invariant:".to_string(),
                "    100% offline, local compute, zero telemetry".to_string(),
                "  • Pure Rust DSP:".to_string(),
                "    STFT outside ONNX graph (>80 dB SNR)".to_string(),
                "  • Dynamic Acceleration:".to_string(),
                "    Intel OpenVINO, CUDA, CoreML, DirectML, CPU".to_string(),
                "  • Input Compatibility:".to_string(),
                "    Local FLAC/WAV/MP3/M4A/OGG, YouTube, SoundCloud".to_string(),
                "  • Export & Remux:".to_string(),
                "    Lossless FLAC, 24/32f WAV, MP3, Video Remux".to_string(),
                "".to_string(),
                "  Press [?] anywhere for keyboard navigation map.".to_string(),
            ];

            let engine_p = Paragraph::new(engine_info.join("\n"))
                .style(theme.text())
                .block(engine_block);
            engine_p.render(sub_chunks[1], buf);
        }

        // 5. Footer / Keybindings
        let footer_text = if self.browser_active {
            " [Up/Down, j/k] Navigate │ [Enter/l] Open │ [Backspace/h] Parent Dir │ [Esc] Close Browser"
        } else if self.focus == HomeFocus::Pipelines {
            " [Up/Down, j/k] Change Pipeline │ [1-6] Direct Select │ [Enter/Tab/Esc] Focus Input │ [q] Quit"
        } else {
            " [Enter] Start │ [Ctrl+V] Paste │ [Tab/1-6] Pipeline │ [b] Browse │ [m] Models │ [d] Doctor │ [q] Quit"
        };

        let footer_p = Paragraph::new(footer_text).style(theme.dim());
        footer_p.render(chunks[4], buf);
    }
}

/// Sanitize pasted strings: strip file:// prefix, terminal escaping backslashes, and quotes
pub fn sanitize_input(input: &str) -> String {
    let mut s = input.trim().to_string();

    if s.starts_with("file://") {
        s = s[7..].to_string();
    }

    if (s.starts_with('\'') && s.ends_with('\'')) || (s.starts_with('"') && s.ends_with('"')) {
        if s.len() >= 2 {
            s = s[1..s.len() - 1].to_string();
        }
    }

    s = s.replace("\\ ", " ");
    s.trim().to_string()
}
