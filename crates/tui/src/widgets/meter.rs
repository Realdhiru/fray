//! ANSI volume / level meter widget with dB markings and clipping indicator.

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    widgets::Widget,
};

use crate::theme::Theme;

pub struct LevelMeter<'a> {
    label: &'a str,
    level_db: f32, // -60.0 to +6.0 dBFS
    theme: &'a Theme,
}

impl<'a> LevelMeter<'a> {
    pub fn new(label: &'a str, level_db: f32, theme: &'a Theme) -> Self {
        Self {
            label,
            level_db,
            theme,
        }
    }
}

impl Widget for LevelMeter<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.width < 10 || area.height < 1 {
            return;
        }

        // Layout: [LABEL] [====================    ] [ -12.4 dB ]
        let label_width = 12.min(area.width as usize / 4);
        let val_width = 10;
        let bar_width = (area.width as usize).saturating_sub(label_width + val_width + 3);

        let label_fmt = format!("{:<width$}", self.label, width = label_width);
        buf.set_string(area.x, area.y, label_fmt, self.theme.text());

        let bar_x = area.x + label_width as u16 + 1;
        buf[(bar_x, area.y)].set_char('[').set_style(self.theme.dim());

        // Map dB [-60.0, 0.0] to [0, bar_width]
        let min_db = -60.0f32;
        let max_db = 0.0f32;
        let clamped_db = self.level_db.clamp(min_db, max_db);
        let fraction = if self.level_db <= min_db {
            0.0
        } else {
            (clamped_db - min_db) / (max_db - min_db)
        };

        let filled_chars = (fraction * bar_width as f32).round() as usize;

        for i in 0..bar_width {
            let col = bar_x + 1 + i as u16;
            if i < filled_chars {
                let seg_db = min_db + (i as f32 / bar_width as f32) * (max_db - min_db);
                let style = if seg_db >= -0.5 || self.level_db > 0.0 {
                    self.theme.meter_clip()
                } else if seg_db >= -6.0 {
                    self.theme.meter_warning()
                } else {
                    self.theme.meter_safe()
                };

                buf[(col, area.y)].set_char('=').set_style(style);
            } else {
                buf[(col, area.y)].set_char(' ').set_style(self.theme.dim());
            }
        }

        let bar_end_x = bar_x + 1 + bar_width as u16;
        buf[(bar_end_x, area.y)].set_char(']').set_style(self.theme.dim());

        // Format dB readout
        let val_str = if self.level_db <= -90.0 {
            "   -inf dB".to_string()
        } else if self.level_db > 0.0 {
            format!("!+{:4.1} dB", self.level_db)
        } else {
            format!(" {:5.1} dB", self.level_db)
        };

        let val_style = if self.level_db > 0.0 {
            self.theme.meter_clip()
        } else if self.level_db >= -6.0 {
            self.theme.meter_warning()
        } else {
            self.theme.dim()
        };

        buf.set_string(bar_end_x + 2, area.y, val_str, val_style);
    }
}
