//! From a measuring tool to the graph.

use crate::model::{Session, Step};
use eframe::egui::Ui;

/// A button that draws a column of the tool in hand and puts the tool away, as its
/// panel is where the graph goes.
pub fn draw_button(ui: &mut Ui, session: &mut Session, column: &str) {
    let is_there = session.column_names().iter().any(|name| name == column);
    if session.step() != Step::Graph || !is_there {
        return;
    }
    if ui.button(format!("Draw {column} on the graph")).clicked() {
        session.draw_column(column);
        session.put_away();
    }
}
