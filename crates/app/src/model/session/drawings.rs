//! What a person has drawn on the clip. The tools give it, and a video that is saved has it.

use super::Session;
use tracker_core::drawing::Drawing;

impl Session {
    pub fn drawings(&self) -> &[Drawing] {
        &self.tools.drawings
    }

    pub fn set_drawings(&mut self, drawings: Vec<Drawing>) {
        self.tools.drawings = drawings;
    }
}
