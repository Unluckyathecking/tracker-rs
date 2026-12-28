//! Turning: the angle of the object about a point, how fast it changes, and the period.

mod graph;
mod model;
mod words;
mod work;

use super::{Canvas, Plugin, Touch};
use crate::model::Session;
use crate::ui::theme::palette;
use crate::ui::{say, unbroken};
use eframe::egui::{Color32, ComboBox, RichText, Stroke, Ui};
use model::{About, Settings, Unit};
use std::cell::RefCell;
use std::rc::Rc;
use tracker_core::notation::{self, seconds};
use tracker_core::table::Column;
use words::Quantity;
use work::Work;

/// What the numbers were worked out for: the project, and the object that was chosen.
type For = (u64, u32);

type Found = Rc<Result<Work, String>>;

#[derive(Default)]
pub struct Turns {
    /// Which one the small graph shows.
    shown: Quantity,
    /// Why the last change was not made.
    problem: Option<String>,
    /// Working it all out takes too long to do at every look.
    kept: RefCell<Option<(For, Found)>>,
}

impl Turns {
    /// Nothing as long as there is no point to turn about.
    fn work(&self, session: &Session) -> Option<Found> {
        let about = Settings::of(session).ok()?.about?;
        let now = (session.revision(), session.chosen_object().number);
        let mut kept = self.kept.borrow_mut();
        if let Some((then, work)) = &*kept
            && *then == now
        {
            return Some(Rc::clone(work));
        }
        let work = Rc::new(Work::of(session, about));
        *kept = Some((now, Rc::clone(&work)));
        Some(work)
    }

    fn menu(&mut self, ui: &mut Ui, session: &mut Session, about: Option<About>) {
        const NAME: &str = "Turns about";
        const ORIGIN: &str = "Origin of the axes";
        const PLACE: &str = "Point on the video";
        let own = session.chosen_object().number;
        let others = session.objects().iter().filter(|o| o.number != own);
        let others: Vec<(u32, String)> = others.map(|o| (o.number, o.name.clone())).collect();
        let now = match about {
            None => "Not chosen".into(),
            Some(About::Origin) => ORIGIN.into(),
            Some(About::Place { .. }) => PLACE.into(),
            Some(About::Object { number }) => {
                let other = others.iter().find(|(other, _)| *other == number);
                other.map_or("Choose again".into(), |(_, name)| name.clone())
            }
        };
        let mut chosen = about;
        ui.horizontal_wrapped(|ui| {
            ui.label(NAME);
            let menu = ComboBox::from_id_salt("turning").selected_text(now);
            let menu = menu.show_ui(ui, |ui| {
                ui.selectable_value(&mut chosen, Some(About::Origin), ORIGIN);
                // Without one, a click makes it.
                if let Some(place @ About::Place { .. }) = about {
                    ui.selectable_value(&mut chosen, Some(place), PLACE);
                }
                for (number, name) in others {
                    let object = Some(About::Object { number });
                    ui.selectable_value(&mut chosen, object, name);
                }
                ui.selectable_value(&mut chosen, None, "Nothing");
            });
            menu.response.accessible_name("Point to turn about");
        });
        if chosen != about {
            self.problem = Settings::set_about(session, chosen).err();
        }
    }

    fn units(&mut self, ui: &mut Ui, session: &mut Session, unit: Unit) {
        // What the whole project has wins, and this choice would do nothing.
        if let Some(angle) = notation::now().units.angle {
            let unit = match angle {
                notation::Angle::Degrees => "degrees",
                notation::Angle::Radians => "radians",
            };
            ui.label(format!(
                "Angles are in {unit}, as chosen in “Units and numbers”."
            ));
            return;
        }
        let mut chosen = unit;
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut chosen, Unit::Degrees, "Degrees");
            ui.radio_value(&mut chosen, Unit::Radians, "Radians");
        });
        if chosen != unit {
            self.problem = Settings::set_unit(session, chosen).err();
        }
    }

    fn graph(&mut self, ui: &mut Ui, session: &mut Session, work: &Work, unit: Unit) {
        // Room for the graph and its axes, also where the panel is no higher than this.
        const HEIGHT: f32 = 170.0;
        ui.horizontal_wrapped(|ui| {
            ui.label("Graph of");
            for quantity in Quantity::ALL {
                let button = ui.selectable_value(&mut self.shown, quantity, quantity.symbol());
                button.on_hover_text(quantity.name());
            }
        });
        if let Some(frame) = graph::show(ui, session, work, self.shown, unit, HEIGHT) {
            session.pause();
            session.show(frame);
        }
    }
}

