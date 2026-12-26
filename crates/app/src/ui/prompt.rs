//! The strip that says what to do next, with the controls for it.

use super::asking::is_about;
use super::distance;
use super::objects::short_name;
use super::question;
use super::remarks::Headline;
use super::screen::Screen;
use super::theme::{is_short, palette};
use super::toolbox::Toolbox;
use super::units;
use super::widgets::{fits, main_button, main_button_if};
use crate::model::{Aim, Desk, Session, Step, Tool, Trouble, advice};
use eframe::egui::{
    Align, Button, Color32, DragValue, FontId, Frame, Id, Key, Layout, Margin, Panel, Response,
    RichText, Stroke, StrokeKind, TextEdit, Ui, accesskit::Live, text::CCursorRange, vec2,
};

/// Sizes of the words.
pub const TITLE: f32 = 16.5;
pub const HINT: f32 = 13.0;

/// The width of all that belongs to the box for the length.
const LENGTH_BOX: f32 = 386.0;

pub fn show(ui: &mut Ui, desk: &mut Desk, screen: &mut Screen, tools: &Toolbox) {
    let p = palette(ui);
    let of_tool = desk.session().and_then(|session| tools.words(session));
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
        ui.set_min_height(height.max(least));
        if desk.problem.is_none()
            && let Some(session) = desk.session_mut()
            && session.aim() == Aim::Length
            && session.line().is_some()
            && screen.first_end.is_none()
        {
            let done = ui.horizontal(|ui| {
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
        if is_stacked {
            room.y = ui.spacing().interact_size.y;
            ui.spacing_mut().item_spacing.y = 1.0;
        }
        let mut below = String::new();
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
                controls(ui, session);
                let words = of_tool.unwrap_or_else(|| words(session, screen));
                let is_question = matches!(session.aim(), Aim::Outline | Aim::Circle);
                aloud = is_question.then(|| question::aloud(session, &words));
                words
            } else {
                return;
            };
            if is_stacked {
                below = std::mem::take(&mut words.1);
            }
            let open = screen.detail == Some(true);
            if let Some(headline) = Headline::new(ui, &remarks, open) {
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
        if !below.is_empty() {
            ui.label(RichText::new(below).size(HINT).color(weak));
        }
        if !keeps_still {
            screen.strip = ui.min_rect().height();
        }
    });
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

/// Have a screen reader read this for a title, now and whenever it changes.
fn read_out(title: &Response, aloud: String) {
    title.ctx.accesskit_node_builder(title.id, |node| {
        node.set_value(aloud);
        node.set_live(Live::Polite);
    });
}

fn say_in_a_line(ui: &mut Ui, (title, hint): (String, String), ink: Color32, weak: Color32) {
    ui.label(RichText::new(title).size(15.0).color(ink));
    // Half a sentence would only puzzle, and the graph is clear without it.
    if fits(ui, &hint, FontId::proportional(HINT), ui.available_width()) {
        ui.label(RichText::new(hint).size(HINT).color(weak));
    }
}

/// What to do now, naming the object if there are several.
fn words(session: &Session, screen: &Screen) -> (String, String) {
    let (title, hint) = plain_words(session, screen);
    (named(session, &title), hint)
}

/// These words with the name of the object, if there are several.
pub fn named(session: &Session, title: &str) -> String {
    if !session.has_several() {
        return title.to_owned();
    }
    naming(title, &short_name(&session.chosen_object().name))
}

fn naming(title: &str, name: &str) -> String {
    if let Some(rest) = title.strip_prefix("Tracking") {
        return format!("Tracking {name}{rest}");
    }
    if title == HAS_POINT {
        return format!("{name} has its point in this frame.");
    }
    title.replace("the object", name)
}

const HAS_POINT: &str = "This frame has its point.";

/// What to do now, and a few words of help with it.
fn plain_words(session: &Session, screen: &Screen) -> (String, String) {
    let own = |title: &str, hint: &str| (title.to_owned(), hint.to_owned());
    if session.is_following() {
        let points = so_far(session.points_used());
        return (
            "Tracking".into(),
            format!("{points} The graph grows as they come in."),
        );
    }
    if session.aim() == Aim::Length
        && screen.first_end.is_none()
        && let Some((title, hint)) = session.carried()
    {
        return own(title, hint);
    }
    match (session.aim(), session.trouble()) {
        (Aim::Length, _) if screen.first_end.is_some() => {
            own("Click the other end.", "Or drag from one end to the other.")
        }
        (Aim::Length, _) if session.drops_marks() => own(
            "How long is it really?",
            "The marks on the old line go with it. They no longer correct the picture.",
        ),
        (Aim::Length, _) if session.takes_length_by_click() => own(
            "How long is it really?",
            "Type the length, then click the object.",
        ),
        (Aim::Length, _) if session.is_drafting() => {
            own("How long is it really?", "Type the length and press Enter.")
        }
        (Aim::Length, _) if session.line().is_some() => match session.same_number() {
            Some((before, now)) => (
                format!("{before} becomes {now}. Is that right?"),
                if session.can_go_to(Step::Graph) {
                    "Use the graph's menu to see other units.".into()
                } else {
                    String::new()
                },
            ),
            None => own(
                "How long is it really?",
                "To draw a new line, start away from this one.",
            ),
        },
        (Aim::Length, _) if session.clip.sample => own(
            "Drag along the 1 m rule, from one end to the other.",
            "In your own clip, use anything whose length you know.",
        ),
        (Aim::Length, _) => own(
            "Drag along something whose length you know.",
            "Best is something long, as far from the camera as the motion is.",
        ),
        (Aim::Object(_), _) if !session.is_in_part(session.frame()) => own(
            "This frame is outside the part you use.",
            "Click to go to the nearest frame in it, or move its ends on the tape.",
        ),
        (Aim::Object(_), _) if screen.is_blank() => own(
            "This frame has no picture.",
            "Go on to the next one. The graph does not need every frame.",
        ),
        (Aim::Outline | Aim::Circle, _) => question::words(session, screen),
        (Aim::Object(Tool::Follow), _) if session.is_looking() => {
            own("Looking at what you clicked.", "")
        }
        (Aim::Object(_), Some(trouble)) if session.tool().is_none() => stopped(session, trouble),
        (Aim::Object(Tool::Mark), _) => marking(session),
        (Aim::Object(Tool::Follow), _) if session.is_stuck() => {
            own("Click the object to track it.", STUCK)
        }
        (Aim::Object(Tool::Follow), _) if session.is_done(Step::Object) => own(
            "Click the object to track it from this frame on.",
            "Points before this frame are kept.",
        ),
        (Aim::Object(Tool::Follow), _) => own(
            "Click the object to track it.",
            "Wrong circle? Drag from the object's middle to its edge.",
        ),
        (Aim::Nothing | Aim::InHand, _) => {
            own("Here is your graph.", "Click a point to see that moment.")
        }
    }
}

/// Why marking by hand is now the button to press.
const STUCK: &str = "That click found no more points. Mark the rest by hand.";

fn marking(session: &Session) -> (String, String) {
    let marks = &session.object().marks;
    let points = session.points_used();
    let (title, hint) = if points == 0 {
        (
            "Click the middle of the object.",
            "Each click puts a point and moves on to the next frame to mark.".into(),
        )
    } else if marks.contains_key(&session.frame()) {
        (
            HAS_POINT,
            "Click to put it again, or move it with the arrow keys.".into(),
        )
    } else {
        let points = so_far(points);
        (
            "Click where the object is now.",
            format!("{points} Arrow keys move the last one."),
        )
    };
    (title.into(), hint)
}

fn stopped(session: &Session, trouble: Trouble) -> (String, String) {
    let time = session.clock(trouble.frame);
    let title = format!("Tracking stopped at {time}. {}", trouble.why);
    // The bar below says what to check, and what to do with a place that is on show.
    if session.to_check().contains(&session.frame()) {
        return (title, String::new());
    }
    let hint = if session.is_stuck() {
        STUCK
    } else {
        advice(trouble.why)
    };
    // The places to check come first. There is no room to ask for both.
    let blur = session.if_blurred();
    let blur = blur.filter(|_| session.to_check().is_empty());
    (title, in_one([hint, blur.unwrap_or_default()]))
}

/// These sentences one after another, without the empty ones.
pub fn in_one<const N: usize>(said: [&str; N]) -> String {
    let said = said.into_iter().filter(|words| !words.is_empty());
    said.collect::<Vec<_>>().join(" ")
}

/// Laid out from the right.
fn controls(ui: &mut Ui, session: &mut Session) {
    if session.is_following() {
        if ui.button("Stop").clicked() {
            session.stop();
        }
        return;
    }
    match session.aim() {
        Aim::Length => {
            let skip = ui
                .button("Skip")
                .on_hover_text("Go on without a length. The graph will be in pixels.");
            if skip.clicked() {
                session.skip_length();
            }
        }
        Aim::Outline | Aim::Circle => question::controls(ui, session),
        Aim::Object(_) if session.has_stopped() => {
            if ui.button("Finish here").clicked() {
                session.finish();
            }
            if is_tracked(session) {
                went_wrong(ui, session);
            } else {
                ways(ui, session);
            }
        }
        Aim::Object(way) => {
            let stuck = session.is_stuck();
            if session.is_done(Step::Object) {
                let done = if stuck {
                    ui.button("Done")
                } else {
                    main_button(ui, "Done")
                };
                if done.clicked() {
                    session.use_tool(None);
                    return;
                }
            }
            match way {
                _ if stuck => ways(ui, session),
                Tool::Mark if session.is_done(Step::Object) => pace(ui, session),
                _ if session.is_done(Step::Object) => {}
                _ => ways(ui, session),
            }
        }
        Aim::InHand => {
            if main_button(ui, "Done").clicked() {
                session.put_away();
            }
        }
        Aim::Nothing => tools(ui, session),
    }
}

/// The two ways to say where the object is. The one chosen lasts until the other is.
/// Laid out from the right.
pub fn ways(ui: &mut Ui, session: &mut Session) {
    by_hand(ui, session);
    let chosen = session.aim() == Aim::Object(Tool::Follow);
    let button = Button::selectable(chosen, "Track it").frame_when_inactive(true);
    let hint = "Click the object once, and it is followed through the clip. To start later in the clip, first move along the tape below.";
    if ui.add(button).on_hover_text(hint).clicked() {
        session.use_tool(Some(Tool::Follow));
    }
}

/// The obvious next thing once tracking gets no further. Returns whether it was chosen.
pub fn by_hand(ui: &mut Ui, session: &mut Session) -> bool {
    let name = question::BY_HAND;
    let button = if session.is_stuck() || session.was_lost_at_once() {
        main_button(ui, name)
    } else {
        let chosen = session.aim() == Aim::Object(Tool::Mark);
        ui.add(Button::selectable(chosen, name).frame_when_inactive(true))
    };
    let hint = "Click the object in one frame after another. This works on any clip.";
    let clicked = button.on_hover_text(hint).clicked();
    if clicked {
        session.mark_by_hand();
    }
    clicked
}

/// How marking by hand goes on. Laid out from the right.
fn pace(ui: &mut Ui, session: &mut Session) {
    let has_point = session.object().marks.contains_key(&session.frame());
    let (name, hint) = if has_point {
        ("Go on", "Leave the point as it is.")
    } else {
        (
            "Skip this frame",
            "Go on if you cannot see the object here.",
        )
    };
    if ui.button(name).on_hover_text(hint).clicked() {
        session.skip();
    }
    let mut every = session.every();
    let last = session.clip.last().max(1);
    let noun = if every == 1 { " frame" } else { " frames" };
    let field = DragValue::new(&mut every)
        .range(1..=last)
        // Or the space in "1 2" would be left out, and "1" would count on the way to "12".
        .custom_parser(|text| text.trim().parse::<u32>().ok().map(f64::from))
        .update_while_editing(false)
        .suffix(noun);
    let field = ui
        .add(field)
        .accessible_name("Frames from one point to the next");
    let hint = "How many frames each click moves on. 10 to 20 points show most motions well.";
    if field.on_hover_text(hint).changed() {
        session.set_every(every);
    }
    ui.label("Every");
}

/// Things to mend in the frame on show. Laid out from the right.
fn tools(ui: &mut Ui, session: &mut Session) {
    let whose = match session.has_several() {
        true => format!("of {} ", short_name(&session.chosen_object().name)),
        false => String::new(),
    };
    let has_point = session.object().marks.contains_key(&session.frame());
    let delete = ui
        .add_enabled(has_point, Button::new("Delete point"))
        .on_hover_text(format!("Delete the point {whose}in this frame."))
        .on_disabled_hover_text("There is no point in this frame.");
    if delete.clicked() {
        session.remove_point();
    }
    let place = if has_point { "Move point" } else { "Add point" };
    if ui
        .button(place)
        .on_hover_text(format!("Put the point {whose}in this frame yourself."))
        .clicked()
    {
        session.use_tool(Some(Tool::Mark));
    }
    if is_tracked(session) {
        went_wrong(ui, session);
    } else if ui
        .button("Track from here")
        .on_hover_text("Click the object again and track it from this frame on.")
        .clicked()
    {
        session.use_tool(Some(Tool::Follow));
    }
}

/// Whether tracking put the point in the frame on show.
fn is_tracked(session: &Session) -> bool {
    let mark = session.object().marks.get(&session.frame());
    mark.is_some_and(|mark| mark.run.is_some())
}

fn went_wrong(ui: &mut Ui, session: &mut Session) {
    let until = if session.used_part().1 < session.clip.last() {
        "to the end of the part you use"
    } else {
        "on"
    };
    let hint =
        format!("Take away what was tracked from this frame {until}, then click the object again.");
    let button = ui.button("It went wrong here").on_hover_text(hint);
    if button.clicked() {
        session.went_wrong_here();
    }
}

fn so_far(points: usize) -> String {
    match points {
        1 => "1 point so far.".into(),
        n => format!("{n} points so far."),
    }
}

const UNIT_HINT: &str = "The unit of the number you typed. To see results in another unit, use \
    the menu on the graph.";

/// The box for the known length.
fn length(ui: &mut Ui, session: &mut Session, screen: &mut Screen) -> Result<(), String> {
    let before = session.length_text.clone();
    let field = TextEdit::singleline(&mut session.length_text)
        .id_salt("length")
        .hint_text("e.g. 0.3")
        .desired_width(64.0)
        .margin(Margin::symmetric(8, 6));
    let field = ui.add(field).accessible_name("Length");
    if field.changed() {
        session.retyped(&before);
    }
    if std::mem::take(&mut screen.wants_length) {
        field.request_focus();
    }
    if field.gained_focus() {
        screen.replaces_length = true;
    }
    if screen.replaces_length {
        select_all(ui, field.id, &session.length_text);
        // A click moves the cursor until the button is let go.
        screen.replaces_length = ui.input(|i| i.pointer.any_down());
    }
    if field.has_focus() {
        let ring = Stroke::new(2.0, palette(ui).now);
        let around = field.rect.expand(1.0);
        ui.painter()
            .rect_stroke(around, 5.0, ring, StrokeKind::Outside);
    }
    // A unit typed after the number counts, so the menu has to show that one.
    let mut unit = match session.typed_length() {
        Ok((_, typed)) => typed,
        Err(_) => session.length_unit,
    };
    let menu = units::menu(ui, "Unit of length", 58.0, &mut unit);
    if menu.on_hover_text(UNIT_HINT).changed() {
        session.choose_unit(unit);
        // Or the number typed next, or Enter, would go nowhere.
        field.request_focus();
        screen.replaces_length = true;
    }
    let typed = session.typed_length();
    let ready = typed.is_ok();
    let set = main_button_if(ui, ready, "Set length");
    let set = match typed {
        Ok(_) => set.clicked(),
        Err(why) => set.on_disabled_hover_text(why).clicked(),
    };
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if entered && !ready {
        field.request_focus();
    }
    if ready && (set || entered) {
        session.set_length();
        return Ok(());
    }
    // Back to the box, which may still need its number.
    screen.wants_length |= distance::ask(ui, session)?;
    Ok(())
}

pub fn select_all(ui: &Ui, field: Id, text: &str) {
    let mut state = TextEdit::load_state(ui.ctx(), field).unwrap_or_default();
    let all = CCursorRange::select_all_str(text);
    state.cursor.set_char_range(Some(all));
    TextEdit::store_state(ui.ctx(), field, state);
}

#[cfg(test)]
mod tests {
    use super::{HAS_POINT, naming, words};
    use crate::model::testing::{circle, place, session};
    use crate::model::{Session, Tool};
    use crate::ui::screen::Screen;

    #[test]
    fn the_strip_says_which_object_is_tracked_or_marked() {
        let said = |s: &Session| words(s, &Screen::default()).0;
        let mut s = session();
        s.skip_length();
        s.use_tool(Some(Tool::Mark));
        s.click(3, place(3));
        s.use_tool(None);
        s.add_object();
        s.use_tool(Some(Tool::Follow));
        assert_eq!(said(&s), "Click Object B to track it.");
        s.track(5, circle(place(5)));
        assert_eq!(said(&s), "Tracking Object B");
        s.use_tool(Some(Tool::Mark));
        s.click(5, place(5));
        s.show(5);
        assert_eq!(said(&s), "Object B has its point in this frame.");
    }

    #[test]
    fn what_is_said_names_the_object_if_there_are_several() {
        for (title, named) in [
            ("Tracking", "Tracking Ball"),
            (
                "Tracking stopped at 0.50 s. The outline has reached the edge of the picture.",
                "Tracking Ball stopped at 0.50 s. The outline has reached the edge of the picture.",
            ),
            (HAS_POINT, "Ball has its point in this frame."),
            ("Click where the object is now.", "Click where Ball is now."),
            ("Which circle is the object?", "Which circle is Ball?"),
            ("Is this the object?", "Is this Ball?"),
            ("Here is your graph.", "Here is your graph."),
        ] {
            assert_eq!(naming(title, "Ball"), named);
        }
    }
}
