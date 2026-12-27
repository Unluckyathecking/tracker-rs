//! What the strip says while tracking waits for an answer, and the other answers there are.

use super::prompt::{HINT, TITLE, by_hand, in_one, named, ways};
use super::screen::Screen;
use crate::model::{Aim, Session, Step};
use eframe::egui::{Color32, FontId, TextStyle, Ui, Vec2};
use tracker_core::follow::TAKEN_BACK;

/// What can be done once the object was lost at once.
const AFTER_LOSS: &str = "\"Mark by hand\" puts it back. If the outline is wrong, click the \
     object, or draw a circle round it to track that.";

const WHICH: &str = "Which circle is the object?";
const IS_IT: &str = "Is this the object?";
/// What to do if it is another object matters as much as how to say yes.
const ONE: &str = "If so, click in it. If not, drag from the object's middle to its edge.";
const TWO: &str = "Click in it. If neither, drag from the object's middle to its edge.";
const MORE: &str = "Click in it. If none, drag from the object's middle to its edge.";

const DRAG: &str = "Drag from the object's middle to its edge. Or click its middle, then its edge.";
/// The same as with a circle for somebody who got here with the keyboard.
const BY_KEY: &str = "If so, press Enter. If not, choose Draw it.";
const CHOOSE_BY_KEY: &str = "Arrow keys show each, Enter takes it. If none, choose Draw it.";
const CHOSEN_BY_KEY: &str = "If so, press Enter. Arrow keys show another. If none, choose Draw it.";
const DRAW_BY_KEY: &str = "Arrow keys move the cross. Press Enter on its middle, then on its edge.";
/// After a drag in the enlarged picture, which does nothing.
const ONLY_CLICKS: &str = "The enlarged part is only for clicks. To draw a circle, choose Draw it.";

pub const BY_HAND: &str = "Mark by hand";
const DRAW: &str = "Draw it";
const NEXT: &str = "Next circle";

/// In a window narrower than this, the words do not fit beside the buttons.
const NARROW: f32 = 900.0;

pub fn is_narrow(ui: &Ui) -> bool {
    ui.ctx().content_rect().width() < NARROW
}

/// Whether the video has to stay where it is: a click there is being answered, or is the
/// first of two.
pub fn keeps_still(session: &Session) -> bool {
    session.is_looking() || session.aim() == Aim::Outline || session.is_drawing()
}

/// How high the strip has to be. It has room for any question before one is asked, and
/// gets no lower until it is answered, or the video would move from under the pointer.
pub fn height(ui: &Ui, session: &Session, screen: &Screen) -> f32 {
    let before = if keeps_still(session) {
        screen.strip
    } else {
        0.0
    };
    if !is_narrow(ui) {
        return before;
    }
    let (spacing, all) = (ui.spacing(), ui.available_width());
    let around = 2.0 * spacing.button_padding.x + spacing.item_spacing.x;
    let font = TextStyle::Button.resolve(ui.style());
    let done = session.is_done(Step::Object).then_some("Done");
    let names = [BY_HAND, DRAW, NEXT].into_iter().chain(done);
    let buttons: f32 = names
        .map(|name| size(ui, name, font.clone(), all).x + around)
        .sum();
    // Rounding must not make it one line less here.
    let left = all - buttons - 2.0;
    let title = named(session, WHICH);
    let title = size(ui, &title, FontId::proportional(TITLE), left).y;
    let hints = [ONE, TWO, DRAG].map(|hint| size(ui, hint, FontId::proportional(HINT), all).y);
    let words = title.max(spacing.interact_size.y) + 1.0 + hints.into_iter().fold(0.0, f32::max);
    words.max(before)
}

fn size(ui: &Ui, text: &str, font: FontId, width: f32) -> Vec2 {
    let painter = ui.painter();
    let laid_out = painter.layout(text.into(), font, Color32::PLACEHOLDER, width);
    laid_out.size()
}

/// What tracking has to know first.
pub fn words(session: &Session, screen: &Screen) -> (String, String) {
    let own = |title: &str, hint: &str| (title.to_owned(), hint.to_owned());
    let draw = if screen.cross.is_some() {
        DRAW_BY_KEY
    } else {
        DRAG
    };
    match session.offered() {
        // Moving the pointer takes the cross away.
        Some(_) if screen.cross.is_some() && !session.is_chosen() => own(WHICH, CHOOSE_BY_KEY),
        Some(_) if screen.cross.is_some() && session.has_other_outlines() => {
            own(IS_IT, CHOSEN_BY_KEY)
        }
        Some(_) if screen.cross.is_some() => own(IS_IT, BY_KEY),
        Some(_) if screen.pointing.has_missed(session) => {
            own(if session.is_chosen() { IS_IT } else { WHICH }, ONLY_CLICKS)
        }
        // Once the user has turned to one of several, only that one is asked about.
        Some(_) if session.is_chosen() => own(IS_IT, ONE),
        Some(_) if session.other_outlines().count() == 1 => own(WHICH, TWO),
        Some(_) => own(WHICH, MORE),
        None if screen.first_end.is_some() && screen.cross.is_some() => own(
            "Now the edge of the object.",
            "Arrow keys move the cross, Enter sets the edge.",
        ),
        None if screen.first_end.is_some() => own(
            "Click the edge of the object.",
            "The circle should hold the whole object.",
        ),
        None if session.was_lost_at_once() => own(
            "Mark the object by hand in each frame instead.",
            &in_one([
                TAKEN_BACK,
                AFTER_LOSS,
                session.if_blurred().unwrap_or_default(),
            ]),
        ),
        // There was a click, and no circle came of it.
        None if session.asked_at().is_some() => own("No clear edge found here.", draw),
        None => own("Draw a circle round the object.", draw),
    }
}

/// The question for a screen reader, as one text. It is read again when it changes, so it
/// says which circle is on show: the words that are seen are the same for each.
pub fn aloud(session: &Session, (title, hint): &(String, String)) -> String {
    match session.which_chosen() {
        Some((n, all)) => format!("{title} Circle {n} of {all}. {hint}"),
        None => format!("{title} {hint}"),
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
    if ui.button(DRAW).on_hover_text(hint).clicked() {
        session.draw_outline();
    }
    let hint = "Show another circle that it may be. The arrow keys do so too.";
    if session.has_other_outlines() && ui.button(NEXT).on_hover_text(hint).clicked() {
        session.show_other_outline(true);
    }
}
