//! What the project keeps about the line of known length, apart from the scale.

use super::Session;
use crate::model::Distance;
use serde::{Deserialize, Serialize};
use tracker_core::calibration::Scale;
use tracker_core::project::Project;

const KEY: &str = "length line";

const UNREADABLE: &str = "What this project says about the length line cannot be read. \
    It may come from a newer version of this program. Check how far the line was from the \
    camera, as lengths are wrong if it was not as far as the motion.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Kept {
    hidden: bool,
    distance: Distance,
}

/// Keep what was said about a new line, together with its length.
pub(super) fn keep(project: &mut Project, distance: Distance) {
    if let Ok(kept) = project.part::<Kept>(KEY) {
        // `set_distance` has tried this already.
        let _ = project.set_part(KEY, &Kept { distance, ..kept });
    }
}

impl Session {
    fn kept(&self) -> Result<Kept, String> {
        self.part(KEY)
    }

    /// Whether the scale comes from a line.
    pub fn has_line(&self) -> bool {
        let scale = self.project().calibration.scale;
        matches!(scale, Some(Scale::Line { .. }))
    }

    /// Whether the user does not want to see the line, except to change it.
    pub fn is_line_hidden(&self) -> bool {
        self.kept().unwrap_or_default().hidden
    }

    pub fn hide_line(&mut self, hidden: bool) -> Result<(), String> {
        let label = if hidden {
            "hiding the line"
        } else {
            "showing the line"
        };
        let kept = self.kept()?;
        self.set_part(KEY, label, &Kept { hidden, ..kept })
    }

    /// How far away the line was: the one just drawn, or the one in use.
    pub fn distance(&self) -> Distance {
        if self.is_drafting() {
            self.asked
        } else {
            self.kept().unwrap_or_default().distance.checked()
        }
    }

    /// Call [`Session::settle`] after the last of several changes. For a new line it is
    /// kept once its length is set.
    pub fn set_distance(&mut self, distance: Distance) -> Result<(), String> {
        let kept = self.kept()?;
        let kept = Kept { distance, ..kept };
        if self.is_drafting() {
            self.project().clone().set_part(KEY, &kept)?;
            self.asked = distance;
            return Ok(());
        }
        self.adjust_part(KEY, "distance from the camera", &kept)
    }

    /// What the distance of the line in use does to the results, if it is not that of
    /// the motion.
    pub fn distance_doubt(&self) -> Option<String> {
        if !self.has_line() {
            return None;
        }
        match self.kept() {
            Ok(kept) => kept.distance.checked().doubt(),
            // It may say that every length is wrong.
            Err(_) => Some(UNREADABLE.into()),
        }
    }
}
