//! Model: how an object should move, by formulas, beside how it did.

mod model;
mod panel;
mod words;
mod work;

use super::{Canvas, GraphLine, Plugin, dashed};
use crate::model::Session;
use eframe::egui::{Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};
use panel::Typed;
use std::cell::{Ref, RefCell};
use tracker_core::calibration::Mapping;
use tracker_core::geom::Point;
use work::Work;

/// On the graph and on the video.
const NAME: &str = "Model";

/// What came of the model of an object, for one state of the project.
type Looked = Option<((u64, u32), Option<Result<Work, String>>)>;

#[derive(Default)]
pub struct Predict {
    /// Kept, as the window is drawn many times a second.
    looked: RefCell<Looked>,
    /// Formulas that are not in the project, or not yet.
    typed: Option<Typed>,
    /// Why the last change was not made.
    problem: Option<String>,
    /// A number has been changed for now, which ends a step to undo.
    is_let_go: bool,
}

impl Predict {
    /// The model of the chosen object, or why it cannot be drawn. Nothing without one.
    fn look(&self, session: &Session) -> Ref<'_, Option<Result<Work, String>>> {
        let now = (session.revision(), session.chosen_object().number);
        let is_known = matches!(&*self.looked.borrow(), Some((then, _)) if *then == now);
        if !is_known {
            let found = model::made(session).map(|made| Work::of(session, made));
            *self.looked.borrow_mut() = Some((now, found));
        }
        Ref::map(self.looked.borrow(), |looked| {
            looked.as_ref().map_or(&None, |(_, found)| found)
        })
    }
}

/// Where the places of the model are in the picture, in parts without a break. A place
/// behind the camera has none.
fn trail(canvas: &Canvas<'_>, mapping: &Mapping, places: impl Iterator<Item = Point>) -> Trail {
    let mut parts: Trail = vec![Vec::new()];
    let picture = canvas.whole();
    // A part of a line that ends far away would have dashes without end.
    let near = picture.expand2(picture.size());
    for place in places {
        match seen(canvas, mapping, place).filter(|at| near.contains(*at)) {
            Some(at) => parts.last_mut().into_iter().for_each(|part| part.push(at)),
            None => parts.push(Vec::new()),
        }
    }
    parts
}

type Trail = Vec<Vec<Pos2>>;

fn seen(canvas: &Canvas<'_>, mapping: &Mapping, place: Point) -> Option<Pos2> {
    Some(canvas.to_screen(pixel(mapping, place)?))
}

fn pixel(mapping: &Mapping, place: Point) -> Option<Point> {
    let pixel = mapping.to_pixel(place);
    // Beyond the horizon of a surface seen at an angle, it comes back as another place.
    let back = mapping.to_world(pixel);
    let is_same = back.distance(place) <= 1e-3 * place.length().max(1e-6);
    (pixel.is_finite() && is_same).then_some(pixel)
}

impl Plugin for Predict {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn about(&self) -> &'static str {
        "Say how the object should move, and compare that with the points."
    }

    fn search(&self) -> &'static str {
        "predict prediction theory simulate simulation expect formula force drag air resistance \
         throw projectile free fall spring pendulum constant speed"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| model::why_not(session))
    }

    fn leave(&mut self, session: &mut Session) {
        // Escape and a click elsewhere come here before the box says that it is left.
        if let Some(mut typed) = self.typed.take() {
            typed.take(session);
        }
        self.problem = None;
    }

    fn hint(&self, session: &Session) -> String {
        match model::made(session) {
            Some(_) => "Change the numbers until the dashed line follows the points.".into(),
            None => "Choose how the object should move.".into(),
        }
    }

    /// Dashed and hollow, while the points are full.
    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        if self.why_not(session).is_some() {
            return;
        }
        let looked = self.look(session);
        let Some(Ok(work)) = &*looked else {
            return;
        };
        let Ok(mapping) = session.project().mapping() else {
            return;
        };
        let width = if canvas.is_active { 2.0 } else { 1.3 };
        let painter = canvas.painter();
        let places = work.motion.moments.iter().map(|moment| moment.place);
        let edge = Color32::from_black_alpha(170);
        let parts = trail(canvas, &mapping, places);
        // All of the edge first, or it would lie over the dashes of the next part.
        for (width, colour) in [(width + 2.0, edge), (width, Color32::WHITE)] {
            painter.extend(dashed(&parts, Stroke::new(width, colour), 7.0, 6.0));
        }
        let project = session.project();
        let frame = canvas.frame.filter(|_| project.has_times().is_ok());
        let time = frame
            .map(|frame| (session.clip.time(frame) - project.zero().time) * project.time_scale());
        let place = time.and_then(|time| work.at(time));
        let picture = painter.clip_rect();
        let is_seen = |pixel: &Point| picture.contains(canvas.to_screen(*pixel));
        let now = place.and_then(|place| pixel(&mapping, place));
        // The name of something out of the picture would seem to be that of the object.
        let Some(pixel) = now.filter(is_seen) else {
            let places = work.motion.moments.iter().rev();
            let mut pixels = places.filter_map(|moment| pixel(&mapping, moment.place));
            if let Some(end) = pixels.find(is_seen) {
                canvas.label(end, NAME);
            }
            return;
        };
        let square = Rect::from_center_size(canvas.to_screen(pixel), Vec2::splat(13.0));
        for (width, colour) in [(width + 2.0, edge), (width, Color32::WHITE)] {
            let stroke = Stroke::new(width, colour);
            painter.rect_stroke(square, 0.0, stroke, StrokeKind::Middle);
        }
        canvas.label(pixel, NAME);
    }

    fn takes_graph(&self) -> bool {
        true
    }

    fn graph_lines(&self, session: &Session) -> Vec<GraphLine> {
        if self.why_not(session).is_some() {
            return Vec::new();
        }
        let looked = self.look(session);
        let Some(Ok(work)) = &*looked else {
            return Vec::new();
        };
        vec![GraphLine {
            name: NAME.into(),
            points: work.line(session.kind(), session.way()),
        }]
    }

    fn readings(&mut self, ui: &mut eframe::egui::Ui, session: &mut Session) {
        self.show(ui, session);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod trials;
