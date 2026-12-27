//! Repeat runs: the next clip with the same settings, and the average of them all.

mod model;
mod words;

use super::Plugin;
use crate::model::Session;
use crate::ui::theme::palette;
use eframe::egui::{Button, ComboBox, RichText, Ui};
use model::{Listed, Run, Runs, name};

#[derive(Default)]
pub struct RepeatRuns {
    /// Why the last change was not made.
    problem: Option<String>,
}

impl RepeatRuns {
    fn another(&mut self, ui: &mut Ui, session: &mut Session, runs: &Runs, this: Result<(), &str>) {
        let button = ui.add_enabled(this.is_ok(), Button::new("Another run like this"));
        let hint = "Choose the next video. It starts with the same length, axes, object and filming speed.";
        if button.on_hover_text(hint).clicked() {
            let next = runs.and_this(session);
            let asked = next.and_then(|next| session.ask_for_another(model::KEY, &next));
            self.problem = asked.err();
            // The dialog opens in the next frame.
            ui.ctx().request_repaint();
        }
        let Err(why) = this else {
            return;
        };
        ui.label(why);
        // Or a wrong clip would be the end of the list.
        if !runs.earlier.is_empty() {
            let button = ui.button("Go on without this clip");
            let hint = "Choose another video for this run. The runs before it are kept.";
            if button.on_hover_text(hint).clicked() {
                let asked = session.ask_for_one_instead(model::KEY, &runs.without_this());
                self.problem = asked.err();
                ui.ctx().request_repaint();
            }
        }
    }

    fn average(&mut self, ui: &mut Ui, session: &mut Session, runs: &Runs, this: Option<&Run>) {
        let list = runs.all(this);
        let (Some((curve, place)), Some(first)) = (runs.place(this), list.first()) else {
            return;
        };
        self.choice(ui, session, &first.run, place);
        let p = palette(ui);
        let result = model::result(&list, curve, place);
        if let Some((_, told)) = &result {
            ui.label(RichText::new(told).size(17.0));
        }
        let mut said = words::which(&list);
        if result.is_none() && model::counted(&list).len() > 1 {
            said[0] = "These numbers are too large to average.".into();
        }
        for text in said {
            ui.label(text);
        }
        let choices = first.run.choices();
        let name = choices.iter().find(|(k, _)| *k == place);
        let name = name.filter(|_| list.len() > 1);
        let cautions = name.map_or(Vec::new(), |(_, name)| words::cautions(place, name));
        let cautions = cautions.into_iter().map(str::to_owned);
        for text in cautions.chain(words::warnings(&list)) {
            ui.label(RichText::new(text).color(p.on_alert));
        }
        self.list(ui, session, &list, place, this.is_some());
        if let Some((average, _)) = result {
            let unit = model::unit_of(&list, curve, place);
            let about = words::about(&average, &list, &unit).into_iter();
            for text in about.chain(words::notes(&list)) {
                ui.label(RichText::new(text).size(13.0));
            }
            let has_lengths = curve.parameters()[place].1 != 0;
            ui.label(RichText::new(words::not_covered(has_lengths)).size(13.0));
        }
        if !runs.earlier.is_empty() {
            ui.label(RichText::new(words::FROZEN).size(13.0));
        }
    }

    /// Which number of the curve to average.
    fn choice(&mut self, ui: &mut Ui, session: &mut Session, run: &Run, now: usize) {
        let choices = run.choices();
        let shown = choices.iter().find(|(place, _)| *place == now);
        let mut chosen = now;
        let combo = ComboBox::from_id_salt("number to average")
            .selected_text(shown.map_or("", |(_, name)| name));
        let combo = combo.show_ui(ui, |ui| {
            for (place, name) in &choices {
                ui.selectable_value(&mut chosen, *place, name);
            }
        });
        combo.response.accessible_name("Number to average");
        if chosen != now {
            self.problem = Runs::choose(session, chosen).err();
        }
    }

    /// A tick, the number and the clip for each run, with what to know about it.
    fn list(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        list: &[Listed],
        place: usize,
        has_this: bool,
    ) {
        let p = palette(ui);
        ui.add_space(4.0);
        for (k, Listed { run, unlike }) in list.iter().enumerate() {
            ui.separator();
            let is_this = has_this && k + 1 == list.len();
            let mut counts = !run.left_out;
            ui.horizontal_wrapped(|ui| {
                let face = if is_this {
                    format!("{}, this clip", name(k))
                } else {
                    name(k)
                };
                let tick = ui.checkbox(&mut counts, face);
                let tick = tick.on_hover_text("Untick a run to leave it out of the average.");
                if tick.changed() {
                    self.problem = Runs::leave_out(session, k, !counts).err();
                }
                ui.label(run.value(place));
            });
            let small = |text: String| RichText::new(text).size(13.0);
            ui.label(small(format!("{} in {}", run.object, run.clip)).color(p.weak));
            if run.left_out {
                ui.label(small("Left out of the average.".into()));
            } else if let Some(why) = unlike {
                ui.label(small(why.clone()).color(p.on_alert));
            }
            for warning in &run.warnings {
                ui.label(small(format!("Warning: {warning}")).color(p.on_alert));
            }
        }
        ui.separator();
    }
}

impl Plugin for RepeatRuns {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Repeat runs"
    }

    fn about(&self) -> &'static str {
        "Go on to another clip with the same settings, and average the runs."
    }

    fn search(&self) -> &'static str {
        "mean again next trial spread uncertainty several videos"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        Runs::of(session).err()
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn go_along(&self, session: &mut Session, is_instead: bool) {
        Runs::go_along(session, is_instead);
    }

    fn hint(&self, _session: &Session) -> String {
        "Open the next clip, or untick a run to leave it out.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        let runs = Runs::of(session).unwrap_or_default();
        let this = runs.this(session);
        let is_ready = this.as_ref().map(|_| ()).map_err(String::as_str);
        self.another(ui, session, &runs, is_ready);
        self.average(ui, session, &runs, this.as_ref().ok());
    }
}

#[cfg(test)]
mod tests;
