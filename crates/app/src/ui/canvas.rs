//! What a tool draws with, in the video's own pixels at any zoom.

use super::overlay::{outlined, plate};
use super::theme::palette;
use super::view::View;
use super::widgets::handle;
use eframe::egui::{Color32, Painter, Pos2, Ui};
use std::cell::{Cell, RefCell};
use tracker_core::geom::Point;

pub struct Canvas<'a> {
    pub(super) ui: &'a Ui,
    pub(super) view: View,
    /// The frame on the screen, which may not be the one asked for.
    pub frame: Option<usize>,
    /// The place that the pointer or the keyboard aims at, while the tool gets
    /// touches.
    pub aim: Option<Point>,
    /// Whether the tool is in use. If not, it should draw only what it has found, and
    /// thinly.
    pub is_active: bool,
    pub(super) handles: Handles,
}

/// The handles of a tool in one pass.
#[derive(Debug, Default)]
pub(super) struct Handles {
    /// Whether they may be dragged, and moved with keys, as the picture that they are
    /// on can be seen.
    pub can_drag: bool,
    pub can_nudge: bool,
    /// Where they are on the screen.
    pub places: RefCell<Vec<Pos2>>,
    /// Someone tried to move one, by dragging it or not.
    pub moved: Cell<Option<bool>>,
}

/// What was done to a handle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grip {
    /// It has been moved here, by dragging or with the arrow keys.
    pub to: Option<Point>,
    /// The movement has ended. Call [`crate::model::Session::settle`].
    pub is_let_go: bool,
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
        self.ui.painter().with_clip_rect(self.view.shown)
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
        plate(&self.painter(), self.view.shown, above, text);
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
        let handles = &self.handles;
        handles.places.borrow_mut().push(place);
        let is_dragged = handle.response.dragged();
        if handle.moved.is_some() {
            handles.moved.set(Some(is_dragged));
        }
        let can_move = if is_dragged {
            handles.can_drag
        } else {
            handles.can_nudge
        };
        let moved = handle.moved.filter(|_| can_move);
        Grip {
            to: moved.map(|by| self.view.to_video(place + by)),
            is_let_go: handle.is_let_go(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Clip;
    use eframe::egui::{Rect, pos2, vec2};

    /// The rest of an enlarged picture reaches under the graph.
    #[test]
    fn a_tool_draws_only_where_the_picture_shows() {
        let clip = Clip {
            width: 640,
            height: 480,
            ..Clip::default()
        };
        let space = Rect::from_min_size(pos2(10.0, 20.0), vec2(320.0, 240.0));
        let whole = View::fit(space, &clip);
        let near = whole.enlarged(space, 3.0, Point::new(320.0, 240.0));
        eframe::egui::__run_test_ui(|ui| {
            for view in [whole, near] {
                let canvas = Canvas {
                    ui,
                    view,
                    frame: None,
                    aim: None,
                    is_active: false,
                    handles: Handles::default(),
                };
                assert_eq!(canvas.painter().clip_rect(), space);
            }
        });
    }
}
