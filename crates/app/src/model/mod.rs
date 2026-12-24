//! What the window knows and how it changes.
//!
//! Nothing here draws, reads files, runs threads or decodes video, so that a
//! version for the browser can share it. Work of that kind is asked for with a
//! [`Job`] and its results come back as [`News`].

mod history;
mod job;
mod length;
mod pictures;
#[cfg(test)]
mod testing;
mod words;

pub use history::History;
pub use job::{Clip, Engine, Job, News, NoVideo, Opened, Picture, Version, is_project};
pub use length::Unit;
pub use pictures::Pictures;
pub use words::{
    advice, curve_hint, curve_name, equation, main_parameter, parameters, tidy_unit, told,
};
