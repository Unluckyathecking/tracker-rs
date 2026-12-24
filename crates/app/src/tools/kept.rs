//! A numbered list of what a measuring tool has measured, kept in the project.

use super::ends::End;
use crate::model::Session;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// More would hide the picture.
pub const MOST: usize = 50;

/// One of them.
pub trait Kept: Clone + PartialEq + Serialize + DeserializeOwned {
    /// Of the tool.
    const KEY: &'static str;
    /// What one is called, such as `tape`.
    const WHAT: &'static str;
    // For "Undo".
    const ADD: &'static str;
    const MOVE: &'static str;
    const DELETE: &'static str;

    /// Kept when another is deleted, as it may be written down somewhere.
    fn number(&self) -> u32;

    fn ends(&self) -> Vec<&End>;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct All<T> {
    pub all: Vec<T>,
}

impl<T> Default for All<T> {
    fn default() -> Self {
        Self { all: Vec::new() }
    }
}

impl<T: Kept> All<T> {
    pub fn of(session: &Session) -> Result<Self, String> {
        let kept: Self = session.part(T::KEY)?;
        let is_right = |(k, one): (usize, &T)| {
            let before = k.checked_sub(1).map_or(0, |k| kept.all[k].number());
            one.number() > before && one.ends().iter().all(|end| end.is_inside(session))
        };
        if kept.all.len() <= MOST && kept.all.iter().enumerate().all(is_right) {
            Ok(kept)
        } else {
            Err(format!(
                "The {}s in this project make no sense, so they are not shown.",
                T::WHAT
            ))
        }
    }

    /// Put another on the picture. `make` is given its number.
    pub fn add(session: &mut Session, make: impl FnOnce(u32) -> T) -> Result<(), String> {
        let mut kept = Self::of(session)?;
        let last = kept.all.last().map_or(0, T::number);
        let number = last.checked_add(1).filter(|_| kept.all.len() < MOST);
        let number = number.ok_or_else(|| {
            let what = T::WHAT;
            format!("There is no room for more {what}s. Delete one first.")
        })?;
        kept.all.push(make(number));
        session.set_part(T::KEY, T::ADD, &kept)
    }

    pub fn delete(session: &mut Session, number: u32) -> Result<(), String> {
        let mut kept = Self::of(session)?;
        kept.all.retain(|one| one.number() != number);
        session.set_part(T::KEY, T::DELETE, &kept)
    }

    /// While something is dragged. Call [`Session::settle`] after it.
    pub fn change(session: &mut Session, changed: T) -> Result<(), String> {
        let mut kept = Self::of(session)?;
        for one in &mut kept.all {
            if one.number() == changed.number() {
                *one = changed.clone();
            }
        }
        session.adjust_part(T::KEY, T::MOVE, &kept)
    }
}
