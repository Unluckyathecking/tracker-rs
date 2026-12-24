//! Asking about a filming speed below that of the clip, with the way back to the box. Half
//! a number typed there makes every result wrong, but it can also be a time-lapse.

use crate::model::{Aim, Remark, Session};
use crate::ui::prompt::HINT;
use crate::ui::screen::Screen;
use crate::ui::theme::palette;
use eframe::egui::{Button, Color32, FontId, RichText, Ui};

const CHANGE: &str = "Change speed";

/// The question, while the words above the video can do without their hint. They cannot
/// while something else is being asked, or when something has gone wrong.
pub fn instead_of_hint(session: &Session, screen: &Screen) -> Option<String> {
    let is_free = match session.aim() {
        Aim::Length => screen.first_end.is_none() && session.line().is_none(),
        Aim::Object(_) => !session.is_looking() && !session.is_stuck() && !screen.is_blank(),
        _ => false,
    };
    let is_calm = session.is_settled() && session.trouble().is_none();
    let question = session.project().slower_than_clip();
    question.filter(|_| is_free && is_calm)
}

/// Whether the results begin with the question.
pub fn is_first(session: &Session, remarks: &[Remark]) -> bool {
    let question = session.project().slower_than_clip();
    question.is_some() && remarks.first().map(|first| &first.text) == question.as_ref()
}

/// The question in the place of a hint. It gets no higher than that, or the video would
/// move, so in a narrow window it can be only the first sentence.
pub fn ask(ui: &mut Ui, session: &Session, screen: &mut Screen, question: &str, hint: &str) {
    let ink = palette(ui).on_alert;
    let font = FontId::proportional(HINT);
    let button = 2.0 * ui.spacing().button_padding.x;
    let height = |text: &str, width: f32| {
        let painter = ui.painter();
        let text = painter.layout(text.into(), font.clone(), Color32::PLACEHOLDER, width);
        text.size().y
    };
    let width = ui.available_width();
    // One line is always there.
    let most = height(hint, width).max(height(CHANGE, width));
    let needed = height(&format!("{question}  {CHANGE}"), width - button);
    let first = question
        .find("? ")
        .map_or(question, |end| &question[..=end]);
    let told = if needed <= most { question } else { first };
    ui.scope(|ui| {
        // A row is as high as a button otherwise.
        ui.spacing_mut().interact_size.y = 0.0;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(told).size(HINT).color(ink));
            change(ui, session, screen);
        });
    });
}

/// Leads back to the box with the number chosen.
pub fn change(ui: &mut Ui, session: &Session, screen: &mut Screen) {
    let button = Button::new(RichText::new(CHANGE).size(HINT - 1.0)).small();
    let button = ui
        .add_enabled(session.is_settled(), button)
        .accessible_name("Change the filming speed");
    screen.wants_speed |= button.clicked();
}
