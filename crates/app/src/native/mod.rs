//! What only a program on a computer can do: run ffmpeg, use threads and files.

mod engine;
mod files;
mod in_use;
mod keeper;
mod keeping;
mod look;
mod open;
mod orders;
mod painter;
mod quit;
mod reader;
mod room;
mod sample;
mod saving;
mod scene;
mod shell;
mod taste;
mod tell;
mod unpacked;

pub use engine::Native;
pub use files::Question;
pub use keeper::Keeper;
pub use room::OPENING_SIZE;
pub use scene::RULE;
pub use shell::Shell;
pub use tell::Wake;

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::thread;
use tracker_core::notation;

/// What to say if a thread fails in a way nobody thought of.
const BROKEN: &str = "Something went wrong inside the program. Save your work, then try again.";

/// What to say if the computer cannot start another thread.
const NO_ROOM: &str =
    "The computer has no room to do this now. Close some other programs, then try again.";

/// Starts some work on a thread of its own. Fails if the computer has no room for
/// one.
type Start = fn(Box<dyn FnOnce() + Send>) -> io::Result<()>;

fn start_thread(work: Box<dyn FnOnce() + Send>) -> io::Result<()> {
    // What it writes has to look as in the window.
    let notation = notation::now();
    let work = move || {
        notation::set(notation);
        work();
    };
    thread::Builder::new().spawn(work).map(drop)
}

/// Do some work, and carry on if it panics. The window waits for an answer to every
/// job, so a thread must never end without one. Gives `None` after a panic.
fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}
