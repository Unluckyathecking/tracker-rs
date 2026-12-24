//! The picture on show.

use super::remarks::Headline;
use super::touch::Drag;
use crate::model::{Pictures, Session, for_screen};
use eframe::egui::{
    ColorImage, Context, Event, Key, TextureHandle, TextureId, TextureOptions, Ui, Vec2, vec2,
};
use tracker_core::geom::Point;

/// How long a picture has to be on show before a press can be meant for it, in seconds. The
/// second one of a double click comes sooner.
const A_LOOK: f64 = 0.4;

/// Keys that can say that a place is right, or move it.
const ANSWERS: [Key; 6] = [
    Key::Enter,
    Key::Space,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
];

#[derive(Default)]
pub struct Screen {
    texture: Option<TextureHandle>,
    /// The part of the video that the texture shows, in the video's pixels.
    covers: Vec2,
    shown: Option<usize>,
    /// When it came up, by the clock of the window.
    since: f64,
    /// Whether the clip has no picture for the frame on show.
    blank: bool,
    /// Where the keyboard points on the video, in its pixels.
    pub cross: Option<Point>,
    /// The first end of a line, while the second is being chosen.
    pub first_end: Option<Point>,
    /// What is being dragged with a tool from the list.
    pub drag: Option<Drag>,
    /// The length has just been drawn and needs a number.
    pub wants_length: bool,
    /// The box for the length has just been gone to, so typing replaces what it says.
    pub replaces_length: bool,
    /// Whether to show everything about the results, if the user has said so.
    pub detail: Option<bool>,
    /// Whether the user wants the bar for places to check where it is optional.
    pub checks: bool,
    /// What the strip above the video says of the results, if it does.
    pub headline: Option<Headline>,
}

impl Screen {
    /// The frame on show. Clicks belong to this one, even if another has been asked
    /// for.
    pub fn shown(&self) -> Option<usize> {
        self.shown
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

    /// Whether a press can be about the frame on show, and not about the one before it. A key
    /// that is held down goes on pressing whatever is shown.
    pub fn takes_answers(&self, ctx: &Context) -> bool {
        let is_held = |event: &Event| match event {
            Event::Key { key, repeat, .. } => *repeat && ANSWERS.contains(key),
            _ => false,
        };
        ctx.input(|i| i.time - self.since >= A_LOOK && !i.events.iter().any(is_held))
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
            self.since = ctx.input(|i| i.time);
            self.blank = false;
        } else if pictures.has_none(frame) {
            self.shown = Some(frame);
            self.blank = true;
        }
    }
}
