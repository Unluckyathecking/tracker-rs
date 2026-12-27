//! The buttons of the strip.

use crate::model::{Aim, Session, Step, Tool};
use crate::ui::objects::short_name;
use crate::ui::question;
use crate::ui::widgets::{is_meant, main_button};
use eframe::egui::{Button, DragValue, Ui};

/// Laid out from the right.
pub fn controls(ui: &mut Ui, session: &mut Session) {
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
        // One picture shows no motion.
        Aim::Object(_) if session.has_pictures() && session.clip.last() == 0 => {}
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
    let mut every = session.frames_a_click();
    let last = session.clip.last().max(1);
    let noun = if every == 1 { " frame" } else { " frames" };
    let field = DragValue::new(&mut every)
        .range(1..=last)
        .clamp_existing_to_range(false)
        .speed(session.step_size().min(last) as f64)
        // Or the space in "1 2" would be left out, and "1" would count on the way to "12".
        .custom_parser(|text| text.trim().parse::<u32>().ok().map(f64::from))
        .update_while_editing(false)
        .suffix(noun);
    let field = ui
        .add(field)
        .accessible_name("Frames from one point to the next");
    let hint = "How many frames each click moves on. 10 to 20 points show most motions well.";
    if field.on_hover_text(hint).changed() {
        session.set_frames_a_click(every);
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
    if is_meant(&delete) {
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
    if is_meant(&button) {
        session.went_wrong_here();
    }
}
