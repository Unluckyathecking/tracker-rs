//! Where the video's pixels are on the screen.

use crate::model::Clip;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use tracker_core::geom::Point;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Where the whole video would be. Enlarged, it is larger than its space.
    pub rect: Rect,
    /// The part of that which shows.
    pub shown: Rect,
    /// Points on the screen for each pixel of the video.
    pub scale: f32,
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
            shown: rect,
            scale,
        }
    }

    /// This many times as large, with a point of the video in the middle, or as near
    /// to it as the edges of the picture allow.
    pub fn enlarged(self, space: Rect, times: f32, middle: Point) -> Self {
        let (scale, size) = (self.scale * times, self.rect.size() * times);
        let start = |low: f32, high: f32, size: f32, at: f64| {
            let centre = (low + high) / 2.0;
            if size <= high - low {
                centre - size / 2.0
            } else {
                (centre - at as f32 * scale).clamp(high - size, low)
            }
        };
        let min = pos2(
            start(space.left(), space.right(), size.x, middle.x),
            start(space.top(), space.bottom(), size.y, middle.y),
        );
        let rect = Rect::from_min_size(min, size);
        Self {
            rect,
            shown: rect.intersect(space),
            scale,
        }
    }

    /// Whether some of the video does not show.
    pub fn is_enlarged(self) -> bool {
        self.shown != self.rect
    }

    /// The point itself if it shows, or else the nearest that does.
    pub fn nearest(self, p: Point) -> Point {
        if !self.is_enlarged() {
            return p;
        }
        let (min, max) = (self.to_video(self.shown.min), self.to_video(self.shown.max));
        Point::new(p.x.clamp(min.x, max.x), p.y.clamp(min.y, max.y))
    }

    pub fn to_screen(self, p: Point) -> Pos2 {
        self.rect.min + vec2(p.x as f32, p.y as f32) * self.scale
    }

    /// Points outside what shows go to its edge.
    pub fn to_video(self, p: Pos2) -> Point {
        let p = (self.shown.clamp(p) - self.rect.min) / self.scale;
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

    #[test]
    fn an_enlarged_picture_keeps_to_its_space_and_its_edges() {
        let clip = Clip {
            width: 640,
            height: 480,
            ..Clip::default()
        };
        let space = Rect::from_min_size(pos2(10.0, 20.0), vec2(400.0, 240.0));
        let whole = View::fit(space, &clip);
        assert!(!whole.is_enlarged());
        for (middle, shows_at) in [
            (Point::new(320.0, 200.0), space.center()),
            (Point::new(0.0, 0.0), space.min),
            (Point::new(640.0, 480.0), space.max),
        ] {
            let view = whole.enlarged(space, 3.0, middle);
            assert!(view.is_enlarged());
            assert_eq!((view.scale, view.shown), (1.5, space));
            assert!(view.to_screen(middle).distance(shows_at) < 1e-3);
            // The picture is drawn where its points are.
            let part = View::around(vec2(640.0, 480.0), middle, 0.0).center();
            let place = view.place(vec2(640.0, 480.0));
            let drawn = place.min + part.to_vec2() * place.size();
            assert!(drawn.distance(shows_at) < 1e-3);
            assert!(view.to_video(shows_at).distance(middle) < 1e-3);
            // What does not show cannot be pointed at.
            for far in [Point::new(-9.0, -9.0), Point::new(999.0, 999.0)] {
                let near = view.to_screen(view.nearest(far));
                assert!(space.expand(1e-3).contains(near));
            }
        }
        // A picture held upright still has room beside it.
        let upright = Clip {
            width: 100,
            height: 480,
            ..Clip::default()
        };
        let view = View::fit(space, &upright).enlarged(space, 3.0, Point::new(9.0, 200.0));
        assert_eq!(view.rect.center().x, space.center().x);
        assert_eq!(view.shown.height(), space.height());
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
