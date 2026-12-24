//! Where the video's pixels are on the screen.

use crate::model::Clip;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use tracker_core::geom::Point;

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub rect: Rect,
    /// Points on the screen for each pixel of the video.
    pub scale: f32,
    size: Vec2,
}

impl View {
    /// As large as fits, in the middle.
    pub fn fit(space: Rect, clip: &Clip) -> Self {
        let size = vec2(clip.width.max(1) as f32, clip.height.max(1) as f32);
        let scale = (space.width() / size.x).min(space.height() / size.y);
        let scale = scale.max(1e-3);
        Self {
            rect: Rect::from_center_size(space.center(), size * scale),
            scale,
            size,
        }
    }

    pub fn to_screen(self, p: Point) -> Pos2 {
        self.rect.min + vec2(p.x as f32, p.y as f32) * self.scale
    }

    /// Points outside the picture go to its edge.
    pub fn to_video(self, p: Pos2) -> Point {
        let p = (self.rect.clamp(p) - self.rect.min) / self.scale;
        Point::new(f64::from(p.x), f64::from(p.y))
    }

    /// The part of the texture around a point of the video, `width` pixels across.
    pub fn around(self, p: Point, width: f32) -> Rect {
        let centre = pos2(p.x as f32 / self.size.x, p.y as f32 / self.size.y);
        Rect::from_center_size(centre, vec2(width, width) / self.size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_keeps_its_shape_and_points_come_back() {
        let clip = Clip {
            width: 640,
            height: 480,
            ..Clip::default()
        };
        let space = Rect::from_min_size(pos2(10.0, 20.0), vec2(1000.0, 240.0));
        let view = View::fit(space, &clip);
        assert_eq!(view.rect.size(), vec2(320.0, 240.0));
        assert_eq!(view.rect.center(), space.center());
        let p = Point::new(123.0, 45.5);
        assert!(view.to_video(view.to_screen(p)).distance(p) < 1e-3);
        assert_eq!(view.to_video(pos2(0.0, 0.0)), Point::new(0.0, 0.0));
    }
}
