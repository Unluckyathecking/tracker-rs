//! What the tool for relative motion saves.

use crate::model::{Listed, Session};
use serde::{Deserialize, Serialize};

pub const KEY: &str = "relative";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The number of the object to measure from, which stays its own when others are
    /// removed. Nothing is worked out until it is chosen.
    pub from: Option<u32>,
    /// Whether that object stands still in reality, so that what it seems to do is what the
    /// camera did.
    pub is_fixed: bool,
}

impl Settings {
    pub fn of(session: &Session) -> Result<Self, String> {
        session.part(KEY)
    }

    /// Whether the last object stood still says nothing about this one.
    pub fn set_from(session: &mut Session, from: Option<u32>) -> Result<(), String> {
        let is_same = Self::of(session)?.from == from;
        if is_same {
            return Ok(());
        }
        let settings = Self {
            from,
            is_fixed: false,
        };
        session.set_part(KEY, "object to measure from", &settings)
    }

    pub fn set_fixed(session: &mut Session, is_fixed: bool) -> Result<(), String> {
        let settings = Self::of(session)?;
        session.set_part(
            KEY,
            "camera that moves",
            &Self {
                is_fixed,
                ..settings
            },
        )
    }
}

/// The object with this number, if it is still there.
pub fn listed(session: &Session, number: u32) -> Option<&Listed> {
    session.objects().iter().find(|o| o.number == number)
}
