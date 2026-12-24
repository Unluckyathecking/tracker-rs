//! Keys that work wherever the keyboard is, except in a text box.

use super::dialogs::Dialog;
use super::sight::Sight;
use super::toolbox::Toolbox;
use crate::model::{Aim, Desk, Request, Session, Step, Tool};
use eframe::egui::{Context, Event, Key, KeyboardShortcut, Modifiers};
use tracker_core::geom::Point;

const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const QUIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);
const TOOLS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::T);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const REDO_TOO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);

/// Whether [`act`] may change with it what a click after it is for. That comes after the
/// video has dealt with its clicks.
pub fn changes(event: &Event) -> bool {
    let Event::Key {
        key,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return false;
    };
    match key {
        Key::Z | Key::Y | Key::T => modifiers.command,
        Key::Escape
        | Key::Backspace
        | Key::Delete
        | Key::Enter
        | Key::Space
        | Key::Home
        | Key::End
        | Key::PageUp
        | Key::PageDown
        | Key::ArrowLeft
        | Key::ArrowRight
        | Key::ArrowUp
        | Key::ArrowDown => true,
        _ => false,
    }
}

/// It works everywhere, as the window's own button does.
pub fn quit(ctx: &Context, desk: &mut Desk) {
    if ctx.input_mut(|i| i.consume_shortcut(&QUIT)) {
        desk.quit();
    }
}

pub fn act(
    ctx: &Context,
    desk: &mut Desk,
    dialog: &mut Option<Dialog>,
    tools: &mut Toolbox,
    sight: &mut Sight,
) {
    let pressed = |keys: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&keys));
    if pressed(OPEN) {
        desk.request(Request::AskWhatToOpen);
    }
    if pressed(SAVE) {
        desk.save();
    }
    if pressed(TOOLS) && desk.session_mut().is_some() {
        tools.open();
        *dialog = Some(Dialog::Tools);
    }
    if let Some(session) = desk.session_mut()
        && session.in_hand().is_some()
        && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        // Or the rest of a drag would mean something else.
        ctx.stop_dragging();
        session.put_away();
        return;
    }
    // A text box undoes its own typing.
    if ctx.text_edit_focused() {
        return;
    }
    let Some(session) = desk.session_mut() else {
        return;
    };
    if pressed(REDO) || pressed(REDO_TOO) {
        session.redo();
    }
    if pressed(UNDO) {
        session.undo();
    }
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        session.stop();
        session.use_tool(None);
    }
    // These also mean something to whatever has the keyboard.
    if !ctx.egui_wants_keyboard_input() {
        if session.aim() == Aim::Object(Tool::Mark) && session.is_done(Step::Object) {
            mend(ctx, session, sight);
        }
        travel(ctx, session, sight);
    }
}

/// Keys for marking by hand. The arrows are taken here before they move through the
/// clip.
fn mend(ctx: &Context, session: &mut Session, sight: &mut Sight) {
    let count = |held, key| ctx.input_mut(|i| i.count_and_consume_key(held, key)) as f64;
    let along = |on, back| {
        let ten = count(Modifiers::SHIFT, on) - count(Modifiers::SHIFT, back);
        10.0 * ten + count(Modifiers::NONE, on) - count(Modifiers::NONE, back)
    };
    let by = Point::new(
        along(Key::ArrowRight, Key::ArrowLeft),
        along(Key::ArrowDown, Key::ArrowUp),
    );
    if by != Point::default() && session.is_settled() {
        let act = sight.act(session);
        if sight.allows(ctx, session, act).is_some() {
            session.nudge(by);
        }
    }
    if count(Modifiers::NONE, Key::Backspace) > 0.0 {
        session.back();
    }
    if count(Modifiers::NONE, Key::Enter) > 0.0 {
        session.skip();
    }
}

fn travel(ctx: &Context, session: &mut Session, sight: &mut Sight) {
    let count =
        |held: Modifiers, key| ctx.input_mut(|i| i.count_and_consume_key(held, key)) as isize;
    let ten = count(Modifiers::SHIFT, Key::ArrowRight) - count(Modifiers::SHIFT, Key::ArrowLeft);
    let one = count(Modifiers::NONE, Key::ArrowRight) - count(Modifiers::NONE, Key::ArrowLeft)
        + count(Modifiers::NONE, Key::PageDown)
        - count(Modifiers::NONE, Key::PageUp);
    let last = session.clip.last();
    let end = if count(Modifiers::NONE, Key::Home) > 0 {
        Some(0)
    } else if count(Modifiers::NONE, Key::End) > 0 {
        Some(last)
    } else {
        None
    };
    let toggle = count(Modifiers::NONE, Key::Space) > 0;
    let delete = count(Modifiers::NONE, Key::Delete) + count(Modifiers::NONE, Key::Backspace) > 0;
    // The keyboard should not fight with tracking over which frame is on show.
    if !session.is_settled() {
        return;
    }
    if ten != 0 || one != 0 {
        session.step_by(10 * ten + one);
    }
    if let Some(end) = end {
        session.pause();
        session.show(end);
    }
    // Whoever has a tool in hand means something of that tool.
    if delete && session.in_hand().is_none() {
        let act = sight.act(session);
        if sight.allows(ctx, session, act).is_some() {
            session.remove_point();
        }
    }
    if toggle && session.is_playing() {
        session.pause();
    } else if toggle {
        session.play();
    }
}
