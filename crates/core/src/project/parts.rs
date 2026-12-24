//! What the tools of the window keep in a project, each under a key of its own.
//!
//! The project does not know what is in a part. It only sees to it that one can be
//! saved, so a new tool changes nothing here. A program without that tool keeps its
//! part as it is.

use super::{Project, room};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::sync::Arc;

/// Said for a part that the tool itself cannot make sense of.
const UNREADABLE: &str =
    "What this tool saved in the project cannot be read. It stays in the project as it is.";

/// Said if a part would come back as something else.
const CHANGED: &str = "This cannot be saved as it is, so nothing has changed.";

impl Project {
    /// What a tool has saved, or its default if that is nothing.
    pub fn part<T: DeserializeOwned + Default>(&self, key: &str) -> Result<T, String> {
        match self.tools.get(key) {
            Some(part) => T::deserialize(&**part).map_err(|_| UNREADABLE.to_owned()),
            None => Ok(T::default()),
        }
    }

    /// Keep this for a tool. Nothing changes if it would not come back the same, for
    /// example because a number in it is not finite, or if all the tools together would
    /// keep more than about a million numbers.
    pub fn set_part<T>(&mut self, key: &str, part: &T) -> Result<(), String>
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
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
}
