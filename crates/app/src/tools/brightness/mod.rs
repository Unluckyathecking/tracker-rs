//! Brightness: along a line in one picture, and in a region through the clip.
//!
//! A spectrum with wavelengths would be a line too, with marks at lamp lines that turn
//! distances into wavelengths. The core has that in `light::wavelength`. Nothing here uses
//! it yet.

mod follow;
mod fringes;
mod graph;
mod look;
mod model;
mod panel;
mod table;

use super::{Canvas, Plugin, Touch};
use crate::model::{Answer, Session};
use eframe::egui::epaint::EllipseShape;
use eframe::egui::{Color32, Pos2, Rect, Shape as Drawing, Stroke, StrokeKind, vec2};
use eframe::egui::{Painter, Ui};
use follow::{Ended, Readings};
use fringes::Which;
use look::Looker;
use model::{Item, KEY, Marks, Patch, Shape, Strip};
use std::time::Duration;
use tracker_core::geom::Point;
use tracker_core::light::Channel;
use tracker_core::table::Column;

/// Seconds that a region has to stay as it is before the clip is read for it.
const SETTLED: f64 = 0.3;
/// How often to look how far reading has come.
const LOOK: Duration = Duration::from_millis(100);

/// What a drag on the video makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Draw {
    #[default]
    Line,
    Region(Shape),
}

#[derive(Default)]
pub struct Brightness {
    draw: Draw,
    /// What the panel is about, if it is still there.
    chosen: Option<Item>,
    /// One end or corner, while the other is being chosen.
    first: Option<Point>,
    /// What is still being dragged out.
    draft: Option<(Point, Point)>,
    /// Why the last change was not made.
    problem: Option<String>,
    looker: Looker,
    /// The frame on show could not be read from the clip.
    is_blank: bool,
    readings: Readings,
    /// A region has just been drawn or moved.
    is_moved: bool,
    /// When to begin reading the clip for that, in seconds of the window.
    due: Option<f64>,
    /// Why reading came to nothing.
    failed: Option<String>,
}

impl Brightness {
    /// The line or region that the panel is about.
    fn item(&self, marks: &Marks) -> Option<Item> {
        let items = marks.items();
        let chosen = self.chosen.filter(|item| items.contains(item));
        chosen.or(items.last().copied())
    }

    fn add(&mut self, session: &mut Session, from: Point, to: Point) {
        let added = match self.draw {
            Draw::Line => Marks::add_line(session, from, to),
            Draw::Region(shape) => Marks::add_region(session, shape, from, to),
        };
        match added {
            Ok(None) => self.problem = None,
            Ok(item) => {
                self.problem = None;
                self.chosen = item;
                self.is_moved |= matches!(item, Some(Item::Region(_)));
            }
            Err(why) => self.problem = Some(why),
        }
    }

    /// Two handles, where they have been moved to, and whether one was let go.
    fn ends(
        &mut self,
        canvas: &Canvas<'_>,
        item: Item,
        ends: [(&str, Point); 2],
    ) -> (Option<[Point; 2]>, bool) {
        let name = item.name();
        let grips = ends.map(|(end, at)| canvas.handle(&format!("{name}, {end}"), at));
        if grips.iter().any(|grip| grip.is_held) {
            self.chosen = Some(item);
        }
        let is_moved = grips.iter().any(|grip| grip.to.is_some());
        let is_let_go = grips.iter().any(|grip| grip.is_let_go);
        let mut to = ends.map(|(_, at)| at);
        for (to, grip) in to.iter_mut().zip(grips) {
            *to = grip.to.unwrap_or(*to);
        }
        (is_moved.then_some(to), is_let_go)
    }

    fn line(&mut self, canvas: &Canvas<'_>, session: &mut Session, line: Strip, colour: Channel) {
        canvas.line(line.from, line.to);
        let is_chosen = canvas.is_active && self.chosen == Some(line.item());
        if canvas.is_active {
            band(canvas, line);
        }
        let seen = self.looker.of(line.number);
        let is_now = |which: &Which| {
            (Some(which.frame), which.line, which.colour) == (canvas.frame, line, colour)
        };
        if is_chosen
            && let Some((which, Ok(seen))) = seen
            && is_now(which)
        {
            for peak in seen.pixels() {
                tick(canvas, line, peak);
            }
        }
        canvas.label(line.from, &line.item().name());
        // A handle would take the click that chooses the other end.
        if self.first.is_some() {
            return;
        }
        let ends = [("first end", line.from), ("second end", line.to)];
        let (moved, is_let_go) = self.ends(canvas, line.item(), ends);
        if let Some([from, to]) = moved {
            self.problem = Marks::move_line(session, Strip { from, to, ..line }).err();
        }
        if is_let_go {
            session.settle();
        }
    }

