//! What the session does for the tools in the list: which one is in hand, what each
//! keeps in the project, its columns, and its work in the background.

use super::Session;
use crate::model::{Answer, Job, Work};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracker_core::export;
use tracker_core::table::{Column, Decimal, Table};

/// Said if a tool tries to change something while points are arriving.
const WAIT: &str = "Wait until tracking has finished, or stop it first.";

/// What the tools have going, apart from what the project keeps.
#[derive(Clone, Debug, Default)]
pub(super) struct Tools {
    /// The key of the tool in hand.
    in_hand: Option<&'static str>,
    columns: Vec<Column>,
    /// Whose work is being done in the background.
    working: Option<&'static str>,
    answers: Vec<(&'static str, Result<Answer, String>)>,
}

impl Session {
    /// The key of the tool from the list that has the clicks.
    pub fn in_hand(&self) -> Option<&'static str> {
        self.tools.in_hand
    }

    /// Give the clicks to a tool. What they meant before comes back with
    /// [`Self::put_away`].
    pub fn pick_up(&mut self, key: &'static str) {
        if self.is_settled() {
            self.pause();
            self.draft = None;
            self.settle();
            self.tools.in_hand = Some(key);
        }
    }

    pub fn put_away(&mut self) {
        self.settle();
        self.tools.in_hand = None;
    }

    /// Changes whenever the project does.
    pub fn revision(&self) -> u64 {
        self.history.revision()
    }

    /// What a tool has saved in the project, or its default. It comes from a file, so
    /// the tool has to check that the numbers make sense.
    pub fn part<T: DeserializeOwned + Default>(&self, key: &str) -> Result<T, String> {
        self.project().part(key)
    }

    /// Save this for a tool, as one step to undo. `label` says what the step was, as
    /// in "Undo: tape measure". What cannot be read is never written over.
    pub fn set_part<T>(&mut self, key: &str, label: &'static str, part: &T) -> Result<(), String>
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
        self.settle();
        let done = self.adjust_part(key, label, part);
        self.settle();
        done
    }

    /// The same while something is dragged. Everything up to [`Self::settle`] is one
    /// step to undo.
    pub fn adjust_part<T>(&mut self, key: &str, label: &'static str, part: &T) -> Result<(), String>
    where
        T: Serialize + DeserializeOwned + Default + PartialEq,
    {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        self.part::<T>(key)?;
        let mut done = Ok(());
        self.adjust(label, |project| done = project.set_part(key, part));
        done
    }

    /// The columns that the tools add, with an entry for each row of
    /// [`Self::analysis`].
    pub fn tool_columns(&self) -> &[Column] {
        &self.tools.columns
    }

    /// Any that does not fit the rows is left out, as its numbers would stand beside
    /// the wrong times.
    pub fn set_tool_columns(&mut self, columns: Vec<Column>) {
        let rows = self.analysis().rows.len();
        let fits = |column: &Column| column.len() == rows;
        debug_assert!(columns.iter().all(fits), "{rows} rows: {columns:?}");
        self.tools.columns = columns.into_iter().filter(fits).collect();
    }

    /// The table for a spreadsheet, with the columns of the tools at the end.
    pub fn table_text(&self) -> String {
        let text = self.analysis().csv();
        let Ok(added) = Table::new(self.tools.columns.clone()) else {
            return text;
        };
        // It begins with a mark that tells Excel how to read `±`, which has to come
        // first in the file.
        let added = export::csv(&added, Decimal::Point);
        let (mark, added) = added.split_at('\u{feff}'.len_utf8());
        let lines = text.lines().zip(added.lines());
        let lines = lines.map(|(line, more)| format!("{line},{more}\n"));
        std::iter::once(mark.to_owned()).chain(lines).collect()
    }

    /// Do slow work in the background. It takes the place of any that is still going.
    /// What comes of it goes to [`crate::tools::Plugin::hear`].
    pub fn start_work(&mut self, work: Work) {
        self.tools.answers.clear();
        self.tools.working = Some(work.tool);
        self.jobs.push(Job::Work(work));
    }

    pub fn stop_work(&mut self) {
        if self.tools.working.take().is_some() {
            self.jobs.push(Job::StopWork);
        }
    }

    /// Whether work of the tool with this key is still going.
    pub fn is_working(&self, key: &str) -> bool {
        self.tools.working == Some(key)
    }

    pub(in crate::model) fn work_done(
        &mut self,
        tool: &'static str,
        answer: Result<Answer, String>,
    ) {
        if self.is_working(tool) {
            self.tools.working = None;
            self.tools.answers.push((tool, answer));
        }
    }

    /// What work has come to, once.
    pub fn take_answers(&mut self) -> Vec<(&'static str, Result<Answer, String>)> {
        std::mem::take(&mut self.tools.answers)
    }
}
