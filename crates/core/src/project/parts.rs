//! What the tools of the window keep in a project, each under a key of its own.
//!
//! The project does not know what is in a part. It only sees to it that one can be
//! saved, so a new tool changes nothing here. A program without that tool keeps its
//! part as it is.

use super::Project;
use super::check::{check_part, check_text};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Said for a part that the tool itself cannot make sense of.
const UNREADABLE: &str =
    "What this tool saved in the project cannot be read. It stays in the project as it is.";

impl Project {
    /// What a tool has saved, or its default if that is nothing.
    pub fn part<T: DeserializeOwned + Default>(&self, key: &str) -> Result<T, String> {
        match self.tools.get(key) {
            Some(part) => T::deserialize(part).map_err(|_| UNREADABLE.to_owned()),
            None => Ok(T::default()),
        }
    }

    /// Keep this for a tool. Nothing changes if it could not be saved and read again,
    /// for example because a number in it is not finite.
    pub fn set_part<T>(&mut self, key: &str, part: &T) -> Result<(), String>
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
        if *part == T::default() {
            self.tools.remove(key);
            return Ok(());
        }
        let value = serde_json::to_value(part).map_err(|why| why.to_string())?;
        check_text(key, "The key of a tool")?;
        check_part(&value)?;
        T::deserialize(&value).map_err(|_| UNREADABLE.to_owned())?;
        self.tools.insert(key.to_owned(), value);
        Ok(())
    }
}
