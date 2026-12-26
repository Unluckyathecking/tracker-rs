//! What a table of several objects has to say of each of them.

use super::{Table, about_to_check};
use crate::project::Reason;

impl Table {
    /// Say what the table of each object warns of, after its name. Whatever is made from
    /// this table prints it, and says nothing more about rows to check.
    pub fn with_warnings_of<'a>(
        self,
        objects: impl IntoIterator<Item = (&'a str, &'a Table)>,
    ) -> Self {
        let of_one = |(name, table): (&str, &Table)| {
            let doubts = table.doubts.iter().filter(|doubt| doubt.is_warning());
            let doubts = doubts.map(|doubt| format!("Warning: {name}: {doubt}"));
            let to_check = table.about_to_check();
            let to_check = to_check.map(|told| format!("{name}: {told}"));
            doubts.chain(to_check).collect::<Vec<_>>()
        };
        let objects: Vec<_> = objects.into_iter().collect();
        let doubted = objects.iter().filter(|(_, table)| table.any_to_check());
        let reason = doubted.map(|(_, table)| table.reason).reduce(Reason::and);
        Self {
            reason: reason.unwrap_or(self.reason),
            of_objects: objects.into_iter().flat_map(of_one).collect(),
            ..self
        }
    }

    /// Whole sentences, each with the name of its object. Empty for a table of one.
    pub(crate) fn warnings_of_objects(&self) -> &[String] {
        &self.of_objects
    }

    /// What to say while any row is to check, unless it is said for each object.
    pub(crate) fn about_to_check(&self) -> Option<String> {
        let is_unsaid = self.any_to_check() && self.of_objects.is_empty();
        is_unsaid.then(|| about_to_check(self.reason))
    }
}
