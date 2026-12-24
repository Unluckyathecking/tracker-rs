//! The strip that says what to do next, with the controls for it.

use super::screen::Screen;
use super::theme::palette;
use super::widgets::{main_button, main_button_if};
use crate::model::{Aim, Desk, Session, Step, Tool, Trouble, Unit, advice};
use eframe::egui::{
    Align, Button, ComboBox, Frame, Key, Layout, Margin, Panel, RichText, Stroke, TextEdit, Ui,
    vec2,
};

pub fn show(ui: &mut Ui, desk: &mut Desk, screen: &mut Screen) {
    let p = palette(ui);
    let alert = desk.problem.is_some() || desk.open.as_ref().is_some_and(is_alert);
    let fill = if alert { p.alert } else { p.card };
    let frame = Frame::new()
        .fill(fill)
        .inner_margin(Margin::symmetric(14, 7))
        .stroke(Stroke::new(1.0, p.line));
    Panel::top("next step").frame(frame).show(ui, |ui| {
        ui.set_min_height(40.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (title, hint) = if let Some(problem) = &desk.problem {
                let words = (problem.clone(), String::new());
                if main_button(ui, "OK").clicked() {
                    desk.problem = None;
                }
                words
            } else if let Some(session) = &mut desk.open {
                controls(ui, session, screen);
                words(session)
            } else {
                return;
            };
            let ink = if alert { p.on_alert } else { p.ink };
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(title).size(16.5).color(ink));
                if !hint.is_empty() {
                    let hint = RichText::new(hint).size(13.0);
                    ui.label(hint.color(if alert { ink } else { p.weak }));
                }
            });
        });
    });
}

fn is_alert(session: &Session) -> bool {
    session.tool().is_none() && session.step() == Step::Graph && session.trouble().is_some()
}

/// What to do now, and a few words of help with it.
pub fn words(session: &Session) -> (String, String) {
    let own = |title: &str, hint: &str| (title.to_owned(), hint.to_owned());
    if session.is_following() {
        let points = session.project().marks.len();
        return (
            "Tracking".into(),
            format!("{points} points so far. The graph grows as they come in."),
        );
    }
    match (session.aim(), session.trouble()) {
        (Aim::Length, _) if session.is_drafting() => {
            own("How long is it really?", "Type the length and press Enter.")
        }
        (Aim::Length, _) if session.clip.sample => own(
            "Drag along the white rod.",
            "It is 1 m long. In your own clip, use anything whose length you know.",
        ),
        (Aim::Length, _) => own(
            "Drag along something whose length you know.",
            "Best is something long, as far from the camera as the motion is.",
        ),
        (Aim::Place, _) => own(
            "Click where the object is.",
            "Each click puts a point and moves on one frame.",
        ),
        (Aim::Follow, Some(trouble)) if session.tool().is_none() => stopped(session, trouble),
        (Aim::Follow, _) if session.tool().is_some() => own(
            "Click the object to track it from this frame on.",
            "Points before this frame are kept.",
        ),
        (Aim::Follow, _) => own(
            "Click the object to track it.",
            "To start later in the clip, first move along the tape below.",
        ),
        (Aim::Nothing, _) => own(
            "Here is your graph.",
            "Click a point on it to see that moment. Drag the round handle to move zero.",
        ),
    }
}

fn stopped(session: &Session, trouble: Trouble) -> (String, String) {
    let time = session.clip.time(trouble.frame);
    (
        format!("Tracking stopped at {time:.2} s. {}", trouble.why),
        advice(trouble.why).into(),
    )
}

fn controls(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
    if session.is_following() {
        if ui.button("Stop").clicked() {
            session.stop();
        }
        return;
    }
    match session.aim() {
        Aim::Length => length(ui, session, screen),
        Aim::Follow if is_alert(session) => {
            if main_button(ui, "Finish here").clicked() {
                session.finish();
            }
        }
        Aim::Follow | Aim::Place if session.tool().is_some() => {
            if main_button(ui, "Done").clicked() {
                session.use_tool(None);
            }
        }
        Aim::Follow | Aim::Place => {}
        Aim::Nothing => tools(ui, session),
    }
}

/// Things to mend in the frame on show. Laid out from the right.
fn tools(ui: &mut Ui, session: &mut Session) {
    let has_point = session.project().marks.contains_key(&session.frame());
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
        session.use_tool(Some(Tool::Place));
    }
    if ui
        .button("Track from here")
        .on_hover_text("Click the object again and track it from this frame on.")
        .clicked()
    {
        session.use_tool(Some(Tool::Follow));
    }
}

/// The box for the known length. Laid out from the right.
fn length(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
    let has_line = session.line().is_some();
    if !has_line {
        if ui
            .button("Skip")
            .on_hover_text("Go on without a length. The graph will be in pixels.")
            .clicked()
        {
            session.skip_length();
        }
        return;
    }
    let ready = session.typed_length().is_some();
    let set = main_button_if(ui, ready, "Set length")
        .on_disabled_hover_text("Type a number first, such as 0.3")
        .clicked();
    unit(ui, session);
    let field = TextEdit::singleline(&mut session.length_text)
        .id_salt("length")
        .hint_text("1.0")
        .desired_width(64.0)
        .margin(Margin::symmetric(8, 6));
    let field = ui.add(field).accessible_name("Length");
    if std::mem::take(&mut screen.wants_length) {
        field.request_focus();
    }
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if entered && !ready {
        field.request_focus();
    }
    if ready && (set || entered) {
        session.set_length();
    }
}

fn unit(ui: &mut Ui, session: &mut Session) {
    let combo = ComboBox::from_id_salt("unit")
        .width(58.0)
        .selected_text(session.length_unit.symbol());
    let combo = combo.show_ui(ui, |ui| {
        ui.set_min_size(vec2(58.0, 0.0));
        for unit in Unit::ALL {
            ui.selectable_value(&mut session.length_unit, unit, unit.symbol());
        }
    });
    combo.response.accessible_name("Unit of length");
}
