//! Why a model cannot be worked out, in words for its user.

use super::formulas::MAX_NUMBERS;
use crate::calibration::CalibrationError;
use crate::expr::ExprError;
use thiserror::Error;

#[derive(Clone, Debug, Error, PartialEq)]
pub enum MotionError {
    #[error("In the formula for {what}: {error}")]
    Formula { what: String, error: ExprError },
    #[error("Give a value for {}.", .0.join(" and "))]
    Missing(Vec<String>),
    #[error(
        "{0} cannot be the name of a number. Use a letter or a word that has no other meaning in these formulas, and use it once."
    )]
    BadName(String),
    #[error("The value of {0} has to be an ordinary number.")]
    BadNumber(String),
    #[error("A model can have at most {MAX_NUMBERS} numbers.")]
    TooManyNumbers,
    #[error("A model needs one body or two.")]
    BadCount,
    #[error("A force between bodies needs two of them.")]
    Alone,
    #[error("{0} needs a mass, in kilograms.")]
    NoMass(String),
    #[error("The mass of {0} has to be a number above zero.")]
    BadMass(String),
    #[error(
        "There is no value for {0}. Check for a division by zero or the root of a negative number."
    )]
    NoStart(String),
    #[error("No tracked object is called {0}. Choose which one to start from.")]
    NoObject(String),
    #[error("More than one tracked object is called {0}. Give them different names.")]
    TwoObjects(String),
    #[error("{name} has no position in use in frame {frame}. Start from a frame where it has one.")]
    NoPlace { name: String, frame: usize },
    #[error(
        "The speed of {name} in frame {frame} is not known, as there are too few positions near it. Start from another frame."
    )]
    NoSpeed { name: String, frame: usize },
    #[error("The video does not have all the frames that this model runs over.")]
    NoFrames,
    #[error("The scale or the axes are not ready. {0}")]
    Calibration(#[from] CalibrationError),
    #[error(
        "The formula for {what} has no value at t = {time:.4} s. Check for a division by zero or the root of a negative number, or end the model earlier."
    )]
    NoValue { what: String, time: f64 },
    #[error(
        "A force has no value at t = {0:.4} s. Check for a division by zero or the root of a negative number, or end the model earlier."
    )]
    NoForce(f64),
    #[error(
        "The motion cannot be followed past t = {0:.4} s. A force there grows without limit, or keeps jumping from one value to another. For friction that brings something to rest, use a force that stops with it, such as if(vx > 0, -F, 0). Or end the model earlier."
    )]
    Lost(f64),
    #[error(
        "From t = {0:.4} s this motion depends too much on tiny differences to be worked out accurately. End the model earlier, or start it differently."
    )]
    Unsure(f64),
    #[error("This model is too much work. Use shorter formulas or fewer frames.")]
    TooMuchWork,
    #[error("None of this model is near the picture, so there is no track to make.")]
    OutOfSight,
}
