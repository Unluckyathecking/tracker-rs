//! Saving one file that holds the project and its video: what it means, and how far
//! it is.

use super::dialogs::{Dialog, modal};
use super::theme::{is_short, palette};
use super::widgets::main_button;
use crate::NAME;
use crate::model::{Desk, Request};
use eframe::egui::{Align, Context, Frame, Layout, Margin, Panel, ProgressBar, Ui};

/// Say who can be seen before the video goes anywhere.
pub fn ask(ctx: &Context, desk: &mut Desk, dialog: &mut Option<Dialog>) {
    let response = modal(ctx, |ui| {
        ui.heading("Save one file to hand in");
        ui.label(
            format!("This file holds your project and the whole video, so whoever gets it can open your work with {NAME}."),
        );
        ui.label(
            "They can also see and hear everyone in the video. A video from a phone can say where and when it was filmed too.",
        );
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let choose = main_button(ui, "Choose where to save").clicked();
            if choose {
                desk.request(Request::AskWhereToShare);
            }
            ui.button("Cancel").clicked() || choose
        })
        .inner
    });
    if response.inner || response.should_close() {
        *dialog = None;
    }
}

/// A strip at the bottom while a video is being copied. Everything else goes on.
pub fn progress(ui: &mut Ui, desk: &mut Desk) {
    let Some(copying) = desk.copying() else {
        return;
    };
    let frame = Frame::new()
        .fill(palette(ui).panel)
        .inner_margin(Margin::symmetric(12, if is_short(ui) { 2 } else { 6 }));
    Panel::bottom("copying").frame(frame).show(ui, |ui| {
        ui.horizontal(|ui| {
            if copying.is_stopping {
                ui.label("Stopping");
                return;
            }
            let percent = copying.percent;
            ui.label(format!("Saving your project and its video: {percent} %"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let stop = ui.button("Stop saving");
                if stop.on_hover_text("Nothing new is saved.").clicked() {
                    desk.stop_copying();
                }
                let done = f32::from(percent) / 100.0;
                ui.add(ProgressBar::new(done).desired_height(8.0));
            });
        });
    });
}
