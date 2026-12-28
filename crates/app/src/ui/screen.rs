//! The picture on show.

use super::asking::{Pointing, SEEN, is_covered};
use super::limits::Zoom as GraphZoom;
use super::playing::Playing;
use super::remarks::Headline;
use super::shown::Shown;
use super::speed::Other;
use super::touch::Drag;
use super::trail::Beside;
use super::zoom::Zoom;
use crate::model::{Aim, Edition, LineBefore, MOST_GRAPHS, Painted, Pictures, Session, for_screen};
use eframe::egui::{
    ColorImage, Context, Event, Key, Pos2, Rect, TextureHandle, TextureId, TextureOptions, Vec2,
    vec2,
};
use std::sync::Arc;
use std::time::Duration;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;

/// Seconds to wait for a changed picture before that is said.
const SLOW: f64 = 0.4;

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
    /// Whether that is the video's own picture.
    edition: Edition,
    /// Since when a changed picture has been waited for.
    waits: Option<f64>,
    is_slow: bool,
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
    /// Whether the user has asked to say when the pictures were taken.
    pub wants_times: bool,
    /// What the strip above the video says of the results, if it does.
    pub headline: Option<Headline>,
    /// Where on the screen the button went down on the graph, for a tool that has it.
    pub graph_press: Option<Pos2>,
    /// The labels beside the points.
    pub beside: Beside,
    /// Where the graph was drawn last, with the numbers of its axes.
    pub graph_area: Option<Rect>,
    /// How much of the picture is seen, and how large.
    pub zoom: Zoom,
    /// What the box beside the tape is about to do.
    pub playing: Playing,
    /// What is going on with the limits of each graph, from the top.
    pub graph_zooms: [GraphZoom; MOST_GRAPHS],
    /// How wide the numbers and words up the side were when several graphs were last drawn.
    pub graph_side: f32,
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

    /// What the picture on show is, whatever has been asked for since.
    pub fn edition(&self) -> Edition {
        self.edition
    }

    /// Whether changing the picture takes so long that it has to be said.
    pub fn is_slow(&self) -> bool {
        self.is_slow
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
        self.shows_original(frame) && self.place.is_seen() && !self.is_early
    }

    /// What tracking found can only be judged on this.
    fn shows_original(&self, frame: usize) -> bool {
        let is_changed = matches!(self.edition, Edition::Changed(_) | Edition::WithGaps(_));
        self.is_ready(frame) && !self.blank && !is_changed
    }

    /// Once everything has been drawn, count how long the place to check in this frame has
    /// been on show. It begins again after another frame, a menu or a dialog.
    pub fn watch_place(&mut self, ctx: &Context, frame: Option<usize>) {
        let (is_down, is_pressed) = ctx.input(|i| (i.pointer.any_down(), i.pointer.any_pressed()));
        // A click that waited can still be let go in a later drawing, and a button that is
        // held may have gone down for the place before.
        let was_early = self.is_early && !is_pressed;
        self.is_early = is_down && (was_early || !self.place.is_seen());
        if frame.is_some_and(|frame| self.shows_original(frame)) {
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
        let painting = session.painting(frame);
        let awaited = matches!(painting, Painted::Awaited);
        self.watch_wait(ctx, awaited);
        let edition = match painting {
            Painted::Not => Edition::Original,
            Painted::Refused => Edition::Refused,
            Painted::Ready(_, edition) => edition,
            // The one before stays, with all that is said of it.
            Painted::Awaited => return,
        };
        // One that was thought missing may have come late.
        let is_there = self.shown == Some(frame) && !self.blank && self.edition == edition;
        if self.is_held || is_there {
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
        let picture = match painting {
            Painted::Ready(picture, _) => Some(picture),
            _ => pictures.latest(after, frame),
        };
        if let Some(picture) = picture {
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
            if self.shown.replace(picture.frame) != Some(picture.frame) || self.blank {
                self.place = Shown::default();
            }
            self.keep_original(pictures);
            self.blank = false;
            self.edition = edition;
        } else if pictures.has_none(frame) {
            self.shown = Some(frame);
            self.image = None;
            self.place = Shown::default();
            self.blank = true;
            self.edition = edition;
        }
    }

    fn watch_wait(&mut self, ctx: &Context, awaited: bool) {
        let now = ctx.input(|i| i.time);
        let since = *self.waits.get_or_insert(now);
        self.is_slow = awaited && now - since >= SLOW;
        if !awaited {
            self.waits = None;
        } else {
            // Other settings do not wait for it for ever either.
            let next = if self.is_slow {
                SLOW
            } else {
                SLOW - (now - since)
            };
            ctx.request_repaint_after(Duration::from_secs_f64(next));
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