    fn region(&mut self, canvas: &Canvas<'_>, session: &mut Session, region: Patch) {
        outline(canvas, region.shape, region.a, region.b);
        let top = Point::new(region.a.x.min(region.b.x), region.a.y.min(region.b.y));
        canvas.label(top, &region.item().name());
        if self.first.is_some() {
            return;
        }
        let corners = [("first corner", region.a), ("second corner", region.b)];
        let (moved, is_let_go) = self.ends(canvas, region.item(), corners);
        if let Some([a, b]) = moved {
            self.problem = Marks::move_region(session, Patch { a, b, ..region }).err();
            self.is_moved = true;
        }
        if is_let_go {
            session.settle();
        }
    }

    /// Look at the chosen line in the picture on show.
    fn look(&mut self, canvas: &Canvas<'_>, session: &Session, marks: &Marks) {
        self.is_blank = canvas.is_blank();
        if self.is_blank {
            self.looker.forget();
        }
        let line = marks
            .lines
            .iter()
            .find(|line| self.chosen == Some(line.item()));
        if let (Some(line), Some(frame), Some(image)) = (line, canvas.frame, canvas.picture()) {
            let which = Which {
                frame,
                line: *line,
                colour: marks.colour,
                revision: session.revision(),
            };
            let ctx = canvas.painter().ctx().clone();
            self.looker.want(&ctx, session, which, image);
        }
    }

    /// Begin to read the clip once a region has been left alone for a moment.
    fn go_on(&mut self, canvas: &Canvas<'_>, session: &mut Session, marks: &Marks) {
        let ctx = canvas.painter().ctx().clone();
        let (now, is_down) = ctx.input(|i| (i.time, i.pointer.any_down()));
        if std::mem::take(&mut self.is_moved) || (is_down && self.due.is_some()) {
            self.due = Some(now + SETTLED);
        }
        self.readings.give_up_unless(session, &marks.regions);
        if marks.regions.is_empty() {
            self.due = None;
        }
        if let Some(due) = self.due {
            if must_wait(session) {
                // To begin now would throw away what the other has done, such as half a film.
                ctx.request_repaint_after(LOOK);
            } else if now < due || is_down {
                let left = Duration::from_secs_f64((due - now).max(0.0));
                ctx.request_repaint_after(left);
            } else {
                self.read(session, marks);
            }
        }
        if self.readings.was_stopped(session) {
            self.failed = Some("Reading stopped, as another tool needed the clip.".into());
            ctx.request_repaint();
        }
        if self.readings.progress().is_some() {
            ctx.request_repaint_after(LOOK);
        }
    }

    fn read(&mut self, session: &mut Session, marks: &Marks) {
        self.due = None;
        self.failed = None;
        self.readings.start(session, &marks.regions);
    }
}

/// Whether another tool has the clip.
fn must_wait(session: &Session) -> bool {
    session.has_work() && !session.is_working(KEY)
}

