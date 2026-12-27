//! Highlights and shadows.

use super::lookup::Lookup;
use super::{BLACK, Clip, Describe, FilterError, Step, WHITE, within};
use serde::{Deserialize, Serialize};

/// Brightens or darkens the dark parts and the light parts separately. Black and
/// white stay where they are, so nothing is cut off.
///
/// Tracking: over a plain background it does not move an object. Over a pattern,
/// changing some greys more than others makes one side of the object count more
/// than the other. The larger or fainter the object, the further that moves its
/// centre: by up to 0.7 of a pixel at the strongest settings, for a ball of radius
/// 20 that differs from its background by 80 grey levels, over a pattern of up to
/// 24 either way.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shades {
    /// From -1, darkest, to 1, lightest. Zero changes nothing.
    pub shadows: f64,
    /// From -1, darkest, to 1, lightest. Zero changes nothing.
    pub highlights: f64,
}

const CAUTION: &str = "Changing highlights or shadows can move the centre of an object on a patterned background, most of all if it is large or faint.";

impl Describe for Shades {
    fn example(_: Clip) -> Self {
        Self {
            shadows: 0.5,
            highlights: 0.0,
        }
    }

    fn prepare(&self, _: Clip) -> Result<Box<dyn Step>, FilterError> {
        within("Shadows", self.shadows, -1.0, 1.0)?;
        within("Highlights", self.highlights, -1.0, 1.0)?;
        let (black, range) = (f64::from(BLACK), f64::from(WHITE - BLACK));
        // Each hump is largest a third of the way from its own end. At settings up
        // to 1 the slope never goes below zero, so lighter always stays lighter.
        let curve = |v: f64| {
            let x = (v - black) / range;
            if !(0.0..=1.0).contains(&x) {
                return v;
            }
            let shadows = self.shadows * x * (1.0 - x).powi(2);
            let highlights = self.highlights * x.powi(2) * (1.0 - x);
            black + range * (x + shadows + highlights)
        };
        let changes = self.shadows != 0.0 || self.highlights != 0.0;
        let caution = changes.then_some(CAUTION);
        Ok(Box::new(Lookup::new(curve, |v| v, caution)))
    }
}
