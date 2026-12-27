//! What the tools of the window keep in a project, each under a key of its own.
//!
//! The project does not know what is in a part. It only sees to it that one can be
//! saved, so a new tool changes nothing here. A program without that tool keeps its
//! part as it is.

use super::{Project, room};
use crate::notation::Units;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::Arc;

/// Said for a part that the tool itself cannot make sense of.
const UNREADABLE: &str = "What this tool saved in the project cannot be read. It may be from a \
    newer version of the program. It stays in the project as it is.";

/// Said if a tool would delete something it does not know.
const NEWER: &str = "This project was saved by a newer version of the program, which keeps more for \
    this tool. Nothing was changed. To change it here, update the program.";

/// Said if a part would come back as something else.
const CHANGED: &str = "This cannot be saved as it is, so nothing has changed.";

/// The units that a project is shown in are kept as a part, so that programs which do not know
/// them keep them, and nothing that is worked out can depend on them.
pub const UNITS: &str = "units";

impl Project {
    /// The units to show numbers in, for whoever writes something for people. Those that
    /// cannot be read are the usual ones, which every table and graph names.
    pub fn units(&self) -> Units {
        self.part(UNITS).unwrap_or_default()
    }

    /// What a tool has saved, or its default if that is nothing.
    pub fn part<T: DeserializeOwned + Default>(&self, key: &str) -> Result<T, String> {
        match self.tools.get(key) {
            Some(part) => T::deserialize(&**part).map_err(|_| UNREADABLE.to_owned()),
            None => Ok(T::default()),
        }
    }

    /// Keep this for a tool. Nothing changes if it would not come back the same, for
    /// example because a number in it is not finite, if what is there now has something
    /// in it that `T` passes over, or if all the tools together would keep more than
    /// about a million numbers.
    pub fn set_part<T>(&mut self, key: &str, part: &T) -> Result<(), String>
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
        self.knows_all_of::<T>(key)?;
        if *part == T::default() {
            self.tools.remove(key);
            return Ok(());
        }
        let value = serde_json::to_value(part).map_err(|why| why.to_string())?;
        // A number that is not finite is written as nothing at all.
        if !T::deserialize(&value).is_ok_and(|again| again == *part) {
            return Err(CHANGED.into());
        }
        let mut tools = self.tools.clone();
        tools.insert(key.to_owned(), Arc::new(value));
        room::check(&tools)?;
        self.tools = tools;
        Ok(())
    }

    /// Whether nothing saved here is lost by reading it as `T`.
    fn knows_all_of<T>(&self, key: &str) -> Result<(), String>
    where
        T: Serialize + DeserializeOwned + Default,
    {
        let Some(saved) = self.tools.get(key) else {
            return Ok(());
        };
        let known = serde_json::to_value(self.part::<T>(key)?).map_err(|why| why.to_string())?;
        has_all_of(&known, saved).then_some(()).ok_or(NEWER.into())
    }
}

/// Whether every name in `saved`, at any depth, is in `known` too. Values may differ.
/// Neither is deep, as [`room::check`] has seen to it.
fn has_all_of(known: &Value, saved: &Value) -> bool {
    match (known, saved) {
        (Value::Object(known), Value::Object(saved)) => saved.iter().all(|(name, saved)| {
            let known = known.get(name);
            known.is_some_and(|known| has_all_of(known, saved))
        }),
        (Value::Array(known), Value::Array(saved)) => {
            let mut pairs = known.iter().zip(saved);
            known.len() >= saved.len() && pairs.all(|(known, saved)| has_all_of(known, saved))
        }
        (_, Value::Object(saved)) => saved.is_empty(),
        _ => true,
    }
}
