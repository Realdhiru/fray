//! Probe screen: inspections of audio/video metadata and source characteristics.

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::MediaProbe;

use crate::theme::Theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeAction {
    None,
    ProceedToOptions,
    Back,
}

pub struct ProbeScreen {
    pub input_path: String,
    pub probe: Option<MediaProbe>,
    pub error: Option<String>,
    pub is_probing: bool,
}

impl ProbeScreen {
    pub fn new(input_path: String) -> Self {
        Self {
            input_path,
            probe: None,
            error: None,
            is_probing: true,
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
            KeyCode::Esc | KeyCode::Char('b') => ProbeAction::Back,
            _ => ProbeAction::None,
        }
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme, tick: usize) {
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
                Constraint::Min(10),   // Probe details
                Constraint::Length(3), // Footer keybinds
            ])
            .split(content_area);

        // Header
        let is_remote = self.input_path.starts_with("http://")
            || self.input_path.starts_with("https://")
            || self.input_path.starts_with("ytsearch:");
        let title_icon = if is_remote { "🌐 REMOTE SOURCE" } else { "📁 LOCAL FILE" };
        let header_p = Paragraph::new(format!("PROBE // Media Inspection  [{}]", title_icon))
            .style(theme.header());
        header_p.render(chunks[0], buf);

        // Content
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
                    "\n  Fetching remote stream metadata via yt-dlp{} \n  Analyzing audio format, container stream, and sample rate.\n  (Remote audio will be cached locally for instant subsequent re-runs)",
                    dots
                )
            } else {
                format!(
                    "\n  Inspecting container headers and decoding bitstream{} \n  Verifying multichannel layout, sample rate, and integrity.",
                    dots
                )
            };

            let lines = vec![
                format!("  [ {} ] Analyzing source media stream{}", spin_char, dots),
                sub_msg,
            ];
            let p = Paragraph::new(lines.join("\n")).style(theme.text()).block(block);
            p.render(chunks[1], buf);
        } else if let Some(ref err) = self.error {
            let msg = format!("  Failed to probe media:\n\n  {}\n\n  Press [Esc] or [b] to return to Home.", err);
            let p = Paragraph::new(msg).style(theme.error()).block(block);
            p.render(chunks[1], buf);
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
                "Video container with audio stream (eligible for audio remux)"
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
                "  Diagnostic Observations:".to_string(),
            ];

            if probe.channels == 1 {
                lines.push("    * Note: Mono source detected. Panning separation cues unavailable.".to_string());
            }
            if let Some(b) = probe.bitrate_kbps {
                if b < 128 {
                    lines.push(format!("    * Warning: Low source bitrate ({} kbps). High-frequency stem artifacts may occur.", b));
                }
            }
            if probe.duration_seconds > 600.0 {
                lines.push("    * Note: Extended track duration (> 10 min). Chunk streaming active to conserve RAM.".to_string());
            }
            if probe.is_video_container {
                lines.push("    * Remux: Target output can replace audio directly inside original video.".to_string());
            }

            let p = Paragraph::new(lines.join("\n"))
                .style(theme.text())
                .block(block);
            p.render(chunks[1], buf);
        }

        // Footer
        let footer_text = if self.probe.is_some() {
            "  [Enter] Configure Pipeline & Options  •  [Esc / b] Back to Home"
        } else {
            "  [Esc / b] Back to Home"
        };
        let footer_p = Paragraph::new(footer_text).style(theme.dim());
        footer_p.render(chunks[2], buf);
    }
}
