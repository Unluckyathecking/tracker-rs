//! Where the video's pixels are on the screen.

use crate::model::Clip;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use tracker_core::geom::Point;

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub rect: Rect,
    /// Points on the screen for each pixel of the video.
    pub scale: f32,
    /// The part of `rect` that there is room for. The rest of an enlarged picture is out
    /// of sight.
    pub seen: Rect,
}

impl View {
    /// As large as fits, in the middle.
    pub fn fit(space: Rect, clip: &Clip) -> Self {
        let size = vec2(clip.width.max(1) as f32, clip.height.max(1) as f32);
        let scale = (space.width() / size.x).min(space.height() / size.y);
        let scale = scale.max(1e-3);
        let rect = Rect::from_center_size(space.center(), size * scale);
        Self {
            rect,
            scale,
            seen: rect,
        }
    }

    /// This many times as large, with a place in the middle of the space. But no gap beside
    /// the picture gets wider than it was, so what was under the pointer can stay there.
    pub fn enlarged(self, space: Rect, times: f32, middle: Point) -> Self {
        let (size, scale) = (self.rect.size() * times, self.scale * times);
        let min = space.center() - vec2(middle.x as f32, middle.y as f32) * scale;
        let (first, last) = (self.rect.max - size, self.rect.min);
        let min = pos2(
            min.x.max(first.x).min(last.x),
            min.y.max(first.y).min(last.y),
        );
        let rect = Rect::from_min_size(min, size);
        Self {
            rect,
            scale,
            seen: rect.intersect(space),
        }
    }

    pub fn is_enlarged(self) -> bool {
        self.seen != self.rect
    }

    /// Whether something at this place can be seen, and so can have a label. While the
    /// whole picture is on show, everything can.
    pub fn is_in_sight(self, at: Pos2) -> bool {
        !self.is_enlarged() || self.seen.expand(2.0).contains(at)
    }

    pub fn to_screen(self, p: Point) -> Pos2 {
        self.rect.min + vec2(p.x as f32, p.y as f32) * self.scale
    }

    /// Points outside the picture go to its edge.
    pub fn to_video(self, p: Pos2) -> Point {
        let p = (self.rect.clamp(p) - self.rect.min) / self.scale;
        Point::new(f64::from(p.x), f64::from(p.y))
    }

    /// The part of a picture around a point, `width` of the video's pixels across.
    /// The picture shows as much of the video as `covers` says.
    pub fn around(covers: Vec2, p: Point, width: f32) -> Rect {
        let centre = pos2(p.x as f32, p.y as f32).to_vec2() / covers;
        Rect::from_center_size(centre.to_pos2(), Vec2::splat(width) / covers)
    }

    /// Where a picture that shows this much of the video belongs.
    pub fn place(self, covers: Vec2) -> Rect {
        Rect::from_min_size(self.rect.min, covers * self.scale)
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

    /// Stretched over the whole video, everything in it would be drawn beside its
    /// true place.
    #[test]
    fn a_picture_of_part_of_the_video_covers_that_part_only() {
        let clip = Clip {
            width: 4000,
            height: 3000,
            ..Clip::default()
        };
        let space = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0));
        let view = View::fit(space, &clip);
        let covers = vec2(3999.0, 2997.0);
        let place = view.place(covers);
        let p = Point::new(3000.0, 1500.0);
        let part = View::around(covers, p, 0.0).center();
        let drawn = place.min + part.to_vec2() * place.size();
        assert!(drawn.distance(view.to_screen(p)) < 1e-3, "{drawn:?}");
    }
}
