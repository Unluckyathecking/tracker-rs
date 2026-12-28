//! Relative motion: what one object does as seen from another. Seen from something that
//! stands still, that is the motion without the movement of the camera.

mod graph;
mod model;
mod words;
mod work;

use super::{Canvas, Plugin};
use crate::model::Session;
use crate::ui::theme::palette;
use crate::ui::{say, unbroken};
use eframe::egui::{ComboBox, RichText, Ui};
use model::{Settings, listed};
use std::cell::RefCell;
use std::rc::Rc;
use tracker_core::analysis::Quantity;
use tracker_core::notation::seconds;
use tracker_core::table::Column;
use work::Work;

/// What the numbers were worked out for: the project, and the object that was chosen.
type For = (u64, u32);

type Found = Rc<Result<Work, String>>;

pub struct RelativeMotion {
    /// Which one the small graph shows.
    shown: Quantity,
    /// Why the last change was not made.
    problem: Option<String>,
    /// Working it all out takes too long to do at every look.
    kept: RefCell<Option<(For, Found)>>,
}

impl Default for RelativeMotion {
    fn default() -> Self {
        Self {
            shown: Quantity::X,
            problem: None,
            kept: RefCell::default(),
        }
    }
}

impl RelativeMotion {
    /// Nothing as long as there is no object to measure from.
    fn work(&self, session: &Session) -> Option<Found> {
        let settings = Settings::of(session).ok()?;
        settings.from?;
        let now = (session.revision(), session.chosen_object().number);
        let mut kept = self.kept.borrow_mut();
        if let Some((then, work)) = &*kept
            && *then == now
        {
            return Some(Rc::clone(work));
        }
        let work = Rc::new(Work::of(session, settings));
        *kept = Some((now, Rc::clone(&work)));
        Some(work)
    }

    fn menu(&mut self, ui: &mut Ui, session: &mut Session, from: Option<u32>) {
        let own = session.chosen_object();
        let title = format!("Motion of {}", words::short(&own.name));
        let others = session.objects().iter().filter(|o| o.number != own.number);
        let others: Vec<(u32, String)> = others
            .map(|o| (o.number, format!("from {}", words::short(&o.name))))
            .collect();
        let now = match from.map(|number| listed(session, number)) {
            None => "from … (choose)".into(),
            Some(None) => "from … (choose again)".into(),
            Some(Some(other)) => format!("from {}", words::short(&other.name)),
        };
        let mut chosen = from;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(title).strong());
            let menu = ComboBox::from_id_salt("relative").selected_text(now);
            let menu = menu.show_ui(ui, |ui| {
                for (number, name) in others {
                    ui.selectable_value(&mut chosen, Some(number), name);
                }
                ui.selectable_value(&mut chosen, None, "from nothing (off)");
            });
            menu.response.accessible_name("Object to measure from");
        });
        if chosen != from {
            self.problem = Settings::set_from(session, chosen).err();
        }
    }

    /// Look from the one at the other instead.
    fn swap(&mut self, ui: &mut Ui, session: &mut Session, from: u32) {
        let Some(place) = listed(session, from).map(|other| other.place) else {
            return;
        };
        let button = ui.button("Swap the two");
        if button.on_hover_text("Look the other way round.").clicked() {
            let own = session.chosen_object().number;
            self.problem = Settings::set_from(session, Some(own)).err();
            if self.problem.is_none() {
                look_at(session, place);
            }
        }
    }

    fn graph(&mut self, ui: &mut Ui, session: &mut Session, work: &Work) {
        // Room for the graph and its axes, also where the panel is no higher than this.
        const HEIGHT: f32 = 170.0;
        ui.horizontal_wrapped(|ui| {
            ui.label("Draw");
            for quantity in words::ALL {
                let button = ui.selectable_value(&mut self.shown, quantity, quantity.symbol());
                button
                    .on_hover_text(words::name(quantity))
                    .accessible_name(format!("Draw relative {}", quantity.symbol()));
            }
        });
        if let Some(frame) = graph::show(ui, session, work, self.shown, HEIGHT) {
            session.pause();
            session.show(frame);
        }
    }

    fn camera(&mut self, ui: &mut Ui, session: &mut Session, settings: Settings) {
        let Some(from) = settings.from.and_then(|number| listed(session, number)) else {
            return;
        };
        let name = words::stands_still(&from.name);
        let mut is_fixed = settings.is_fixed;
        if ui.checkbox(&mut is_fixed, name).changed() {
            self.problem = Settings::set_fixed(session, is_fixed).err();
        }
    }
}

/// Turn to this object with the tool still in hand, as a click in it is no reason to close it.
fn look_at(session: &mut Session, place: usize) {
    session.choose_object(place);
    session.pick_up(model::KEY);
}

/// The numbers at the frame on show.
fn now(ui: &mut Ui, session: &Session, work: &Work, from: u32) {
    let alert = palette(ui).on_alert;
    let frame = session.frame();
    let rows = &session.analysis().rows;
    let own = session.chosen_object();
    let missing = |name: &str, place| words::missing(session, name, place, frame);
    let Some(k) = rows.iter().position(|row| row.frame == frame) else {
        ui.label(RichText::new(missing(&own.name, own.place)).color(alert));
        return;
    };
    ui.label(RichText::new(format!("At {}", seconds(rows[k].state.time, 2))).strong());
    let Some(at) = &work.rows[k] else {
        if let Some(other) = listed(session, from) {
            ui.label(RichText::new(missing(&other.name, other.place)).color(alert));
        }
        return;
    };
    for quantity in words::ALL {
        let value = unbroken(&words::value(session, at, quantity));
        ui.label(format!("{}: {value}", words::name(quantity)));
    }
    if at.to_check {
        let text = "A place in this frame has not been checked. If it is wrong, so is this.";
        say(ui, text, false);
    }
}

