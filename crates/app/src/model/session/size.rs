//! The outline of what is followed, and changing its size.

use super::Session;
use tracker_core::follow::Circle;
use tracker_core::geom::Point;

impl Session {
    /// Centre and radius of what is followed, in the frame asked for. There is none
    /// where the clip is not used, as nothing is followed there.
    pub fn outline(&self) -> Option<(Point, f64)> {
        if !self.is_in_part(self.frame) {
            return None;
        }
        let mark = self.object().marks.get(&self.frame)?;
        mark.run?;
        Some((mark.pixel, self.resizing.unwrap_or(mark.radius)))
    }

    /// Draw the outline at another size. Nothing is followed again until
    /// [`Self::use_size`].
    pub fn resize(&mut self, radius: f64) {
        if radius.is_finite() && radius > 0.0 && self.outline().is_some() {
            self.pause();
            if !self.halt() {
                self.resizing = Some(radius);
            }
        }
    }

    /// Follow the object again at the new size, from where it was clicked, or from the
    /// start of the part used if that is later.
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
        let start = self.used_part().0;
        let click = marks
            .range(start..=self.frame)
            .find(|(_, m)| click.0 < start && m.run == here.run)
            .map_or(click, |(frame, mark)| (*frame, *mark));
        // It may have grown since the click by coming closer.
        let radius = radius * click.1.radius / here.radius;
        let centre = click.1.pixel;
        self.follow(click.0, Circle::Drawn { centre, radius });
    }
}
