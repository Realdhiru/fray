//! ANSI 16-color theme system adhering strictly to terminal accessibility standards
//! and respecting the `NO_COLOR` standard (https://no-color.org).

use ratatui::style::{Color, Modifier, Style};
use std::env;

/// Global theme definition using only standard 16 ANSI colors and text attributes.
#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub no_color: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            no_color: env::var_os("NO_COLOR").is_some(),
        }
    }
}

impl Theme {
    pub fn new() -> Self {
        Self::default()
    }

    // --- Color primitives respecting NO_COLOR ---

    fn color(&self, color: Color) -> Option<Color> {
        if self.no_color {
            None
        } else {
            Some(color)
        }
    }

    // --- Typography & semantic styles ---

    /// Primary headers, active section titles
    pub fn header(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if let Some(c) = self.color(Color::Cyan) {
            s = s.fg(c);
        }
        s
    }

    /// Subtitle, secondary headers
    pub fn subheader(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if let Some(c) = self.color(Color::White) {
            s = s.fg(c);
        }
        s
    }

    /// Regular body text
    pub fn text(&self) -> Style {
        let mut s = Style::default();
        if let Some(c) = self.color(Color::Reset) {
            s = s.fg(c);
        }
        s
    }

    /// Dimmed / muted text (descriptions, unselected items, secondary info)
    pub fn dim(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::DIM);
        if let Some(c) = self.color(Color::Reset) {
            s = s.fg(c);
        }
        s
    }

    /// Highlights, active selections, focus
    pub fn highlight(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD);
        if let Some(c) = self.color(Color::Cyan) {
            s = s.fg(c);
        }
        s
    }

    /// Active list item or cursor selection (not reversed)
    pub fn selected(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if let Some(c) = self.color(Color::Yellow) {
            s = s.fg(c);
        }
        s
    }

    /// Borders for active / focused windows
    pub fn border_focused(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if let Some(c) = self.color(Color::Cyan) {
            s = s.fg(c);
        }
        s
    }

    /// Borders for inactive / unfocused windows
    pub fn border_unfocused(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::DIM);
        if let Some(c) = self.color(Color::Reset) {
            s = s.fg(c);
        }
        s
    }

    /// Success / OK / Ready / Completed
    pub fn success(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if let Some(c) = self.color(Color::Green) {
            s = s.fg(c);
        }
        s
    }

    /// Warning / In-progress / Overridden
    pub fn warning(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if let Some(c) = self.color(Color::Yellow) {
            s = s.fg(c);
        }
        s
    }

    /// Error / Failed / Canceled / Clipping
    pub fn error(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if let Some(c) = self.color(Color::Red) {
            s = s.fg(c);
        }
        s
    }

    /// Progress bar filled style
    pub fn progress_bar(&self) -> Style {
        let mut s = Style::default();
        if let Some(c) = self.color(Color::Cyan) {
            s = s.fg(c);
        }
        s
    }

    /// Keybinding pill or hint: [Key] Action
    pub fn keybind_key(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if let Some(c) = self.color(Color::Yellow) {
            s = s.fg(c);
        }
        s
    }

    /// Keybinding label
    pub fn keybind_desc(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::DIM);
        if let Some(c) = self.color(Color::White) {
            s = s.fg(c);
        }
        s
    }

    /// Level meter styles: Safe (-inf to -6 dB), Warning (-6 to -0.1 dB), Clip (>= 0 dB)
    pub fn meter_safe(&self) -> Style {
        let mut s = Style::default();
        if let Some(c) = self.color(Color::Green) {
            s = s.fg(c);
        }
        s
    }

    pub fn meter_warning(&self) -> Style {
        let mut s = Style::default();
        if let Some(c) = self.color(Color::Yellow) {
            s = s.fg(c);
        }
        s
    }

    pub fn meter_clip(&self) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if let Some(c) = self.color(Color::Red) {
            s = s.fg(c);
        }
        s
    }

    /// Clickable button style supporting hover, active state, and primary call-to-action.
    pub fn button(&self, active: bool, primary: bool, hovered: bool) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if hovered || active {
            s = s.add_modifier(Modifier::REVERSED);
            let c = if primary {
                Color::Green
            } else if active {
                Color::Yellow
            } else {
                Color::Cyan
            };
            if let Some(col) = self.color(c) {
                s = s.fg(col);
            }
        } else if primary {
            s = s.add_modifier(Modifier::REVERSED);
            if let Some(col) = self.color(Color::Cyan) {
                s = s.fg(col);
            }
        } else if let Some(col) = self.color(Color::Cyan) {
            s = s.fg(col);
        }
        s
    }

    /// Danger / Mute button style
    pub fn button_danger(&self, active: bool, hovered: bool) -> Style {
        let mut s = Style::default().add_modifier(Modifier::BOLD);
        if active || hovered {
            s = s.add_modifier(Modifier::REVERSED);
            if let Some(col) = self.color(Color::Red) {
                s = s.fg(col);
            }
        } else if let Some(col) = self.color(Color::Reset) {
            s = s.fg(col);
        }
        s
    }
}
