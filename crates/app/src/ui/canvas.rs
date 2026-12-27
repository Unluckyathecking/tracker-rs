//! What a tool draws with, in the video's own pixels at any zoom.

use super::looks::colour;
use super::overlay::{Closer, loupe, outlined, plate};
use super::screen::Screen;
use super::theme::palette;
use super::view::View;
use super::widgets::handle;
use eframe::egui::{Color32, Painter, Pos2, Ui};
use std::cell::Cell;
use std::sync::Arc;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;

pub struct Canvas<'a> {
    pub(super) ui: &'a Ui,
    pub(super) view: View,
    pub(super) screen: &'a Screen,
    /// The frame on the screen, which may not be the one asked for.
    pub frame: Option<usize>,
    /// The place that the pointer or the keyboard aims at, while the tool gets
    /// touches.
    pub aim: Option<Point>,
    /// Whether the tool is in use. If not, it should draw only what it has found, and
    /// thinly.
    pub is_active: bool,
    /// Whether the button is down on a handle, so that the picture has to stay.
    pub(super) is_held: &'a Cell<bool>,
}

/// What was done to a handle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grip {
    /// It has been moved here, by dragging or with the arrow keys.
    pub to: Option<Point>,
    /// The movement has ended. Call [`crate::model::Session::settle`].
    pub is_let_go: bool,
    /// It is being dragged, or has the keyboard.
    pub is_held: bool,
}

impl Canvas<'_> {
    pub fn to_screen(&self, at: Point) -> Pos2 {
        self.view.to_screen(at)
    }

    /// Points on the screen for each pixel of the video.
    pub fn scale(&self) -> f32 {
        self.view.scale
    }

    /// The picture of [`Self::frame`] as it was decoded, for a tool that reads its colours.
    /// None until it is there.
    pub fn picture(&self) -> Option<Arc<Yuv>> {
        self.screen.image()
    }

    /// Whether [`Self::frame`] has no picture and will get none, as in a damaged clip.
    pub fn is_blank(&self) -> bool {
        self.screen.is_blank()
    }

    /// For anything that the rest does not do. It works in points on the screen and
    /// draws nothing outside the picture.
    pub fn painter(&self) -> Painter {
        self.ui.painter().with_clip_rect(self.view.rect)
    }

    /// An enlarged look at a place, as there is while aiming a click. For a handle that is
    /// held and has to be put exactly.
    pub fn magnify(&self, at: Point) {
        loupe(self.ui, self.screen, self.view, at, Closer::Place);
    }

    /// The colour for what a tool draws.
    pub fn colour(&self) -> Color32 {
        palette(self.ui).now
    }

    /// The colour that an object is drawn in, given its `look`.
    pub fn colour_of(&self, look: usize) -> Color32 {
        colour(self.ui, look)
    }

    /// A line with dark edges, which shows on any picture.
    pub fn line(&self, from: Point, to: Point) {
        let ends = [self.to_screen(from), self.to_screen(to)];
        let width = if self.is_active { 3.0 } else { 1.5 };
        outlined(&self.painter(), ends, width, self.colour());
    }

    /// Text on a dark plate, a little above this place and kept inside the picture.
    pub fn label(&self, at: Point, text: &str) {
        let above = self.to_screen(at) - eframe::egui::vec2(0.0, 18.0);
        plate(&self.painter(), self.view.rect, above, text);
    }

    /// How many labels stand beside the points of the object with this number, and how many
    /// would if there were room for all. Nothing while there are to be none.
    pub fn labels_beside(&self, number: u32) -> Option<(usize, usize)> {
        self.screen.beside.count(number)
    }

    /// Something to drag, or to move with the arrow keys. It takes the click from the
    /// video under it. Only a tool in use has any. No two may have the same name.
    pub fn handle(&self, name: &str, at: Point) -> Grip {
        if !self.is_active {
            return Grip::default();
        }
        let place = self.to_screen(at);
        let handle = handle(self.ui, place, name, self.view.scale);
        handle.paint(self.ui, place, self.colour());
        if handle.is_held() {
            self.is_held.set(true);
        }
        Grip {
            to: handle.moved.map(|by| self.view.to_video(place + by)),
            is_let_go: handle.is_let_go(),
            is_held: handle.is_held() || handle.response.has_focus(),
        }
    }
}
