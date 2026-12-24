//! The window of the video motion tracker.

pub mod lab;
pub mod model;
pub mod native;
pub mod tools;
pub mod ui;

pub use tracker_core::NAME;

/// The ending of a project's file name.
pub const PROJECT_ENDING: &str = "motion";
