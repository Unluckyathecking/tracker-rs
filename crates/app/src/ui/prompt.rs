//! The strip that says what to do next, with the controls for it.

mod controls;
mod length;
mod words;

pub use controls::{by_hand, ways};
pub use length::select_all;
pub use words::{in_one, named};

use super::asking::is_about;
use super::is_marking;
use super::plugin::CallBack;
use super::question;
use super::remarks::Headline;
use super::screen::Screen;
use super::theme::{BIG_BUTTON, is_short, is_small, palette};
use super::toolbox::Toolbox;
use super::widgets::{fits, main_button};
use crate::model::{Aim, Desk, Session};
use controls::controls;
use eframe::egui::{
    Align, Button, Color32, FontId, Frame, Layout, Margin, Panel, Response, RichText, Stroke, Ui,
    accesskit::Live, vec2,
};
use length::length;
use words::words;

/// Sizes of the words.
pub const TITLE: f32 = 16.5;
pub const HINT: f32 = 13.0;
const SMALL_TITLE: f32 = 14.5;

/// The width of all that belongs to the box for the length.
const LENGTH_BOX: f32 = 386.0;

/// With less room beside the buttons or a box than this, words are no use there.
const LEAST_WORDS: f32 = 150.0;

/// The most width that the buttons take while an object is marked by hand.
const MARKING: f32 = 370.0;

/// And with a button that leads back to a tool, whatever that says before and after a click.
const CALLING: f32 = 100.0;

/// Beside those the words need this much, or they go below.
const MARKING_WORDS: f32 = 200.0;

pub fn show(ui: &mut Ui, desk: &mut Desk, screen: &mut Screen, tools: &Toolbox) {
    let p = palette(ui);
    let of_tool = desk.session().and_then(|session| tools.words(session));
    let call_back = desk.session().and_then(|session| tools.calls_back(session));
    let short = is_short(ui);
    let waits = desk.session().is_some_and(|s| s.aim() == Aim::Nothing);
    // Nothing has to be done now, so the words can stand back.
    let in_a_line = short && waits && desk.problem.is_none();
    let settled = desk
        .session()
        .filter(|session| in_a_line && session.is_settled());
    let remarks = settled.map_or(Vec::new(), Session::remarks);
    let warns = remarks.first().is_some_and(|first| first.is_warning);
    let has_stopped = |s: &Session| s.has_stopped() && s.in_hand().is_none();
    let stopped = desk.session().is_some_and(has_stopped);
    let lost = desk.session().is_some_and(Session::was_lost_at_once);
    let alert = desk.problem.is_some() || stopped || warns || lost;
    screen.headline = None;
    let fill = if alert { p.alert } else { p.card };
    let (margin, height): (i8, f32) = match (in_a_line, short) {
        (true, _) => (2, 23.0),
        (_, true) => (4, 40.0),
        _ => (7, 40.0),
    };
    let frame = Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(14, margin))
        .stroke(Stroke::new(1.0, p.line));
    let (ink, weak) = if alert {
        (p.on_alert, p.on_alert)
    } else {
        (p.ink, p.weak)
    };
    Panel::top("next step").frame(frame).show(ui, |ui| {
        let has_no_problem = desk.problem.is_none();
        let asks = desk.session().filter(|s| has_no_problem && is_about(s));
        // The click that takes the length is about the object, and the video must not move
        // after it either.
        let is_next = |s: &&Session| is_about(s) || s.takes_length_by_click();
        let next = desk.session().filter(|s| has_no_problem && is_next(s));
        let least = next.map_or(0.0, |session| question::height(ui, session, screen));
        let keeps_still = asks.is_none_or(question::keeps_still);
        let is_stacked = asks.is_some() && question::is_narrow(ui);
        // The video may not move from under the next click, whatever the words are then.
        let marks = has_no_problem && !stopped && desk.session().is_some_and(is_marking);
        let calling = if call_back.is_some() { CALLING } else { 0.0 };
        let beside = ui.available_width() - MARKING - calling;
        let marks_below = marks && (is_small(ui) || beside < MARKING_WORDS);
        let height = match marks && !marks_below {
            true => height.max(marking_height(ui, beside, TITLE)),
            false => height,
        };
        let least = match marks_below {
            true => BIG_BUTTON.y + 1.0 + marking_height(ui, ui.available_width(), SMALL_TITLE),
            false => least,
        };
        ui.set_min_height(height.max(least));
        if desk.problem.is_none()
            && let Some(session) = desk.session_mut()
            && session.aim() == Aim::Length
            && session.line().is_some()
            && screen.first_end.is_none()
        {
            // Beside the box the words would have less than the width of a hand.
            let is_beside = ui.available_width() > LENGTH_BOX + LEAST_WORDS;
            if !is_beside {
                say_small(ui, words(session, screen), p.ink, p.weak);
            }
            let done = ui.horizontal(|ui| {
                if !is_beside {
                    return length(ui, session, screen);
                }
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width() - LENGTH_BOX);
                    say(ui, words(session, screen), p.ink, p.weak);
                });
                ui.add_space(16.0);
                length(ui, session, screen)
            });
            if let Err(why) = done.inner {
                desk.problem = Some(why);
            }
            screen.strip = ui.min_rect().height();
            return;
        }
        // Not all the height there is, or the strip would stay as high as it ever was.
        let mut room = vec2(ui.available_width(), height);
        // Beside the buttons the words would be broken into many lines.
        let says_below = marks_below
            || is_small(ui)
                && (stopped || !is_stacked)
                && desk.problem.is_none()
                && desk
                    .session()
                    .is_some_and(|s| matches!(s.aim(), Aim::Object(_)));
        if is_stacked || says_below {
            // "Done" is higher than the others and comes with the first point.
            room.y = match marks {
                true => BIG_BUTTON.y,
                false => ui.spacing().interact_size.y,
            };
            ui.spacing_mut().item_spacing.y = 1.0;
        }
        let open = screen.detail == Some(true);
        let mut goes_below = false;
        let session_has_tool = of_tool.is_some();
        let mut below = String::new();
        let mut all_below = None;
        ui.allocate_ui_with_layout(room, Layout::right_to_left(Align::Center), |ui| {
            let mut aloud = None;
            let mut words = if let Some(problem) = &desk.problem {
                let problem = problem.clone();
                let stuck = desk.session_mut().filter(|session| session.is_stuck());
                let is_seen = if let Some(session) = stuck {
                    by_hand(ui, session) | ui.button("OK").clicked()
                } else {
                    main_button(ui, "OK").clicked()
                };
                if is_seen {
                    desk.problem = None;
                }
                (problem, String::new())
            } else if let Some(session) = desk.session_mut() {
                if let Some((key, button)) = call_back {
                    back_to(ui, session, key, button, in_a_line);
                }
                controls(ui, session);
                let words = of_tool.unwrap_or_else(|| words(session, screen));
                let is_question = matches!(session.aim(), Aim::Outline | Aim::Circle);
                aloud = is_question.then(|| question::aloud(session, &words));
                words
            } else {
                return;
            };
            let is_narrow = ui.available_width() < LEAST_WORDS;
            if says_below || waits && is_narrow && !in_a_line {
                all_below = Some(words);
                return;
            }
            if is_stacked {
                below = std::mem::take(&mut words.1);
            }
            // What warns gets a line of its own where the buttons leave no room for it.
            let is_crowded = is_small(ui) || is_narrow;
            goes_below = is_crowded && !remarks.is_empty();
            if goes_below {
                // The words of a tool are what to do with it.
                if session_has_tool {
                    let side = Layout::left_to_right(Align::Center);
                    ui.with_layout(side, |ui| say_in_a_line(ui, words, ink, weak));
                }
            } else if let Some(headline) = Headline::new(ui, &remarks, open) {
                // It would take room from the graph anywhere else.
                let side = Layout::left_to_right(Align::Center);
                ui.with_layout(side, |ui| headline.show(ui));
                screen.headline = Some(headline);
            } else if in_a_line {
                let side = Layout::left_to_right(Align::Center);
                ui.with_layout(side, |ui| say_in_a_line(ui, words, ink, weak));
            } else {
                let side = Layout::top_down(Align::Min);
                let said = ui.with_layout(side, |ui| say(ui, words, ink, weak));
                if let Some(aloud) = aloud {
                    read_out(&said.inner, aloud);
                }
            }
        });
        if let Some(words) = all_below {
            say_small(ui, words, ink, weak);
        }
        if goes_below && let Some(headline) = Headline::new(ui, &remarks, open) {
            ui.spacing_mut().item_spacing.y = 1.0;
            headline.show(ui);
            screen.headline = Some(headline);
        }
        if !below.is_empty() {
            ui.label(RichText::new(below).size(HINT).color(weak));
        }
        if !keeps_still {
            screen.strip = ui.min_rect().height();
        }
    });
}

