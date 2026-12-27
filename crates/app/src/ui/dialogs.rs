//! Questions and notes that take over the window for a moment.

use super::brought;
use super::theme::palette;
use super::times;
use super::toolbox::Toolbox;
use super::which_pictures;
use super::widgets::{command, main_button};
use crate::NAME;
use crate::model::{Desk, Leaving, LeftBehind, Request};
use eframe::egui::{
    Button, Context, Frame, Grid, Id, Modal, ModalResponse, RichText, ScrollArea, Ui, vec2,
};
use std::time::SystemTime;
use tracker_core::video::Offer;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    About,
    Keys,
    Tools,
    /// When the pictures were taken.
    Times,
    /// What came from a file of another program.
    Brought {
        details: bool,
    },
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
    } else if desk.wanted().is_some() {
        wanted(ctx, desk);
    } else if let Some(offer) = desk.pictures_offered().cloned() {
        which_pictures(ctx, desk, &offer);
    } else if !desk.offered().is_empty() {
        left_behind(ctx, desk);
    } else if let Some(Dialog::Brought { details }) = dialog {
        let report = desk.report().cloned();
        let response = report.map(|report| modal(ctx, |ui| brought::show(ui, &report, details)));
        // Another clip may have been opened over it.
        if response.is_none_or(|response| response.inner || response.should_close()) {
            *dialog = None;
        }
    } else if let Some(Dialog::Times) = dialog {
        let session = desk.session_mut();
        let response = session.map(|session| modal(ctx, |ui| times::ask(ui, session)));
        if response.is_none_or(|response| response.inner || response.should_close()) {
            times::forget(ctx);
            *dialog = None;
        }
    } else if let Some(shown) = *dialog {
        let response = modal(ctx, |ui| {
            let mut is_done = false;
            match shown {
                Dialog::About => about(ui),
                Dialog::Keys => keys(ui),
                Dialog::Brought { .. } | Dialog::Times => {}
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

fn modal<R>(ctx: &Context, content: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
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
    let lost = desk.leaves_behind().map_or_else(
        || format!("If you {verb} now, what you have done since you last saved is lost."),
        str::to_owned,
    );
    let refused = desk.problem.clone();
    let response = modal(ctx, |ui| {
        ui.heading("Save your work first?");
        if let Some(why) = refused {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        ui.label(lost);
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
    // Nobody keeps a copy of a table.
    let rest = match (desk.is_saving_work(), desk.keeps_copies) {
        (false, _) => "",
        (true, true) => {
            " Work that was not saved is then offered the next time the program starts."
        }
        (true, false) => " Work that was not saved is then lost.",
    };
    let response = modal(ctx, |ui| {
        ui.heading("Still saving");
        ui.label(format!(
            "{then} as soon as your file is written. If you do not wait, the file may be missing or out of date.{rest}"
        ));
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

fn which_pictures(ctx: &Context, desk: &mut Desk, offer: &Offer) {
    let response = modal(ctx, |ui| which_pictures::show(ui, desk, offer));
    if response.inner || response.should_close() {
        desk.refuse_pictures();
    }
}

fn missing(ctx: &Context, desk: &mut Desk) {
    let Some(waiting) = desk.missing() else {
        return;
    };
    let name = waiting.project.clip.name.clone();
    let why = waiting.why.clone();
    let has_pictures = waiting.project.pictures.is_some();
    let has_some = waiting.some_at.is_some();
    let (found, kept) = match waiting.file {
        Some(_) => ("which is not beside it", "Nothing else is lost.".into()),
        None => (
            "and only its name was kept",
            format!(
                "Your points are still there. If the video was inside a project from {}, choose \
                 that project.",
                brought::programs()
            ),
        ),
    };
    let response = modal(ctx, |ui| {
        ui.heading(if has_pictures {
            "Where are the pictures?"
        } else {
            "Where is the video?"
        });
        if let Some(why) = why {
            ui.label(why);
        }
        ui.label(if has_pictures {
            format!(
                "This project uses numbered pictures. The first is “{name}”. Find any one of them to carry on. Your points are still there."
            )
        } else {
            format!("This project uses “{name}”, {found}. Find it to carry on. {kept}")
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let find = if has_pictures {
                "Find a picture"
            } else {
                "Find the video"
            };
            if main_button(ui, find).clicked() {
                desk.request(Request::AskForVideo);
            }
            if has_some {
                let without = ui.button("Open without them");
                let what = "The places of the missing pictures stay empty";
                if without.on_hover_text(what).clicked() {
                    desk.open_without_missing();
                }
            }
            ui.button("Cancel").clicked()
        })
        .inner
    });
    if response.inner || response.should_close() {
        desk.forget_missing();
    }
}

/// The same for a file of another program.
fn wanted(ctx: &Context, desk: &mut Desk) {
    let Some(waiting) = desk.wanted().cloned() else {
        return;
    };
    let response = modal(ctx, |ui| {
        ui.heading("Where is the video?");
        if let Some(why) = &waiting.why {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        ui.label(&waiting.which);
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

/// Work that was not saved when the program stopped without warning.
fn left_behind(ctx: &Context, desk: &mut Desk) {
    let now = SystemTime::now();
    let offered = desk.offered().to_vec();
    let refused = desk.problem.clone();
    let response = modal(ctx, |ui| {
        ui.heading("Recover unsaved work?");
        if let Some(why) = refused {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        ui.label("This may not have been saved.");
        let room = (ui.ctx().content_rect().height() - 230.0).max(80.0);
        ScrollArea::vertical().max_height(room).show(ui, |ui| {
            for one in &offered {
                ui.add_space(8.0);
                ui.push_id(one.id, |ui| offer(ui, desk, one, now));
            }
        });
        ui.add_space(8.0);
        ui.label(
            "What you leave now is offered again the next time the program starts. Anyone who uses this login can see it.",
        );
        ui.button("Not now").clicked()
    });
    if response.inner || response.should_close() {
        desk.recover_later();
    }
}

fn offer(ui: &mut Ui, desk: &mut Desk, one: &LeftBehind, now: SystemTime) {
    ui.label(one.title(now));
    if let Err(unreadable) = &one.work {
        ui.label(&unreadable.why);
    }
    // Asked twice, as it cannot be undone.
    let sure = ui.scope_id().with("sure");
    if ui.data(|data| data.get_temp(sure)).unwrap_or(false) {
        // The keyboard stays with the id of a button. With ids of their own, a second
        // Enter does no harm.
        ui.push_id("sure", |ui| are_you_sure(ui, desk, one.id, sure));
        return;
    }
    ui.horizontal(|ui| {
        if one.work.is_ok() && main_button(ui, "Recover").clicked() {
            desk.recover(one.id);
        }
        let may_discard = one.work.as_ref().err().is_none_or(|why| why.for_good);
        if may_discard && ui.button("Discard").clicked() {
            ui.data_mut(|data| data.insert_temp(sure, true));
        }
    });
}

fn are_you_sure(ui: &mut Ui, desk: &mut Desk, id: u64, sure: Id) {
    ui.horizontal(|ui| {
        // Covers the buttons that were here, so that a second click does no harm.
        let keep = Button::new("Keep it").min_size(vec2(180.0, 0.0));
        if ui.add(keep).clicked() {
            ui.data_mut(|data| data.insert_temp(sure, false));
        }
        if ui.button("Discard for good").clicked() {
            desk.discard(id);
        }
    });
}

/// What a careful user should know.
const LIMITS: [&str; 5] = [
    "One camera sees one flat sheet of space. Something 10 % nearer the camera than your known length reads about 10 % too large.",
    "The camera must not move or zoom while filming.",
    "Phone cameras read the picture row by row, so very fast motion is slightly stretched or squeezed.",
    "The uncertainties come from placing the points, the fit and marking the line. They cannot know of a wrong length or a tilted camera.",
    "If the program stops without warning, it offers your unsaved work the next time it starts. Some school computers delete that work when you sign out, so save it to a file to be safe.",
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
    let command = command(ui);
    let keys = [
        ("Space".to_owned(), "Play or pause"),
        ("← →".into(), "One step back or on, usually one frame"),
        ("Shift ← →".into(), "Ten steps back or on"),
        (
            "Page Up, Page Down".into(),
            "One step back or on, also while marking",
        ),
        ("Home, End".into(), "Start or end of the part used"),
        ("Tab".into(), "Next button, handle, video or graph"),
        ("Arrows, Enter".into(), "Aim and click on the video"),
        ("Arrows".into(), "Marking by hand: move the last point"),
        ("Backspace".into(), "Marking by hand: go back a point"),
        ("Enter".into(), "Marking by hand: skip this frame"),
        ("Delete".into(), "Delete the point in this frame"),
        ("Shift ↑ ↓".into(), "Data table: choose more rows"),
        (
            format!("{command} ↑ ↓, Space"),
            "Data table: choose single rows",
        ),
        ("Esc".into(), "Stop tracking, or put a tool away"),
        ("O".into(), "See the original of a changed picture"),
        ("+ −".into(), "Over the video: larger or smaller picture"),
        ("0".into(), "Over the video: the whole picture"),
        ("Alt ← → ↑ ↓".into(), "Move the enlarged picture"),
        (format!("{command} G"), "Go to a frame or a time"),
        (
            "+ − 0".into(),
            "Over the graph: closer, further, all points",
        ),
        (format!("{command} arrows"), "Move the graph"),
        (format!("{command} T"), "Find a tool"),
        (format!("{command} O"), "Open"),
        (format!("{command} S"), "Save the project"),
        (format!("{command} Z"), "Undo"),
        (format!("{command} Shift Z"), "Redo"),
        (format!("{command} + −"), "Larger or smaller window"),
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
