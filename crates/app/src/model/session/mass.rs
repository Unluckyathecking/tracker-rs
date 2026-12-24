//! The masses of the objects, asked for by what needs them.

use super::Session;
use tracker_core::geom::Measured;

impl Session {
    /// The mass of an object in kilograms, if anybody has typed it.
    pub fn mass(&self, place: usize) -> Option<Measured> {
        self.project().objects.get(place)?.mass
    }

    /// All that is typed until [`Self::settle`] is one step to undo.
    pub fn set_mass(&mut self, place: usize, mass: Measured) {
        let is_there = place < self.project().objects.len();
        if self.is_settled() && is_there && self.mass(place) != Some(mass) {
            self.adjust("mass of an object", |p| p.objects[place].mass = Some(mass));
        }
    }
}
