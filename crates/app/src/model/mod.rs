//! What the window knows and how it changes.
//!
//! Nothing here draws, reads files, runs threads or decodes video, so that a
//! version for the browser can share it. Work of that kind is asked for with a
//! [`Job`] and its results come back as [`News`].

mod axis;
mod changed;
mod colour;
mod desk;
mod distance;
mod effect;
mod graph;
mod history;
mod job;
mod left_behind;
mod length;
mod number;
mod pictures;
mod report;
mod session;
#[cfg(test)]
pub(crate) mod testing;
mod words;
mod work;

pub use axis::{Axis, in_words, power_of, unit_of_powers};
pub use changed::Edition;
pub use colour::{Shown, for_screen};
pub use desk::{Busy, Desk, Leaving, Request};
pub use distance::read_distance;
pub use effect::{Before, Effect, Maker, Makers, NoPicture};
pub use graph::{Dot, Graph, Kind, Way, quantity};
pub use history::History;
pub use job::{
    Clip, Engine, Job, News, NoVideo, Opened, Picture, Placed, TableToSave, Version, Wanted,
    is_project,
};
pub use left_behind::{Decision, LeftBehind, Unreadable};
pub use length::Unit;
pub use pictures::Pictures;
pub use report::{Report, in_short};
pub use session::{
    Aim, Among, Corrected, End, Estimated, Estimates, LOOKS, Limits, LineBefore, Listed,
    MOST_GRAPHS, Pace, Painted, Placing, Range, Remark, Session, Step, Tool, Trouble, moved,
    read_end, zoomed,
};
pub use words::{
    advice, curve_hint, curve_name, equation, main_parameter, parameters, tidy_unit, told,
    told_angle, told_as_typed, told_up,
};
pub use work::{Answer, TableFile, Work};

use std::path::Path;

/// The name of a file without its folder, for people.
fn name(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}
