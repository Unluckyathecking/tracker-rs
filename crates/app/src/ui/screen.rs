//! The picture on show.

use super::remarks::Headline;
use super::sight::{Sight, WhenDrawn};
use super::view::View;
use crate::model::{LONGEST, Pictures, Session, Shown, for_screen, part};
use eframe::egui::{
    ColorImage, Context, Rect, TextureHandle, TextureId, TextureOptions, Vec2, vec2,
};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;

/// Longest side of a picture when the processor has to draw the window. Sending a
/// large one takes it most of a second.
const SMALL: usize = 960;

/// Which part of which frame.
#[derive(Clone, Copy, PartialEq)]
struct Near {
    frame: usize,
    corner: (usize, usize),
    side: usize,
}

#[derive(Default)]
pub struct Screen {
    texture: Option<TextureHandle>,
    /// The part of the video that the texture shows, in the video's pixels.
    covers: Vec2,
    shown: Option<usize>,
    /// Whether to send small pictures, because drawing is slow.
    small: bool,
    /// The frame as it is in the video, if the texture has less detail.
    full: Option<Yuv>,
    /// A part of it, as last asked for.
    near: Option<(Near, TextureHandle, Vec2)>,
    /// Whether the clip has no picture for the frame on show.
    blank: bool,
    pub sight: Sight,
    /// Where the keyboard points on the video, in its pixels. To change it, use
    /// [`Self::put_cross`].
    pub cross: Option<Point>,
    /// The first end of a line, while the second is being chosen.
    pub first_end: Option<Point>,
    /// Whether something is being dragged out with a tool from the list.
    pub is_dragging: bool,
    /// The length has just been drawn and needs a number.
    pub wants_length: bool,
    /// The box for the length has just been gone to, so typing replaces what it says.
    pub replaces_length: bool,
    /// Whether to show everything about the results, if the user has said so.
    pub detail: Option<bool>,
    /// What the strip above the video says of the results, if it does.
    pub headline: Option<Headline>,
}

impl Screen {
    pub fn new(when_drawn: Option<WhenDrawn>, small: bool) -> Self {
        Self {
            small,
            sight: Sight::new(when_drawn),
            ..Self::default()
        }
    }

    /// The frame drawn last, even if another has been asked for. For what the person
    /// can see by now, ask [`Sight`].
    pub fn shown(&self) -> Option<usize> {
        self.shown
    }

    /// Move the cross, or take it away.
    pub fn put_cross(&mut self, ctx: &Context, at: Option<Point>) {
        self.cross = at;
        self.sight.keep_cross(ctx, at.is_some());
    }

    /// The frame on show has no picture to click on.
    pub fn is_blank(&self) -> bool {
        self.blank
    }

    /// The picture, and how much of the video it shows.
    pub fn picture(&self) -> Option<(TextureId, Vec2)> {
        let texture = self.texture.as_ref().filter(|_| !self.blank)?;
        Some((texture.id(), self.covers))
    }

    /// The picture around a point, `width` of the video's pixels across, with all the
    /// detail that the video has. Returns a texture and the part of it to show.
    pub fn around(&mut self, ctx: &Context, p: Point, width: f32) -> Option<(TextureId, Rect)> {
        let (texture, covers) = self.picture()?;
        let (Some(full), Some(frame)) = (&self.full, self.shown) else {
            return Some((texture, View::around(covers, p, width)));
        };
        let from = |at: f64| (at as f32 - 0.5 * width).max(0.0) as usize;
        let corner = (from(p.x), from(p.y));
        let side = width.ceil() as usize + 1;
        let near = Near {
            frame,
            corner,
            side,
        };
        if !self.near.as_ref().is_some_and(|(last, ..)| *last == near) {
            let shown = part(full, corner, side);
            let texture = ctx.load_texture("loupe", image(&shown), TextureOptions::LINEAR);
            self.near = Some((near, texture, covered(&shown)));
        }
        let (_, texture, covers) = self.near.as_ref()?;
        let p = p - Point::new(corner.0 as f64, corner.1 as f64);
        Some((texture.id(), View::around(*covers, p, width)))
    }

    pub fn is_ready(&self, frame: usize) -> bool {
        self.shown == Some(frame)
    }

    /// Show the picture asked for if it is here.
    pub fn update(&mut self, ctx: &Context, session: &Session, pictures: &Pictures) {
        let frame = session.frame();
        // One that was thought missing may have come late.
        if self.shown == Some(frame) && !self.blank {
            return;
        }
        // Tracking runs ahead of the pictures, so show the newest there is.
        let after = match self.shown {
            Some(shown) if session.is_following() && shown < frame => shown + 1,
            _ => frame,
        };
        if let Some(picture) = pictures.latest(after, frame) {
            let longest = if self.small { SMALL } else { LONGEST };
            let shown = for_screen(&picture.image, longest);
            let image = image(&shown);
            match &mut self.texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                none => {
                    *none = Some(ctx.load_texture("video", image, TextureOptions::LINEAR));
                }
            }
            let is_less = shown.width < picture.image.width;
            self.full = is_less.then(|| picture.image.clone());
            self.covers = covered(&shown);
            self.shown = Some(picture.frame);
            self.blank = false;
        } else if pictures.has_none(frame) {
            self.shown = Some(frame);
            self.blank = true;
        }
    }
}

fn image(shown: &Shown) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([shown.width, shown.height], &shown.rgba)
}

fn covered(shown: &Shown) -> Vec2 {
    vec2(shown.covers.0 as f32, shown.covers.1 as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closer_look_has_the_detail_that_a_small_picture_lost() {
        let (width, height) = (1920, 1080);
        let full = Yuv::new(width, height, vec![128; Yuv::byte_len(width, height)]).unwrap();
        let shown = for_screen(&full, SMALL);
        assert_eq!((shown.width, shown.height), (960, 540));
        let ctx = Context::default();
        let texture = ctx.load_texture("video", image(&shown), TextureOptions::LINEAR);
        let mut screen = Screen {
            texture: Some(texture),
            covers: covered(&shown),
            shown: Some(0),
            full: Some(full),
            ..Screen::default()
        };
        for p in [
            Point::new(701.3, 502.8),
            Point::new(0.0, 0.0),
            Point::new(1919.5, 1079.5),
        ] {
            let (id, part) = screen.around(&ctx, p, 30.0).unwrap();
            let (near, texture, covers) = screen.near.as_ref().unwrap();
            assert_eq!(id, texture.id());
            assert_eq!(
                texture.resolution_vec2(),
                *covers,
                "one pixel for each of the video's"
            );
            let at = part.center().to_vec2() * *covers;
            let back = Point::new(
                f64::from(at.x) + near.corner.0 as f64,
                f64::from(at.y) + near.corner.1 as f64,
            );
            assert!(back.distance(p) < 1e-3, "{back:?}");
            assert!((part.width() * covers.x - 30.0).abs() < 1e-3);
        }
    }
}
