//! Save / Export screen: export individual separated stems AND/OR your live Custom Mix
//! directly to ~/Downloads/fray with mouse-clickable checkboxes, format buttons, and actions.

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Widget},
};

use fray_core::audio::encode::OutputFormat;
use fray_core::audio::playback::MixerTrack;

use crate::theme::Theme;
use crate::widgets::ui::{draw_button, rect_contains, HitMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveField {
    Format,
    NormalizeLoudness,
    RemuxVideo,
    ExportSidecar,
    ExportCustomMix,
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
        export_custom_mix: bool,
        out_dir: PathBuf,
        selected_stems: Vec<String>,
    },
    Back,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SaveHit {
    FormatBtn(OutputFormat),
    ToggleNormalize,
    ToggleRemux,
    ToggleSidecar,
    ToggleCustomMix,
    ToggleStem(usize),
    SelectAllStems,
    SelectNoStems,
    Back,
    StartExport,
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
    pub export_custom_mix: bool,
    pub out_dir: String,
    pub stem_selected: Vec<bool>,
    pub selected_stem_idx: usize,
    pub export_in_progress: bool,
    pub export_status: Option<String>,
    pub exported_paths: Vec<PathBuf>,
    pub hover_pos: Option<(u16, u16)>,
    hits: HitMap<SaveHit>,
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
            selected_field: SaveField::ExportCustomMix,
            format: OutputFormat::Flac,
            normalize_ebu_r128: false,
            remux_video: is_video_source,
            export_sidecar: true,
            export_custom_mix: true,
            out_dir: default_out,
            stem_selected: vec![true; count],
            selected_stem_idx: 0,
            export_in_progress: false,
            export_status: None,
            exported_paths: Vec::new(),
            hover_pos: None,
            hits: HitMap::new(),
        }
    }

    fn emit_export(&self) -> SaveAction {
        let chosen: Vec<String> = self
            .stems
            .iter()
            .enumerate()
            .filter(|(i, _)| self.stem_selected[*i])
            .map(|(_, s)| s.name.clone())
            .collect();

        SaveAction::Export {
            format: self.format,
            normalize_ebu_r128: self.normalize_ebu_r128,
            remux_video: self.remux_video,
            sidecar_metadata: self.export_sidecar,
            export_custom_mix: self.export_custom_mix,
            out_dir: PathBuf::from(&self.out_dir),
            selected_stems: chosen,
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> SaveAction {
        if self.export_in_progress {
            return SaveAction::None;
        }

        match key.code {
            KeyCode::Up => match self.selected_field {
                SaveField::Format => self.selected_field = SaveField::StemsList,
                SaveField::NormalizeLoudness => self.selected_field = SaveField::Format,
                SaveField::RemuxVideo => self.selected_field = SaveField::NormalizeLoudness,
                SaveField::ExportSidecar => self.selected_field = SaveField::RemuxVideo,
                SaveField::ExportCustomMix => self.selected_field = SaveField::ExportSidecar,
                SaveField::StemsList => {
                    if self.selected_stem_idx > 0 {
                        self.selected_stem_idx -= 1;
                    } else {
                        self.selected_field = SaveField::ExportCustomMix;
                    }
                }
            },
            KeyCode::Down | KeyCode::Tab => match self.selected_field {
                SaveField::Format => self.selected_field = SaveField::NormalizeLoudness,
                SaveField::NormalizeLoudness => self.selected_field = SaveField::RemuxVideo,
                SaveField::RemuxVideo => self.selected_field = SaveField::ExportSidecar,
                SaveField::ExportSidecar => self.selected_field = SaveField::ExportCustomMix,
                SaveField::ExportCustomMix => {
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
            },
            KeyCode::Left => {
                if self.selected_field == SaveField::Format {
                    self.format = match self.format {
                        OutputFormat::Flac => OutputFormat::Mp3_320,
                        OutputFormat::Wav24 => OutputFormat::Flac,
                        OutputFormat::Wav32Float => OutputFormat::Wav24,
                        OutputFormat::Mp3_320 => OutputFormat::Wav32Float,
                    };
                }
            }
            KeyCode::Right => {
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
                SaveField::NormalizeLoudness => self.normalize_ebu_r128 = !self.normalize_ebu_r128,
                SaveField::RemuxVideo => {
                    if self.is_video_source {
                        self.remux_video = !self.remux_video;
                    }
                }
                SaveField::ExportSidecar => self.export_sidecar = !self.export_sidecar,
                SaveField::ExportCustomMix => self.export_custom_mix = !self.export_custom_mix,
                SaveField::StemsList => {
                    if let Some(val) = self.stem_selected.get_mut(self.selected_stem_idx) {
                        *val = !*val;
                    }
                }
            },
            KeyCode::Enter => return self.emit_export(),
            KeyCode::Esc => return SaveAction::Back,
            _ => {}
        }

        SaveAction::None
    }

    pub fn handle_mouse(&mut self, mouse: MouseEvent) -> SaveAction {
        self.hover_pos = Some((mouse.column, mouse.row));
        if self.export_in_progress {
            return SaveAction::None;
        }
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            if let Some(hit) = self.hits.hit(mouse.column, mouse.row) {
                match hit {
                    SaveHit::FormatBtn(fmt) => self.format = fmt,
                    SaveHit::ToggleNormalize => self.normalize_ebu_r128 = !self.normalize_ebu_r128,
                    SaveHit::ToggleRemux => {
                        if self.is_video_source {
                            self.remux_video = !self.remux_video;
                        }
                    }
                    SaveHit::ToggleSidecar => self.export_sidecar = !self.export_sidecar,
                    SaveHit::ToggleCustomMix => self.export_custom_mix = !self.export_custom_mix,
                    SaveHit::ToggleStem(idx) => {
                        self.selected_field = SaveField::StemsList;
                        self.selected_stem_idx = idx;
                        if let Some(val) = self.stem_selected.get_mut(idx) {
                            *val = !*val;
                        }
                    }
                    SaveHit::SelectAllStems => {
                        for v in &mut self.stem_selected {
                            *v = true;
                        }
                        self.export_custom_mix = true;
                    }
                    SaveHit::SelectNoStems => {
                        for v in &mut self.stem_selected {
                            *v = false;
                        }
                    }
                    SaveHit::Back => return SaveAction::Back,
                    SaveHit::StartExport => return self.emit_export(),
                }
            }
        }
        SaveAction::None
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
                Constraint::Min(15),   // Export Options Card
                Constraint::Length(2), // Buttons
                Constraint::Length(2), // Footer
            ])
            .split(content_area);

        Paragraph::new(format!("SAVE & EXPORT // Destination: {}", self.out_dir))
            .style(theme.header())
            .render(chunks[0], buf);

        let block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(theme.border_focused())
            .title(" Click Format, Checkboxes & Stems to Export ");
        let inner = block.inner(chunks[1]);
        block.render(chunks[1], buf);

        let max_r = inner.x + inner.width;
        let mut y = inner.y + 1;

        // 1. Format Pill Row
        buf.set_string(inner.x + 2, y, "Audio Format:", theme.subheader());
        let mut fx = inner.x + 20;
        let formats = [
            (OutputFormat::Flac, "FLAC Lossless"),
            (OutputFormat::Wav24, "WAV 24-bit"),
            (OutputFormat::Wav32Float, "WAV 32f"),
            (OutputFormat::Mp3_320, "MP3 320k"),
        ];
        for (fmt, label) in formats {
            let active = self.format == fmt;
            let est = Rect::new(fx, y, label.chars().count() as u16 + 2, 1);
            let r = draw_button(
                buf,
                fx,
                y,
                max_r,
                label,
                theme.button(active, false, self.is_hovered(est)),
            );
            self.hits.push(r, SaveHit::FormatBtn(fmt));
            fx = r.x + r.width + 1;
        }
        y += 2;

        // 2. Checkboxes
        let draw_chk = |buf: &mut Buffer, y_pos: u16, label: &str, checked: bool, enabled: bool| {
            let rect = Rect::new(inner.x + 1, y_pos, inner.width.saturating_sub(2), 1);
            let badge = if !enabled {
                "[N/A]"
            } else if checked {
                "[✓]"
            } else {
                "[ ]"
            };
            let style = if !enabled {
                theme.dim()
            } else if self.is_hovered(rect) || checked {
                theme.text()
            } else {
                theme.dim()
            };
            Paragraph::new(Line::from(Span::styled(format!(" {} {}", badge, label), style)))
                .render(rect, buf);
            rect
        };

        let r_norm = draw_chk(
            buf,
            y,
            "EBU R128 Normalization (-14 LUFS loudness leveling)",
            self.normalize_ebu_r128,
            true,
        );
        self.hits.push(r_norm, SaveHit::ToggleNormalize);
        y += 1;

        let r_remux = draw_chk(
            buf,
            y,
            "Video Remux (Embed separated mix into source video container)",
            self.remux_video,
            self.is_video_source,
        );
        self.hits.push(r_remux, SaveHit::ToggleRemux);
        y += 1;

        let r_side = draw_chk(
            buf,
            y,
            "Save Audit JSON Metadata (_fray_audit.json)",
            self.export_sidecar,
            true,
        );
        self.hits.push(r_side, SaveHit::ToggleSidecar);
        y += 2;

        // 3. Components to Export Header + [All] [None]
        buf.set_string(inner.x + 2, y, "Tracks to Export:", theme.subheader());
        let r_all = draw_button(
            buf,
            inner.x + 22,
            y,
            max_r,
            "Select All",
            theme.button(false, false, self.is_hovered(Rect::new(inner.x + 22, y, 12, 1))),
        );
        self.hits.push(r_all, SaveHit::SelectAllStems);
        let r_none = draw_button(
            buf,
            r_all.x + r_all.width + 1,
            y,
            max_r,
            "Select None",
            theme.button(false, false, self.is_hovered(Rect::new(r_all.x + r_all.width + 1, y, 13, 1))),
        );
        self.hits.push(r_none, SaveHit::SelectNoStems);
        y += 1;

        // Custom Mix Option
        let r_mix = draw_chk(
            buf,
            y,
            "custom_mix  (Your current live mixer volume, mute & solo settings)",
            self.export_custom_mix,
            true,
        );
        self.hits.push(r_mix, SaveHit::ToggleCustomMix);
        y += 1;

        // Individual Separated Instrument Stems
        for (i, stem) in self.stems.iter().enumerate() {
            if y >= inner.y + inner.height.saturating_sub(2) {
                break;
            }
            let checked = self.stem_selected.get(i).copied().unwrap_or(true);
            let r_stem = draw_chk(
                buf,
                y,
                &format!("{}  (isolated instrument stem)", stem.name),
                checked,
                true,
            );
            self.hits.push(r_stem, SaveHit::ToggleStem(i));
            y += 1;
        }

        // Export status
        if let Some(ref status) = self.export_status {
            y += 1;
            if y < inner.y + inner.height {
                buf.set_string(inner.x + 2, y, status, theme.success());
            }
            for p in self.exported_paths.iter().take(4) {
                y += 1;
                if y >= inner.y + inner.height {
                    break;
                }
                buf.set_string(inner.x + 4, y, format!("* {}", p.display()), theme.text());
            }
        }

        // Action Buttons
        let act = chunks[2];
        let act_max = act.x + act.width;
        let mut bx = act.x + 1;

        let r_back = draw_button(
            buf,
            bx,
            act.y,
            act_max,
            "← Back to Mixer",
            theme.button(false, false, self.is_hovered(Rect::new(bx, act.y, 17, 1))),
        );
        self.hits.push(r_back, SaveHit::Back);
        bx = r_back.x + r_back.width + 2;

        let exp_lbl = if self.export_in_progress {
            "⏳ Exporting..."
        } else {
            "💾 Export Selected Files →"
        };
        let r_exp = draw_button(
            buf,
            bx,
            act.y,
            act_max,
            exp_lbl,
            theme.button(
                false,
                !self.export_in_progress,
                self.is_hovered(Rect::new(bx, act.y, exp_lbl.chars().count() as u16 + 2, 1)),
            ),
        );
        self.hits.push(r_exp, SaveHit::StartExport);

        Paragraph::new(
            " Click format/checkboxes/buttons  │  [Space] Toggle  │  [Enter] Export  │  [Esc] Back",
        )
        .style(theme.dim())
        .render(chunks[3], buf);
    }
}
