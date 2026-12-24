//! Where the video's pixels are on the screen.

use crate::model::Clip;
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use tracker_core::geom::Point;

#[derive(Clone, Copy, Debug)]
pub struct View {
    pub rect: Rect,
    /// Points on the screen for each pixel of the video.
    pub scale: f32,
    /// The part of the screen that the video has. Closer up the picture is larger.
    pub room: Rect,
    /// How far one press of an arrow key moves something, in the video's pixels.
    pub step: f32,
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
            room: space,
            step: 1.0,
        }
    }

    pub fn to_screen(self, p: Point) -> Pos2 {
        self.rect.min + vec2(p.x as f32, p.y as f32) * self.scale
    }

    /// This works outside the picture as well, as `to_screen` does.
    pub fn to_video(self, p: Pos2) -> Point {
        let p = (p - self.rect.min) / self.scale;
        Point::new(f64::from(p.x), f64::from(p.y))
    }

    /// The same for what has to be in the picture. Places outside it go to its edge.
    pub fn to_picture(self, p: Pos2) -> Point {
        self.to_video(self.rect.clamp(p))
    }

    /// The part of the picture that is in sight.
    pub fn seen(self) -> Rect {
        self.rect.intersect(self.room)
    }

    /// How far one press of an arrow key moves something, in points.
    pub fn nudge(self) -> f32 {
        self.step * self.scale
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
        assert_eq!(view.to_picture(pos2(0.0, 0.0)), Point::new(0.0, 0.0));
        let outside = Point::new(-300.0, 900.0);
        assert!(view.to_video(view.to_screen(outside)).distance(outside) < 1e-3);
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
