//! What a tool draws with, in the video's own pixels at any zoom.

use super::looks::colour;
use super::overlay::{Closer, loupe, outlined, plate};
use super::screen::Screen;
use super::theme::palette;
use super::view::View;
use super::widgets::handle;
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Ui, vec2};
use std::cell::Cell;
use std::sync::Arc;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::light::Line;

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
        self.ui.painter().with_clip_rect(self.view.seen)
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

    /// The edges of what a line is averaged over, if they stand apart from it.
    pub fn band(&self, line: &Line) {
        if line.width * f64::from(self.scale()) < 6.0 {
            return;
        }
        let along = line.to - line.from;
        let aside = Point::new(-along.y, along.x) * (0.5 * line.width / along.length());
        let corners = [
            line.from + aside,
            line.to + aside,
            line.to - aside,
            line.from - aside,
        ];
        let corners = corners.map(|corner| self.to_screen(corner)).to_vec();
        let edge = |width, colour| Shape::closed_line(corners.clone(), Stroke::new(width, colour));
        let painter = self.painter();
        painter.add(edge(2.5, Color32::from_black_alpha(120)));
        painter.add(edge(1.0, self.colour()));
    }

    /// A mark across a line, such as at a peak.
    pub fn tick(&self, line: &Line, at: Point, colour: Color32) {
        let along = self.to_screen(line.to) - self.to_screen(line.from);
        let half = 0.5 * line.width as f32 * self.scale() + 5.0;
        let aside = vec2(-along.y, along.x).normalized() * half;
        let at = self.to_screen(at);
        let ends = [at - aside, at + aside];
        let painter = self.painter();
        painter.line_segment(ends, Stroke::new(4.0, Color32::from_black_alpha(170)));
        painter.line_segment(ends, Stroke::new(2.0, colour));
    }

    /// The whole picture on the screen, also what of it is out of sight. The painter draws
    /// only in the part that is seen.
    pub fn whole(&self) -> Rect {
        self.view.rect
    }

    /// Whether something at this place on the screen can be seen. The label of what cannot
    /// would seem to belong to something else.
    pub fn is_in_sight(&self, at: Pos2) -> bool {
        self.view.is_in_sight(at)
    }

    /// Text on a dark plate, a little above this place and kept inside the picture. There is
    /// none for a place that is out of sight.
    pub fn label(&self, at: Point, text: &str) {
        self.label_beside(at, at, text);
    }

    /// The same for something at `what`, with the text above another place.
    pub fn label_beside(&self, what: Point, at: Point, text: &str) {
        if self.is_in_sight(self.to_screen(what)) {
            let above = self.to_screen(at) - vec2(0.0, 18.0);
            plate(&self.painter(), self.view.seen, above, text);
        }
    }

    /// Text at the top of what is seen, which belongs to no place.
    pub fn note(&self, text: &str) {
        let seen = self.view.seen;
        plate(&self.painter(), seen, seen.center_top(), text);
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
