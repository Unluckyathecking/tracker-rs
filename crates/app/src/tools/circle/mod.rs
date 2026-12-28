//! The circle: its radius and centre, from points on it.

mod model;
mod scale;

use super::{Canvas, Plugin, Touch};
use crate::model::{Session, Unit};
use crate::ui::theme::palette;
use crate::ui::{is_meant, main_button_if, say, unbroken, unit_menu};
use eframe::egui::{Color32, Id, Key, RichText, Shape, Stroke, TextEdit, Ui, vec2};
use model::{Found, Points, Through};

/// The longest name of an object that is written out here, in letters.
const LONGEST: usize = 16;

#[derive(Default)]
pub struct FitCircle {
    /// Whether a click puts another point. If not, the points can be moved.
    is_adding: bool,
    /// What the user has typed for the real radius.
    radius: String,
    unit: Unit,
    /// Why the last change was not made.
    problem: Option<Problem>,
    /// The circle, with the state of the project and the object that it is for. Every
    /// drawing needs it, and only a change makes another.
    seen: Option<((u64, u32), Result<Found, String>)>,
}

/// Why a change was not made, and when that was.
struct Problem {
    why: String,
    revision: u64,
    was_settled: bool,
}

impl Problem {
    fn of(session: &Session, done: Result<(), String>) -> Option<Self> {
        done.err().map(|why| Self {
            why,
            revision: session.revision(),
            was_settled: session.is_settled(),
        })
    }

    /// Any change can have taken the reason away. While an object is followed the project
    /// changes all the time, and then only the end of it counts.
    fn still_holds(&self, session: &Session) -> bool {
        let is_same = !self.was_settled || self.revision == session.revision();
        self.was_settled == session.is_settled() && is_same
    }
}

impl FitCircle {
    fn look(&mut self, session: &Session, points: &Points) -> &Result<Found, String> {
        let now = (session.revision(), session.chosen_object().number);
        if self.seen.as_ref().is_none_or(|(then, _)| *then != now) {
            self.seen = Some((now, model::look(session, points)));
        }
        &self.seen.as_ref().expect("it was just put there").1
    }

    /// Undo and an object's points can change what a click means.
    fn settle_clicks(&mut self, points: &Points) {
        let is_few = points.clicks.len() < model::FEWEST;
        self.is_adding = points.through == Through::Clicks && (self.is_adding || is_few);
    }

    fn save(&mut self, session: &mut Session, points: &Points, label: &'static str) {
        let done = points.save(session, label);
        self.problem = Problem::of(session, done);
    }

    fn paint_points(&mut self, canvas: &Canvas<'_>, session: &mut Session, points: &Points) {
        let painter = canvas.painter();
        for (k, at) in points.clicks.iter().enumerate() {
            if self.is_adding {
                // A handle would take the clicks for another point close by.
                let at = canvas.to_screen(*at);
                painter.circle_filled(at, 3.5, Color32::from_black_alpha(170));
                painter.circle_filled(at, 2.5, canvas.colour());
                continue;
            }
            let grip = canvas.handle(&format!("Circle, point {}", k + 1), *at);
            if let Some(to) = grip.to {
                let done = Points::move_to(session, k, to);
                self.problem = Problem::of(session, done);
            }
            if grip.is_held {
                canvas.magnify(*at);
            }
            if grip.is_let_go {
                session.settle();
            }
        }
    }

