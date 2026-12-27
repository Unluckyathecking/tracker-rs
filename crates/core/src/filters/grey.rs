//! Greyscale.

use super::lookup::Lookup;
use super::{Clip, Describe, FilterError, NEUTRAL, Step};
use serde::{Deserialize, Serialize};

/// Takes the colour away and leaves brightness as it was.
///
/// Tracking: does not move an object. One that differs from what is behind it only
/// in colour will disappear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Greyscale {}

impl Describe for Greyscale {
    fn example(_: Clip) -> Self {
        Self {}
    }

    fn prepare(&self, _: Clip) -> Result<Box<dyn Step>, FilterError> {
        Ok(Box::new(Lookup::new(|v| v, |_| f64::from(NEUTRAL), None)))
    }
}
