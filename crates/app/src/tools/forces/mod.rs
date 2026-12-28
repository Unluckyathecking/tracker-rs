//! A force diagram on the video: forces that the student knows or thinks up, and their sum.
//!
//! None of these numbers is measured. The tool draws and adds up what was typed or drawn.

mod model;
mod paint;
mod plane;
mod steps;
mod sum;
mod typed;
mod words;

use super::{Canvas, Grip, Plugin, Touch};
use crate::model::{Aim, Session};
use crate::ui::theme::palette;
use crate::ui::{is_meant, main_button};
use eframe::egui::{Button, Checkbox, Response, RichText, Role, Sense, TextEdit, Ui};
use eframe::egui::{WidgetInfo, vec2};
use model::{Diagram, Force};
use plane::{Plane, View};
use std::rc::Rc;
use tracker_core::geom::Point;
use tracker_core::notation::{seconds, written};

/// A box to type in, in the order in which they are taken: a size can bring its unit, and
/// what stands after ± is in that unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    Name,
    Unit,
    Size,
    Half,
    Direction,
}

/// What has been typed and is not in the project, or not yet.
struct Typed {
    /// The number of the force.
    number: u32,
    into: Field,
    text: String,
    refused: Option<String>,
}

/// A tip that is being dragged. What is saved of it is rounded, and a slow drag would never
/// get past the rounding.
#[derive(Clone, Copy)]
struct Held {
    number: u32,
    tip: Point,
    /// The size and the turn that came of it, to notice any other change.
    drawn: (f64, f64),
}

#[derive(Default)]
pub struct Forces {
    typed: Vec<Typed>,
    /// Where the first force starts, while its tip is being chosen.
    first: Option<Point>,
    /// The force that is being dragged out, from its start to the pointer.
    draft: Option<(Point, Point)>,
    held: Option<Held>,
    /// Whether new forces are for the frame on show only.
    is_only_here: bool,
    /// Why the last change was not made.
    problem: Option<String>,
    /// Worked out once for each change and each frame, and not at every look.
    view: Option<(u64, Rc<View>)>,
}

impl Typed {
    /// Put it in the project. What cannot be read stays in its box, with the reason.
    fn take(&mut self, session: &mut Session) -> bool {
        self.refused = self.put(session).err();
        self.refused.is_none()
    }

    fn put(&self, session: &mut Session) -> Result<(), String> {
        let label = match self.into {
            Field::Name => "naming a force",
            Field::Unit => "unit of a force",
            Field::Size => "size of a force",
            Field::Half => "± of a force",
            Field::Direction => "direction of a force",
        };
        // Only this one needs to know the axes.
        let turn = match self.into {
            Field::Direction => Some(model::turn(session, typed::direction(&self.text)?)),
            _ => None,
        };
        Diagram::edit(session, label, |diagram| {
            // It may have been deleted since.
            let Some(force) = diagram.get(self.number) else {
                return Ok(());
            };
            force.turn = turn.unwrap_or(force.turn);
            self.change(force)
        })
    }

    fn change(&self, force: &mut Force) -> Result<(), String> {
        let text = &self.text;
        match self.into {
            Field::Name => force.name = model::check_name(text)?,
            Field::Unit => force.unit = model::check_unit(text)?,
            Field::Size => {
                let (size, unit) = typed::size(text)?;
                force.size = size;
                if let Some(unit) = unit.filter(|unit| *unit != force.unit) {
                    // The ± was in the old one.
                    force.half = None;
                    force.unit = unit;
                }
            }
            Field::Half => force.half = typed::half(text, &force.unit)?,
            // It is not a text by itself. See `put`.
            Field::Direction => {}
        }
        Ok(())
    }
}

