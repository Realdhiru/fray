//! Run screen: live multi-stage pipeline execution, chunk progress, ETA, and memory telemetry.

use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, Borders, Paragraph, Widget},
};

use fray_core::engine::inference::InferenceProgress;

use crate::theme::Theme;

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
}

impl RunScreen {
    pub fn new(active_provider: String) -> Self {
        Self {
            stage: PipelineStage::Pending,
            stage_desc: "Initializing inference runtime...".to_string(),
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
            KeyCode::Char('q') | KeyCode::Esc => {
                if self.stage == PipelineStage::Completed {
                    RunAction::ProceedToPreview
                } else {
                    RunAction::Cancel
                }
            }
            KeyCode::Enter if self.stage == PipelineStage::Completed => {
                RunAction::ProceedToPreview
            }
            _ => RunAction::None,
        }
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Header
                Constraint::Min(12),   // Run execution details & progress
                Constraint::Length(3), // Footer keybinds
            ])
            .split(area);

        // Header
        let header_p = Paragraph::new("RUN // Neural Separation Pipeline")
            .style(theme.header());
        header_p.render(chunks[0], buf);

        // Content Block
        let block_title = format!(" Active Provider: [{}] ", self.active_provider);
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(theme.border_focused())
            .title(block_title);

        let mut lines = Vec::new();

        let stage_name = match self.stage {
            PipelineStage::Pending => "Pending initialization",
            PipelineStage::Downloading => "Stage 1/4: Downloading remote audio via yt-dlp",
            PipelineStage::Decoding => "Stage 2/4: Decoding & Resampling audio stream",
            PipelineStage::Inference => "Stage 3/4: Neural Inference & STFT processing",
            PipelineStage::Mixing => "Stage 4/4: Multi-track DAG Mixing & Synthesizing",
            PipelineStage::Completed => "COMPLETE: All stems successfully separated and cached",
            PipelineStage::Failed => "FAILED: Separation encountered a fatal error",
            PipelineStage::Canceled => "CANCELED: Separation cleanly stopped (chunks cached)",
        };

        lines.push(format!("  Status: {}", stage_name));
        lines.push(format!("  Task:   {}", self.stage_desc));
        lines.push("".to_string());

        // Progress Bar
        let bar_width = (area.width as usize).saturating_sub(12).max(10);
        let percent = (self.chunk_fraction * 100.0).clamp(0.0, 100.0);
        let filled = ((self.chunk_fraction.clamp(0.0, 1.0) * bar_width as f32).round() as usize).min(bar_width);
        let empty = bar_width.saturating_sub(filled);

        let bar_str = format!("  [{}{}] {:>5.1}%", "=".repeat(filled), " ".repeat(empty), percent);
        lines.push(bar_str);
        lines.push("".to_string());

        // Telemetry
        let elapsed_mins = (self.elapsed_secs as u64) / 60;
        let elapsed_s = (self.elapsed_secs as u64) % 60;
        let eta_mins = (self.eta_secs as u64) / 60;
        let eta_s = (self.eta_secs as u64) % 60;

        lines.push(format!(
            "  Chunk:   {}/{}  |  Elapsed: {:02}:{:02}  |  ETA: {:02}:{:02}  |  RAM: {} MB",
            self.current_chunk, self.total_chunks, elapsed_mins, elapsed_s, eta_mins, eta_s, self.memory_mb
        ));

        if let Some(snr) = self.null_residual_db {
            lines.push(format!("  Reconstruction Null Residual: {:.1} dB SNR", snr));
        }

        if let Some(ref err) = self.error_message {
            lines.push("".to_string());
            lines.push(format!("  Error: {}", err));
        }

        let p = Paragraph::new(lines.join("\n"))
            .style(if self.stage == PipelineStage::Failed {
                theme.error()
            } else if self.stage == PipelineStage::Completed {
                theme.success()
            } else {
                theme.text()
            })
            .block(block);
        p.render(chunks[1], buf);

        // Footer
        let footer_text = if self.stage == PipelineStage::Completed {
            "[Enter] OPEN PREVIEW & MIXER | [Esc/q] Done"
        } else if self.stage == PipelineStage::Failed {
            "[Esc/q] Return to Options"
        } else {
            "[Esc/q] Cancel Separation (resumable at chunk boundary)"
        };
        let footer_p = Paragraph::new(footer_text).style(theme.dim());
        footer_p.render(chunks[3], buf);
    }
}
