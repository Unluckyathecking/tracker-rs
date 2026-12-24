//! The enlarged picture beside a small circle.

use eframe::egui::{Pos2, Rect, vec2};
use tracker_core::geom::Point;

#[derive(Clone, Copy, Debug)]
pub struct Lens {
    pub rect: Rect,
    /// What is in the middle of it.
    pub middle: Point,
    /// Points on the screen for each pixel of the video.
    pub scale: f32,
}

impl Lens {
    pub fn to_screen(self, p: Point) -> Pos2 {
        let off = p - self.middle;
        self.rect.center() + vec2(off.x as f32, off.y as f32) * self.scale
    }

    /// What is seen here, if this is in the enlarged picture.
    pub fn to_video(self, p: Pos2) -> Option<Point> {
        let off = (p - self.rect.center()) / self.scale;
        let at = self.middle + Point::new(f64::from(off.x), f64::from(off.y));
        self.rect.contains(p).then_some(at)
    }
}
