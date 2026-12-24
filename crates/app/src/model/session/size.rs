//! The outline of what is followed, and changing its size.

use super::Session;
use tracker_core::follow::Target;
use tracker_core::geom::Point;

impl Session {
    /// Centre and radius of what is followed, in the frame asked for.
    pub fn outline(&self) -> Option<(Point, f64)> {
        let mark = self.object().marks.get(&self.frame)?;
        mark.run?;
        Some((mark.pixel, self.resizing.unwrap_or(mark.radius)))
    }

    /// Draw the outline at another size. Nothing is followed again until
    /// [`Self::use_size`].
    pub fn resize(&mut self, radius: f64) {
        if radius.is_finite() && radius > 0.0 && self.outline().is_some() {
            self.pause();
            self.halt();
            self.resizing = Some(radius);
        }
    }

    /// Follow the object again at the new size, from where it was clicked.
    pub fn use_size(&mut self) {
        let Some(radius) = self.resizing.take() else {
            return;
        };
        let marks = &self.object().marks;
        let Some(here) = marks.get(&self.frame).copied() else {
            return;
        };
        let click = marks
            .range(..=self.frame)
            .rev()
            .find(|(_, m)| m.run == here.run && m.is_click())
            .map_or((self.frame, here), |(frame, mark)| (*frame, *mark));
        // It may have grown since the click by coming closer.
        let radius = radius * click.1.radius / here.radius;
        let target = Target {
            at: click.1.pixel,
            radius: Some(radius),
        };
        self.follow(click.0, target);
    }
}