/// What makes the places of either object doubtful.
fn doubts(session: &Session, settings: Settings) -> Vec<String> {
    let warnings = |analysis: &tracker_core::analysis::Analysis| -> Vec<String> {
        let doubts = analysis.doubts.iter().filter(|doubt| doubt.is_warning());
        doubts.map(ToString::to_string).collect()
    };
    let mut said = warnings(session.analysis());
    said.extend(session.analysis().distance_doubt.clone());
    said.extend(session.analysis().speed_doubt.map(str::to_owned));
    // Something at rest is right to have hardly moved.
    let others = session.other_analyses().filter(|_| !settings.is_fixed);
    for (other, analysis) in others.filter(|(other, _)| Some(other.number) == settings.from) {
        let name = words::short(&other.name);
        said.extend(
            warnings(analysis)
                .iter()
                .map(|why| format!("{name}: {why}")),
        );
    }
    said
}

impl Plugin for RelativeMotion {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Relative motion"
    }

    fn about(&self) -> &'static str {
        "See how one object moves as seen from another, or take out a camera that shook."
    }

    fn search(&self) -> &'static str {
        "moving frame of reference observer shake shaking stabilise stabilize steady background"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| Settings::of(session).err())
    }

    fn leave(&mut self, _session: &mut Session) {
        self.problem = None;
    }

    fn hint(&self, session: &Session) -> String {
        let from = Settings::of(session).ok().and_then(|s| s.from);
        match from {
            None => "Choose the object to measure from.",
            Some(_) => "Move along the video to see the motion from the other object.",
        }
        .into()
    }

    /// A line from the one to the other, only while the tool is in use, as it runs through
    /// the very places that are clicked to mark them.
    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        if !canvas.is_active {
            return;
        }
        let from = Settings::of(session).ok().and_then(|s| s.from);
        let Some(other) = from.and_then(|number| listed(session, number)) else {
            return;
        };
        let place = |object: usize| {
            let marks = &session.project().objects[object].marks;
            marks.get(&canvas.frame?).map(|mark| mark.pixel)
        };
        let own = session.chosen_object().place;
        if own != other.place
            && let (Some(from), Some(to)) = (place(other.place), place(own))
        {
            canvas.line(from, to);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let alert = palette(ui).on_alert;
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(alert));
        }
        let settings = Settings::of(session).unwrap_or_default();
        if !session.has_several() && settings.from.is_none() {
            ui.label("This shows how one object moves as seen from another.");
            ui.label(words::ADD);
            ui.add_space(6.0);
            ui.label(words::CAMERA);
            say(ui, words::LIMITS, false);
            return;
        }
        self.menu(ui, session, settings.from);
        // What was just chosen counts at once.
        let settings = Settings::of(session).unwrap_or_default();
        let Some((from, work)) = settings.from.zip(self.work(session)) else {
            ui.label("Choose the object to measure from.");
            ui.add_space(6.0);
            ui.label(words::CAMERA);
            say(ui, words::LIMITS, false);
            return;
        };
        let work = match &*work {
            Ok(work) => work,
            Err(why) => {
                ui.label(RichText::new(why).color(alert));
                self.offer(ui, session, settings);
                return;
            }
        };
        now(ui, session, work, from);
        for doubt in doubts(session, settings) {
            say(ui, &doubt, true);
        }
        for note in &work.notes {
            say(ui, note, true);
        }
        ui.add_space(6.0);
        self.graph(ui, session, work);
        ui.add_space(6.0);
        self.swap(ui, session, from);
        self.camera(ui, session, settings);
        if !settings.is_fixed {
            say(ui, words::CAMERA, false);
        }
        for text in words::about(session, settings) {
            say(ui, &text, false);
        }
        let name = words::short(&session.chosen_object().name);
        let told = format!(
            "All this is for {name}, which is the object that is chosen. A saved table has it \
             for that one only."
        );
        say(ui, &told, false);
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        let settings = Settings::of(session).unwrap_or_default();
        match self.work(session).as_deref() {
            Some(Ok(work)) => words::columns(session, settings, work),
            _ => Vec::new(),
        }
    }
}

impl RelativeMotion {
    /// The ways out, where there is nothing to show.
    fn offer(&mut self, ui: &mut Ui, session: &mut Session, settings: Settings) {
        if settings.is_fixed {
            self.camera(ui, session, settings);
        }
        if settings.from != Some(session.chosen_object().number) {
            return;
        }
        let others = session.objects().iter();
        let others: Vec<(usize, String)> = others
            .filter(|o| Some(o.number) != settings.from)
            .map(|o| (o.place, format!("Look at {}", words::short(&o.name))))
            .collect();
        for (place, name) in others {
            if ui.button(name).clicked() {
                look_at(session, place);
            }
        }
    }
}

#[cfg(test)]
mod tests;
