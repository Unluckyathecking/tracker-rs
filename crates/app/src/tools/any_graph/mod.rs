//! A graph of any column of the table against any other, beside the video.

mod model;
mod plot;
#[cfg(test)]
mod tests;

use super::Plugin;
use crate::model::Session;
use crate::ui::say;
use crate::ui::theme::{is_short, palette};
use eframe::egui::{ComboBox, Label, RichText, Ui};
use model::{KEY, Kept, Line, Saved, Shown, Side, View};

#[derive(Default)]
pub struct AnyGraph {
    kept: Kept,
    /// Why the last choice was not kept.
    problem: Option<String>,
}

impl AnyGraph {
    /// The two columns and the line, on as few lines as there is room for.
    fn choose(&mut self, ui: &mut Ui, session: &mut Session, saved: &Saved, shown: &Shown) {
        let mut wanted = saved.clone();
        let choices = &shown.choices;
        let width = width(ui);
        let height = 0.75 * ui.ctx().content_rect().height();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (side, name, before) in [
                (Side::Up, "Column up the side", ""),
                (Side::Across, "Column along the bottom", "against"),
            ] {
                if !before.is_empty() {
                    ui.label(before);
                }
                let chosen = saved.name(side);
                let known = choices.iter().any(|choice| choice == chosen);
                let text = match (&shown.graph, side) {
                    // There is no room for two names on one line.
                    (Ok(view), Side::Across) if is_short(ui) => &view.across.symbol,
                    (Ok(view), Side::Up) if is_short(ui) => &view.up.symbol,
                    _ if known => chosen,
                    _ => "Choose a column",
                };
                let combo = ComboBox::from_id_salt(name).selected_text(text);
                let combo = combo.truncate().width(width).height(height);
                let combo = combo.show_ui(ui, |ui| {
                    for choice in choices {
                        if ui.selectable_label(choice == chosen, choice).clicked() {
                            wanted.choose(side, choice);
                            // A key alone would leave it open.
                            ui.close();
                        }
                    }
                });
                combo.response.accessible_name(name);
            }
            ui.checkbox(&mut wanted.line, "Line of best fit");
        });
        if wanted != *saved {
            self.problem = wanted.save(session).err();
        }
        if let Some(why) = &self.problem {
            say(ui, why, true);
        }
    }
}

fn graph(ui: &mut Ui, session: &mut Session, view: &View, bottom: f32) {
    if view.points.is_empty() {
        let why = session
            .problem()
            .unwrap_or("No point has a number in both of these columns. Choose another column.");
        ui.label(why);
        return;
    }
    let below = match (is_short(ui), &view.line) {
        (true, None) => 24.0,
        (true, Some(_)) => 62.0,
        (false, None) => 90.0,
        (false, Some(_)) => 190.0,
    };
    let height = (bottom - ui.cursor().top() - below).max(plot::LEAST);
    plot::show(ui, session, view, height);
    match &view.line {
        Some(Ok(line)) => numbers(ui, line),
        Some(Err(why)) => {
            say(ui, why, true);
        }
        None => {}
    }
    let told = view.told(session.frame());
    let told = told.unwrap_or_else(|| "No point in this frame".into());
    ui.add(Label::new(RichText::new(told).size(13.0).color(palette(ui).ink)).wrap());
    if let Some(Ok(line)) = &view.line {
        for (note, is_warning) in &line.notes {
            say(ui, note, *is_warning);
        }
    }
}

/// Half of the width, less what stands between the two.
fn width(ui: &Ui) -> f32 {
    (0.5 * (ui.max_rect().width() - 70.0)).clamp(70.0, 220.0)
}

fn numbers(ui: &mut Ui, line: &Line) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (name, number) in [("Gradient", &line.gradient), ("Intercept", &line.intercept)] {
            // A number must not be read without its uncertainty.
            let mut text = format!("{name}: {number}");
            if is_short(ui) {
                text = text.replace("uncertainty not known", "± not known");
            }
            let text = text.replace(' ', "\u{a0}");
            let text = RichText::new(text).size(15.0).color(palette(ui).ink);
            ui.add(Label::new(text).wrap());
        }
    });
}

impl Plugin for AnyGraph {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        "Any graph"
    }

    fn about(&self) -> &'static str {
        "Draw any column of the table against any other, such as the path."
    }

    fn search(&self) -> &'static str {
        "plot axes xy path trajectory against versus phase scatter straight line gradient \
         intercept slope linear"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        if let Err(why) = Saved::of(session) {
            return Some(why);
        }
        let mut objects = session.project().objects.iter();
        let is_empty = objects.all(|object| object.marks.is_empty());
        is_empty.then(|| "There are no points yet. Track or mark an object first.".into())
    }

    fn leave(&mut self, _session: &mut Session) {
        self.problem = None;
    }

    fn hint(&self, _session: &Session) -> String {
        "Choose what to draw. Click a point to see that moment.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let bottom = ui.clip_rect().bottom();
        let Ok(saved) = Saved::of(session) else {
            return;
        };
        let shown = self.kept.show(session, &saved);
        self.choose(ui, session, &saved, &shown);
        // The buttons may have changed it.
        let shown = match Saved::of(session) {
            Ok(saved) => self.kept.show(session, &saved),
            Err(_) => shown,
        };
        match &shown.graph {
            Ok(view) => graph(ui, session, view, bottom),
            Err(why) => {
                say(ui, why, true);
            }
        }
        // It stands in the graph's place, so it has to say what the graph would.
        for warning in session.warnings() {
            say(ui, &warning, true);
        }
        let not_covered = &session.analysis().not_covered;
        if !not_covered.is_empty() {
            say(ui, not_covered, false);
        }
        if let Ok(view) = &shown.graph {
            for note in &view.notes {
                say(ui, note, false);
            }
        }
    }
}
