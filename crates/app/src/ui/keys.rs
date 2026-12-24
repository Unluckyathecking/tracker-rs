//! Keys that work wherever the keyboard is, except in a text box.

use crate::model::{Desk, Request, Session};
use eframe::egui::{Context, Key, KeyboardShortcut, Modifiers};

const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const REDO_TOO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);

pub fn act(ctx: &Context, desk: &mut Desk) {
    let pressed = |keys: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&keys));
    if pressed(OPEN) {
        desk.request(Request::AskWhatToOpen);
    }
    if pressed(SAVE) {
        desk.save();
    }
    // A text box undoes its own typing.
    if ctx.text_edit_focused() {
        return;
    }
    let Some(session) = &mut desk.open else {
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
        travel(ctx, session);
    }
}

fn travel(ctx: &Context, session: &mut Session) {
    let count =
        |held: Modifiers, key| ctx.input_mut(|i| i.count_and_consume_key(held, key)) as isize;
    let ten = count(Modifiers::SHIFT, Key::ArrowRight) - count(Modifiers::SHIFT, Key::ArrowLeft);
    let one = count(Modifiers::NONE, Key::ArrowRight) - count(Modifiers::NONE, Key::ArrowLeft);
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
    if delete {
        session.remove_point();
    }
    if toggle && session.is_playing() {
        session.pause();
    } else if toggle {
        session.play();
    }
}
