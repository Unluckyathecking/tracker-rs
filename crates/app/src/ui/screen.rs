//! The picture on show.

use super::remarks::Headline;
use super::touch::Drag;
use crate::model::{Pictures, Session, for_screen};
use eframe::egui::{
    ColorImage, Context, Event, Key, PointerButton, TextureHandle, TextureId, TextureOptions, Vec2,
    vec2,
};
use tracker_core::geom::Point;

#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub button: PointerButton,
    /// [`Screen::first_end`] from when it went down.
    pub first_end: Option<Point>,
    /// What it did has been given up, and what is left of it means nothing.
    pub is_given_up: bool,
}

#[derive(Default)]
pub struct Screen {
    texture: Option<TextureHandle>,
    /// The part of the video that the texture shows, in the video's pixels.
    covers: Vec2,
    shown: Option<usize>,
    /// Whether the clip has no picture for the frame on show.
    blank: bool,
    /// Where the keyboard points on the video, in its pixels.
    pub cross: Option<Point>,
    /// The first end of a line, while the second is being chosen.
    pub first_end: Option<Point>,
    /// The button is down on the video or on a handle there. The picture stays until it
    /// is let go, or the pointer would mean something in another one.
    pub is_held: bool,
    /// The button that went down on the video, until it is up again.
    pub press: Option<Press>,
    /// What is being dragged with a tool from the list.
    pub drag: Option<Drag>,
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

    pub fn is_ready(&self, frame: usize) -> bool {
        self.shown == Some(frame)
    }

    /// Show the picture asked for if it is here.
    pub fn update(&mut self, ctx: &Context, session: &Session, pictures: &Pictures) {
        let frame = session.frame();
        // One that was thought missing may have come late.
        if self.is_held || (self.shown == Some(frame) && !self.blank) {
            return;
        }
        // A click is meant for the picture that was there when it was made.
        if may_click(ctx) {
            ctx.request_repaint();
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

/// Whether something has just been done that can be a click on the video.
fn may_click(ctx: &Context) -> bool {
    ctx.input(|i| {
        let is_asked = |event: &Event| matches!(event, Event::AccessKitActionRequest(_));
        i.pointer.any_pressed()
            || i.key_pressed(Key::Enter)
            || i.key_pressed(Key::Space)
            || i.events.iter().any(is_asked)
    })
}
