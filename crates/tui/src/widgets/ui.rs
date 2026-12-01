//! Reusable mouse hit-testing regions and clickable button helpers.

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
};
use std::cell::RefCell;

/// Stores clickable screen rectangles mapped to semantic UI actions for the current frame.
#[derive(Debug, Default)]
pub struct HitMap<T: Clone> {
    regions: RefCell<Vec<(Rect, T)>>,
}

impl<T: Clone> HitMap<T> {
    pub fn new() -> Self {
        Self {
            regions: RefCell::new(Vec::new()),
        }
    }

    pub fn clear(&self) {
        self.regions.borrow_mut().clear();
    }

    pub fn push(&self, rect: Rect, action: T) {
        if rect.width > 0 && rect.height > 0 {
            self.regions.borrow_mut().push((rect, action));
        }
    }

    /// Returns the topmost (most recently registered) region matching `(col, row)`.
    pub fn hit(&self, col: u16, row: u16) -> Option<T> {
        let regions = self.regions.borrow();
        for (rect, action) in regions.iter().rev() {
            if col >= rect.x
                && col < rect.x.saturating_add(rect.width)
                && row >= rect.y
                && row < rect.y.saturating_add(rect.height)
            {
                return Some(action.clone());
            }
        }
        None
    }
}

/// Checks if a point `(col, row)` falls inside `rect`.
#[inline]
pub fn rect_contains(rect: Rect, col: u16, row: u16) -> bool {
    col >= rect.x
        && col < rect.x.saturating_add(rect.width)
        && row >= rect.y
        && row < rect.y.saturating_add(rect.height)
}

/// Render a clickable inline button `[ label ]` and return its exact occupied `Rect`.
pub fn draw_button(
    buf: &mut Buffer,
    x: u16,
    y: u16,
    max_right: u16,
    label: &str,
    style: Style,
) -> Rect {
    let text = format!(" {} ", label);
    let len = text.chars().count() as u16;
    if x >= max_right {
        return Rect::ZERO;
    }
    let avail = max_right.saturating_sub(x);
    let draw_w = len.min(avail);
    let clipped: String = text.chars().take(draw_w as usize).collect();
    buf.set_string(x, y, clipped, style);
    Rect::new(x, y, draw_w, 1)
}
