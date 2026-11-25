//! Help modal widget detailing keyboard navigation and shortcuts.

use ratatui::{
    buffer::Buffer,
    layout::{Alignment, Rect},
    widgets::{Block, Borders, Clear, Widget},
};

use crate::theme::Theme;

pub struct HelpModal<'a> {
    screen_name: &'a str,
    shortcuts: &'a [(&'a str, &'a str)], // (Key, Description)
    theme: &'a Theme,
}

impl<'a> HelpModal<'a> {
    pub fn new(screen_name: &'a str, shortcuts: &'a [(&'a str, &'a str)], theme: &'a Theme) -> Self {
        Self {
            screen_name,
            shortcuts,
            theme,
        }
    }
}

impl Widget for HelpModal<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        // Calculate centered modal rectangle
        let modal_width = 64.min(area.width.saturating_sub(4));
        let modal_height = (self.shortcuts.len() as u16 + 8).min(area.height.saturating_sub(4));

        let modal_x = area.x + (area.width.saturating_sub(modal_width)) / 2;
        let modal_y = area.y + (area.height.saturating_sub(modal_height)) / 2;

        let modal_area = Rect::new(modal_x, modal_y, modal_width, modal_height);

        // Clear backdrop
        Clear.render(modal_area, buf);

        // Outer border
        let title = format!(" HELP: {} ", self.screen_name.to_uppercase());
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(self.theme.border_focused())
            .title(title)
            .title_alignment(Alignment::Center);

        block.render(modal_area, buf);

        // Content lines
        let mut curr_y = modal_area.y + 2;
        let left_x = modal_area.x + 3;

        buf.set_string(left_x, curr_y, "Keybinding", self.theme.keybind_key());
        buf.set_string(left_x + 16, curr_y, "Action", self.theme.subheader());
        curr_y += 1;

        let div_len = (modal_width.saturating_sub(6)) as usize;
        let divider = "─".repeat(div_len);
        buf.set_string(left_x, curr_y, divider, self.theme.dim());
        curr_y += 1;

        for (key, desc) in self.shortcuts {
            if curr_y >= modal_area.y + modal_height - 2 {
                break;
            }
            buf.set_string(left_x, curr_y, format!("{:<14}", key), self.theme.keybind_key());
            buf.set_string(left_x + 16, curr_y, *desc, self.theme.keybind_desc());
            curr_y += 1;
        }

        // Close prompt at bottom
        let close_hint = "[Esc] or [?] to close";
        let hint_x = modal_area.x + (modal_width.saturating_sub(close_hint.len() as u16)) / 2;
        buf.set_string(hint_x, modal_area.y + modal_height - 2, close_hint, self.theme.dim());
    }
}
