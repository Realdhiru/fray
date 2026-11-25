//! High-density audio waveform visualizer using Unicode braille and block elements.

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    widgets::Widget,
};

use crate::theme::Theme;

/// Waveform display widget for rendering amplitude envelopes and playback cursors
pub struct WaveformWidget<'a> {
    peaks: &'a [f32],
    cursor_pos: Option<f64>,       // 0.0 to 1.0 fraction
    loop_region: Option<(f64, f64)>, // (start, end) fraction
    theme: &'a Theme,
    label: Option<&'a str>,
}

impl<'a> WaveformWidget<'a> {
    pub fn new(peaks: &'a [f32], theme: &'a Theme) -> Self {
        Self {
            peaks,
            cursor_pos: None,
            loop_region: None,
            theme,
            label: None,
        }
    }

    pub fn cursor(mut self, pos: Option<f64>) -> Self {
        self.cursor_pos = pos;
        self
    }

    pub fn loop_region(mut self, region: Option<(f64, f64)>) -> Self {
        self.loop_region = region;
        self
    }

    pub fn label(mut self, label: Option<&'a str>) -> Self {
        self.label = label;
        self
    }
}

impl Widget for WaveformWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < 2 || area.height < 1 {
            return;
        }

        let width = area.width as usize;
        let height = area.height as usize;

        // Resample peaks to match column width
        let mut col_peaks = vec![0.0f32; width];
        if !self.peaks.is_empty() {
            for x in 0..width {
                let start_idx = (x * self.peaks.len()) / width;
                let end_idx = (((x + 1) * self.peaks.len()) / width).max(start_idx + 1).min(self.peaks.len());
                let mut max_val = 0.0f32;
                for &val in &self.peaks[start_idx..end_idx] {
                    max_val = max_val.max(val.abs());
                }
                col_peaks[x] = max_val.min(1.0);
            }
        }

        let cursor_col = self.cursor_pos.map(|p| ((p.clamp(0.0, 1.0) * (width as f64 - 1.0)).round() as usize).min(width - 1));
        let loop_cols = self.loop_region.map(|(s, e)| {
            let start = ((s.clamp(0.0, 1.0) * (width as f64 - 1.0)).round() as usize).min(width - 1);
            let end = ((e.clamp(0.0, 1.0) * (width as f64 - 1.0)).round() as usize).min(width - 1);
            (start.min(end), start.max(end))
        });

        let mid_row = height / 2;

        for y in 0..height {
            let row_idx = area.y + y as u16;
            for x in 0..width {
                let col_idx = area.x + x as u16;
                let amp = col_peaks[x];

                let dist_from_mid = if y >= mid_row {
                    y - mid_row
                } else {
                    mid_row - y
                };
                let norm_dist = dist_from_mid as f32 / mid_row.max(1) as f32;

                let is_cursor = cursor_col == Some(x);
                let in_loop = loop_cols.map(|(s, e)| x >= s && x <= e).unwrap_or(false);

                let (ch, mut style) = if is_cursor {
                    ('|', self.theme.highlight())
                } else if norm_dist <= amp {
                    let fill_char = if norm_dist < amp * 0.5 {
                        '█'
                    } else if norm_dist < amp * 0.8 {
                        '▓'
                    } else {
                        '▒'
                    };

                    let st = if in_loop {
                        self.theme.selected()
                    } else {
                        self.theme.text()
                    };
                    (fill_char, st)
                } else if y == mid_row {
                    ('─', self.theme.dim())
                } else {
                    (' ', Style::default())
                };

                if is_cursor {
                    style = self.theme.highlight();
                }

                buf[(col_idx, row_idx)].set_char(ch).set_style(style);
            }
        }

        if let Some(lbl) = self.label {
            let max_len = (area.width.saturating_sub(2)) as usize;
            let display_str: String = lbl.chars().take(max_len).collect();
            buf.set_string(area.x + 1, area.y, display_str, self.theme.subheader());
        }
    }
}
