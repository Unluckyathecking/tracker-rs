//! What a tool draws with, in the video's own pixels at any zoom.

use super::overlay::{loupe, outlined, plate};
use super::theme::palette;
use super::view::View;
use super::widgets::handle;
use eframe::egui::{Color32, Painter, Pos2, TextureId, Ui, Vec2};
use tracker_core::geom::Point;

pub struct Canvas<'a> {
    pub(super) ui: &'a Ui,
    pub(super) view: View,
    pub(super) picture: Option<(TextureId, Vec2)>,
    /// The frame on the screen, which may not be the one asked for.
    pub frame: Option<usize>,
    /// The place that the pointer or the keyboard aims at, while the tool gets
    /// touches.
    pub aim: Option<Point>,
    /// Whether the tool is in use. If not, it should draw only what it has found, and
    /// thinly.
    pub is_active: bool,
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

    /// For anything that the rest does not do. It works in points on the screen and
    /// draws nothing outside the picture.
    pub fn painter(&self) -> Painter {
        self.ui.painter().with_clip_rect(self.view.rect)
    }

    /// The picture on show, and how much of the video it covers, in the video's pixels.
    pub fn picture(&self) -> Option<(TextureId, Vec2)> {
        self.picture
    }

    /// An enlarged look at a place, as there is while clicking. For a handle that is held.
    pub fn magnify(&self, at: Point) {
        loupe(self.ui, self.picture, self.view, at);
    }

    /// The colour for what a tool draws.
    pub fn colour(&self) -> Color32 {
        palette(self.ui).now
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

    /// Something to drag, or to move with the arrow keys. It takes the click from the
    /// video under it. Only a tool in use has any. No two may have the same name.
    pub fn handle(&self, name: &str, at: Point) -> Grip {
        if !self.is_active {
            return Grip::default();
        }
        let place = self.to_screen(at);
        let handle = handle(self.ui, place, name, self.view.scale);
        handle.paint(self.ui, place, self.colour());
        Grip {
            to: handle.moved.map(|by| self.view.to_video(place + by)),
            is_let_go: handle.is_let_go(),
            is_held: handle.response.dragged() || handle.response.has_focus(),
        }
    }
}
