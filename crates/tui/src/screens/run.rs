//! Run screen: live separation progress, chunk telemetry, ETA, and clickable controls.

use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::engine::inference::InferenceProgress;

use crate::theme::Theme;
use crate::widgets::ui::{draw_button, rect_contains, HitMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineStage {
    Pending,
    Downloading,
    Decoding,
    Inference,
    Mixing,
    Completed,
    Failed,
    Canceled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunAction {
    None,
    Cancel,
    ProceedToPreview,
    BackToOptions,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RunHit {
    Cancel,
    OpenMixer,
    Back,
}

pub struct RunScreen {
    pub stage: PipelineStage,
    pub stage_desc: String,
    pub current_chunk: usize,
    pub total_chunks: usize,
    pub chunk_fraction: f32,
    pub elapsed_secs: f32,
    pub eta_secs: f32,
    pub memory_mb: u64,
    pub active_provider: String,
    pub null_residual_db: Option<f32>,
    pub error_message: Option<String>,
    pub start_time: Instant,
    pub hover_pos: Option<(u16, u16)>,
    hits: HitMap<RunHit>,
}

impl RunScreen {
    pub fn new(active_provider: String) -> Self {
        Self {
            stage: PipelineStage::Pending,
            stage_desc: "Preparing model weights and decoding audio...".to_string(),
            current_chunk: 0,
            total_chunks: 1,
            chunk_fraction: 0.0,
            elapsed_secs: 0.0,
            eta_secs: 0.0,
            memory_mb: 0,
            active_provider,
            null_residual_db: None,
            error_message: None,
            start_time: Instant::now(),
            hover_pos: None,
            hits: HitMap::new(),
        }
    }

    pub fn update_progress(&mut self, progress: &InferenceProgress) {
        self.current_chunk = progress.current_chunk;
        self.total_chunks = progress.total_chunks;
        self.chunk_fraction = progress.progress_ratio;
        self.elapsed_secs = progress.elapsed_seconds;
        self.eta_secs = progress.eta_seconds;
        self.active_provider = progress.active_provider.clone();
        self.memory_mb = progress.ram_usage_mb;
        self.stage_desc = progress.stage.clone();

        if progress.progress_ratio >= 1.0 {
            self.stage = PipelineStage::Completed;
        } else if self.stage == PipelineStage::Pending {
            self.stage = PipelineStage::Inference;
        }
    }

    pub fn set_stage(&mut self, stage: PipelineStage, desc: &str) {
        self.stage = stage;
        self.stage_desc = desc.to_string();
    }

    pub fn set_error(&mut self, err: String) {
        self.stage = PipelineStage::Failed;
        self.error_message = Some(err);
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> RunAction {
        match key.code {
            KeyCode::Esc => {
                if self.stage == PipelineStage::Completed {
                    RunAction::ProceedToPreview
                } else if matches!(self.stage, PipelineStage::Failed | PipelineStage::Canceled) {
                    RunAction::BackToOptions
                } else {
                    RunAction::Cancel
                }
            }
            KeyCode::Enter if self.stage == PipelineStage::Completed => RunAction::ProceedToPreview,
            KeyCode::Enter if matches!(self.stage, PipelineStage::Failed | PipelineStage::Canceled) => {
                RunAction::BackToOptions
            }
            _ => RunAction::None,
        }
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> RunAction {
        self.hover_pos = Some((mouse.column, mouse.row));
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                match hit {
                    RunHit::Cancel => return RunAction::Cancel,
                    RunHit::OpenMixer => return RunAction::ProceedToPreview,
                    RunHit::Back => return RunAction::BackToOptions,
                }
            }
        }
        RunAction::None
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
                Constraint::Min(12),   // Progress details
                Constraint::Length(2), // Buttons
                Constraint::Length(2), // Footer
            ])
            .split(content_area);

        let spectrum_chars = [' ', '▂', '▃', '▄', '▅', '▆', '▇', '█', '▇', '▆', '▅', '▄', '▃'];
        let mut visualizer = String::with_capacity(16);
        for i in 0..10 {
            let idx = (tick / 2 + i * 2) % spectrum_chars.len();
            visualizer.push(spectrum_chars[idx]);
        }

        let header_str = if self.stage == PipelineStage::Completed {
            "RUN // Neural Separation  ✔ COMPLETE".to_string()
        } else if self.stage == PipelineStage::Failed {
            "RUN // Neural Separation  ✖ FAILED".to_string()
        } else {
            format!("RUN // Neural Separation  ♫ [ {} ]", visualizer)
        };
        Paragraph::new(header_str).style(theme.header()).render(chunks[0], buf);

        let block_title = format!(" Active Engine: [{}] ", self.active_provider);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(block_title);

        const SPINNER: &[char] = &['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
        let spin_char = SPINNER[(tick / 2) % SPINNER.len()];

        let mut lines = Vec::new();
        let stage_name = match self.stage {
            PipelineStage::Pending => format!("{} Initializing runtime & downloading model if needed...", spin_char),
            PipelineStage::Downloading => format!("{} Downloading remote media via yt-dlp...", spin_char),
            PipelineStage::Decoding => format!("{} Decoding audio & resampling to 44.1 kHz...", spin_char),
            PipelineStage::Inference => format!("{} Extracting all instruments locally...", spin_char),
            PipelineStage::Mixing => format!("{} Preparing multi-track mixer stems...", spin_char),
            PipelineStage::Completed => "✔ Complete! All individual instruments separated".to_string(),
            PipelineStage::Failed => "✖ Separation failed".to_string(),
            PipelineStage::Canceled => "⊘ Canceled by user (completed chunks cached)".to_string(),
        };

        lines.push(format!("  Stage:           {}", stage_name));
        lines.push(format!("  Status:          {}", self.stage_desc));
        lines.push("".to_string());

        let bar_width = (content_width as usize).saturating_sub(20).max(10);
        let percent = (self.chunk_fraction * 100.0).clamp(0.0, 100.0);
        let filled = ((self.chunk_fraction.clamp(0.0, 1.0) * bar_width as f32).round() as usize).min(bar_width);
        let empty = bar_width.saturating_sub(filled);

        lines.push(format!(
            "  Progress:        [{}{}] {:>5.1}%",
            "█".repeat(filled),
            "░".repeat(empty),
            percent
        ));
        lines.push("".to_string());

        let elapsed_secs = if self.stage == PipelineStage::Completed || self.elapsed_secs > 0.0 {
            self.elapsed_secs
        } else {
            self.start_time.elapsed().as_secs_f32()
        };
        let elapsed_mins = (elapsed_secs as u64) / 60;
        let elapsed_s = (elapsed_secs as u64) % 60;
        let eta_mins = (self.eta_secs as u64) / 60;
        let eta_s = (self.eta_secs as u64) % 60;

        lines.push(format!(
            "  Telemetry:       Chunks {}/{}  •  Elapsed {:02}:{:02}  •  ETA {:02}:{:02}  •  RAM {} MB",
            self.current_chunk, self.total_chunks, elapsed_mins, elapsed_s, eta_mins, eta_s, self.memory_mb
        ));

        if let Some(snr) = self.null_residual_db {
            lines.push(format!("  Accuracy:        Null Test Residual Error: {:.1} dB", snr));
        }

        if let Some(ref err) = self.error_message {
            lines.push("".to_string());
            lines.push(format!("  Error Details:   {}", err));
        }

        Paragraph::new(lines.join("\n"))
            .style(if self.stage == PipelineStage::Failed {
                theme.error()
            } else if self.stage == PipelineStage::Completed {
                theme.success()
            } else {
                theme.text()
            })
            .block(block)
            .render(chunks[1], buf);

        // Action Buttons
        let act = chunks[2];
        let max_r = act.x + act.width;
        let bx = act.x + 1;

        if self.stage == PipelineStage::Completed {
            let lbl = "▶ Open Studio Mixer →";
            let est = Rect::new(bx, act.y, lbl.chars().count() as u16 + 2, 1);
            let r = draw_button(
                buf,
                bx,
                act.y,
                max_r,
                lbl,
                theme.button(false, true, self.is_hovered(est)),
            );
            self.hits.push(r, RunHit::OpenMixer);
        } else if matches!(self.stage, PipelineStage::Failed | PipelineStage::Canceled) {
            let lbl = "← Back to Options";
            let est = Rect::new(bx, act.y, lbl.chars().count() as u16 + 2, 1);
            let r = draw_button(
                buf,
                bx,
                act.y,
                max_r,
                lbl,
                theme.button(false, false, self.is_hovered(est)),
            );
            self.hits.push(r, RunHit::Back);
        } else {
            let lbl = "✕ Cancel Separation";
            let est = Rect::new(bx, act.y, lbl.chars().count() as u16 + 2, 1);
            let r = draw_button(
                buf,
                bx,
                act.y,
                max_r,
                lbl,
                theme.button_danger(false, self.is_hovered(est)),
            );
            self.hits.push(r, RunHit::Cancel);
        }

        let footer_text = if self.stage == PipelineStage::Completed {
            " Click [▶ Open Studio Mixer →] or press [Enter] to mix individual instruments"
        } else if matches!(self.stage, PipelineStage::Failed | PipelineStage::Canceled) {
            " Click [← Back to Options] or press [Esc]"
        } else {
            " Click [✕ Cancel] or press [Esc] to stop (processed chunks are saved for resume)"
        };
        Paragraph::new(footer_text).style(theme.dim()).render(chunks[3], buf);
    }
}
