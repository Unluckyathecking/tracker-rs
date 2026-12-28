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
//! A tool for the graph instead of the video is added in the same way. Copy `gradient/`
//! and `crates/app/tests/gradient.rs`:
//! - [`Plugin::takes_graph`] says that it has the graph while it is in use, and
//!   [`Plugin::why_not`] says when there is none ([`Session::step`]).
//! - [`Plugin::drag_graph`] hears a drag from one point to another. A click still goes to
//!   that place in the clip.
//! - [`Plugin::paint_graph`] draws. [`GraphCanvas::handle`] is something to move from point
//!   to point, with the arrow keys too.
//! - [`Plugin::readings`] shows the numbers. Put the main one first: a short window has
//!   room for a few lines only, and the rest has to be scrolled to.
//! - [`Plugin::graph_lines`] adds a line for something that nobody measured, which stays
//!   when the tool is put away.
//! - What is chosen on the graph belongs in the tool's own fields. Nothing tells when a drag
//!   has ended, so each movement would be a step of its own to undo.
//! - Points go by their frames. The graph can change to another quantity or object at any
//!   time, and may then have no point in a frame.
//!
//! Keep in mind:
//! - Write every number that a person reads through one of these, so that it follows the units,
//!   the figures and the decimal sign that were chosen in “Units and numbers”:
//!   [`told`] for a value with its ±, [`told_up`] for a limit or a ± that stands by itself,
//!   [`told_as_typed`] for what somebody typed, [`notation::seconds`] for a moment, [`told_angle`] and
//!   [`notation::degrees`] for angles, [`notation::written`] for a text with plain numbers in
//!   it, and [`Along`] for the axis of a graph. Give them SI units, and the unit of length of
//!   the project. Put [`notation::typed`] before the parser of a number that is typed,
//!   or read one without a unit with [`notation::number`], and put
//!   [`notation::in_equations`] beside a field for an equation. A column stays in SI: the table
//!   turns it.
//! - From `ui` a tool may use only what `ui/mod.rs` hands out: [`Plugin`] and what it draws
//!   with, `theme`, and a few parts that show text. Nothing of one tool may be handed out in
//!   this file, or used by another. `crates/core/tests/modules.rs` checks the order of the
//!   modules, and that no tool is named outside its folder but here.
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
//! - What belongs to several clips of an experiment is lost on the next one, unless
//!   [`Plugin::go_along`] keeps it.
//! - Never wait. Decoding goes into [`Work`] for [`Session::start_work`]. It takes the
//!   place of any work that is going, another tool's too.
//! - The project may have changed since the work began. Note [`Session::revision`] or
//!   the scale at the start, and compare it in [`Plugin::hear`]. Another object may have
//!   been chosen too, which changes neither, so note [`Session::chosen_object`] as well.
//! - A tool that changes how the video looks gives an [`Effect`] with [`Plugin::effect`],
//!   and draws nothing itself. `filtering/` is the example.
//! - [`Plugin::columns`] is asked again only after a change to the project, an answer or
//!   the choice of another object.
//! - What was worked out for a frame without a point is no measurement. Give it with
//!   [`Plugin::estimates`], never with a column.
//! - The video and what is saved from it draw the tracks. [`Plugin::trails`] says how, by
//!   the numbers of the objects. Places to check stay to be seen in all of it.
//! - Say what every number is in, how sure it is, and what that leaves out. For a
//!   column, [`Column::with_note`] puts that into the saved table. Begin it with the
//!   name of the tool, as it stands among notes on other columns.
//!
//! [`told`]: crate::model::told
//! [`told_up`]: crate::model::told_up
//! [`told_as_typed`]: crate::model::told_as_typed
//! [`notation::number`]: tracker_core::notation::number
//! [`told_angle`]: crate::model::told_angle
//! [`Along`]: crate::ui::Along
//! [`notation::seconds`]: tracker_core::notation::seconds
//! [`notation::degrees`]: tracker_core::notation::degrees
//! [`notation::written`]: tracker_core::notation::written
//! [`notation::typed`]: tracker_core::notation::typed
//! [`notation::in_equations`]: tracker_core::notation::in_equations
//! [`Session::set_part`]: crate::model::Session::set_part
//! [`Session::adjust_part`]: crate::model::Session::adjust_part
//! [`Session::chosen_object`]: crate::model::Session::chosen_object
//! [`Session::settle`]: crate::model::Session::settle
//! [`Session::start_work`]: crate::model::Session::start_work
//! [`Session::revision`]: crate::model::Session::revision
//! [`Session::step`]: crate::model::Session::step
//! [`Work`]: crate::model::Work
//! [`Effect`]: crate::model::Effect
//! [`Column::with_note`]: tracker_core::table::Column::with_note

mod any_graph;
mod arrows;
mod bounces;
mod brightness;
mod camera;
mod centre_of_mass;
mod circle;
mod collisions;
mod column;
mod drawings;
mod energy;
mod film;
mod filtering;
mod forces;
mod frequencies;
mod gaps;
mod gradient;
mod guide;
mod own_curve;
mod own_data;
mod predict;
mod protractor;
mod relative;
mod repeats;
mod spectrum;
mod statistics;
mod steady_camera;
mod table;
mod tape;
mod trails;
mod travelled;
mod turning;
mod units_and_numbers;

pub use crate::ui::{Canvas, GraphCanvas, GraphLine, Grip, Pasted, Plugin, Touch, dashed};

/// Every tool, new for each clip. The window sorts them by name.
pub fn all() -> Vec<Box<dyn Plugin>> {
    vec![
        // One to a line. This comment keeps them so.
        Box::<bounces::Bounces>::default(),
        Box::<any_graph::AnyGraph>::default(),
        Box::<arrows::Arrows>::default(),
        Box::<brightness::Brightness>::default(),
        Box::<camera::Camera>::default(),
        Box::<centre_of_mass::CentreOfMass>::default(),
        Box::<circle::FitCircle>::default(),
        Box::<collisions::Collisions>::default(),
        Box::<column::CalculatedColumn>::default(),
        Box::<drawings::DrawOnVideo>::default(),
        Box::<energy::Energy>::default(),
        Box::<film::SaveFilm>::default(),
        Box::<filtering::ChangePicture>::default(),
        Box::<forces::Forces>::default(),
        Box::<frequencies::Frequencies>::default(),
        Box::<gaps::Gaps>::default(),
        Box::<gradient::Gradient>::default(),
        Box::<travelled::PathTravelled>::default(),
        Box::<predict::Predict>::default(),
        Box::<guide::Guided>::default(),
        Box::<own_curve::OwnCurve>::default(),
        Box::<own_data::OwnData>::default(),
        Box::<protractor::Protractor>::default(),
        Box::<relative::RelativeMotion>::default(),
        Box::<repeats::RepeatRuns>::default(),
        Box::<spectrum::SpectrumTool>::default(),
        Box::<statistics::Statistics>::default(),
        Box::<steady_camera::SteadyCamera>::default(),
        Box::<table::DataTable>::default(),
        Box::<tape::TapeMeasure>::default(),
        Box::<trails::Trails>::default(),
        Box::<turning::Turns>::default(),
        Box::<units_and_numbers::UnitsAndNumbers>::default(),
    ]
}

#[cfg(test)]
mod tests;
