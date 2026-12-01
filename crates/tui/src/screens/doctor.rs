//! Doctor screen: system diagnostics with clickable Close button.

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::doctor::{run_diagnostics, DoctorReport};

use crate::theme::Theme;
use crate::widgets::ui::{draw_button, rect_contains, HitMap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoctorAction {
    None,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DoctorHit {
    Back,
}

pub struct DoctorScreen {
    pub report: DoctorReport,
    pub hover_pos: Option<(u16, u16)>,
    hits: HitMap<DoctorHit>,
}

impl DoctorScreen {
    pub fn new() -> Self {
        let report = run_diagnostics();
        Self {
            report,
            hover_pos: None,
            hits: HitMap::new(),
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> DoctorAction {
        match key.code {
            KeyCode::Esc | KeyCode::Enter => DoctorAction::Close,
            _ => DoctorAction::None,
        }
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> DoctorAction {
        self.hover_pos = Some((mouse.column, mouse.row));
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            if let Some(DoctorHit::Back) = self.hits.hit(mouse.column, mouse.row) {
                return DoctorAction::Close;
            }
        }
        DoctorAction::None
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
                Constraint::Min(14),   // Report
                Constraint::Length(2), // Button
                Constraint::Length(2), // Footer
            ])
            .split(content_area);

        Paragraph::new("DOCTOR // Environment & Hardware Diagnostics")
            .style(theme.header())
            .render(chunks[0], buf);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" System Health & Provider Readiness ");

        let mut lines = Vec::new();
        let hw = &self.report.hardware;
        lines.push("  HARDWARE & SYSTEM:".to_string());
        lines.push(format!(
            "    * CPU:              {} ({} physical cores, {} logical threads)",
            hw.cpu_brand, hw.physical_cores, hw.logical_cores
        ));
        lines.push(format!(
            "    * Memory:           {} MB total, {} MB available",
            hw.total_memory_mb, hw.available_memory_mb
        ));

        let mut gpus = Vec::new();
        if hw.has_nvidia_gpu {
            gpus.push("NVIDIA CUDA GPU");
        }
        if hw.has_amd_gpu {
            gpus.push("AMD ROCm / MIGraphX GPU");
        }
        if hw.has_intel_gpu {
            gpus.push("Intel iGPU / ARC GPU");
        }
        if hw.has_apple_silicon {
            gpus.push("Apple Silicon Neural Engine (ANE)");
        }
        let gpu_str = if gpus.is_empty() {
            "CPU baseline only (no discrete accelerator detected)".to_string()
        } else {
            gpus.join(", ")
        };
        lines.push(format!("    * Accelerators:     {}", gpu_str));
        lines.push("".to_string());

        lines.push("  INFERENCE ENGINE & PROVIDERS:".to_string());
        lines.push(format!(
            "    * Recommended:      {}",
            hw.recommended_provider.display_name()
        ));
        lines.push(format!("    * Selection Reason: {}", hw.recommended_reason));
        lines.push("".to_string());

        lines.push("  AUDIO SUBSYSTEM (CPAL):".to_string());
        let dev_name = self
            .report
            .audio_device_name
            .as_deref()
            .unwrap_or("Default System Output Device");
        let dev_status = if self.report.audio_device_ok {
            "Ready (Stereo stream configured)"
        } else {
            "Unavailable"
        };
        lines.push(format!("    * Device:           {} [{}]", dev_name, dev_status));
        lines.push("".to_string());

        lines.push("  EXTERNAL TOOLS:".to_string());
        let ytdlp_str = match (&self.report.ytdlp_version, &self.report.ytdlp_path) {
            (Some(v), Some(p)) => format!("{} ({})", v, p),
            (Some(v), None) => format!("Installed ({})", v),
            (None, _) => "Not in PATH or ~/.local/share/fray/bin (auto-downloads on first remote query)".to_string(),
        };
        let ffmpeg_str = match &self.report.ffmpeg_version {
            Some(v) => format!("Installed ({})", v),
            None => "Not installed (pure Rust decoding & encoding active)".to_string(),
        };
        lines.push(format!("    * yt-dlp:           {}", ytdlp_str));
        lines.push(format!("    * ffmpeg:           {}", ffmpeg_str));

        if !self.report.actionable_fixes.is_empty() {
            lines.push("".to_string());
            lines.push("  NOTES:".to_string());
            for fix in &self.report.actionable_fixes {
                lines.push(format!("    * {}", fix));
            }
        }

        Paragraph::new(lines.join("\n"))
            .style(theme.text())
            .block(block)
            .render(chunks[1], buf);

        let act = chunks[2];
        let r_back = draw_button(
            buf,
            act.x + 1,
            act.y,
            act.x + act.width,
            "← Back",
            theme.button(false, false, self.is_hovered(Rect::new(act.x + 1, act.y, 10, 1))),
        );
        self.hits.push(r_back, DoctorHit::Back);

        Paragraph::new(" Click [← Back] or press [Esc] / [Enter] to return")
            .style(theme.dim())
            .render(chunks[3], buf);
    }
}
