//! Questions and notes that take over the window for a moment.

use super::share;
use super::theme::palette;
use super::toolbox::Toolbox;
use super::widgets::main_button;
use crate::NAME;
use crate::model::{Copying, Desk, Leaving, Request};
use eframe::egui::{Context, Frame, Grid, Id, Modal, ModalResponse, RichText, ScrollArea, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    About,
    Keys,
    /// Before the project and its video are saved in one file.
    Share,
    Tools,
}

pub fn show(ctx: &Context, desk: &mut Desk, dialog: &mut Option<Dialog>, tools: &mut Toolbox) {
    if desk.changed().is_some() {
        changed(ctx, desk);
    } else if desk.is_waiting_to_leave() {
        still_saving(ctx, desk);
    } else if desk.leaving().is_some() {
        leaving(ctx, desk);
    } else if desk.missing().is_some() {
        missing(ctx, desk);
    } else if *dialog == Some(Dialog::Share) {
        share::ask(ctx, desk, dialog);
    } else if let Some(shown) = *dialog {
        let response = modal(ctx, |ui| {
            let mut is_done = false;
            match shown {
                Dialog::About => about(ui),
                Dialog::Keys => keys(ui),
                Dialog::Share => {}
                Dialog::Tools => {
                    let session = desk.session_mut();
                    is_done = session.is_none_or(|session| tools.choose(ui, session));
                }
            }
            ui.add_space(8.0);
            main_button(ui, "Close").clicked() || is_done
        });
        if response.inner || response.should_close() {
            *dialog = None;
        }
    }
}

pub(super) fn modal<R>(ctx: &Context, content: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
    let width = (ctx.content_rect().width() - 80.0).min(500.0);
    let frame = Frame::popup(&ctx.global_style()).inner_margin(16);
    let modal = Modal::new(Id::unique("dialog")).frame(frame);
    modal.show(ctx, |ui| {
        ui.set_width(width);
        content(ui)
    })
}

fn leaving(ctx: &Context, desk: &mut Desk) {
    let (verb, without) = match desk.leaving() {
        Some(Leaving::Quit) => ("close", "Close without saving"),
        _ => ("open the other one", "Open without saving"),
    };
    let refused = desk.problem.clone();
    let response = modal(ctx, |ui| {
        ui.heading("Save your work first?");
        if let Some(why) = refused {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        ui.label(format!(
            "If you {verb} now, what you have done since you last saved is lost."
        ));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if main_button(ui, "Save").clicked() {
                desk.save_and_leave();
            }
            if ui.button(without).clicked() {
                desk.leave_without_saving();
            }
            ui.button("Cancel").clicked()
        })
        .inner
    });
    if response.inner || response.should_close() {
        desk.stay();
    }
}

fn still_saving(ctx: &Context, desk: &mut Desk) {
    let (then, without) = match desk.leaving() {
        Some(Leaving::Quit) => ("The window closes", "Close without waiting"),
        _ => ("The other one opens", "Open without waiting"),
    };
    let copying = desk.copying();
    // Opening something else does not stop the copy.
    let lost = match (desk.leaving(), desk.would_lose_work()) {
        (Some(Leaving::Quit), true) => {
            " Your latest changes are not saved yet. If you do not wait, they may be lost, and this file is not saved."
        }
        (Some(Leaving::Quit), false) => " If you do not wait, it is not saved.",
        (_, true) => {
            " Your latest changes are not saved yet. If you do not wait, they may be lost."
        }
        (_, false) => "",
    };
    let response = modal(ctx, |ui| {
        ui.heading("Still saving");
        ui.label(match copying {
            Some(Copying { percent, .. }) => format!(
                "Your file with the video in it is {percent} % done. {then} as soon as it is saved.{lost}"
            ),
            None => format!(
                "{then} as soon as your file is written. If you do not wait, what is new in it may be lost."
            ),
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(without).clicked() {
                desk.leave_without_saving();
            }
            ui.button("Cancel").clicked()
        })
        .inner
    });
    if response.inner || response.should_close() {
        desk.stay();
    }
}

