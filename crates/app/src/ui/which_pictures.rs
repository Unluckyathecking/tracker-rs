//! Which of the numbered pictures in a folder to open.

use super::theme::palette;
use super::widgets::main_button_if;
use crate::model::Desk;
use eframe::egui::{Button, RichText, ScrollArea, Ui};
use tracker_core::video::{Choice, Offer};

/// Returns whether to open none.
pub fn show(ui: &mut Ui, desk: &mut Desk, offer: &Offer) -> bool {
    let mut chosen = None;
    let is_one = offer.runs.len() == 1;
    ui.heading(if is_one {
        "Open the whole run?"
    } else {
        "Which pictures?"
    });
    // The buttons below stay in sight.
    let room = (ui.ctx().content_rect().height() - 170.0).max(80.0);
    ScrollArea::vertical().max_height(room).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for (i, run) in offer.runs.iter().enumerate() {
            if !is_one {
                ui.add_space(6.0);
            }
            about(ui, run);
            if !is_one && ui.push_id(i, |ui| button(ui, run, &open_all(run))).inner {
                chosen = Some(run);
            }
        }
        for note in &offer.notes {
            ui.add_space(6.0);
            ui.label(note);
        }
        if let Some(few) = &offer.chosen {
            if few.problem.is_some() || !few.notes.is_empty() {
                ui.add_space(6.0);
                ui.label(format!("{}:", only(few)));
            }
            if let Some(why) = &few.problem {
                ui.label(RichText::new(why).color(palette(ui).on_alert));
            }
            for note in &few.notes {
                ui.label(note);
            }
        }
    });
    ui.add_space(8.0);
    let is_refused = ui.horizontal_wrapped(|ui| {
        if let [run] = &offer.runs[..]
            && main_button_if(ui, run.problem.is_none(), &open_all(run)).clicked()
        {
            chosen = Some(run);
        }
        if let Some(few) = &offer.chosen {
            if button(ui, few, &only(few)) {
                chosen = Some(few);
            }
        }
        ui.button("Cancel").clicked()
    });
    if let Some(run) = chosen {
        desk.open_pictures(run.files.clone());
    }
    is_refused.inner
}

fn open_all(run: &Choice) -> String {
    match run.files.len() {
        1 => "Open this picture".into(),
        n => format!("Open all {n}"),
    }
}

fn only(few: &Choice) -> String {
    match few.files.len() {
        1 => "Only this picture".into(),
        n => format!("Only the {n} chosen"),
    }
}

fn button(ui: &mut Ui, run: &Choice, face: &str) -> bool {
    let can_open = run.problem.is_none();
    ui.add_enabled(can_open, Button::new(face)).clicked()
}

fn about(ui: &mut Ui, run: &Choice) {
    let [first, last] = &run.ends;
    ui.label(match run.files.len() {
        1 => format!("“{first}”"),
        n => format!("{n} pictures, “{first}” to “{last}”"),
    });
    if let Some(why) = &run.problem {
        let why = format!("They cannot be opened together. {why}");
        ui.label(RichText::new(why).color(palette(ui).on_alert));
    }
    for note in &run.notes {
        ui.label(note);
    }
}