impl Forces {
    fn take_all(&mut self, session: &mut Session) {
        self.typed.sort_by_key(|typed| typed.into);
        let before = Diagram::of(session).unwrap_or_default().all;
        self.typed.retain_mut(|typed| !typed.take(session));
        let after = Diagram::of(session).unwrap_or_default().all;
        // Only a new unit beside the size takes a ± away. An emptied box needs no word.
        let is_lost = |(old, new): (&Force, &Force)| {
            old.half.is_some() && new.half.is_none() && old.unit != new.unit
        };
        if before.iter().zip(&after).any(is_lost) {
            self.problem = Some("The unit is another one now, so type the ± again in it.".into());
        }
    }

    /// The diagram of a frame. Nothing if what is saved cannot be used.
    fn view(&mut self, session: &Session, frame: usize) -> Option<Rc<View>> {
        let now = session.revision();
        let known = self.view.as_ref();
        if known.is_none_or(|(of, view)| (*of, view.frame) != (now, frame)) {
            let view = View::of(session, frame).ok()?;
            self.view = Some((now, Rc::new(view)));
        }
        self.view.as_ref().map(|(_, view)| view.clone())
    }

    /// Put in a force from `from`, or from where the next one starts, to `tip`.
    fn add(&mut self, session: &mut Session, frame: usize, from: Point, tip: Point) {
        self.problem = self.try_add(session, frame, from, tip).err();
    }

    fn try_add(
        &mut self,
        session: &mut Session,
        frame: usize,
        from: Point,
        tip: Point,
    ) -> Result<(), String> {
        let Some(view) = self.view(session, frame) else {
            return Ok(());
        };
        let (plane, tail) = match &view.plane {
            Some(plane) => (plane.clone()?, view.next),
            None => {
                let plane = Plane::at(session, model::on_picture(session, from))?;
                let start = plane.start;
                (plane, start)
            }
        };
        let tip = model::on_picture(session, tip);
        let Some(drawn) = plane.read(tail, tip, view.length)? else {
            return Ok(());
        };
        self.put_in(session, frame, from, drawn)
    }

    fn put_in(
        &self,
        session: &mut Session,
        frame: usize,
        from: Point,
        drawn: (f64, f64),
    ) -> Result<(), String> {
        let mut diagram = Diagram::of(session)?;
        diagram.add(session, frame, self.is_only_here, from, drawn)?;
        session.set_part(model::KEY, "drawing a force", &diagram)
    }

    /// Without the pointer: one of a common size, to type the rest.
    fn add_usual(&mut self, session: &mut Session, view: &View) {
        self.first = None;
        let frame = view.frame;
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        let mark = session.object().marks.get(&frame).map(|mark| mark.pixel);
        let from = mark.unwrap_or(Point::new(w / 2.0, h / 2.0));
        let size = steps::round(0.2 * w.min(h) / view.length);
        let size = size.clamp(*model::SIZES.start(), *model::SIZES.end());
        // Down first, as that is where most diagrams begin.
        let way = [270.0, 90.0, 0.0, 180.0][view.shown.len() % 4];
        let drawn = (size, model::turn(session, way));
        self.problem = self.put_in(session, frame, from, drawn).err();
    }

