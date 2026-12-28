//! Keys that work wherever the keyboard is, except in a text box.

use super::dialogs::Dialog;
use super::edition;
use super::screen::Screen;
use super::toolbox::Toolbox;
use crate::model::{Aim, Desk, End, Request, Session, Step, Tool};
use eframe::egui::{Context, Event, Key, KeyboardShortcut, Modifiers};
use tracker_core::geom::Point;

const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const QUIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);
const TOOLS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::T);
pub const GO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::G);
const UNDO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
const REDO: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z);
const REDO_TOO: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Y);

/// A key held down presses once. Enter and Space say yes, and what a second yes would be
/// for has only just come on show. Typing goes on as it is.
pub fn drop_held(ctx: &Context) {
    if ctx.text_edit_focused() {
        return;
    }
    ctx.input_mut(|i| {
        i.events.retain(|event| {
            let is_yes = |key: &Key| matches!(key, Key::Enter | Key::Space);
            !matches!(event, Event::Key { key, repeat: true, .. } if is_yes(key))
        });
    });
}

/// It was for a menu, and says nothing about a tool or about tracking.
pub fn drop_escape(ctx: &Context) {
    ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
}

/// It ended the typing in a box, and says nothing about marking by hand.
pub fn drop_enter(ctx: &Context) {
    ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
}

/// It works everywhere, as the window's own button does.
pub fn quit(ctx: &Context, desk: &mut Desk) {
    if ctx.input_mut(|i| i.consume_shortcut(&QUIT)) {
        desk.quit();
    }
}

/// No key moves through the video, or changes a point, past a menu or a form in front of it.
pub fn act(
    ctx: &Context,
    desk: &mut Desk,
    dialog: &mut Option<Dialog>,
    tools: &mut Toolbox,
    screen: &mut Screen,
    is_covered: bool,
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
    if pressed(GO) && !is_covered && desk.session().is_some_and(Session::is_settled) {
        screen.playing.ask();
        ctx.request_repaint();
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
    edition::on_key(ctx, session);
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        session.stop();
        session.use_tool(None);
    }
    // These also mean something to whatever has the keyboard.
    if !is_covered && !ctx.egui_wants_keyboard_input() {
        if session.aim() == Aim::Object(Tool::Mark) && session.is_done(Step::Object) {
            mend(ctx, session, screen);
        }
        travel(ctx, session);
    }
}

/// Keys for marking by hand. The arrows are taken here before they move through the
/// clip.
fn mend(ctx: &Context, session: &mut Session, screen: &Screen) {
    // Moving a place says that it is right, which nobody can tell before a look at it, nor
    // with a key held down since the one before. This has to ask before the presses are taken.
    let is_repeat = |event: &Event| matches!(event, Event::Key { repeat: true, .. });
    let is_held = ctx.input(|i| i.events.iter().any(is_repeat));
    let here = session.frame();
    let has_looked = screen.takes_answers(here) && !is_held;
    let is_early = !has_looked && session.to_check().contains(&here);
    let count = |held, key| ctx.input_mut(|i| i.count_and_consume_key(held, key)) as f64;
    let along = |on, back| {
        let ten = count(Modifiers::SHIFT, on) - count(Modifiers::SHIFT, back);
        10.0 * ten + count(Modifiers::NONE, on) - count(Modifiers::NONE, back)
    };
    let by = Point::new(
        along(Key::ArrowRight, Key::ArrowLeft),
        along(Key::ArrowDown, Key::ArrowUp),
    );
    if by != Point::default() && !is_early {
        session.nudge(by);
    }
    if count(Modifiers::NONE, Key::Backspace) > 0.0 {
        session.back();
    }
    if count(Modifiers::NONE, Key::Enter) > 0.0 {
        session.skip();
    }
}

fn travel(ctx: &Context, session: &mut Session) {
    let count =
        |held: Modifiers, key| ctx.input_mut(|i| i.count_and_consume_key(held, key)) as isize;
    let ten = count(Modifiers::SHIFT, Key::ArrowRight) - count(Modifiers::SHIFT, Key::ArrowLeft);
    let one = count(Modifiers::NONE, Key::ArrowRight) - count(Modifiers::NONE, Key::ArrowLeft)
        + count(Modifiers::NONE, Key::PageDown)
        - count(Modifiers::NONE, Key::PageUp);
    let end = if count(Modifiers::NONE, Key::Home) > 0 {
        Some(End::First)
    } else if count(Modifiers::NONE, Key::End) > 0 {
        Some(End::Second)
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
        session.show_end(end);
    }
    // Whoever has a tool in hand means something of that tool.
    if delete && session.in_hand().is_none() {
        session.remove_point();
    }
    if toggle && session.is_playing() {
        session.pause();
    } else if toggle {
        session.play();
    }
}
