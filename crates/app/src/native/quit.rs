//! Quitting on macOS by other ways than the window's own button.

use eframe::egui::Context;
use std::cell::Cell;
use std::rc::Rc;

/// Whether closing now would lose something. The window keeps it up to date.
pub type WouldLose = Rc<Cell<bool>>;

/// Treat Cmd Q, the menu, the Dock and logging out as the button that closes the
/// window, so that there is one question about unsaved work.
#[cfg(target_os = "macos")]
pub fn ask_first(ctx: &Context, would_lose: &WouldLose) {
    let (ctx, would_lose) = (ctx.clone(), would_lose.clone());
    let may_quit = move || {
        if would_lose.get() {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        }
        !would_lose.get()
    };
    // The program is of use without it.
    if let Err(why) = tracker_quit::ask_first(may_quit) {
        eprintln!("Quitting will not ask about unsaved work: {why}.");
    }
}

/// Other systems close the window.
#[cfg(not(target_os = "macos"))]
pub fn ask_first(_: &Context, _: &WouldLose) {}
