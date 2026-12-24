//! How far the known length was from the camera, beside the motion.

use serde::{Deserialize, Serialize};

/// In metres. Nobody films anything from further away.
pub const FARTHEST: f64 = 10_000.0;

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
                 further away. ± does not cover this. At the Length step you can type both \
                 distances to see by how much."
                    .into(),
            );
        }
        // A thing twice as far away looks half as big.
        let percent = 100.0 * (line / motion - 1.0);
        let (size, place) = if percent > 0.0 {
            ("large", "nearer to")
        } else {
            ("small", "further from")
        };
        (line != motion).then(|| {
            format!(
                "Every length is about {} % too {size}. So are speeds and accelerations, as the \
                 motion was {place} the camera than the line. ± does not cover this.",
                told(percent.abs())
            )
        })
    }
}

/// Two figures are more than anybody knows.
fn told(percent: f64) -> String {
    match percent {
        p if p < 0.1 => "0.1".into(),
        p if p < 9.95 => format!("{p:.1}"),
        p => format!("{p:.0}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doubt(line: f64, motion: f64) -> String {
        Distance::Other { line, motion }.doubt().unwrap()
    }

    /// A metre at 2 m looks as long as 1.25 m do at 2.5 m, so with the line there
    /// everything reads a quarter too large.
    #[test]
    fn a_nearer_motion_reads_too_large_and_a_further_one_too_small() {
        let near = doubt(2.5, 2.0);
        assert!(near.contains("25 % too large") && near.contains("nearer to"));
        let far = doubt(2.0, 2.5);
        assert!(far.contains("20 % too small") && far.contains("further from"));
        assert!(doubt(2.0, 1.96).contains("2.0 % too large"));
    }

    #[test]
    fn only_a_no_puts_the_results_in_doubt() {
        assert_eq!(Distance::Unknown.doubt(), None);
        assert_eq!(Distance::Same.doubt(), None);
        let same = Distance::Other {
            line: 2.0,
            motion: 2.0,
        };
        assert_eq!(same.doubt(), None);
        for (line, motion) in [(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)] {
            assert!(doubt(line, motion).starts_with("The line was not as far"));
        }
    }

    #[test]
    fn distances_that_make_no_sense_leave_the_no() {
        for (line, motion) in [(-1.0, 2.0), (f64::NAN, 1.0), (1.0, 1e300)] {
            let checked = Distance::Other { line, motion }.checked();
            assert_eq!(checked.doubt().unwrap(), doubt(0.0, 0.0));
        }
    }
}
