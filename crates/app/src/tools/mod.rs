//! The tools behind the "Tools" button.
//!
//! # Add a tool
//!
//! The tape measure in `tape/` is the example to copy. For a tool called `lamp`:
//!
//! 1. Add `tools/lamp/model.rs` with what it saves and works out. Nothing there may
//!    draw, read files or use threads, so that the browser can share it. What it saves
//!    is a struct with `Default` and serde's traits. It comes back from files made by
//!    others, so check its numbers and how many there are when reading it. Put
//!    `#[serde(deny_unknown_fields)]` on it and on every struct and enum of yours inside
//!    it. What a newer version saved can then not be read, and the tool says so before
//!    anybody works on it. Without that, only its changes are refused.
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
//! - Once a version is out, a field that is added needs `#[serde(default)]`. One that
//!   comes to mean something else needs a new name, and the old one has to stay. Never
//!   rename one, not even with serde's `alias`: the tool would refuse to change every
//!   project that has the old name.
//!   `VERSION` in the core's `project/file.rs` goes up only if older programs would
//!   misread the project itself, as they then refuse all of it.
//! - A field with `#[serde(skip)]` must always have its default when it is saved.
//!   Keep the rest in the tool's own fields.
//! - Never wait. Decoding goes into [`Work`] for [`Session::start_work`]. It takes the
//!   place of any work that is going, another tool's too.
//! - The project may have changed since the work began. Note [`Session::revision`] or
//!   the scale at the start, and compare it in [`Plugin::hear`]. Another object may have
//!   been chosen too, which changes neither, so note [`Session::chosen_object`] as well.
//! - [`Plugin::columns`] is asked again only after a change to the project, an answer or
//!   the choice of another object.
//! - What was worked out for a frame without a point is no measurement. Give it with
//!   [`Plugin::estimates`], never with a column.
//! - Say what every number is in, how sure it is, and what that leaves out. For a
//!   column, [`Column::with_note`] puts that into the saved table. Begin it with the
//!   name of the tool, as it stands among notes on other columns.
//!
//! [`Session::set_part`]: crate::model::Session::set_part
//! [`Session::adjust_part`]: crate::model::Session::adjust_part
//! [`Session::settle`]: crate::model::Session::settle
//! [`Session::start_work`]: crate::model::Session::start_work
//! [`Session::revision`]: crate::model::Session::revision
//! [`Work`]: crate::model::Work
//! [`Column::with_note`]: tracker_core::table::Column::with_note

mod gaps;
mod plugin;
mod repeats;
mod tape;

pub use crate::ui::{Canvas, Grip};
pub use plugin::{Plugin, Touch};

/// Every tool, new for each clip. The window sorts them by name.
pub fn all() -> Vec<Box<dyn Plugin>> {
    vec![
        // One to a line. This comment keeps them so.
        Box::<gaps::Gaps>::default(),
        Box::<repeats::RepeatRuns>::default(),
        Box::<tape::TapeMeasure>::default(),
    ]
}

#[cfg(test)]
mod tests;
