//! How long something has been on the screen, for what counts only once it was seen.

use eframe::egui::Context;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default)]
pub struct Shown {
    /// When it was first drawn.
    first: Option<f64>,
    /// Since when it has been on the screen.
    since: Option<f64>,
    is_seen: bool,
}

impl Shown {
    /// It is being drawn, and counts as seen once it has been there for `least` seconds.
    pub fn draw(&mut self, ctx: &Context, least: f64) {
        let now = ctx.input(|i| i.time);
        // A drawing is on the screen only once it has ended, and a slow computer may take
        // long for that. So the time counts from the next one.
        if self.first.is_none_or(|first| now <= first) {
            self.first = Some(now);
            ctx.request_repaint();
            return;
        }
        let left = least - (now - *self.since.get_or_insert(now));
        self.is_seen = left <= 0.0;
        if left > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(left));
        }
    }

    /// Whether it had been there long enough when it was drawn last. What came since then
    /// may have waited while the computer was busy, so its own time says nothing.
    pub fn is_seen(&self) -> bool {
        self.is_seen
    }
}