    fn choose_points(&mut self, ui: &mut Ui, session: &mut Session, points: &mut Points) {
        let before = points.through;
        let chosen = session.chosen_object();
        // The one it goes through stays, whichever object is looked at.
        let used = points.object(session).map(|(object, _)| object);
        let other = used.filter(|used| used.number != chosen.number);
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut points.through, Through::Clicks, "Points I click");
            for object in other.into_iter().chain([chosen]) {
                let through = Through::Object(object.number);
                ui.add_enabled_ui(object.has_marks || before == through, |ui| {
                    let text = format!("Path of {}", short(&object.name));
                    ui.radio_value(&mut points.through, through, text);
                });
            }
        });
        if points.through != before {
            self.is_adding = true;
            self.settle_clicks(points);
            self.save(session, points, "points of the circle");
        }
    }

    fn change_clicks(&mut self, ui: &mut Ui, session: &mut Session, points: &Points) {
        if points.clicks.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if points.clicks.len() >= model::FEWEST {
                let text = match self.is_adding {
                    true => "Move the points",
                    false => "Add more points",
                };
                if ui.button(text).clicked() {
                    self.is_adding = !self.is_adding;
                }
            }
            if ui.button("Remove the last point").clicked() {
                let done = Points::remove_last(session);
                self.problem = Problem::of(session, done);
            }
        });
    }

    fn change_part(&mut self, ui: &mut Ui, session: &mut Session, points: &mut Points) {
        let (frame, last) = (session.frame(), session.clip.last());
        let before = points.part;
        ui.horizontal_wrapped(|ui| {
            let hint = "Move along the video first, to where the part should begin.";
            if ui
                .button("Begin at this frame")
                .on_hover_text(hint)
                .clicked()
            {
                points.cut(frame, true, last);
            }
            let hint = "Move along the video first, to where the part should end.";
            if ui
                .button("Stop at this frame")
                .on_hover_text(hint)
                .clicked()
            {
                points.cut(frame, false, last);
            }
            if points.part.is_some() && ui.button("All of the path").clicked() {
                points.part = None;
            }
        });
        if points.part != before {
            self.save(session, points, "part of the circle");
        }
    }

    fn set_zero(&mut self, ui: &mut Ui, session: &mut Session, found: &Found) {
        let why_not = match &found.centre {
            _ if found.circle.is_off => {
                Some("These points are not on a circle, so it has no centre to count from.".into())
            }
            Ok(at) if model::is_zero(session, *at) => {
                say(ui, "The axes count from this centre.", false);
                return;
            }
            Ok(at) => session.can_place_zero(*at).err(),
            Err(why) => Some(why.clone()),
        };
        let button = ui.add_enabled_ui(why_not.is_none(), |ui| {
            ui.button("Put the zero at the centre")
        });
        if is_meant(&button.inner) {
            let done = model::set_zero(session, found);
            self.problem = Problem::of(session, done);
        }
        match why_not {
            Some(why) => say(ui, &why, true),
            None => say(ui, &model::about_zero(session), false),
        };
    }

    fn set_scale(&mut self, ui: &mut Ui, session: &mut Session, points: &Points, found: &Found) {
        let mut entered = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Real radius");
            let field = TextEdit::singleline(&mut self.radius)
                .id(Id::unique("real radius"))
                .desired_width(56.0);
            let field = ui.add(field).accessible_name("Real radius of the circle");
            entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            unit_menu(ui, "Unit of the radius", 48.0, &mut self.unit);
        });
        let typed = match self.radius.trim() {
            "" => None,
            text => Some(self.unit.read(text)),
        };
        // Whether it can be done at all is said before anything is typed.
        let any = (found.circle.radius.value, self.unit);
        let plan = match &typed {
            Some(Ok(typed)) => scale::plan(session, found, *typed),
            _ => scale::plan(session, found, any),
        };
        let ready = typed.clone().and_then(Result::ok).filter(|_| plan.is_ok());
        let pressed = main_button_if(ui, ready.is_some(), "Set the scale from it");
        if let Some(typed) = ready.filter(|_| entered || is_meant(&pressed)) {
            let done = model::set_radius(session, points, found, typed);
            self.problem = Problem::of(session, done);
            if self.problem.is_none() {
                self.radius.clear();
                self.unit = typed.1;
            }
            return;
        }
        match (plan, typed) {
            (Err(why), _) | (_, Some(Err(why))) => say(ui, &why, true),
            (Ok(plan), Some(Ok(_))) => say(ui, &plan.note, false),
            (Ok(_), None) => say(
                ui,
                "If you know the real radius, type it to set the scale of the whole video.",
                false,
            ),
        };
    }
}

/// A long name would push everything else out of sight.
fn short(name: &str) -> String {
    match name.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", name[..end].trim_end()),
        None => name.to_owned(),
    }
}

/// The circle as the camera sees it, and its centre.
fn draw(canvas: &Canvas<'_>, found: &Found, is_adding: bool) {
    let painter = canvas.painter();
    // Thin while a click is to come, or it would hide the edge to be clicked.
    let width = if canvas.is_active && !is_adding {
        3.0
    } else {
        1.5
    };
    let edge = Stroke::new(width + 1.5, Color32::from_black_alpha(130));
    for part in &found.outline {
        let part: Vec<_> = part.iter().map(|at| canvas.to_screen(*at)).collect();
        painter.add(Shape::line(part.clone(), edge));
        painter.add(Shape::line(part, Stroke::new(width, canvas.colour())));
    }
    let Ok(centre) = found.centre else {
        return;
    };
    let at = canvas.to_screen(centre);
    for (width, colour) in [
        (width + 1.5, Color32::from_black_alpha(130)),
        (width.min(2.0), canvas.colour()),
    ] {
        for arm in [vec2(6.0, 0.0), vec2(0.0, 6.0)] {
            painter.line_segment([at - arm, at + arm], Stroke::new(width, colour));
        }
    }
}