fn changed(ctx: &Context, desk: &mut Desk) {
    let file = desk.changed().and_then(|file| file.file_name());
    let name = file.unwrap_or_default().to_string_lossy().into_owned();
    let response = modal(ctx, |ui| {
        ui.heading("Keep both versions?");
        ui.label(format!(
            "“{name}” has been changed since you opened or saved it here, perhaps in another window. Save yours as a copy to keep both."
        ));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if main_button(ui, "Save a copy").clicked() {
                desk.save_copy();
            }
            let replace = ui.button("Replace the other one");
            if replace
                .on_hover_text("What was saved there is lost.")
                .clicked()
            {
                desk.replace_changed();
            }
            ui.button("Cancel").clicked()
        })
        .inner
    });
    if response.inner || response.should_close() {
        desk.stay();
    }
}

fn missing(ctx: &Context, desk: &mut Desk) {
    let Some(waiting) = desk.missing() else {
        return;
    };
    let name = waiting.project.clip.name.clone();
    let why = waiting.why.clone();
    let response = modal(ctx, |ui| {
        ui.heading("Where is the video?");
        if let Some(why) = why {
            ui.label(why);
        }
        ui.label(format!(
            "This project uses “{name}”, which is not beside it. Find it to carry on. Nothing else is lost."
        ));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if main_button(ui, "Find the video").clicked() {
                desk.request(Request::AskForVideo);
            }
            ui.button("Cancel").clicked()
        })
        .inner
    });
    if response.inner || response.should_close() {
        desk.forget_missing();
    }
}

/// What a careful reader of the numbers should know.
const LIMITS: [&str; 4] = [
    "One camera sees one flat sheet of space. Something 10 % nearer the camera than your known length reads about 10 % too large.",
    "The camera must not move or zoom while filming.",
    "Phone cameras read the picture row by row, so very fast motion is slightly stretched or squeezed.",
    "The uncertainties come from placing the points, the fit and marking the line. They cannot know of a wrong length or a tilted camera.",
];

fn about(ui: &mut Ui) {
    ui.heading(NAME);
    ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
    ui.label("Not connected with Open Source Physics or its Tracker program.");
    ui.add_space(6.0);
    ui.label(RichText::new("What to keep in mind").color(palette(ui).accent));
    let room = (ui.ctx().content_rect().height() - 270.0).max(80.0);
    ScrollArea::vertical().max_height(room).show(ui, |ui| {
        for limit in LIMITS {
            ui.label(limit);
        }
    });
}

fn keys(ui: &mut Ui) {
    let command = if ui.ctx().os().is_mac() {
        "Cmd"
    } else {
        "Ctrl"
    };
    let keys = [
        ("Space".to_owned(), "Play or pause"),
        ("← →".into(), "One frame back or on"),
        ("Shift ← →".into(), "Ten frames back or on"),
        (
            "Page Up, Page Down".into(),
            "One frame back or on, also while marking",
        ),
        ("Home, End".into(), "First or last frame"),
        ("Tab".into(), "Next button, handle, video or graph"),
        ("Arrows, Enter".into(), "Aim and click on the video"),
        ("Arrows".into(), "Marking by hand: move the last point"),
        ("Backspace".into(), "Marking by hand: go back a point"),
        ("Enter".into(), "Marking by hand: skip this frame"),
        ("Delete".into(), "Delete the point in this frame"),
        ("Esc".into(), "Stop tracking, or put a tool away"),
        (format!("{command} T"), "Find a tool"),
        (format!("{command} O"), "Open"),
        (format!("{command} S"), "Save the project"),
        (format!("{command} Z"), "Undo"),
        (format!("{command} Shift Z"), "Redo"),
        (format!("{command} + −"), "Larger or smaller"),
        (format!("{command} Q"), "Close the program"),
    ];
    ui.heading("Keyboard shortcuts");
    let room = (ui.ctx().content_rect().height() - 190.0).max(80.0);
    // With only a greatest height the dialog jumps as it opens.
    let list = ScrollArea::vertical()
        .max_height(room)
        .min_scrolled_height(room);
    list.show(ui, |ui| {
        Grid::new("keys").spacing([24.0, 5.0]).show(ui, |ui| {
            for (key, does) in keys {
                ui.label(RichText::new(key).monospace());
                ui.label(does);
                ui.end_row();
            }
        });
    });
}