/// The edges of what a line is averaged over, if they stand apart from it.
fn band(canvas: &Canvas<'_>, line: Strip) {
    if line.width * f64::from(canvas.scale()) < 6.0 {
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
    let corners = corners.map(|corner| canvas.to_screen(corner)).to_vec();
    let edge = |width, colour| Drawing::closed_line(corners.clone(), Stroke::new(width, colour));
    let painter = canvas.painter();
    painter.add(edge(2.5, Color32::from_black_alpha(120)));
    painter.add(edge(1.0, canvas.colour()));
}

/// A mark across a line at a peak.
fn tick(canvas: &Canvas<'_>, line: Strip, at: Point) {
    let along = canvas.to_screen(line.to) - canvas.to_screen(line.from);
    let half = 0.5 * line.width as f32 * canvas.scale() + 5.0;
    let aside = vec2(-along.y, along.x).normalized() * half;
    let at = canvas.to_screen(at);
    let ends = [at - aside, at + aside];
    let painter = canvas.painter();
    painter.line_segment(ends, Stroke::new(4.0, Color32::from_black_alpha(170)));
    painter.line_segment(ends, Stroke::new(2.0, Color32::WHITE));
}

/// The edge of a region, which shows on any picture.
fn outline(canvas: &Canvas<'_>, shape: Shape, a: Point, b: Point) {
    let place = Rect::from_two_pos(canvas.to_screen(a), canvas.to_screen(b));
    let width = if canvas.is_active { 2.5 } else { 1.5 };
    let painter = canvas.painter();
    let dark = Stroke::new(width + 2.0, Color32::from_black_alpha(170));
    for stroke in [dark, Stroke::new(width, canvas.colour())] {
        edge(&painter, shape, place, stroke);
    }
}

fn edge(painter: &Painter, shape: Shape, place: Rect, stroke: Stroke) {
    match shape {
        Shape::Rectangle => {
            painter.rect_stroke(place, 0.0, stroke, StrokeKind::Middle);
        }
        Shape::Ellipse => {
            let middle: Pos2 = place.center();
            painter.add(EllipseShape::stroke(middle, 0.5 * place.size(), stroke));
        }
    }
}

impl Plugin for Brightness {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        "Brightness"
    }

    fn about(&self) -> &'static str {
        "See how bright the picture is along a line, or in a region over time."
    }

    fn search(&self) -> &'static str {
        "light intensity colour fringes diffraction interference pattern shadow lamp flash \
         profile luminance"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| Marks::of(session).err())
    }

    /// Reading goes on, and what has been read is kept.
    fn leave(&mut self, _session: &mut Session) {
        self.first = None;
        self.draft = None;
        self.problem = None;
    }

    fn hint(&self, _session: &Session) -> String {
        match (self.first, self.draw) {
            (Some(_), Draw::Line) => "Click the other end.",
            (Some(_), Draw::Region(_)) => "Click the opposite corner.",
            (None, Draw::Line) => "Drag a line across what you want to look at.",
            (None, Draw::Region(_)) => "Drag from corner to corner round what you want to follow.",
        }
        .into()
    }

    fn takes_touches(&self) -> bool {
        true
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        match touch {
            Touch::Click { at, .. } => match self.first.take() {
                None => self.first = Some(at),
                Some(from) => self.add(session, from, at),
            },
            Touch::Drag { from, to, .. } => {
                self.first = None;
                self.draft = Some((from, to));
            }
            Touch::Drop { from, to, .. } => {
                self.draft = None;
                self.add(session, from, to);
            }
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let marks = Marks::of(session).unwrap_or_default();
        self.chosen = self.item(&marks);
        for line in &marks.lines {
            self.line(canvas, session, *line, marks.colour);
        }
        for region in &marks.regions {
            self.region(canvas, session, *region);
        }
        if let Some((from, to)) = self.draft.or(self.first.zip(canvas.aim)) {
            match self.draw {
                Draw::Line => canvas.line(from, to),
                Draw::Region(shape) => outline(canvas, shape, from, to),
            }
        }
        // What was moved just now counts.
        let marks = Marks::of(session).unwrap_or_default();
        if canvas.is_active {
            self.look(canvas, session, &marks);
        }
        self.go_on(canvas, session, &marks);
        if let Some((read, all)) = self.readings.progress().filter(|_| !canvas.is_active) {
            // The panel is not there to say it.
            let top = Point::new(session.clip.width as f64 / 2.0, 0.0);
            let percent = 100 * read / all.max(1);
            canvas.label(top, &format!("Reading brightness: {percent} %"));
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        self.show(ui, session);
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        table::columns(session, &self.readings)
    }

    fn has_new_columns(&mut self) -> bool {
        self.readings.take_new()
    }

    fn hear(&mut self, _session: &mut Session, answer: Result<Answer, String>) {
        match answer {
            Ok(answer) => {
                let ended = answer.downcast_ref::<Ended>();
                // If it was an earlier one, the last has to begin again.
                self.is_moved |= ended.is_some_and(|ended| !self.readings.end(ended));
            }
            Err(why) => {
                self.readings.fail();
                self.failed = Some(why);
            }
        }
    }
}

#[cfg(test)]
mod tests;