impl Plugin for FitCircle {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Circle"
    }

    fn about(&self) -> &'static str {
        "Find the radius and the centre of anything that is round or moves round."
    }

    fn search(&self) -> &'static str {
        "center diameter round"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| Points::of(session).err())
    }

    fn enter(&mut self, session: &mut Session) {
        self.unit = session.unit().unwrap_or_default();
        self.settle_clicks(&Points::of(session).unwrap_or_default());
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, session: &Session) -> String {
        let points = Points::of(session).unwrap_or_default();
        match (points.through, points.clicks.len()) {
            (Through::Object(_), _) => "The circle goes through the path of the object.".into(),
            (_, 0) => "Click points on the edge of something round, far apart.".into(),
            (_, n @ (1 | 2)) => format!("Click another point on the edge. {n} of 3 are placed."),
            _ if self.is_adding => "Click more points on the edge, for a surer circle.".into(),
            _ => "Drag a point to move it.".into(),
        }
    }

    fn takes_touches(&self) -> bool {
        self.is_adding
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        // The end of a drag is where the hand meant to be.
        if let Touch::Click { at, .. } | Touch::Drop { to: at, .. } = touch {
            let done = Points::add(session, at);
            self.problem = Problem::of(session, done);
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let points = Points::of(session).unwrap_or_default();
        if points.is_empty() {
            self.is_adding |= canvas.is_active;
            return;
        }
        if canvas.is_active {
            self.settle_clicks(&points);
        }
        let is_adding = self.is_adding;
        if let Ok(found) = self.look(session, &points) {
            draw(canvas, found, is_adding);
        }
        if canvas.is_active && points.through == Through::Clicks {
            self.paint_points(canvas, session, &points);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        self.problem
            .take_if(|problem| !problem.still_holds(session));
        if let Some(Problem { why, .. }) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        let mut points = Points::of(session).unwrap_or_default();
        self.choose_points(ui, session, &mut points);
        let found = self.look(session, &points).clone();
        if let Ok(found) = &found {
            show(ui, session, found);
        } else if let Err(why) = &found {
            // Before there are enough points nothing is wrong yet.
            let is_begun = points.is_path() || points.clicks.len() >= model::FEWEST;
            say(ui, why, is_begun);
        }
        match points.through {
            Through::Clicks => self.change_clicks(ui, session, &points),
            Through::Object(_) => self.change_part(ui, session, &mut points),
        }
        if let Ok(found) = &found {
            ui.separator();
            self.set_zero(ui, session, found);
            ui.separator();
            self.set_scale(ui, session, &points, found);
            ui.separator();
        }
        if !points.is_empty() && is_meant(&ui.button("Delete the circle")) {
            self.is_adding = true;
            self.save(session, &Points::default(), "deleting the circle");
        }
        if found.is_ok() {
            say(ui, &model::about_uncertainty(session), false);
        }
    }
}

/// The numbers, and what to know before trusting them.
fn show(ui: &mut Ui, session: &Session, found: &Found) {
    let unit = session.project().calibration.unit();
    let radius = format!("Radius = {}", unbroken(&found.radius(unit)));
    ui.label(RichText::new(radius).strong());
    let [x, y] = found.centre(unit).map(|number| unbroken(&number));
    // Each on a line of its own, or a narrow panel would part a name from its number.
    ui.label(format!("Centre: x = {x}"));
    ui.label(format!("Centre: y = {y}"));
    let from = model::counts_from(session);
    let stretch = match &found.stretch {
        Some(stretch) => format!("{stretch}. "),
        None => format!("{} points. ", found.through.len()),
    };
    say(
        ui,
        &format!("{stretch}The centre counts from {from}."),
        false,
    );
    if let Some(doubt) = session.project().distance_doubt() {
        say(ui, &doubt, true);
    }
    for (remark, is_warning) in found.remarks(session) {
        say(ui, &remark, is_warning);
    }
}
