//! What only a program on a computer can do: run ffmpeg, use threads and files.

mod engine;
mod files;
mod in_use;
mod open;
mod orders;
mod reader;
mod sample;
mod shell;
mod tell;

pub use engine::Native;
pub use shell::Shell;
pub use tell::Wake;

use std::panic::{AssertUnwindSafe, catch_unwind};

/// What to say if a thread fails in a way nobody thought of.
const BROKEN: &str = "Something went wrong inside the program. Save your work, then try again.";

/// Do some work, and carry on if it panics. The window waits for an answer to every
/// job, so a thread must never end without one. Gives `None` after a panic.
fn guarded<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}
