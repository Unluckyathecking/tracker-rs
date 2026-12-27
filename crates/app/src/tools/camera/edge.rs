//! An edge that is really straight, for a lens that bends the picture.

use super::{Canvas, grid, handles, is_waiting, percent};
use crate::model::{Corrected, Session};
use crate::ui::{is_meant, main_button_if, say};
use eframe::egui::Ui;
use tracker_core::calibration::{FEWEST_ON_EDGE as FEWEST, Scale};
use tracker_core::geom::Point;

/// More would only hide the edge.
const MOST: usize = 20;

#[derive(Default)]
pub struct Edge {
    /// Along the edge, in the order of the clicks.
    points: Vec<Point>,
    /// How the picture would be measured, or why it cannot be.
    found: Option<Result<Corrected, String>>,
}

impl Edge {
    /// The one in use, to look at and to change.
    pub fn of(session: &Session) -> Self {
        Self {
            points: session.project().calibration.edge.clone(),
            found: None,
        }
    }

    pub fn hint(&self, session: &Session) -> String {
        if is_waiting(session, self.found.as_ref()) {
            return "Nothing changes before you press “Use this edge”.".into();
        }
        match self.points.len() {
            0 => "Click along something really straight, near a side.",
            n if n < FEWEST => "Click on along the same edge, at least 4 points.",
            _ if self.takes_more() => "Click more points along the edge, or drag one to move it.",
            _ => "That is as many points as it takes. Drag one to move it.",
        }
        .into()
    }

    /// Whether it could be used and is not yet.
    pub fn is_kept(&self, session: &Session) -> bool {
        is_waiting(session, self.found.as_ref())
    }

    pub fn takes_more(&self) -> bool {
        self.points.len() < MOST
    }

    pub fn add(&mut self, at: Point) {
        if self.takes_more() {
            self.points.push(at);
        }
    }

    fn look(&mut self, session: &Session) {
        let has_enough = self.points.len() >= FEWEST;
        self.found = has_enough.then(|| session.unbent(&self.points));
    }

    pub fn paint(&mut self, canvas: &Canvas<'_>, session: &Session) -> bool {
        self.look(session);
        if let Some(Ok(found)) = &self.found {
            grid::paint(canvas, found);
        }
        // Straight between the two that are furthest apart, to see the bend against it.
        if let Some((from, to)) = furthest(&self.points) {
            canvas.line(from, to);
        }
        let has_moved = handles(canvas, session, &mut self.points, "Point on the edge");
        if has_moved {
            self.look(session);
        }
        has_moved
    }

    /// Returns what came of a button that changes the project.
    pub fn panel(&mut self, ui: &mut Ui, session: &mut Session) -> Option<Result<(), String>> {
        let mut done = None;
        self.look(session);
        if let Some(found) = &self.found {
            let is_ready = is_waiting(session, self.found.as_ref());
            if main_button_if(ui, is_ready, "Use this edge").clicked() {
                done = Some(session.set_edge(&self.points));
            }
            match found {
                Err(why) => {
                    say(ui, why, true);
                }
                Ok(found) if found.is_straight => {
                    ui.label(
                        "This edge is as straight as your clicks can show, so there is nothing \
                         to correct.",
                    );
                }
                Ok(found) => explain(ui, found),
            }
        } else {
            ui.label(
                "A door frame or the edge of a wall will do, near a side of the picture. Use at least 4 points, \
                 better more, from end to end.",
            );
        }
        ui.horizontal_wrapped(|ui| {
            if !self.points.is_empty() {
                if ui.button("Take back the last point").clicked() {
                    self.points.pop();
                }
                if is_meant(&ui.button("Place the points again")) {
                    self.points.clear();
                }
            }
            if session.project().calibration.lens.bulge != 0.0
                && is_meant(&ui.button("Remove the lens correction"))
            {
                done = Some(session.remove_edge());
            }
        });
        done
    }
}

fn furthest(points: &[Point]) -> Option<(Point, Point)> {
    let pairs = points.iter().flat_map(|a| points.iter().map(|b| (*a, *b)));
    pairs.max_by(|(a, b), (c, d)| a.distance(*b).total_cmp(&c.distance(*d)))
}

/// What changes with it and how sure it is.
fn explain(ui: &mut Ui, found: &Corrected) {
    if let Some(why) = found.calibration.about_edge() {
        say(ui, why, true);
    }
    ui.label(
        "The grid shows lines that are really straight. Check that they bend as other straight \
         things in the picture do.",
    );
    if let Some(note) = found.note {
        ui.label(note);
    }
    let [_, corner] = found.errors.map(percent);
    ui.label(format!(
        "Going by your clicks, the bend could still put lengths at the corners of the picture \
         out by {corner}. Nearer to the middle it is less. The ± of your results allows for this."
    ));
    ui.label(
        "It takes the edge to be really straight, and the lens to bend the picture evenly all \
         round.",
    );
    match found.calibration.scale {
        Some(Scale::Line { .. }) => ui.label("The length that you set still counts."),
        Some(Scale::Rectangle { .. }) => ui.label("Your rectangle still counts."),
        None => return,
    };
}
