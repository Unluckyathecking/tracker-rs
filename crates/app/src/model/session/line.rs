//! What the project keeps about the line of known length, apart from the scale.

use super::Session;
use serde::{Deserialize, Serialize};
use tracker_core::calibration::Scale;

const KEY: &str = "length line";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Kept {
    hidden: bool,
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
}
