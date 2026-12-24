//! The picture on show.

use super::closer::Closer;
use super::remarks::Headline;
use super::sight::{Sight, WhenDrawn};
use crate::model::{Pictures, Session, for_screen};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureId, TextureOptions, Vec2, vec2};
use tracker_core::geom::Point;

#[derive(Default)]
pub struct Screen {
    texture: Option<TextureHandle>,
    /// The part of the video that the texture shows, in the video's pixels.
    covers: Vec2,
    shown: Option<usize>,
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
    /// Whether to show the whole picture while marking by hand too.
    pub is_whole: bool,
    /// Whether to leave the points so far out of the picture while marking by hand.
    pub hides_points: bool,
    /// Where the picture is enlarged.
    pub closer: Closer,
    /// What the strip above the video says of the results, if it does.
    pub headline: Option<Headline>,
}

impl Screen {
    pub fn new(when_drawn: Option<WhenDrawn>) -> Self {
        Self {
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
            let shown = for_screen(&picture.image);
            let size = [shown.width, shown.height];
            let image = ColorImage::from_rgba_unmultiplied(size, &shown.rgba);
            match &mut self.texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                none => {
                    *none = Some(ctx.load_texture("video", image, TextureOptions::LINEAR));
                }
            }
            self.covers = vec2(shown.covers.0 as f32, shown.covers.1 as f32);
            self.shown = Some(picture.frame);
            self.blank = false;
        } else if pictures.has_none(frame) {
            self.shown = Some(frame);
            self.blank = true;
        }
    }
}
