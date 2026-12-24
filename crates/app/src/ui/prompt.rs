//! The strip that says what to do next, with the controls for it.

use super::remarks::Headline;
use super::screen::Screen;
use super::signs::Sign;
use super::theme::{is_short, palette};
use super::toolbox::Toolbox;
use super::units;
use super::widgets::{fits, main_button, main_button_if, paint_sign};
use crate::model::{Aim, Desk, Session, Step, Tool, Trouble, advice};
use eframe::egui::{
    Align, Button, Color32, DragValue, FontId, Frame, Id, Key, Layout, Margin, Panel, RichText,
    Role, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo, text::CCursorRange, vec2,
};

pub fn show(ui: &mut Ui, desk: &mut Desk, screen: &mut Screen, tools: &Toolbox) {
    let p = palette(ui);
    let of_tool = desk.session().and_then(|session| tools.words(session));
    let short = is_short(ui);
    let waits = desk.session().is_some_and(|s| s.aim() == Aim::Nothing);
    // Nothing has to be done now, so the words can stand back.
    let in_a_line = short && waits && desk.problem.is_none();
    // Something that did not count is said first.
    let has_room = in_a_line && !screen.sight.has_refused();
    let settled = desk
        .session()
        .filter(|session| has_room && session.is_settled());
    let remarks = settled.map_or(Vec::new(), Session::remarks);
    let warns = remarks.first().is_some_and(|first| first.is_warning);
    let has_stopped = |s: &Session| s.has_stopped() && s.in_hand().is_none();
    let stopped = desk.session().is_some_and(has_stopped);
    let alert = desk.problem.is_some() || stopped || warns;
    screen.headline = None;
    let fill = if alert { p.alert } else { p.card };
    let (margin, height) = match (in_a_line, short) {
        (true, _) => (2, 23.0),
        (_, true) => (4, 40.0),
        _ => (7, 40.0),
    };
    let frame = Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(14, margin))
        .stroke(Stroke::new(1.0, p.line));
    Panel::top("next step").frame(frame).show(ui, |ui| {
        ui.set_min_height(height);
        if desk.problem.is_none()
            && let Some(session) = desk.session_mut()
            && session.aim() == Aim::Length
            && session.line().is_some()
            && screen.first_end.is_none()
        {
            ui.horizontal(|ui| {
                ui.vertical(|ui| say(ui, words(session, screen), p.ink, p.weak));
                ui.add_space(16.0);
                length(ui, session, screen);
            });
            return;
        }
        // Not all the height there is, or the strip would stay as high as it ever was.
        let room = vec2(ui.available_width(), height);
        ui.allocate_ui_with_layout(room, Layout::right_to_left(Align::Center), |ui| {
            let words = if let Some(problem) = &desk.problem {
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
                let refusal = desk.session().and_then(|s| screen.sight.refusal(s));
                let hint = refusal.map(|(title, hint)| format!("{title} {hint}"));
                (problem, hint.unwrap_or_default())
            } else if let Some(session) = desk.session_mut() {
                controls(ui, session, screen);
                // What did not count is said before the words of a tool too.
                let own = of_tool.filter(|_| !screen.sight.has_refused());
                own.unwrap_or_else(|| words(session, screen))
            } else {
                return;
            };
            let (ink, weak) = if alert {
                (p.on_alert, p.on_alert)
            } else {
                (p.ink, p.weak)
            };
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
                ui.with_layout(side, |ui| say(ui, words, ink, weak));
            }
        });
    });
}

fn say(ui: &mut Ui, (title, hint): (String, String), ink: Color32, weak: Color32) {
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.label(RichText::new(title).size(16.5).color(ink));
    if !hint.is_empty() {
        ui.label(RichText::new(hint).size(13.0).color(weak));
    }
}

fn say_in_a_line(ui: &mut Ui, (title, hint): (String, String), ink: Color32, weak: Color32) {
    ui.label(RichText::new(title).size(15.0).color(ink));
    // Half a sentence would only puzzle, and the graph is clear without it.
    if fits(ui, &hint, FontId::proportional(13.0), ui.available_width()) {
        ui.label(RichText::new(hint).size(13.0).color(weak));
    }
}