    /// What can be dragged: the start of all, and each tip.
    fn grips(&mut self, canvas: &Canvas<'_>, session: &mut Session, view: &View) {
        let (Some(from), Some(plane)) = (view.from, &view.plane) else {
            return;
        };
        let mut tips = Vec::new();
        for one in view.shown.iter().filter(|_| plane.is_ok()) {
            let way = one.way.as_ref().map(|way| paint::on_screen(canvas, way));
            let Some((at, ahead)) = way.as_deref().and_then(paint::tip) else {
                continue;
            };
            let real = one.way.as_ref().and_then(|way| way.last().copied());
            let real = real.filter(|real| model::on_picture(session, *real) == *real);
            // One outside of the picture would lie on something else.
            let Some(real) = real else { continue };
            let place = at + ahead * paint::BEYOND;
            let off = (place - at) / canvas.scale();
            let off = Point::new(f64::from(off.x), f64::from(off.y));
            tips.push((one, real, model::on_picture(session, real + off)));
        }
        let places: Vec<Point> = tips.iter().map(|tip| tip.2).collect();
        self.start(canvas, session, (view, from), &places);
        for (one, real, place) in tips {
            let number = one.force.number;
            let grip = canvas.handle(&format!("Tip of force {number}"), place);
            if let (Some(to), Ok(plane)) = (grip.to, plane) {
                let drawn = (one.force.size, one.force.turn);
                let is_same = |held: &Held| (held.number, held.drawn) == (number, drawn);
                let from = self.held.filter(is_same).map_or(real, |held| held.tip);
                let tip = from + (to - place);
                self.drag_tip(session, plane, one.tail, tip, (number, view.length));
                let drawn = Diagram::of(session).ok().and_then(|mut diagram| {
                    let force = diagram.get(number)?;
                    Some((force.size, force.turn))
                });
                self.held = drawn.map(|drawn| Held { number, tip, drawn });
            }
            if grip.is_let_go {
                self.held = None;
                session.settle();
            }
        }
    }

    fn drag_tip(
        &mut self,
        session: &mut Session,
        plane: &Plane,
        tail: Point,
        tip: Point,
        (number, length): (u32, f64),
    ) {
        let is_of_this = |typed: &Typed| {
            typed.number == number && matches!(typed.into, Field::Size | Field::Direction)
        };
        // What was refused there is not meant any more.
        self.typed.retain(|typed| !is_of_this(typed));
        self.problem = match plane.read(tail, tip, length) {
            Ok(Some((size, turn))) => Diagram::adjust(session, "dragging a force", |diagram| {
                if let Some(force) = diagram.get(number) {
                    (force.size, force.turn) = (size, turn);
                }
            })
            .err(),
            Ok(None) => None,
            Err(why) => Some(why),
        };
    }

    /// The handle at the start moves all forces of the frame.
    fn start(
        &mut self,
        canvas: &Canvas<'_>,
        session: &mut Session,
        (view, from): (&View, Point),
        tips: &[Point],
    ) {
        let place = beside(canvas, session, from, tips, view.diagram.tip_to_tail);
        let Grip { to, is_let_go, .. } = canvas.handle("Start of the forces", place);
        if let Some(to) = to {
            let to = to - (place - from);
            let diagram = Diagram::of(session).map(|mut diagram| {
                diagram.move_start(session, view.frame, to);
                diagram
            });
            let moved =
                diagram.and_then(|d| session.adjust_part(model::KEY, "moving the forces", &d));
            self.problem = moved.err();
        }
        if is_let_go {
            session.settle();
        }
    }
}

/// A place for the handle of the start that no handle of a tip covers. Tip to tail it is a
/// little beside the start, which is where to click for forces that balance.
fn beside(
    canvas: &Canvas<'_>,
    session: &Session,
    from: Point,
    tips: &[Point],
    is_chain: bool,
) -> Point {
    const APART: f64 = 23.0;
    let points = 1.0 / f64::from(canvas.scale());
    let nearest = |at: &Point| {
        let far = tips.iter().map(|tip| tip.distance(*at));
        far.fold(f64::INFINITY, f64::min)
    };
    let round = (0..8).map(|n| {
        let way = f64::from(n) * std::f64::consts::FRAC_PI_4;
        from + Point::new(APART * points, 0.0).rotated(way)
    });
    let is_free =
        |at: &Point| nearest(at) >= 0.95 * APART * points && model::on_picture(session, *at) == *at;
    (!is_chain)
        .then_some(from)
        .into_iter()
        .chain(round)
        .find(is_free)
        .unwrap_or(from)
}

/// Say which one it is to whoever cannot see it, as all of them look alike.
fn named(response: &Response, role: Role, is_on: bool, name: &str) {
    let enabled = response.enabled();
    response.widget_info(|| match role {
        Role::CheckBox => WidgetInfo::selected(role, enabled, is_on, name),
        _ => WidgetInfo::labeled(role, enabled, name),
    });
}

