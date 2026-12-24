//! What a doubt about a fit means for the numbers that come from it.

use crate::fit::{Doubt, Fit};
use crate::geom::Measured;
use crate::table::Value;

impl Doubt {
    /// Whether it is a warning. The others only help to read the uncertainties.
    pub fn is_warning(self) -> bool {
        match self {
            Self::Misses => true,
            Self::Linked | Self::TooShort => false,
        }
    }

    /// Whether to say it when `all` of these are known. That there may be too few points to
    /// tell adds nothing once the curve is known to miss them. A link that was found does.
    pub fn is_worth_saying(self, all: &[Self]) -> bool {
        self != Self::TooShort || !all.contains(&Self::Misses)
    }

    /// Whether the uncertainties are known to be too small, not only perhaps.
    fn understates(self) -> bool {
        match self {
            Self::Misses => true,
            Self::Linked | Self::TooShort => false,
        }
    }
}

impl Fit {
    /// Any number worked out from this fit, ready to be shown: a parameter, or what follows
    /// from one, such as g, a gradient, an area or how far off a run lies. If the fit misses
    /// its points, the uncertainty is only a lower limit. Do not use [`Value::measured`]
    /// for these, as it cannot know that.
    pub fn value(&self, found: Measured) -> Option<Value> {
        let value = Value::measured(found)?;
        Some(if self.understates() {
            value.at_least()
        } else {
            value
        })
    }

    pub(super) fn understates(&self) -> bool {
        self.doubts.iter().any(|doubt| doubt.understates())
    }
}