/// What to do now, and a few words of help with it.
fn words(session: &Session, screen: &mut Screen) -> (String, String) {
    let own = |title: &str, hint: &str| (title.to_owned(), hint.to_owned());
    if let Some(refusal) = screen.sight.refusal(session) {
        return refusal;
    }
    if session.is_following() {
        let points = so_far(session.object().marks.len());
        return (
            "Tracking".into(),
            format!("{points} The graph grows as they come in."),
        );
    }
    match (session.aim(), session.trouble()) {
        (Aim::Length, _) if screen.first_end.is_some() => {
            own("Click the other end.", "Or drag from one end to the other.")
        }
        (Aim::Length, _) if session.is_drafting() => {
            own("How long is it really?", "Type the length and press Enter.")
        }
        (Aim::Length, _) if session.line().is_some() => own(
            "How long is it really?",
            "Drag the ends of the line to move them.",
        ),
        (Aim::Length, _) if session.clip.sample => own(
            "Drag along the 1 m rule, from one end to the other.",
            "In your own clip, use anything whose length you know.",
        ),
        (Aim::Length, _) => own(
            "Drag along something whose length you know.",
            "Best is something long, as far from the camera as the motion is.",
        ),
        (Aim::Object(_), _) if screen.is_blank() => own(
            "This frame has no picture.",
            "Go on to the next one. The graph does not need every frame.",
        ),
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
            "To start later in the clip, first move along the tape below.",
        ),
        (Aim::Nothing, _) if session.has_marked_to_the_end() => own(
            "That was the last frame to mark.",
            "Here is your graph. Click a point to see that moment.",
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
    let (title, hint) = if marks.is_empty() {
        (
            "Click the middle of the object.",
            "Each click puts a point and moves on to the next frame to mark.".into(),
        )
    } else if marks.contains_key(&session.frame()) {
        (
            "This frame has its point.",
            "Click to put it again, or move it with the arrow keys.".into(),
        )
    } else {
        let points = so_far(marks.len());
        (
            "Click where the object is now.",
            format!("{points} Arrows move the last one."),
        )
    };
    (title.into(), hint)
}

fn stopped(session: &Session, trouble: Trouble) -> (String, String) {
    let time = session.clock(trouble.frame);
    let hint = if session.is_stuck() {
        STUCK
    } else {
        advice(trouble.why)
    };
    (
        format!("Tracking stopped at {time}. {}", trouble.why),
        hint.into(),
    )
}

/// Laid out from the right.
fn controls(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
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
                Tool::Mark if session.is_done(Step::Object) => {
                    pace(ui, session);
                    sight(ui, screen);
                }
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
fn ways(ui: &mut Ui, session: &mut Session) {
    by_hand(ui, session);
    let chosen = session.aim() == Aim::Object(Tool::Follow);
    let button = Button::selectable(chosen, "Track it").frame_when_inactive(true);
    let hint = "Click the object once, and it is followed through the clip.";
    if ui.add(button).on_hover_text(hint).clicked() {
        session.use_tool(Some(Tool::Follow));
    }
}

/// The obvious next thing once tracking gets no further. Returns whether it was chosen.
fn by_hand(ui: &mut Ui, session: &mut Session) -> bool {
    let name = "Mark by hand";
    let button = if session.is_stuck() {
        main_button(ui, name)
    } else {
        let chosen = session.aim() == Aim::Object(Tool::Mark);
        ui.add(Button::selectable(chosen, name).frame_when_inactive(true))
    };
    let hint = "Click the object in one frame after another. This works on any clip.";
    let clicked = button.on_hover_text(hint).clicked();
    if clicked {
        session.use_tool(Some(Tool::Mark));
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
    let field = DragValue::new(&mut every).range(1..=last).suffix(noun);
    let field = ui
        .add(field)
        .accessible_name("Frames from one point to the next");
    let hint = "How many frames each click moves on. 10 to 20 points show most motions well.";
    if field.on_hover_text(hint).changed() {
        session.set_every(every);
    }
    ui.label("Every");
}

/// What to see while marking by hand. Laid out from the right.
fn sight(ui: &mut Ui, screen: &mut Screen) {
    let hint =
        "Enlarge the picture around the last point. Turn this off if the object is not in it.";
    if switch(ui, Sign::Enlarge, !screen.is_whole, "Enlarge", hint) {
        screen.is_whole = !screen.is_whole;
    }
    let hint = "Show the points so far. Turn this off if they hide the object.";
    if switch(ui, Sign::Points, !screen.hides_points, "Show points", hint) {
        screen.hides_points = !screen.hides_points;
    }
}

/// A sign that is on or off. Returns whether it was clicked.
fn switch(ui: &mut Ui, sign: Sign, is_on: bool, name: &str, hint: &str) -> bool {
    let button = Button::selectable(is_on, "").frame_when_inactive(true);
    let button = ui.add(button.min_size(ui.spacing().interact_size));
    paint_sign(ui, &button, sign);
    button.widget_info(|| WidgetInfo::selected(Role::Button, true, is_on, name));
    button.on_hover_text(hint).clicked()
}

/// Things to mend in the frame on show. Laid out from the right.
fn tools(ui: &mut Ui, session: &mut Session) {
    let has_point = session.object().marks.contains_key(&session.frame());
    let delete = ui
        .add_enabled(has_point, Button::new("Delete point"))
        .on_hover_text("Take away the point in this frame.")
        .on_disabled_hover_text("There is no point in this frame.");
    if delete.clicked() {
        session.remove_point();
    }
    let place = if has_point { "Move point" } else { "Add point" };
    if ui
        .button(place)
        .on_hover_text("Put the point in this frame yourself.")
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
    let hint = "Take away what was tracked from this frame on, then click the object again.";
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

/// The box for the known length.
fn length(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
    let field = TextEdit::singleline(&mut session.length_text)
        .id_salt("length")
        .hint_text("e.g. 0.3")
        .desired_width(64.0)
        .margin(Margin::symmetric(8, 6));
    let field = ui.add(field).accessible_name("Length");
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
    units::menu(ui, "Unit of length", 58.0, &mut session.length_unit);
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
    }
}

fn select_all(ui: &Ui, field: Id, text: &str) {
    let mut state = TextEdit::load_state(ui.ctx(), field).unwrap_or_default();
    let all = CCursorRange::select_all_str(text);
    state.cursor.set_char_range(Some(all));
    TextEdit::store_state(ui.ctx(), field, state);
}
