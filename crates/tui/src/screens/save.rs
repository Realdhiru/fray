//! Save / Export screen: stem selection, lossless/lossy audio format selection,
//! destination directory, EBU R128 loudness normalization, video remux, and sidecar metadata.

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::encode::OutputFormat;
use fray_core::audio::playback::MixerTrack;

use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveField {
    Format,
    NormalizeLoudness,
    RemuxVideo,
    ExportSidecar,
    OutDir,
    StemsList,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveAction {
    None,
    Export {
        format: OutputFormat,
        normalize_ebu_r128: bool,
        remux_video: bool,
        sidecar_metadata: bool,
        out_dir: PathBuf,
        selected_stems: Vec<String>,
    },
    Back,
}

pub struct SaveScreen {
    pub stems: Vec<MixerTrack>,
    pub sample_rate: u32,
    pub is_video_source: bool,
    pub selected_field: SaveField,
    pub format: OutputFormat,
    pub normalize_ebu_r128: bool,
    pub remux_video: bool,
    pub export_sidecar: bool,
    pub out_dir: String,
    pub stem_selected: Vec<bool>,
    pub selected_stem_idx: usize,
    pub export_in_progress: bool,
    pub export_status: Option<String>,
    pub exported_paths: Vec<PathBuf>,
}

impl SaveScreen {
    pub fn new(stems: Vec<MixerTrack>, sample_rate: u32, is_video_source: bool) -> Self {
        let count = stems.len();
        let default_out = dirs::download_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join("Downloads"))
            .join("fray")
            .to_string_lossy()
            .to_string();

        Self {
            stems,
            sample_rate,
            is_video_source,
            selected_field: SaveField::Format,
            format: OutputFormat::Flac,
            normalize_ebu_r128: false,
            remux_video: is_video_source,
            export_sidecar: true,
            out_dir: default_out,
            stem_selected: vec![true; count],
            selected_stem_idx: 0,
            export_in_progress: false,
            export_status: None,
            exported_paths: Vec::new(),
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> SaveAction {
        if self.export_in_progress {
            return SaveAction::None;
        }

        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                match self.selected_field {
                    SaveField::Format => self.selected_field = SaveField::StemsList,
                    SaveField::NormalizeLoudness => self.selected_field = SaveField::Format,
                    SaveField::RemuxVideo => self.selected_field = SaveField::NormalizeLoudness,
                    SaveField::ExportSidecar => self.selected_field = SaveField::RemuxVideo,
                    SaveField::OutDir => self.selected_field = SaveField::ExportSidecar,
                    SaveField::StemsList => {
                        if self.selected_stem_idx > 0 {
                            self.selected_stem_idx -= 1;
                        } else {
                            self.selected_field = SaveField::OutDir;
                        }
                    }
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                match self.selected_field {
                    SaveField::Format => self.selected_field = SaveField::NormalizeLoudness,
                    SaveField::NormalizeLoudness => self.selected_field = SaveField::RemuxVideo,
                    SaveField::RemuxVideo => self.selected_field = SaveField::ExportSidecar,
                    SaveField::ExportSidecar => self.selected_field = SaveField::OutDir,
                    SaveField::OutDir => {
                        self.selected_field = SaveField::StemsList;
                        self.selected_stem_idx = 0;
                    }
                    SaveField::StemsList => {
                        if self.selected_stem_idx + 1 < self.stem_selected.len() {
                            self.selected_stem_idx += 1;
                        } else {
                            self.selected_field = SaveField::Format;
                        }
                    }
                }
            }
            KeyCode::Left | KeyCode::Char('h') => {
                if self.selected_field == SaveField::Format {
                    self.format = match self.format {
                        OutputFormat::Flac => OutputFormat::Mp3_320,
                        OutputFormat::Wav24 => OutputFormat::Flac,
                        OutputFormat::Wav32Float => OutputFormat::Wav24,
                        OutputFormat::Mp3_320 => OutputFormat::Wav32Float,
                    };
                }
            }
            KeyCode::Right | KeyCode::Char('l') => {
                if self.selected_field == SaveField::Format {
                    self.format = match self.format {
                        OutputFormat::Flac => OutputFormat::Wav24,
                        OutputFormat::Wav24 => OutputFormat::Wav32Float,
                        OutputFormat::Wav32Float => OutputFormat::Mp3_320,
                        OutputFormat::Mp3_320 => OutputFormat::Flac,
                    };
                }
            }
            KeyCode::Char(' ') => match self.selected_field {
                SaveField::Format => {
                    self.format = match self.format {
                        OutputFormat::Flac => OutputFormat::Wav24,
                        OutputFormat::Wav24 => OutputFormat::Wav32Float,
                        OutputFormat::Wav32Float => OutputFormat::Mp3_320,
                        OutputFormat::Mp3_320 => OutputFormat::Flac,
                    };
                }
                SaveField::NormalizeLoudness => {
                    self.normalize_ebu_r128 = !self.normalize_ebu_r128;
                }
                SaveField::RemuxVideo => {
                    if self.is_video_source {
                        self.remux_video = !self.remux_video;
                    }
                }
                SaveField::ExportSidecar => {
                    self.export_sidecar = !self.export_sidecar;
                }
                SaveField::StemsList => {
                    if let Some(val) = self.stem_selected.get_mut(self.selected_stem_idx) {
                        *val = !*val;
                    }
                }
                _ => {}
            },
            KeyCode::Char('n') => {
                self.normalize_ebu_r128 = !self.normalize_ebu_r128;
            }
            KeyCode::Char('v') => {
                if self.is_video_source {
                    self.remux_video = !self.remux_video;
                }
            }
            KeyCode::Char('m') => {
                self.export_sidecar = !self.export_sidecar;
            }
            KeyCode::Enter => {
                let chosen: Vec<String> = self
                    .stems
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| self.stem_selected[*i])
                    .map(|(_, s)| s.name.clone())
                    .collect();

                return SaveAction::Export {
                    format: self.format,
                    normalize_ebu_r128: self.normalize_ebu_r128,
                    remux_video: self.remux_video,
                    sidecar_metadata: self.export_sidecar,
                    out_dir: PathBuf::from(&self.out_dir),
                    selected_stems: chosen,
                };
            }
            KeyCode::Esc => {
                return SaveAction::Back;
            }
            _ => {}
        }

        SaveAction::None
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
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
                Constraint::Min(14),   // Form options
                Constraint::Length(3), // Footer
            ])
            .split(content_area);

        // Header
        let header_p = Paragraph::new("SAVE & EXPORT // Audio Output Configuration")
            .style(theme.header());
        header_p.render(chunks[0], buf);

        // Options Block
        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" Export Settings ");

        let mut lines = Vec::new();

        // 1. Format
        let fmt_sel = if self.selected_field == SaveField::Format { "❯" } else { " " };
        lines.push(format!(" {} Audio Format:               [< {} >]", fmt_sel, self.format.display_name()));
        lines.push("".to_string());

        // 2. Normalization
        let norm_sel = if self.selected_field == SaveField::NormalizeLoudness { "❯" } else { " " };
        let norm_badge = if self.normalize_ebu_r128 {
            "[X] Enabled (-14 LUFS integrated, -1.0 dBFS true peak limiter)"
        } else {
            "[ ] Disabled (Preserve original source mastering dynamics)"
        };
        lines.push(format!(" {} EBU R128 Normalization:     {}  (Hotkey: 'n')", norm_sel, norm_badge));
        lines.push("".to_string());

        // 3. Video Remux
        let remux_sel = if self.selected_field == SaveField::RemuxVideo { "❯" } else { " " };
        let remux_badge = if !self.is_video_source {
            "[N/A - Source is pure audio]"
        } else if self.remux_video {
            "[X] Enabled (Remux separated audio into original video container)"
        } else {
            "[ ] Disabled (Export audio files only)"
        };
        lines.push(format!(" {} Video Remux:                {}  (Hotkey: 'v')", remux_sel, remux_badge));
        lines.push("".to_string());

        // 4. Sidecar JSON Metadata
        let sidecar_sel = if self.selected_field == SaveField::ExportSidecar { "❯" } else { " " };
        let sidecar_badge = if self.export_sidecar {
            "[X] Enabled (Write <name>.json with model ID, DAG, and residual SNR)"
        } else {
            "[ ] Disabled"
        };
        lines.push(format!(" {} Sidecar JSON Metadata:      {}  (Hotkey: 'm')", sidecar_sel, sidecar_badge));
        lines.push("".to_string());

        // 5. Destination Directory
        let dir_sel = if self.selected_field == SaveField::OutDir { "❯" } else { " " };
        lines.push(format!(" {} Output Directory:           {}", dir_sel, self.out_dir));
        lines.push("".to_string());

        // 6. Stems Checkmarks
        lines.push("  Select Stems to Export:".to_string());
        for (i, stem) in self.stems.iter().enumerate() {
            let is_foc = self.selected_field == SaveField::StemsList && self.selected_stem_idx == i;
            let stem_cursor = if is_foc { "❯" } else { " " };
            let checked = if self.stem_selected.get(i).copied().unwrap_or(true) { "[X]" } else { "[ ]" };
            lines.push(format!("   {} {} {}", stem_cursor, checked, stem.name));
        }

        if let Some(ref status) = self.export_status {
            lines.push("".to_string());
            lines.push(format!("  STATUS: {}", status));
            for p in &self.exported_paths {
                lines.push(format!("    * Saved: {}", p.display()));
            }
        }

        let p = Paragraph::new(lines.join("\n"))
            .style(theme.text())
            .block(block);
        p.render(chunks[1], buf);

        // Footer
        let footer_text = "  [↑/↓] Navigate  •  [Space] Toggle Check / Change  •  [Enter] EXPORT STEMS  •  [Esc] Back to Mixer";
        let footer_p = Paragraph::new(footer_text).style(theme.dim());
        footer_p.render(chunks[2], buf);
    }
}
