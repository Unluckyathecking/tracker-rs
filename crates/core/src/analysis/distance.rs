//! How far the line of known length was from the camera, beside the motion.

use crate::calibration::Scale;
use crate::notation::written;
use crate::project::Project;
use serde::{Deserialize, Serialize};

/// In metres. Nobody films anything from further away.
pub const FARTHEST: f64 = 10_000.0;

const UNREADABLE: &str = "What this project says about the length line cannot be read. \
    It may come from a newer version of this program. Check how far the line was from the \
    camera, as lengths are wrong if it was not as far as the motion.";

/// Whether the known length was as far from the camera as the motion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Distance {
    /// Nobody has said.
    #[default]
    Unknown,
    Same,
    /// Metres from the camera to the line and to the motion, or 0 if not known.
    Other {
        line: f64,
        motion: f64,
    },
}

/// What a project keeps about its line of known length, apart from the scale.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AboutLine {
    pub hidden: bool,
    pub distance: Distance,
}

impl AboutLine {
    /// Of the project's part with this in it.
    pub const KEY: &'static str = "length line";
}

impl Distance {
    /// This comes from a file, so its numbers can be anything.
    pub fn checked(self) -> Self {
        let right = |far: f64| (0.0..=FARTHEST).contains(&far);
        match self {
            Self::Other { line, motion } if !(right(line) && right(motion)) => Self::Other {
                line: 0.0,
                motion: 0.0,
            },
            distance => distance,
        }
    }

    /// What it does to the results, if they are wrong because of it.
    pub fn doubt(self) -> Option<String> {
        let Self::Other { line, motion } = self else {
            return None;
        };
        if line <= 0.0 || motion <= 0.0 {
            return Some(
                "The line was not as far from the camera as the motion. Lengths, speeds and \
                 accelerations are too large if the motion was nearer, and too small if it was \
                 further away. Times are not affected. The ± does not cover this. In the \
                 window, at the Length step, you can type both distances to see by how much."
                    .into(),
            );
        }
        // A thing twice as far away looks half as big.
        let (size, put_right, by, place) = if line > motion {
            ("large", "divide", line / motion, "nearer to")
        } else {
            ("small", "multiply", motion / line, "further from")
        };
        let by = told(by);
        (by != "1").then(|| {
            format!(
                "Every length is too {size}: {put_right} it by about {by}. Do the same with \
                 speeds, accelerations and their ±, as the motion was {place} the camera than \
                 the line. Times are not affected. The ± does not cover this."
            )
        })
    }

    /// Whether somebody has said that both were as far away.
    fn is_same(self) -> bool {
        self != Self::Unknown && self.doubt().is_none()
    }
}

/// Close to 1 every place counts.
fn told(factor: f64) -> String {
    let told = format!("{factor:.3}");
    written(told.trim_end_matches('0').trim_end_matches('.'))
}

impl Project {
    /// Of the line that the scale comes from, if it does.
    fn distance(&self) -> Result<Distance, String> {
        if !matches!(self.calibration.scale, Some(Scale::Line { .. })) {
            return Ok(Distance::Unknown);
        }
        let about: AboutLine = self.part(AboutLine::KEY)?;
        Ok(about.distance.checked())
    }

    /// Why every length is wrong, if the line of known length was not as far from the
    /// camera as the motion. [`Analysis`](super::Analysis) has it too.
    pub fn distance_doubt(&self) -> Option<String> {
        match self.distance() {
            Ok(distance) => distance.doubt(),
            // It may say that every length is wrong.
            Err(_) => Some(UNREADABLE.into()),
        }
    }

    pub(super) fn not_covered(&self) -> String {
        let is_as_far = self.distance().is_ok_and(Distance::is_same);
        self.calibration.not_covered(is_as_far)
    }
}