impl Forces {
    /// A box that shows what is saved until something is typed.
    fn field(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        force: &Force,
        into: Field,
        width: f32,
    ) {
        let number = force.number;
        let example = written("e.g. 9.8");
        let (what, hint, saved) = match into {
            Field::Name => ("Name", "e.g. Weight", force.name.clone()),
            Field::Unit => ("Unit", "N", force.unit.clone()),
            Field::Size => ("Size", &*example, written(&force.size.to_string())),
            Field::Half => (
                "± on the size",
                "",
                force
                    .half
                    .map_or(String::new(), |h| written(&h.to_string())),
            ),
            Field::Direction => (
                "Direction",
                "e.g. 270",
                written(&force.direction(session).to_string()),
            ),
        };
        let is_this = |typed: &Typed| typed.number == number && typed.into == into;
        let typed = self.typed.iter().find(|typed| is_this(typed));
        let mut text = typed.map_or(saved, |typed| typed.text.clone());
        let field = TextEdit::singleline(&mut text)
            .id_salt(("force", number, into as u8))
            .hint_text(hint)
            .desired_width(width);
        let field = ui
            .add(field)
            .accessible_name(format!("{what} of force {number}"));
        if field.changed() {
            self.typed.retain(|typed| !is_this(typed));
            self.typed.push(Typed {
                number,
                into,
                text,
                refused: None,
            });
        }
        if field.lost_focus() {
            self.take_all(session);
        }
    }

