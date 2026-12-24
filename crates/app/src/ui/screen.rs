//! The picture on show.

use crate::model::{Job, Picture, Pictures, Session};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use tracker_core::geom::Point;

#[derive(Default)]
pub struct Screen {
    pictures: Pictures,
    texture: Option<TextureHandle>,
    shown: Option<usize>,
    /// Where the keyboard points on the video, in its pixels.
    pub cross: Option<Point>,
    /// The first end of a line, while the second is being chosen.
    pub first_end: Option<Point>,
    /// The length has just been drawn and needs a number.
    pub wants_length: bool,
}

impl Screen {
    /// The frame whose picture is on show. Clicks belong to this one, even if
    /// another has been asked for.
    pub fn shown(&self) -> Option<usize> {
        self.shown
    }

    pub fn texture(&self) -> Option<&TextureHandle> {
        self.texture.as_ref()
    }

    pub fn is_ready(&self, frame: usize) -> bool {
        self.shown == Some(frame)
    }

    pub fn add(&mut self, picture: Picture, wanted: usize) {
        self.pictures.add(picture, wanted);
    }

    /// Show the picture asked for if it is here. Returns what to fetch.
    pub fn update(&mut self, ctx: &Context, session: &Session) -> Option<Job> {
        let frame = session.frame();
        if self.shown != Some(frame) {
            // Tracking runs ahead of the pictures, so show the newest there is.
            let after = match self.shown {
                Some(shown) if session.is_following() && shown < frame => shown + 1,
                _ => frame,
            };
            if let Some(picture) = self.pictures.latest(after, frame) {
                let size = [picture.width, picture.height];
                let image = ColorImage::from_rgba_unmultiplied(size, &picture.rgba);
                match &mut self.texture {
                    Some(texture) => texture.set(image, TextureOptions::LINEAR),
                    none => {
                        let texture = ctx.load_texture("video", image, TextureOptions::LINEAR);
                        *none = Some(texture);
                    }
                }
                self.shown = Some(picture.frame);
            }
        }
        self.pictures.ask(frame, session.clip.last())
    }
}
