//! The picture on show.

use super::asking::{Pointing, SEEN, is_covered};
use super::remarks::Headline;
use super::shown::Shown;
use super::speed::Other;
use super::touch::Drag;
use crate::model::{Aim, LineBefore, Pictures, Session, for_screen};
use eframe::egui::{
    ColorImage, Context, Event, Key, Pos2, Rect, TextureHandle, TextureId, TextureOptions, Vec2,
    vec2,
};
use std::sync::Arc;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;

#[derive(Default)]
pub struct Screen {
    texture: Option<TextureHandle>,
    /// The picture of that frame as it was decoded, whatever the texture shows of it. Tools
    /// measure in this one.
    image: Option<Arc<Yuv>>,
    /// The part of the video that the texture shows, in the video's pixels.
    covers: Vec2,
    shown: Option<usize>,
    /// How long a place to check has been on show with its picture.
    place: Shown,
    /// Whether the button was down before that was long enough.
    is_early: bool,
    /// Whether the clip has no picture for the frame on show.
    blank: bool,
    /// Where the keyboard points on the video, in its pixels.
    pub cross: Option<Point>,
    /// What a click on the video meant when it was last drawn.
    pub aim: Option<Aim>,
    /// The first end of a line, while the second is being chosen.
    pub first_end: Option<Point>,
    /// What there was before the first end of a line was clicked. It comes back if no line
    /// is drawn.
    pub line_before: Option<LineBefore>,
    /// The room that the picture had when it was last drawn.
    pub room: Option<Rect>,
    /// Where on the video the line is held, while it is moved as a whole.
    pub line_grip: Option<Point>,
    /// The button is down on the video or on a handle there. The picture stays until it
    /// is let go, or the pointer would mean something in another one.
    pub is_held: bool,
    /// What the pointer is doing to say what to track.
    pub pointing: Pointing,
    /// How high the words above the video were when the object was last clicked.
    pub strip: f32,
    /// How long the keyboard has been free for a yes.
    pub free: Shown,
    /// Whether the button last went down to close a menu, or for the rest of a double click
    /// that did. It then means nothing on the video.
    pub closes: bool,
    /// How long no menu has been open, once one was.
    clear: Option<Shown>,
    /// What is being dragged with a tool from the list.
    pub drag: Option<Drag>,
    /// The length has just been drawn and needs a number.
    pub wants_length: bool,
    /// The box for the length has just been gone to, so typing replaces what it says.
    pub replaces_length: bool,
    /// What is typed for the filming speed beside the tape, until it is taken.
    pub speed: Option<Other>,
    /// Whether the filming speed was the last thing to be set, so that a doubt about it is
    /// told there and then.
    pub is_speed_new: bool,
    /// Whether to show everything about the results, if the user has said so.
    pub detail: Option<bool>,
    /// Whether the user wants the bar for places to check where it is optional.
    pub checks: bool,
    /// What the strip above the video says of the results, if it does.
    pub headline: Option<Headline>,
    /// Where on the screen the button went down on the graph, for a tool that has it.
    pub graph_press: Option<Pos2>,
}

impl Screen {
    /// See what the button goes down for. Before anything is drawn, as the menu that a
    /// click closes is gone by the time the video is.
    pub fn watch_press(&mut self, ctx: &Context) {
        let is_covered = is_covered(ctx);
        if ctx.input(|i| i.pointer.any_pressed()) {
            self.closes = is_covered || self.clear.is_some_and(|clear| !clear.is_seen());
        }
        if is_covered {
            self.clear = Some(Shown::default());
        } else if let Some(clear) = &mut self.clear {
            let double = ctx.options(|options| options.input_options.max_double_click_delay);
            clear.draw(ctx, double);
        }
    }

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

    /// The picture on show as it was decoded, at full size. None until it is there.
    pub fn image(&self) -> Option<Arc<Yuv>> {
        self.image.clone().filter(|_| !self.blank)
    }

    /// Whether a press can be about the place to check in this frame, and not about the one
    /// before it.
    pub fn takes_answers(&self, frame: usize) -> bool {
        self.is_ready(frame) && !self.blank && self.place.is_seen() && !self.is_early
    }

    /// Once everything has been drawn, count how long the place to check in this frame has
    /// been on show. It begins again after another frame, a menu or a dialog.
    pub fn watch_place(&mut self, ctx: &Context, frame: Option<usize>) {
        let (is_down, is_pressed) = ctx.input(|i| (i.pointer.any_down(), i.pointer.any_pressed()));
        // A click that waited can still be let go in a later drawing, and a button that is
        // held may have gone down for the place before.
        let was_early = self.is_early && !is_pressed;
        self.is_early = is_down && (was_early || !self.place.is_seen());
        if frame.is_some_and(|frame| self.is_ready(frame) && !self.blank) {
            self.place.draw(ctx, SEEN);
        } else {
            self.place = Shown::default();
        }
    }

    pub fn is_ready(&self, frame: usize) -> bool {
        self.shown == Some(frame)
    }

    /// Show the picture asked for if it is here.
    pub fn update(&mut self, ctx: &Context, session: &Session, pictures: &Pictures) {
        // Before anything that can leave this early.
        if self.image.is_none() {
            self.keep_original(pictures);
        }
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
            self.keep_original(pictures);
            self.place = Shown::default();
            self.blank = false;
        } else if pictures.has_none(frame) {
            self.shown = Some(frame);
            self.image = None;
            self.place = Shown::default();
            self.blank = true;
        }
    }

    /// From the store, and not from what the texture is made of, as that may be changed for
    /// the eye.
    fn keep_original(&mut self, pictures: &Pictures) {
        let picture = self.shown.and_then(|frame| pictures.get(frame));
        self.image = picture.map(|picture| picture.image.clone());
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
