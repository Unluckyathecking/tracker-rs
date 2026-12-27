//! Brightness and contrast.

use super::lookup::Lookup;
use super::{BLACK, Clip, Describe, FilterError, Step, WHITE, within};
use serde::{Deserialize, Serialize};

/// Makes the picture brighter or darker, and differences stronger or weaker.
///
/// Tracking: does not move an object while nothing is cut off at full black or
/// white. If this filter and those before it cut the darkest or lightest parts off,
/// there is a caution. On a patterned background that moved the centre of a large,
/// faint ball by 1.1 pixels. Weak contrast rounds nearby greys to the same one: at
/// 0.1 that moved it by 0.05 of a pixel, and with less there is a caution.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Levels {
    /// Grey levels to add, from -128 to 128. Zero changes nothing.
    pub brightness: f64,
    /// What to multiply differences from mid grey by, from 0.1 to 10. One changes
    /// nothing.
    pub contrast: f64,
}

impl Describe for Levels {
    fn example(_: Clip) -> Self {
        Self {
            brightness: 10.0,
            contrast: 1.05,
        }
    }

    fn prepare(&self, _: Clip) -> Result<Box<dyn Step>, FilterError> {
        within("Brightness", self.brightness, -128.0, 128.0)?;
        within("Contrast", self.contrast, 0.1, 10.0)?;
        let middle = f64::from(BLACK) / 2.0 + f64::from(WHITE) / 2.0;
        let new = |v: f64| (v - middle) * self.contrast + middle + self.brightness;
        Ok(Box::new(Lookup::new(new, |v| v, None)))
    }
}
