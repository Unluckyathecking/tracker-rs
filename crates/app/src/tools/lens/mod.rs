//! An edge that is really straight, for a lens that bends the picture.

use super::corrected::{Preview, percent, warn};
use super::{Canvas, Plugin, Touch};
use crate::model::{Session, Unbent};
use crate::ui::main_button_if;
use eframe::egui::{RichText, TextureId, Ui, Vec2};
use tracker_core::geom::Point;

/// Fewer say nothing about a bend.
const FEWEST: usize = 3;
/// More would only hide the edge.
const MOST: usize = 20;

#[derive(Default)]
pub struct BentEdges {
    /// Along the edge, in the order of the clicks.
    points: Vec<Point>,
    problem: Option<String>,
    picture: Option<(TextureId, Vec2)>,
}

impl BentEdges {
    fn preview(&self, ui: &mut Ui, session: &Session, found: &Unbent) {
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        // A lens can make it bigger by half, and it can only be seen where there is some.
        let preview = Preview {
            picture: self.picture,
            size: (w, h),
            mapping: &found.mapping,
            around: [Point::new(-0.5 * w, -0.5 * h), Point::new(1.5 * w, 1.5 * h)],
            line: &self.points,
        };
        ui.label(RichText::new("As it would be measured").strong());
        if !preview.show(ui) {
            warn(
                ui,
                "None of the picture can be shown like this. Check the points.",
            );
        }
    }
}

/// How sure it is, and what changes with it.
fn explain(ui: &mut Ui, found: &Unbent) {
    ui.label(format!(
        "Judging by your clicks, lengths in the corners of the picture could still be out by \
         {} against those in its middle, and by less further in. That leaves out an edge that \
         is not really straight, and a lens that bends the picture in a less simple way.",
        percent(found.error)
    ));
    ui.label("The video itself will look the same. Only what is measured on it changes.");
    if let Some(note) = found.note {
        ui.label(note);
    }
}

impl Plugin for BentEdges {
    fn key(&self) -> &'static str {
        "lens"
    }

    fn name(&self) -> &'static str {
        "Straight edges look bent"
    }

    fn about(&self) -> &'static str {
        "Correct a wide lens by clicking along something that is really straight."
    }

    fn search(&self) -> &'static str {
        "lens bulge barrel fisheye curved distortion wide radial camera action"
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        match self.points.len() {
            0 => "Click along something that is really straight, such as a door frame near a \
                  side of the picture."
                .into(),
            MOST => "That is as many points as it takes. Drag any of them to move it.".into(),
            n if n < FEWEST => "Click more points along the same edge.".into(),
            _ => "Click more points along the same edge, or drag one to move it.".into(),
        }
    }

    fn takes_touches(&self) -> bool {
        self.points.len() < MOST
    }

    fn touch(&mut self, _session: &mut Session, touch: Touch) {
        if let Touch::Click { at, .. } | Touch::Drop { to: at, .. } = touch {
            self.problem = None;
            self.points.push(at);
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, _session: &mut Session) {
        self.picture = canvas.picture();
        if !canvas.is_active {
            return;
        }
        // Straight from the first to the last, so that the bend can be seen against it.
        if let [first, .., last] = self.points[..] {
            canvas.line(first, last);
        }
        let mut held = None;
        for (k, point) in self.points.iter_mut().enumerate() {
            let grip = canvas.handle(&format!("Point {} on the edge", k + 1), *point);
            if let Some(to) = grip.to {
                *point = to;
                self.problem = None;
            }
            if grip.is_held {
                held = Some(*point);
            }
        }
        if let Some(at) = held {
            canvas.magnify(at);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            warn(ui, why);
        }
        if self.points.len() < FEWEST {
            ui.label("Three points are enough to begin with, and five or more are better.");
        } else {
            let found = session.unbent(&self.points);
            let is_ready = found.as_ref().is_ok_and(|found| !found.is_straight);
            let use_it = main_button_if(ui, is_ready, "Use this edge").clicked();
            match &found {
                Err(why) => warn(ui, why),
                Ok(found) if found.is_straight => {
                    ui.label(
                        "This edge is as straight as your clicks can show, so there is nothing \
                         to correct.",
                    );
                }
                Ok(found) => {
                    self.preview(ui, session, found);
                    explain(ui, found);
                }
            }
            if use_it {
                self.problem = session.set_edge(&self.points).err();
            }
        }
        if !self.points.is_empty() {
            if ui.button("Take back the last point").clicked() {
                self.points.pop();
            }
            if ui.button("Place the points again").clicked() {
                self.points.clear();
            }
        }
        if session.has_edge() {
            ui.label("The lens is being corrected now, with an edge that you clicked before.");
            if ui.button("Remove the correction").clicked() {
                self.problem = session.remove_edge().err();
            }
        }
    }
}
