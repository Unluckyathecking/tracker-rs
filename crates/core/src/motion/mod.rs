//! Motion worked out from equations, to set beside the motion measured.
//!
//! A model is in the project's unit of length, counts from its axes, and its `t` is
//! the `t` of the project's graphs. Angles are in radians, anticlockwise from x.
//! In its formulas every other name is a number of the model, see [`Number`].
//!
//! - Equations give the position itself: x and y, or r and theta.
//! - Forces or accelerations give how the velocity changes, and the motion is worked
//!   out step by step. [`XY`], [`POLAR`] and [`BETWEEN`] list the names they can use.
//!
//! Each such motion is worked out twice, the second time far more carefully, and is
//! refused where the two differ. What neither can see is a push that is over within a
//! sixteenth of the time from one frame to the next.
//!
//! Nothing here is a measurement. So a result has types of its own, without
//! uncertainties, which nothing that takes measurements accepts.

mod error;
mod forces;
mod formulas;
mod predict;
mod sight;
mod solve;
mod start;
mod track;

pub use error::MotionError;
pub use formulas::{BETWEEN, POLAR, XY};
pub use predict::{Moment, Path, Prediction};
pub use start::Measurement;
pub use track::{ModelPlace, ModelTrack};

use serde::{Deserialize, Serialize};

/// The part of a project that holds its models.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Motions {
    pub models: Vec<MotionModel>,
    /// Models that were turned into tracks, and no longer change.
    pub tracks: Vec<ModelTrack>,
}

/// Equations for a motion. Work them out with
/// [`Project::predict`](crate::project::Project::predict).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionModel {
    pub name: String,
    pub numbers: Vec<Number>,
    pub motion: Motion,
    /// The frame it starts from, where starting values hold.
    pub first: usize,
    /// The last frame it runs to.
    pub last: usize,
}

/// A number that formulas use by name, for a person to change.
/// [`MotionModel::missing`] lists those still to be given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Number {
    pub name: String,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Motion {
    /// Two formulas in `t`, for x and y or for r and theta.
    Position {
        axes: Axes,
        formulas: [String; 2],
    },
    Forces(Forces),
}

/// Which directions a pair of formulas is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axes {
    /// Along x and along y.
    #[default]
    Xy,
    /// Away from where the axes cross, and anticlockwise around it.
    Polar,
}

/// What a body's formulas give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Law {
    /// To be divided by the mass. For its unit see [`force_unit`].
    #[default]
    Force,
    Acceleration,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Forces {
    pub axes: Axes,
    pub law: Law,
    /// One, or two.
    pub bodies: Vec<Body>,
    /// A force between two bodies, along the line that joins them. Above zero it
    /// pushes them apart. It acts on both alike, in opposite directions. Always a
    /// force, so both need a mass.
    pub between: Option<String>,
}

/// Something that moves under forces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Body {
    pub name: String,
    /// Along each of the axes.
    pub formulas: [String; 2],
    /// In kilograms, as a formula of the model's numbers. Without it, the mass of the
    /// object that it starts from.
    pub mass: Option<String>,
    pub start: Start,
}

/// Where a body is in the first frame, and how it moves there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Start {
    /// Formulas of the model's numbers: x and y with vx and vy, or r and theta with vr
    /// and omega.
    Typed {
        place: [String; 2],
        velocity: [String; 2],
    },
    /// The measured place and velocity of the tracked object with this name.
    Object(String),
}

/// The unit of a force whose lengths are in the given unit. In newtons only for
/// metres, so show it where a force is typed.
pub fn force_unit(length: &str) -> String {
    if length == "m" {
        "N".into()
    } else {
        format!("kg {length}/s^2")
    }
}
