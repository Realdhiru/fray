//! Probe screen: media inspection with clickable Continue & Back buttons.

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::MediaProbe;

use crate::theme::Theme;
use crate::widgets::ui::{draw_button, rect_contains, HitMap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeAction {
    None,
    ProceedToOptions,
    Back,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ProbeHit {
    Back,
    Continue,
}

pub struct ProbeScreen {
    pub input_path: String,
    pub probe: Option<MediaProbe>,
    pub error: Option<String>,
    pub is_probing: bool,
    pub hover_pos: Option<(u16, u16)>,
    hits: HitMap<ProbeHit>,
}

impl ProbeScreen {
    pub fn new(input_path: String) -> Self {
        Self {
            input_path,
            probe: None,
            error: None,
            is_probing: true,
            hover_pos: None,
            hits: HitMap::new(),
        }
    }

    pub fn set_probe_result(&mut self, result: Result<MediaProbe, String>) {
        self.is_probing = false;
        match result {
            Ok(p) => self.probe = Some(p),
            Err(e) => self.error = Some(e),
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> ProbeAction {
        match key.code {
            KeyCode::Enter if self.probe.is_some() => ProbeAction::ProceedToOptions,
            KeyCode::Esc => ProbeAction::Back,
            _ => ProbeAction::None,
        }
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> ProbeAction {
        self.hover_pos = Some((mouse.column, mouse.row));
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                match hit {
                    ProbeHit::Back => return ProbeAction::Back,
                    ProbeHit::Continue if self.probe.is_some() => {
                        return ProbeAction::ProceedToOptions
                    }
                    _ => {}
                }
            }
        }
        ProbeAction::None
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

        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(2), // Header
                Constraint::Min(10),   // Probe details
                Constraint::Length(2), // Action Buttons
                Constraint::Length(2), // Footer
            ])
            .split(content_area);

        let is_remote = self.input_path.starts_with("http://")
            || self.input_path.starts_with("https://")
            || self.input_path.starts_with("ytsearch:")
            || !std::path::Path::new(&self.input_path).exists();
        let title_icon = if is_remote {
            "🌐 REMOTE / SEARCH"
        } else {
            "📁 LOCAL FILE"
        };
        Paragraph::new(format!("PROBE // Media Inspection  [{}]", title_icon))
            .style(theme.header())
            .render(chunks[0], buf);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(format!(" Source: {} ", self.input_path));

        if self.is_probing {
            const SPINNER: &[char] = &['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
            let spin_char = SPINNER[(tick / 2) % SPINNER.len()];
            let dot_count = (tick / 4) % 4;
            let dots = match dot_count {
                0 => "",
                1 => ".",
                2 => "..",
                _ => "...",
            };

            let sub_msg = if is_remote {
                format!(
                    "\n  Fetching audio stream via yt-dlp{}\n  Inspecting format, channels, and sample rate.\n  (Downloaded audio is cached locally for fast re-runs)",
                    dots
                )
            } else {
                format!(
                    "\n  Inspecting audio container and bitstream{}\n  Verifying multichannel layout and sample rate.",
                    dots
                )
            };

            let lines = vec![
                format!("  [ {} ] Analyzing media{}", spin_char, dots),
                sub_msg,
            ];
            Paragraph::new(lines.join("\n"))
                .style(theme.text())
                .block(block)
                .render(chunks[1], buf);
        } else if let Some(ref err) = self.error {
            let msg = format!(
                "  Failed to load media:\n\n  {}\n\n  Click [ ← Back ] or press [Esc] to try another song or file.",
                err
            );
            Paragraph::new(msg)
                .style(theme.error())
                .block(block)
                .render(chunks[1], buf);
        } else if let Some(ref probe) = self.probe {
            let duration_secs = probe.duration_seconds as u64;
            let mins = duration_secs / 60;
            let secs = duration_secs % 60;

            let channel_desc = match probe.channels {
                1 => "Mono (1 channel)",
                2 => "Stereo (2 channels)",
                6 => "5.1 Surround (6 channels)",
                _ => "Multi-channel",
            };

            let bitrate_desc = match probe.bitrate_kbps {
                Some(b) => format!("{} kbps", b),
                None => "Lossless / VBR".to_string(),
            };

            let media_kind = if probe.is_video_container {
                "Video container with audio stream (eligible for video remux)"
            } else {
                "Audio container"
            };

            let title_display = probe.title.as_deref().unwrap_or(&probe.file_path);

            let mut lines = vec![
                format!("  Title:        {}", title_display),
                format!("  Duration:     {:02}:{:02} ({:.1}s)", mins, secs, probe.duration_seconds),
                format!("  Channels:     {}", channel_desc),
                format!("  Sample Rate:  {} Hz", probe.sample_rate),
                format!("  Codec:        {}", probe.codec_name),
                format!("  Bitrate:      {}", bitrate_desc),
                format!("  Media Type:   {}", media_kind),
                "".to_string(),
                "  Ready to separate into individual instrument tracks.".to_string(),
            ];

            if probe.sample_rate != 44100 {
                lines.push(format!(
                    "    * Note: {} Hz will be high-precision sinc resampled for 44.1 kHz neural inference.",
                    probe.sample_rate
                ));
            }

            Paragraph::new(lines.join("\n"))
                .style(theme.text())
                .block(block)
                .render(chunks[1], buf);
        }

        // Action Buttons Row
        let act = chunks[2];
        let max_r = act.x + act.width;
        let mut bx = act.x + 1;

        let back_est = Rect::new(bx, act.y, 10, 1);
        let r_back = draw_button(
            buf,
            bx,
            act.y,
            max_r,
            "← Back",
            theme.button(false, false, self.is_hovered(back_est)),
        );
        self.hits.push(r_back, ProbeHit::Back);
        bx = r_back.x + r_back.width + 2;

        if self.probe.is_some() {
            let label = "▶ Configure & Separate →";
            let cont_est = Rect::new(bx, act.y, label.chars().count() as u16 + 2, 1);
            let r_cont = draw_button(
                buf,
                bx,
                act.y,
                max_r,
                label,
                theme.button(false, true, self.is_hovered(cont_est)),
            );
            self.hits.push(r_cont, ProbeHit::Continue);
        }

        let footer_text = if self.probe.is_some() {
            " Click [▶ Configure & Separate →] or press [Enter]  │  [Esc] Back"
        } else {
            " Click [← Back] or press [Esc] to return Home"
        };
        Paragraph::new(footer_text).style(theme.dim()).render(chunks[3], buf);
    }
}
