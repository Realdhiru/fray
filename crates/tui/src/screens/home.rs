//! Home screen: song search / URL / local file input, mouse-clickable buttons,
//! engine selection, interactive file browser, and fluid animations.

use std::fs;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Widget},
};

use crate::theme::Theme;
use crate::widgets::ui::{draw_button, rect_contains, HitMap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HomeAction {
    None,
    Submit {
        input: String,
        model_id: String,
    },
    OpenModels,
    OpenSettings,
    OpenDoctor,
    OpenHelp,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum HomeHit {
    NavModels,
    NavSettings,
    NavDoctor,
    NavHelp,
    NavQuit,
    FocusInput,
    PasteClipboard,
    PasteAndGo,
    ToggleBrowser,
    StartSubmit,
    SelectEngine(usize),
    BrowserRow(usize),
    BrowserParent,
    BrowserOpen,
    BrowserClose,
}

const ENGINES: &[(&str, &str, &str)] = &[
    (
        "htdemucs-6s",
        "HTDemucs 6-Stem (Recommended • 136 MB)",
        "Vocals, Drums, Bass, Guitar, Piano, Other",
    ),
    (
        "bs-roformer-sw-6stem",
        "BS-Roformer SW 6-Stem (Studio • 336 MB)",
        "Vocals, Drums, Bass, Guitar, Piano, Other",
    ),
    (
        "htdemucs-4stem",
        "HTDemucs 4-Stem (Compact • 166 MB)",
        "Vocals, Drums, Bass, Other",
    ),
];

pub struct HomeScreen {
    pub input: String,
    pub cursor_idx: usize,
    pub browser_active: bool,
    pub browser_dir: PathBuf,
    pub browser_entries: Vec<PathBuf>,
    pub browser_selected: usize,
    pub clipboard_hint: Option<String>,
    pub selected_engine_idx: usize,
    pub hover_pos: Option<(u16, u16)>,
    hits: HitMap<HomeHit>,
}

/// Retrieve text from system clipboard with Wayland / X11 fallback.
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
        if let Ok(output) = std::process::Command::new("xclip")
            .args(["-selection", "clipboard", "-o"])
            .output()
        {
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
            browser_active: false,
            browser_dir: current_dir,
            browser_entries: Vec::new(),
            browser_selected: 0,
            clipboard_hint: None,
            selected_engine_idx: 0,
            hover_pos: None,
            hits: HitMap::new(),
        };
        screen.refresh_browser();
        screen.check_clipboard();
        screen
    }

    pub fn selected_model_id(&self) -> String {
        ENGINES
            .get(self.selected_engine_idx)
            .map(|e| e.0.to_string())
            .unwrap_or_else(|| "htdemucs-6s".to_string())
    }

    pub fn check_clipboard(&mut self) {
        self.clipboard_hint = get_system_clipboard();
    }

    pub fn refresh_browser(&mut self) {
        self.browser_entries.clear();
        if let Ok(entries) = fs::read_dir(&self.browser_dir) {
            let mut list: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|de| de.path()))
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .map(|name| !name.starts_with('.'))
                        .unwrap_or(false)
                })
                .collect();

            list.sort_by(|a, b| {
                let a_dir = a.is_dir();
                let b_dir = b.is_dir();
                if a_dir && !b_dir {
                    std::cmp::Ordering::Less
                } else if !a_dir && b_dir {
                    std::cmp::Ordering::Greater
                } else {
                    a.file_name().cmp(&b.file_name())
                }
            });

            self.browser_entries = list;
            self.browser_selected = self
                .browser_selected
                .min(self.browser_entries.len().saturating_sub(1));
        }
    }

    fn submit_current(&self) -> HomeAction {
        let sanitized = sanitize_input(&self.input);
        if sanitized.is_empty() {
            HomeAction::None
        } else {
            HomeAction::Submit {
                input: sanitized,
                model_id: self.selected_model_id(),
            }
        }
    }

    fn open_selected_browser_entry(&mut self) -> HomeAction {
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
                    model_id: self.selected_model_id(),
                };
            }
        }
        HomeAction::None
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> HomeAction {
        if self.browser_active {
            match key.code {
                KeyCode::Esc => self.browser_active = false,
                KeyCode::Up => {
                    if self.browser_selected > 0 {
                        self.browser_selected -= 1;
                    }
                }
                KeyCode::Down => {
                    if self.browser_selected + 1 < self.browser_entries.len() {
                        self.browser_selected += 1;
                    }
                }
                KeyCode::Backspace | KeyCode::Left => {
                    if let Some(parent) = self.browser_dir.parent() {
                        self.browser_dir = parent.to_path_buf();
                        self.browser_selected = 0;
                        self.refresh_browser();
                    }
                }
                KeyCode::Enter | KeyCode::Right => {
                    return self.open_selected_browser_entry();
                }
                _ => {}
            }
            return HomeAction::None;
        }

        // Ctrl+V or Shift+Insert pastes anywhere
        if (matches!(key.code, KeyCode::Char('v') | KeyCode::Char('V'))
            && key.modifiers.contains(KeyModifiers::CONTROL))
            || (key.code == KeyCode::Insert && key.modifiers.contains(KeyModifiers::SHIFT))
        {
            if let Some(clip) = get_system_clipboard() {
                self.handle_paste(&clip);
            }
            return HomeAction::None;
        }

        match key.code {
            KeyCode::Esc => HomeAction::Quit,
            KeyCode::Tab => {
                self.selected_engine_idx = (self.selected_engine_idx + 1) % ENGINES.len();
                HomeAction::None
            }
            KeyCode::Up => {
                if self.selected_engine_idx > 0 {
                    self.selected_engine_idx -= 1;
                } else {
                    self.selected_engine_idx = ENGINES.len() - 1;
                }
                HomeAction::None
            }
            KeyCode::Down => {
                self.selected_engine_idx = (self.selected_engine_idx + 1) % ENGINES.len();
                HomeAction::None
            }
            KeyCode::Enter => self.submit_current(),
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

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> HomeAction {
        self.hover_pos = Some((mouse.column, mouse.row));

        match mouse.kind {
            MouseEventKind::ScrollUp if self.browser_active => {
                if self.browser_selected > 0 {
                    self.browser_selected -= 1;
                }
            }
            MouseEventKind::ScrollDown if self.browser_active => {
                if self.browser_selected + 1 < self.browser_entries.len() {
                    self.browser_selected += 1;
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                    match hit {
                        HomeHit::NavModels => return HomeAction::OpenModels,
                        HomeHit::NavSettings => return HomeAction::OpenSettings,
                        HomeHit::NavDoctor => return HomeAction::OpenDoctor,
                        HomeHit::NavHelp => return HomeAction::OpenHelp,
                        HomeHit::NavQuit => return HomeAction::Quit,
                        HomeHit::FocusInput => {}
                        HomeHit::PasteClipboard => {
                            if let Some(clip) = get_system_clipboard() {
                                self.input = sanitize_input(&clip);
                                self.cursor_idx = self.input.len();
                            }
                        }
                        HomeHit::PasteAndGo => {
                            if let Some(clip) = get_system_clipboard() {
                                self.input = sanitize_input(&clip);
                                self.cursor_idx = self.input.len();
                                return self.submit_current();
                            }
                        }
                        HomeHit::ToggleBrowser => {
                            self.browser_active = !self.browser_active;
                            if self.browser_active {
                                self.refresh_browser();
                            }
                        }
                        HomeHit::StartSubmit => {
                            return self.submit_current();
                        }
                        HomeHit::SelectEngine(idx) => {
                            if idx < ENGINES.len() {
                                self.selected_engine_idx = idx;
                            }
                        }
                        HomeHit::BrowserRow(idx) => {
                            if self.browser_selected == idx {
                                return self.open_selected_browser_entry();
                            } else {
                                self.browser_selected = idx;
                            }
                        }
                        HomeHit::BrowserParent => {
                            if let Some(parent) = self.browser_dir.parent() {
                                self.browser_dir = parent.to_path_buf();
                                self.browser_selected = 0;
                                self.refresh_browser();
                            }
                        }
                        HomeHit::BrowserOpen => {
                            return self.open_selected_browser_entry();
                        }
                        HomeHit::BrowserClose => {
                            self.browser_active = false;
                        }
                    }
                }
            }
            _ => {}
        }
        HomeAction::None
    }

    pub fn handle_paste(&mut self, text: &str) {
        let cleaned = sanitize_input(text);
        self.input.insert_str(self.cursor_idx, &cleaned);
        self.cursor_idx += cleaned.len();
    }

    fn is_hovered(&self, rect: Rect) -> bool {
        self.hover_pos
            .map(|(c, r)| rect_contains(rect, c, r))
            .unwrap_or(false)
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme, tick: usize) {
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

        // Animated audio spectrum visualizer
        let spectrum_chars = [' ', '▂', '▃', '▄', '▅', '▆', '▇', '█', '▇', '▆', '▅', '▄', '▃'];
        let mut visualizer = String::with_capacity(16);
        for i in 0..12 {
            let idx = (tick / 2 + i * 2) % spectrum_chars.len();
            visualizer.push(spectrum_chars[idx]);
        }

        let show_banner = area.height >= 26;
        let banner_height = if show_banner { 5 } else { 2 };
        let clipboard_height = if self.clipboard_hint.is_some() && !self.browser_active {
            3
        } else {
            0
        };

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),                // Top Clickable Nav Bar
                Constraint::Length(banner_height),    // Banner
                Constraint::Length(3),                // Input Box
                Constraint::Length(2),                // Action Buttons Row
                Constraint::Length(clipboard_height), // Clipboard Quick-Paste
                Constraint::Min(8),                   // Engine Selector / Info or Browser
                Constraint::Length(2),                // Clean Status Footer
            ])
            .split(content_area);

        // 0. Top Navigation Bar (Mouse-clickable buttons)
        let nav = chunks[0];
        buf.set_string(
            nav.x,
            nav.y,
            format!(" FRAY // Multi-Instrument Stem Studio  ♫ [ {} ]", visualizer),
            theme.header(),
        );
        let mut bx = nav.x + nav.width.saturating_sub(48);
        let max_r = nav.x + nav.width;
        let nav_buttons = [
            ("Models", HomeHit::NavModels, false),
            ("Settings", HomeHit::NavSettings, false),
            ("Doctor", HomeHit::NavDoctor, false),
            ("?", HomeHit::NavHelp, false),
            ("Quit", HomeHit::NavQuit, false),
        ];
        for (label, act, primary) in nav_buttons {
            let est_w = label.chars().count() as u16 + 2;
            let probe_rect = Rect::new(bx, nav.y, est_w, 1);
            let hovered = self.is_hovered(probe_rect);
            let rect = draw_button(
                buf,
                bx,
                nav.y,
                max_r,
                label,
                theme.button(false, primary, hovered),
            );
            self.hits.push(rect, act);
            bx = rect.x + rect.width + 1;
        }

        // 1. Header Banner
        if show_banner {
            let banner_lines = vec![
                "  ███████╗██████╗  █████╗ ██╗   ██╗   Separate Every Instrument Individually".to_string(),
                "  ██╔════╝██╔══██╗██╔══██╗╚██╗ ██╔╝   Vocals • Drums • Bass • Guitar • Piano • Other".to_string(),
                "  █████╗  ██████╔╝███████║ ╚████╔╝    100% Local AI  •  Real-time Multitrack Mixer".to_string(),
                "  ██╔══╝  ██╔══██╗██╔══██║  ╚██╔╝     Click controls with mouse or use arrows / Enter".to_string(),
                "  ╚═╝     ╚═╝  ╚═╝╚═╝  ╚═╝   ╚═╝  ".to_string(),
            ];
            let banner_p = Paragraph::new(banner_lines.join("\n")).style(theme.header());
            banner_p.render(chunks[1], buf);
        }

        // 2. Source Input Box
        let is_input_focused = !self.browser_active;
        let input_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(if is_input_focused {
                theme.border_focused()
            } else {
                theme.border_unfocused()
            })
            .title(" ❯ Song Name, YouTube/SoundCloud URL, or Local File ");

        let mut inner_input = self.input.clone();
        if is_input_focused && self.cursor_idx <= inner_input.len() {
            let cursor_char = if (tick / 6) % 2 == 0 { '█' } else { '▏' };
            inner_input.insert(self.cursor_idx, cursor_char);
        }

        let input_content = if self.input.is_empty() && is_input_focused {
            "Type song title (e.g. 'no. no. no. NAOKO GUSHIMA'), paste link (Ctrl+V), or click Browse...".to_string()
        } else {
            inner_input
        };

        let input_style = if self.input.is_empty() && is_input_focused {
            theme.dim()
        } else {
            theme.text()
        };

        let input_p = Paragraph::new(format!("  ❯ {}", input_content))
            .style(input_style)
            .block(input_block);
        input_p.render(chunks[2], buf);
        self.hits.push(chunks[2], HomeHit::FocusInput);

        // 3. Clickable Action Buttons Row
        let act_row = chunks[3];
        let mut ax = act_row.x + 1;
        let act_max_r = act_row.x + act_row.width;

        let paste_rect_est = Rect::new(ax, act_row.y, 17, 1);
        let r_paste = draw_button(
            buf,
            ax,
            act_row.y,
            act_max_r,
            "📋 Paste (Ctrl+V)",
            theme.button(false, false, self.is_hovered(paste_rect_est)),
        );
        self.hits.push(r_paste, HomeHit::PasteClipboard);
        ax = r_paste.x + r_paste.width + 2;

        let browse_label = if self.browser_active {
            "📁 Close Browser"
        } else {
            "📁 Browse Files"
        };
        let browse_rect_est = Rect::new(ax, act_row.y, browse_label.chars().count() as u16 + 2, 1);
        let r_browse = draw_button(
            buf,
            ax,
            act_row.y,
            act_max_r,
            browse_label,
            theme.button(self.browser_active, false, self.is_hovered(browse_rect_est)),
        );
        self.hits.push(r_browse, HomeHit::ToggleBrowser);
        ax = r_browse.x + r_browse.width + 2;

        let can_start = !self.input.trim().is_empty();
        let start_label = "▶ Separate Instruments →";
        let start_rect_est = Rect::new(ax, act_row.y, start_label.chars().count() as u16 + 2, 1);
        let r_start = draw_button(
            buf,
            ax,
            act_row.y,
            act_max_r,
            start_label,
            theme.button(false, can_start, self.is_hovered(start_rect_est)),
        );
        self.hits.push(r_start, HomeHit::StartSubmit);

        // 4. Optional Clipboard Quick-Paste Card
        if let Some(ref clip) = self.clipboard_hint {
            if !self.browser_active && clipboard_height > 0 {
                let clip_area = chunks[4];
                let clip_block = Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(theme.selected())
                    .title(" Clipboard Ready (Click to Paste & Separate) ");

                let truncated = if clip.len() > 64 {
                    format!("{}...", &clip[..61])
                } else {
                    clip.clone()
                };
                let clip_p = Paragraph::new(format!("  Click here to load: {}", truncated))
                    .style(theme.text())
                    .block(clip_block);
                clip_p.render(clip_area, buf);
                self.hits.push(clip_area, HomeHit::PasteAndGo);
            }
        }

        // 5. Center Area: Interactive File Browser OR Engine + Info Cards
        if self.browser_active {
            let b_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(2), Constraint::Min(6)])
                .split(chunks[5]);

            let bar = b_chunks[0];
            let mut bx = bar.x + 1;
            let b_max = bar.x + bar.width;

            let p_est = Rect::new(bx, bar.y, 18, 1);
            let r_parent = draw_button(
                buf,
                bx,
                bar.y,
                b_max,
                "↑ Parent Folder",
                theme.button(false, false, self.is_hovered(p_est)),
            );
            self.hits.push(r_parent, HomeHit::BrowserParent);
            bx = r_parent.x + r_parent.width + 2;

            let o_est = Rect::new(bx, bar.y, 16, 1);
            let r_open = draw_button(
                buf,
                bx,
                bar.y,
                b_max,
                "✓ Open Selected",
                theme.button(false, true, self.is_hovered(o_est)),
            );
            self.hits.push(r_open, HomeHit::BrowserOpen);
            bx = r_open.x + r_open.width + 2;

            let c_est = Rect::new(bx, bar.y, 10, 1);
            let r_close = draw_button(
                buf,
                bx,
                bar.y,
                b_max,
                "✕ Close",
                theme.button(false, false, self.is_hovered(c_est)),
            );
            self.hits.push(r_close, HomeHit::BrowserClose);

            let browser_block = Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(theme.border_focused())
                .title(format!(" Files in: {} (Click row or Scroll) ", self.browser_dir.display()));

            let inner_browser = browser_block.inner(b_chunks[1]);
            browser_block.render(b_chunks[1], buf);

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

            let list = List::new(items);
            list.render(inner_browser, buf);

            // Register each visible file row for direct mouse click
            for (i, _) in self.browser_entries.iter().enumerate() {
                let row_y = inner_browser.y + i as u16;
                if row_y >= inner_browser.y + inner_browser.height {
                    break;
                }
                self.hits.push(
                    Rect::new(inner_browser.x, row_y, inner_browser.width, 1),
                    HomeHit::BrowserRow(i),
                );
            }
        } else {
            let sub_chunks = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
                .split(chunks[5]);

            // Left Card: Interactive Separation Engine Selector
            let eng_block = Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(theme.border_unfocused())
                .title(" Separation Engine (Click to Select) ");
            let eng_inner = eng_block.inner(sub_chunks[0]);
            eng_block.render(sub_chunks[0], buf);

            let mut curr_y = eng_inner.y;
            for (i, (_, title, stems_desc)) in ENGINES.iter().enumerate() {
                if curr_y + 2 > eng_inner.y + eng_inner.height {
                    break;
                }
                let is_selected = i == self.selected_engine_idx;
                let row_rect = Rect::new(eng_inner.x, curr_y, eng_inner.width, 2);
                let hovered = self.is_hovered(row_rect);

                let bullet = if is_selected { "●" } else { "○" };
                let title_style = if is_selected || hovered {
                    theme.highlight()
                } else {
                    theme.text()
                };
                let sub_style = if is_selected {
                    theme.selected()
                } else {
                    theme.dim()
                };

                let line1 = Line::from(Span::styled(
                    format!(" ({}) {}", bullet, title),
                    title_style,
                ));
                let line2 = Line::from(Span::styled(
                    format!("     Stems: {}", stems_desc),
                    sub_style,
                ));
                Paragraph::new(vec![line1, line2]).render(row_rect, buf);
                self.hits.push(row_rect, HomeHit::SelectEngine(i));

                curr_y += 3;
            }

            // Right Card: What You Get
            let info_block = Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(theme.border_unfocused())
                .title(" Individual Instrument Control ");

            let info_lines = vec![
                "  No rigid presets or confusing modes.".to_string(),
                "".to_string(),
                "  1. Every instrument is extracted as its own stem:".to_string(),
                "     Vocals, Drums, Bass, Guitar, Piano, Other".to_string(),
                "".to_string(),
                "  2. Live Multi-Track Studio Mixer:".to_string(),
                "     • Mute / Solo any component with one click".to_string(),
                "     • Adjust each stem's volume independently (0–200%)".to_string(),
                "     • Click waveform to seek, A/B compare vs original".to_string(),
                "".to_string(),
                "  3. Flexible Export:".to_string(),
                "     Save individual stems OR your exact custom mix".to_string(),
                "     directly to ~/Downloads/fray".to_string(),
            ];

            let info_p = Paragraph::new(info_lines.join("\n"))
                .style(theme.text())
                .block(info_block);
            info_p.render(sub_chunks[1], buf);
        }

        // 6. Clean Footer
        let footer_text = if self.browser_active {
            " Click item to select/open (double-click opens)  │  [↑/↓] Navigate  │  [Enter] Open  │  [Esc] Close"
        } else {
            " Click any button or option  │  [Enter] Separate  │  [Ctrl+V] Paste  │  [↑/↓] Engine  │  [Esc] Quit"
        };
        Paragraph::new(footer_text).style(theme.dim()).render(chunks[6], buf);
    }
}

/// Sanitize pasted strings: strip file:// prefix, terminal escaping backslashes, and quotes.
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