/// A tool that waits comes first, as it is what the user set out to do.
fn back_to(ui: &mut Ui, session: &mut Session, key: &'static str, back: CallBack, low: bool) {
    let button = if back.is_next && low {
        let p = palette(ui);
        let name = RichText::new(back.name).color(p.on_accent);
        ui.add(Button::new(name).fill(p.accent))
    } else if back.is_next {
        main_button(ui, back.name)
    } else {
        ui.button(back.name)
    };
    if button.on_hover_text(back.hint).clicked() {
        session.pick_up(key);
    }
}

/// Returns the title.
fn say(ui: &mut Ui, (title, hint): (String, String), ink: Color32, weak: Color32) -> Response {
    ui.spacing_mut().item_spacing.y = 1.0;
    let title = ui.label(RichText::new(title).size(TITLE).color(ink));
    if !hint.is_empty() {
        ui.label(RichText::new(hint).size(HINT).color(weak));
    }
    title
}

/// The height of the longest of the words while an object is marked, on this much width.
fn marking_height(ui: &Ui, width: f32, title: f32) -> f32 {
    let high = |text: String, size: f32| {
        let font = FontId::proportional(size);
        let text = ui.painter().layout(text, font, Color32::PLACEHOLDER, width);
        text.size().y.ceil()
    };
    let all = words::while_marking().into_iter();
    all.map(|(first, hint)| high(first, title) + 1.0 + high(hint, HINT))
        .fold(0.0, f32::max)
}

/// Over the whole width of a small window.
fn say_small(ui: &mut Ui, (title, hint): (String, String), ink: Color32, weak: Color32) {
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.label(RichText::new(title).size(SMALL_TITLE).color(ink));
    if !hint.is_empty() {
        ui.label(RichText::new(hint).size(HINT).color(weak));
    }
}

/// Have a screen reader read this for a title, now and whenever it changes.
fn read_out(title: &Response, aloud: String) {
    title.ctx.accesskit_node_builder(title.id, |node| {
        node.set_value(aloud);
        node.set_live(Live::Polite);
    });
}

fn say_in_a_line(ui: &mut Ui, (title, hint): (String, String), ink: Color32, weak: Color32) {
    // Buttons beside it would be drawn over the rest of it.
    if !fits(ui, &title, FontId::proportional(15.0), ui.available_width()) {
        return;
    }
    ui.label(RichText::new(title).size(15.0).color(ink));
    // Half a sentence would only puzzle, and the graph is clear without it.
    if fits(ui, &hint, FontId::proportional(HINT), ui.available_width()) {
        ui.label(RichText::new(hint).size(HINT).color(weak));
    }
}