/// The numbers at the frame on show.
fn now(ui: &mut Ui, session: &Session, work: &Work, unit: Unit) {
    let rows = &session.analysis().rows;
    let Some(k) = rows.iter().position(|row| row.frame == session.frame()) else {
        ui.label("There is no point in this frame. Move along the video to one.");
        return;
    };
    ui.label(RichText::new(format!("At {}", seconds(rows[k].state.time, 2))).strong());
    match &work.rows[k] {
        Err(why) => {
            ui.label(RichText::new(words::why(*why)).color(palette(ui).on_alert));
        }
        Ok(at) => {
            for quantity in Quantity::ALL {
                let value = unbroken(&quantity.told(at, unit));
                let name = match quantity {
                    Quantity::Angle => "Angle",
                    other => other.name(),
                };
                ui.label(format!("{name} {}: {value}", quantity.symbol()));
            }
        }
    }
    if rows[k].to_check {
        say(
            ui,
            "This place has not been checked. If it is wrong, so is this.",
            false,
        );
    }
}

fn over_the_clip(ui: &mut Ui, work: &Work) {
    match &work.round {
        Some(round) => {
            ui.label(RichText::new("Whole turns").strong());
            for line in words::round(round) {
                ui.label(unbroken(&line));
            }
            say(ui, &words::about_round(round), false);
        }
        None => {
            say(
                ui,
                "A period and a frequency come once the object has gone all the way round \
                 without stopping or turning back.",
                false,
            );
        }
    }
}

impl Plugin for Turns {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Turning"
    }

    fn about(&self) -> &'static str {
        "Measure the angle about a point, how fast it changes, and the period."
    }

    fn search(&self) -> &'static str {
        "angular velocity acceleration rotation wheel circular spin omega frequency period rpm degrees radians"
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
        let about = Settings::of(session)
            .ok()
            .and_then(|settings| settings.about);
        match about {
            None => "Click the point that the object turns about.",
            Some(_) => "Move along the video to see the angle. A click moves the point.",
        }
        .into()
    }

    fn takes_touches(&self) -> bool {
        true
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        if let Touch::Click { at, .. } | Touch::Drop { to: at, .. } = touch {
            self.problem = Settings::set_about(session, Some(About::Place { at })).err();
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let Some(about) = Settings::of(session).ok().and_then(|s| s.about) else {
            return;
        };
        let Some(centre) = canvas
            .frame
            .and_then(|frame| model::centre_in(session, about, frame))
        else {
            return;
        };
        let object = session.chosen_object().place;
        let object = canvas
            .frame
            .and_then(|frame| model::mark(session, object, frame));
        if let Some(object) = object {
            canvas.line(centre, object);
        }
        let middle = canvas.to_screen(centre);
        let painter = canvas.painter();
        painter.circle(
            middle,
            if canvas.is_active { 5.0 } else { 3.5 },
            canvas.colour(),
            Stroke::new(1.5, Color32::from_black_alpha(200)),
        );
        if let About::Place { at } = about
            && canvas.is_active
        {
            let grip = canvas.handle("Point it turns about", at);
            if let Some(to) = grip.to {
                self.problem = Settings::move_to(session, to).err();
            }
            if grip.is_held {
                canvas.magnify(grip.to.unwrap_or(at));
            }
            if grip.is_let_go {
                session.settle();
            }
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
        self.menu(ui, session, settings.about);
        let Some(about) = settings.about else {
            ui.label("Click the point on the video, or choose here.");
            return;
        };
        self.units(ui, session, settings.unit);
        let settings = Settings::of(session).unwrap_or_default();
        let Some(work) = self.work(session) else {
            return;
        };
        let work = match &*work {
            Ok(work) => work,
            Err(why) => {
                ui.label(RichText::new(why).color(alert));
                return;
            }
        };
        if work.rows.is_empty() {
            ui.label("There are no points yet. Follow the object, and its angles come here.");
            return;
        }
        if about == About::Origin && session.project().calibration.origin.is_none() {
            ui.label(RichText::new(words::START).color(alert));
        }
        let doubts = session.analysis().doubts.iter();
        for doubt in doubts.filter(|doubt| doubt.is_warning()) {
            ui.label(RichText::new(doubt.to_string()).color(alert));
        }
        if let Some(doubt) = session.analysis().speed_doubt {
            ui.label(RichText::new(doubt).color(alert));
        }
        now(ui, session, work, settings.unit);
        for note in &work.notes {
            say(ui, note, true);
        }
        ui.add_space(6.0);
        if work.rows.iter().any(Result::is_ok) {
            self.graph(ui, session, work, settings.unit);
            ui.add_space(6.0);
            over_the_clip(ui, work);
        }
        ui.add_space(6.0);
        if session.has_several() {
            let name = &session.chosen_object().name;
            say(
                ui,
                &format!("All this is for {name}. Choose another object to see its angle."),
                false,
            );
        }
        for text in words::about(session, about, work.is_followed) {
            say(ui, &text, false);
        }
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        let settings = Settings::of(session).unwrap_or_default();
        match self.work(session).as_deref() {
            Some(Ok(work)) => words::columns(session, &settings, work),
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
