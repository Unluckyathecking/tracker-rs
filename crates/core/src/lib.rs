//! Video motion analysis without a window.
//!
//! Pixel coordinates run right and down. A pixel covers `[i, i + 1)`, so the
//! centre of the first pixel is `(0.5, 0.5)`. World coordinates run right and
//! up, as on a graph.

pub mod analysis;
pub mod calibration;
pub mod demo;
pub mod fit;
pub mod follow;
pub mod geom;
pub mod image;
pub mod kinematics;
pub mod project;
pub mod synth;
pub mod track;
pub mod video;
