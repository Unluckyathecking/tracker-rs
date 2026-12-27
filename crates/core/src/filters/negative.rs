//! Negative.

use super::lookup::Lookup;
use super::{BLACK, Clip, Describe, FilterError, NEUTRAL, Step, WHITE};
use serde::{Deserialize, Serialize};

/// Swaps light and dark, and each colour for its opposite.
///
/// Tracking: does not move an object. After a filter that brightened the picture, it
/// can cut off the lightest parts, and then gives a caution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Negative {}

impl Describe for Negative {
    fn example(_: Clip) -> Self {
        Self {}
    }

    fn prepare(&self, _: Clip) -> Result<Box<dyn Step>, FilterError> {
        Ok(Box::new(Lookup::new(
            |v| f64::from(BLACK) + f64::from(WHITE) - v,
            // Greys must stay grey, so turn about their value.
            |v| 2.0 * f64::from(NEUTRAL) - v,
            None,
        )))
    }
}
