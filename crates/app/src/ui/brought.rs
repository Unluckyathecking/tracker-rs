//! What became of a file that another program made.

use super::theme::palette;
use super::widgets::main_button;
use crate::model::{Report, in_short};
use eframe::egui::{RichText, ScrollArea, Ui};
use tracker_core::import::FORMATS;

/// How many of one kind to tell at first.
const FEW: usize = 8;

/// The programs whose files can be opened, for a sentence.
pub fn programs() -> String {
    let names: Vec<&str> = FORMATS.iter().map(|format| format.program).collect();
    names.join(" or ")
}

/// Whether the user is done with it. `details` is whether to tell all.
pub fn show(ui: &mut Ui, report: &Report, details: &mut bool) -> bool {
    ui.heading(format!("What came from {}", report.file));
    let room = (ui.ctx().content_rect().height() - 170.0).max(80.0);
    // Each has its own place in the list.
    ui.push_id(*details, |ui| {
        // With only a greatest height the dialog jumps as it opens.
        let list = ScrollArea::vertical()
            .max_height(room)
            .min_scrolled_height(room);
        list.show(ui, |ui| tell(ui, report, *details));
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let is_done = main_button(ui, "Close").clicked();
        let other = if *details {
            "Show less"
        } else {
            "Show details"
        };
        if ui.button(other).clicked() {
            *details = !*details;
        }
        is_done
    })
    .inner
}

fn tell(ui: &mut Ui, report: &Report, details: bool) {
    ui.label(report.summary());
    if details {
        part(ui, "What came across", &report.brought, true);
    }
    let before = "Before you trust the numbers";
    part(ui, before, &report.warnings, details);
    part(ui, "What did not come across", &report.left_out, details);
    ui.add_space(6.0);
    let beside = if report.has_video {
        " with its video beside it"
    } else {
        ""
    };
    ui.label(format!(
        "Save it to keep it. That makes a new project{beside}, and leaves {} as it is.",
        report.file
    ));
}

fn part(ui: &mut Ui, heading: &str, lines: &[String], details: bool) {
    if lines.is_empty() {
        return;
    }
    ui.add_space(6.0);
    ui.label(RichText::new(heading).color(palette(ui).accent));
    let shown = if details { lines.len() } else { FEW };
    for line in lines.iter().take(shown) {
        let line = if details { line } else { in_short(line) };
        ui.label(format!("• {line}"));
    }
    if let more @ 1.. = lines.len().saturating_sub(shown) {
        ui.label(format!("• and {more} more"));
    }
}
