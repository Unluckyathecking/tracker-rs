//! The usual mistakes in filming and measuring, and one thing to check for each.
//!
//! Many mistakes look just like real physics: a ball falls slowly in slow motion,
//! but so does a weight on a pulley. So a note asks the student to check something in
//! the video or on the camera. It never says what the result should be and never
//! offers a corrected value, as that would hand over the expected answer.
//!
//! Some mistakes leave nothing in one object's points to tell them by: a scale at
//! another distance from the camera, a bulging lens, and a camera that turns.
//!
//! So no advice does not mean no problem, and must never be shown as if it did. The
//! mistakes looked for are missed at times too. On made-up clips, lengths 100 times too
//! long went unnoticed in 18 % of those in which nothing falls, and a shaking camera in
//! 26 % of those with rough clicks or a poor lens.

mod curve;
mod ending;
mod fall;
mod motion;
mod shake;
mod size;

use crate::analysis::Analysis;
use crate::project::{Project, TrackedObject};
use motion::Motion;

/// Something that may be wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// One to three short sentences for the user.
    pub text: String,
    /// The frame that shows it, if one does.
    pub frame: Option<usize>,
    pub fix: Fix,
}

/// Where the user can check it and put it right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// The length of the scale and its unit.
    CheckScale,
    /// The frames a second it was filmed at.
    CheckFilmedAt,
    /// The tilt of the axes.
    CheckAxes,
    /// The video, at the frame that shows it.
    Look,
    /// Go to this frame and click the object.
    Click(usize),
    /// Use no frame after this one.
    EndAt(usize),
    /// Fit all the points and not only a part.
    FitAll,
    /// Only a new video helps.
    FilmAgain,
}

/// Whether the user wants a frame.
fn is_wanted(project: &Project, object: &TrackedObject, frame: usize) -> bool {
    project.range.is_none_or(|range| range.uses(frame)) && !object.left_out.contains(&frame)
}

/// Notes on one object of a project, the most important first. `analysis` is what
/// [`Project::analyse`] gave for it. None means only that no mistake was noticed.
pub fn advise(project: &Project, object: &TrackedObject, analysis: &Analysis) -> Vec<Note> {
    let motion = Motion::of(project, object, analysis);
    let motion = motion.as_ref();
    // At most one of these, as each of them explains an odd size.
    let speed = motion.and_then(|m| fall::wrong_size(project, m));
    [
        speed.or_else(|| motion.and_then(|m| size::note(analysis, m))),
        shake::note(project, object),
        curve::note(project, object, analysis),
        motion.and_then(|m| fall::tilted(project, m)),
        ending::note(project, object, analysis),
    ]
    .into_iter()
    .flatten()
    .collect()
}
