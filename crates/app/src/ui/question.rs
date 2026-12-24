//! What the strip says while tracking waits for an answer, and the other answers there are.

use super::prompt::{by_hand, ways};
use super::screen::Screen;
use crate::model::{Aim, Session, Step};
use eframe::egui::Ui;
use tracker_core::follow::TAKEN_BACK;

/// What can be done once the object was lost at once.
const AFTER_LOSS: &str = "\"Mark by hand\" puts it back. If the circle is wrong, click the \
     object, or draw a circle round it to track that.";

/// What tracking has to know first. While a circle is on show the words are short, or
/// they would move the video from under the pointer.
pub fn words(session: &Session, screen: &Screen) -> (String, String) {
    let own = |title: &str, hint: &str| (title.to_owned(), hint.to_owned());
    let how = "Press on its middle and drag to its edge.";
    match session.offered() {
        Some(_) if session.has_other_outlines() => {
            let hint = if session.is_chosen() {
                "Click in it, or press Enter."
            } else {
                "Click in it, or use the arrows."
            };
            own("Which circle is the object?", hint)
        }
        Some(_) => own("Is this the object?", "Click in the circle if so."),
        None if screen.first_end.is_some() => own(
            "Click the edge of the object.",
            "The circle should hold the whole object.",
        ),
        None if session.was_lost_at_once() => own(
            "Mark the object by hand in each frame instead.",
            &format!("{TAKEN_BACK} {AFTER_LOSS}"),
        ),
        None => own(
            "Draw a circle round the object.",
            &format!("{how} Or click its middle and then its edge."),
        ),
    }
}

/// Other answers than a click on the video. Laid out from the right.
pub fn controls(ui: &mut Ui, session: &mut Session) {
    if session.is_done(Step::Object) && ui.button("Done").clicked() {
        session.use_tool(None);
        return;
    }
    if session.aim() == Aim::Circle {
        ways(ui, session);
        return;
    }
    by_hand(ui, session);
    let hint =
        "Draw a circle round the object yourself. A drag from its middle to its edge does so too.";
    if ui.button("Draw it").on_hover_text(hint).clicked() {
        session.draw_outline();
    }
    let hint = "Show another circle that it may be. The arrow keys do so too.";
    if session.has_other_outlines() && ui.button("Next circle").on_hover_text(hint).clicked() {
        session.show_other_outline(true);
    }
}