    fn force(&mut self, ui: &mut Ui, session: &mut Session, view: &View, one: &plane::Shown) {
        let force = &one.force;
        let number = force.number;
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let (room, _) = ui.allocate_exact_size(vec2(30.0, 18.0), Sense::hover());
            paint::sample(ui.painter(), room, paint::colour(number));
            self.field(ui, session, force, Field::Name, 110.0);
        });
        ui.horizontal_wrapped(|ui| {
            self.field(ui, session, force, Field::Size, 58.0);
            ui.label("±");
            self.field(ui, session, force, Field::Half, 40.0);
            self.field(ui, session, force, Field::Unit, 32.0);
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("at");
            self.field(ui, session, force, Field::Direction, 60.0);
            ui.label("°");
            let delete = ui.add(Button::new("Delete"));
            named(
                &delete,
                Role::Button,
                false,
                &format!("Delete force {number}"),
            );
            if is_meant(&delete) {
                self.typed.retain(|typed| typed.number != number);
                self.edit(session, "deleting a force", |diagram| {
                    diagram.delete(number)
                });
            }
        });
        for typed in self.typed.iter().filter(|typed| typed.number == number) {
            if let Some(why) = &typed.refused {
                ui.label(RichText::new(why).color(palette(ui).on_alert));
            }
        }
        if let Some(remark) =
            words::remark(session, one).filter(|_| matches!(view.plane, Some(Ok(_))))
        {
            ui.label(RichText::new(remark).color(palette(ui).on_alert));
        }
        let mut is_here = force.frame.is_some();
        let tick = ui.add(Checkbox::new(&mut is_here, "Only in this frame"));
        named(
            &tick,
            Role::CheckBox,
            is_here,
            &format!("Force {number} only in this frame"),
        );
        if tick.changed() {
            let frame = view.frame;
            self.edit(session, "frame of a force", |diagram| {
                diagram.keep_to(number, frame, is_here);
            });
        }
    }

    fn edit(
        &mut self,
        session: &mut Session,
        label: &'static str,
        change: impl FnOnce(&mut Diagram),
    ) {
        let done = Diagram::edit(session, label, |diagram| {
            change(diagram);
            Ok(())
        });
        self.problem = done.err();
    }

    fn sum(ui: &mut Ui, view: &View) {
        let (Some(first), [_, _, ..]) = (view.shown.first(), &view.shown[..]) else {
            return;
        };
        let unit = &first.force.unit;
        match &view.sum {
            Ok(sum) => {
                ui.label(RichText::new(words::size(view, sum, unit)).strong());
                ui.label(words::parts(view, sum, unit));
                if let Some(about) = words::about_sum(view, sum) {
                    ui.label(RichText::new(about).size(13.0));
                }
            }
            Err(why) => _ = ui.label(RichText::new(why).color(palette(ui).on_alert)),
        }
    }

    fn scale(&mut self, ui: &mut Ui, session: &mut Session, view: &View) {
        ui.label(words::scale(session, view));
        let length = view.length;
        ui.horizontal_wrapped(|ui| {
            for (name, to) in [
                ("Shorter arrows", steps::shorter(length)),
                ("Longer arrows", steps::longer(length)),
            ] {
                if is_meant(&ui.add_enabled(to != length, Button::new(name))) {
                    self.edit(session, "length of the arrows", |d| d.length = Some(to));
                }
            }
            let fit = ui.add_enabled(!view.shown.is_empty(), Button::new("Fit the picture"));
            if is_meant(&fit) {
                match fitting(session, view) {
                    Some(to) => self.edit(session, "length of the arrows", |d| d.length = Some(to)),
                    None => {
                        self.problem = Some(
                            "They do not fit at any length. Move their start away from the edge \
                             of the picture first."
                                .into(),
                        );
                    }
                }
            }
        });
    }

    fn choices(&mut self, ui: &mut Ui, session: &mut Session, view: &View) {
        let mut chain = view.diagram.tip_to_tail;
        ui.horizontal_wrapped(|ui| {
            let point = ui
                .radio_value(&mut chain, false, "From one point")
                .changed();
            let tail = ui.radio_value(&mut chain, true, "Tip to tail").changed();
            if point || tail {
                self.edit(session, "arranging the forces", |d| d.tip_to_tail = chain);
            }
        });
        let mut sum = !view.diagram.hides_sum;
        if ui.checkbox(&mut sum, "Draw the sum").changed() {
            self.edit(session, "drawing the sum", |d| d.hides_sum = !sum);
        }
        let mut stays = !view.diagram.goes_away;
        if ui
            .checkbox(&mut stays, "Keep the diagram on the video")
            .changed()
        {
            self.edit(session, "keeping the diagram", |d| d.goes_away = !stays);
        }
        if stays {
            ui.label(small("It stays there when you leave this tool."));
        }
    }

    /// How to come to the forces that this frame does not show.
    fn elsewhere(&self, ui: &mut Ui, session: &mut Session, view: &View) {
        let frames = view.diagram.all.iter().filter_map(|force| force.frame);
        let mut frames: Vec<usize> = frames.filter(|frame| *frame != view.frame).collect();
        frames.sort_unstable();
        // The next one, and after the last the first.
        let next = frames.iter().find(|frame| **frame > view.frame);
        let Some(next) = next.or(frames.first()).copied() else {
            return;
        };
        ui.add_space(8.0);
        ui.label(words::elsewhere(frames.len()));
        let time = session.clip.time(next);
        if is_meant(&ui.button(format!("Go to the one at {}", seconds(time, 2)))) {
            session.pause();
            session.show(next);
        }
    }
}

/// The longest round length at which all of it is in the picture.
fn fitting(session: &Session, view: &View) -> Option<f64> {
    let largest = view
        .shown
        .iter()
        .map(|one| one.force.size)
        .fold(0.0, f64::max);
    let diagonal = (session.clip.width as f64).hypot(session.clip.height as f64);
    let mut length = steps::longer(diagonal / largest);
    // Any shorter and nobody would see the largest.
    while length * largest >= plane::SHORT {
        let mut diagram = view.diagram.clone();
        diagram.length = Some(length);
        if View::with(session, diagram, view.frame).fits(session) {
            return Some(length);
        }
        length = steps::shorter(length);
    }
    None
}

