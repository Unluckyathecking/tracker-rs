//! The tools behind the "Tools" button.
//!
//! # Add a tool
//!
//! The tape measure in `tape/` is the example to copy. For a tool called `lamp`:
//!
//! 1. Add `tools/lamp/model.rs` with what it saves and works out. Nothing there may
//!    draw, read files or use threads, so that the browser can share it. What it saves
//!    is a struct with `Default` and serde's traits. It comes back from files made by
//!    others, so check its numbers and how many there are when reading it.
//! 2. Add `tools/lamp/mod.rs` with a struct that is a [`Plugin`]. That is all that
//!    draws. Leave out every part that the tool does not need.
//! 3. In this file, add `mod lamp;` and one line in [`all`], both in alphabetical
//!    order. Change nothing else that tools share.
//! 4. Copy `crates/app/tests/tape.rs` to `lamp.rs`: open the tool by its name, use it
//!    with clicks and with keys, save it, undo it, leave it with Escape. The tests at
//!    the end of `tape/model.rs` show how to test numbers without a window.
//!
//! Keep in mind:
//! - Any label must be the only one with that text in the window. "Length" is taken.
//! - Change the project only with [`Session::set_part`], or [`Session::adjust_part`]
//!   during a drag and [`Session::settle`] after it. Then undo, redo and saving work.
//! - Never wait. Decoding goes into [`Work`] for [`Session::start_work`].
//! - Say what every number is in, how sure it is, and what that leaves out.
//!
//! [`Session::set_part`]: crate::model::Session::set_part
//! [`Session::adjust_part`]: crate::model::Session::adjust_part
//! [`Session::settle`]: crate::model::Session::settle
//! [`Session::start_work`]: crate::model::Session::start_work
//! [`Work`]: crate::model::Work

mod plugin;
mod tape;

pub use crate::ui::{Canvas, Grip};
pub use plugin::{Plugin, Touch};

/// Every tool, new for each clip. The window sorts them by name.
pub fn all() -> Vec<Box<dyn Plugin>> {
    vec![
        // One to a line. This comment keeps them so.
        Box::<tape::TapeMeasure>::default(),
    ]
}

#[cfg(test)]
mod tests;
