//! Video motion analysis without a window.
//!
//! Pixel coordinates run right and down. A pixel covers `[i, i + 1)`, so the
//! centre of the first pixel is `(0.5, 0.5)`. World coordinates run right and
//! up, as on a graph.

pub mod analysis;
pub mod bodies;
pub mod calibration;
pub mod clip;
pub mod custom;
#[cfg(not(target_arch = "wasm32"))]
pub mod demo;
pub mod drawing;
pub mod export;
pub mod expr;
#[cfg(not(target_arch = "wasm32"))]
pub mod film;
pub mod filters;
pub mod fit;
pub mod follow;
pub mod gaps;
pub mod geom;
pub mod image;
pub mod import;
pub mod kinematics;
pub mod light;
pub mod measure;
pub mod notation;
pub mod practicals;
pub mod predict;
pub mod project;
pub mod sequence;
pub mod sheet;
pub mod spectrum;
pub mod stats;
pub mod steady;
pub mod synth;
pub mod table;
pub mod track;
pub mod trail;
pub mod video;

/// The program's full name, wherever it is shown.
pub const NAME: &str = "Open Physics Tracker";