fn small(text: &str) -> RichText {
    RichText::new(text).size(13.0)
}

impl Plugin for Forces {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Force diagram"
    }

    fn about(&self) -> &'static str {
        "Put weight, tension and other forces on the video, and get their sum."
    }

    fn search(&self) -> &'static str {
        // Not "arrows", "gravity", "balance", "drag" or "add", which Enter takes to other tools.
        "vector weight tension normal friction thrust lift newton resultant components free body \
         equilibrium"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| Diagram::of(session).err())
    }

    fn leave(&mut self, session: &mut Session) {
        // Escape and a click elsewhere come here before the box says that it is left.
        self.take_all(session);
        session.settle();
        *self = Self::default();
    }

    fn hint(&self, session: &Session) -> String {
        let has_any = Diagram::of(session)
            .is_ok_and(|diagram| diagram.in_frame(session.frame()).next().is_some());
        match (has_any, self.first) {
            (true, _) => "Drag a tip to change a force. Click elsewhere for the tip of another.",
            (false, Some(_)) => "Click where the tip of the force goes.",
            (false, None) => "Drag from where the forces act to the tip of the first one.",
        }
        .into()
    }

    fn takes_touches(&self) -> bool {
        true
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        let (Touch::Click { frame, .. } | Touch::Drag { frame, .. } | Touch::Drop { frame, .. }) =
            touch;
        let view = self.view(session, frame);
        let has_start = view.is_some_and(|view| view.from.is_some());
        match touch {
            Touch::Click { at, .. } if has_start => {
                self.first = None;
                self.add(session, frame, at, at);
            }
            Touch::Click { at, .. } => match self.first.take() {
                None => self.first = Some(at),
                Some(from) => self.add(session, frame, from, at),
            },
            Touch::Drag { from, to, .. } => {
                self.first = None;
                self.draft = Some((from, to));
            }
            Touch::Drop { from, to, .. } => {
                self.first = None;
                self.draft = None;
                self.add(session, frame, from, to);
            }
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        // They would be in the way of what has to be clicked, also for another tool.
        let is_free = canvas.is_active || session.aim() == Aim::Nothing;
        let Some(frame) = canvas.frame.filter(|_| is_free) else {
            return;
        };
        let Some(view) = self.view(session, frame) else {
            return;
        };
        if view.diagram.goes_away && !canvas.is_active {
            return;
        }
        paint::all(canvas, &view);
        if !canvas.is_active {
            return;
        }
        if let Some((from, to)) = self.draft.or(self.first.zip(canvas.aim)) {
            // Another one starts where the diagram says, wherever the button went down.
            paint::draft(canvas, view.next_seen().unwrap_or(from), to);
        }
        if self.first.is_none() {
            self.grips(canvas, session, &view);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let Some(view) = self.view(session, session.frame()) else {
            return;
        };
        let alert = palette(ui).on_alert;
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(alert));
        }
        if let Some(Err(why)) = &view.plane {
            ui.label(RichText::new(format!("The forces cannot be drawn. {why}")).color(alert));
        }
        if view.shown.is_empty() {
            ui.label("There are no forces in this frame yet.");
        }
        Self::sum(ui, &view);
        for one in &view.shown {
            self.force(ui, session, &view, one);
        }
        if !view.shown.is_empty() {
            ui.separator();
        }
        if is_meant(&main_button(ui, "Add a force")) {
            self.add_usual(session, &view);
        }
        ui.checkbox(&mut self.is_only_here, "New forces only in this frame");
        ui.add_space(8.0);
        self.scale(ui, session, &view);
        ui.add_space(8.0);
        self.choices(ui, session, &view);
        self.elsewhere(ui, session, &view);
        ui.add_space(8.0);
        for text in [words::DIRECTIONS, words::about_camera(session)] {
            ui.label(small(text));
            ui.add_space(4.0);
        }
    }
}

#[cfg(test)]
mod tests;
