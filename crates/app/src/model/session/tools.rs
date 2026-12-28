//! What the session does for the tools in the list: which one is in hand, what each
//! keeps in the project, its columns, and its work in the background.

use super::{Estimates, Session};
use crate::model::{Answer, Job, TableToSave, Work};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use tracker_core::drawing::Drawing;
use tracker_core::export::{self, FORMATS, Origin};
use tracker_core::notation;
use tracker_core::table::{Cells, Column, Table};
use tracker_core::trail::Trail;

/// Said if a tool tries to change something while points are arriving.
pub(super) const WAIT: &str = "Wait until tracking has finished, or stop it first.";

/// What the tools have going, apart from what the project keeps.
#[derive(Clone, Debug, Default)]
pub(super) struct Tools {
    /// The key of the tool in hand.
    in_hand: Option<&'static str>,
    columns: Vec<Column>,
    /// The frame that each entry of the columns is for, in order.
    frames: Vec<usize>,
    /// What the tools worked out where nothing was measured.
    pub(super) estimates: Vec<Estimates>,
    /// What a person has drawn on the clip.
    pub(super) drawings: Vec<Drawing>,
    /// How to draw the objects with these numbers.
    pub(super) trails: BTreeMap<u32, Trail>,
    /// Whose work is being done in the background.
    working: Option<&'static str>,
    answers: Vec<(&'static str, Result<Answer, String>)>,
    /// Who wants a table that is in a file.
    wants_table: Option<&'static str>,
    /// A table to ask a name for, and what it is of.
    to_save: Option<(&'static str, Box<TableToSave>)>,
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
            self.drop_line();
            self.settle();
            self.tools.in_hand = Some(key);
        }
    }

    pub fn put_away(&mut self) {
        self.settle();
        self.tools.in_hand = None;
    }

    /// Changes whenever the project does, or the way in which numbers are written. The limits
    /// of the graphs change no number.
    pub fn revision(&self) -> u64 {
        // No project is changed so often that the two could meet.
        self.history.content() ^ (notation::now().style.number() << 56)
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

    /// Save a table that a tool made, one whose rows are not those of the points. The user is
    /// asked for a name. `what` goes into the one to begin with, after that of the clip.
    pub fn save_tool_table(&mut self, what: &'static str, table: Table) {
        // What a project says of these two is about points.
        let origin = Origin {
            scale: "Not used for this table".into(),
            smoothing: "Not used for this table".into(),
            ..Origin::of(self.project())
        };
        let format = &FORMATS[0];
        self.tools.to_save = Some((
            what,
            Box::new(TableToSave {
                format,
                table,
                origin,
            }),
        ));
    }

    pub(in crate::model) fn take_tool_table(&mut self) -> Option<(&'static str, Box<TableToSave>)> {
        self.tools.to_save.take()
    }

    /// The columns that the tools add, with an entry for each row of
    /// [`Self::analysis`].
    pub fn tool_columns(&self) -> &[Column] {
        &self.tools.columns
    }

    /// Any that does not fit the rows is left out, as its numbers would stand beside
    /// the wrong times.
    pub fn set_tool_columns(&mut self, columns: Vec<Column>) {
        let frames: Vec<usize> = self.analysis().rows.iter().map(|row| row.frame).collect();
        let rows = frames.len();
        let fits = |column: &Column| column.len() == rows;
        debug_assert!(columns.iter().all(fits), "{rows} rows: {columns:?}");
        self.tools.columns = columns.into_iter().filter(fits).collect();
        self.tools.frames = frames;
    }

    /// Every point of the chosen object, with the columns of the tools after the others.
    /// It also has the points that are left out, for which tools have nothing, so entries go by frame.
    /// Estimates stand in rows and columns of their own.
    pub fn table(&self) -> Table {
        let table = self.analysis().table();
        let frames = &table.columns()[0];
        let entries: Vec<Option<usize>> = (0..table.rows())
            .map(|line| {
                let frame = frames.value(line)?.value() as usize;
                self.tools.frames.binary_search(&frame).ok()
            })
            .collect();
        let columns = self.tools.columns.iter().map(|c| placed(c, &entries));
        let table = columns.fold(table, |table, column| {
            let wider = table.with_column(column);
            wider.expect("the column has an entry for each line")
        });
        self.with_estimates(table)
    }

    /// The same for a spreadsheet, with every object and notes on what the
    /// uncertainties cover.
    pub fn table_text(&self) -> String {
        // Units and names come from the project. This stops them from running as formulas.
        export::csv(&self.table_to_save(), notation::now().style.decimal)
    }

    /// Let the user choose a file with a table in it. What is in it comes to
    /// [`crate::tools::Plugin::hear`] as a [`TableFile`](crate::model::TableFile), in the
    /// same way as work does. Nothing comes if no file is chosen.
    pub fn ask_for_table(&mut self, key: &'static str) {
        self.tools.wants_table = Some(key);
    }

    pub(in crate::model) fn take_wanted_table(&mut self) -> Option<&'static str> {
        self.tools.wants_table.take()
    }

    /// Do slow work in the background. It takes the place of any that is still going.
    /// What comes of it goes to [`crate::tools::Plugin::hear`].
    pub fn start_work(&mut self, work: Work) {
        self.tools.answers.clear();
        self.tools.working = Some(work.tool);
        self.jobs.push(Job::Work(work));
    }

    /// Stop the work of the tool with this key, if any is still going.
    pub fn stop_work(&mut self, key: &str) {
        if self.is_working(key) {
            self.stop_all_work();
        }
    }

    /// The same whichever tool asked for it.
    pub(in crate::model) fn stop_all_work(&mut self) {
        if self.tools.working.take().is_some() {
            self.jobs.push(Job::StopWork);
        }
    }

    /// Whether work of the tool with this key is still going.
    pub fn is_working(&self, key: &str) -> bool {
        self.tools.working == Some(key)
    }

    /// Whether any tool has work going. What is started then takes its place.
    pub fn has_work(&self) -> bool {
        self.tools.working.is_some()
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

/// The column with these of its entries, and nothing where there is none.
pub(super) fn placed(column: &Column, entries: &[Option<usize>]) -> Column {
    let cells = match &column.cells {
        Cells::Numbers(values) => {
            let values = entries.iter().map(|entry| entry.and_then(|k| values[k]));
            Cells::Numbers(values.collect())
        }
        Cells::Text(words) => {
            let words = entries.iter().map(|entry| entry.map(|k| words[k].clone()));
            Cells::Text(words.map(Option::unwrap_or_default).collect())
        }
    };
    Column {
        cells,
        ..column.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{opened, place};
    use tracker_core::calibration::Scale;
    use tracker_core::geom::Point;
    use tracker_core::project::{Mark, TrackedObject};
    use tracker_core::table::Value;

    /// Five points, some of them left of the axes, and a column from a tool.
    fn session(unit: &str) -> Session {
        let mut opened = opened();
        let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 300.0));
        // Without a scale, everything would be in pixels.
        opened.project.calibration.scale = Some(Scale::Line { a, b, length: 2.0 });
        opened.project.calibration.unit = unit.into();
        let mut object = TrackedObject::new("Ball");
        for frame in 0..5 {
            let mark = Mark::by_hand(opened.clip.time(frame), place(frame), 12.0);
            object.marks.insert(frame, mark);
        }
        opened.project.objects.push(object);
        let mut session = Session::new(opened);
        let lengths = (0..5).map(|k| Value::new(-1.5 - f64::from(k), Some(0.5)));
        session.set_tool_columns(vec![Column::numbers("Tape 1", "", unit, lengths)]);
        session
    }

    fn cells(text: &str, separator: u8) -> Vec<Vec<String>> {
        let text = text.trim_start_matches('\u{feff}');
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(separator)
            .has_headers(false)
            .flexible(true)
            .from_reader(text.as_bytes());
        let rows = reader.records().map(|row| row.unwrap());
        rows.map(|row| row.iter().map(Into::into).collect())
            .collect()
    }

    fn is_formula(cell: &str) -> bool {
        let start = cell.trim_start_matches(|c: char| c == '"' || c.is_whitespace());
        let is_number = start.trim_end_matches('"').parse::<f64>().is_ok();
        start.starts_with(['=', '+', '-', '@']) && !is_number
    }

    /// The unit comes from the project, which may be from anybody.
    #[test]
    fn a_unit_cannot_put_a_formula_in_the_table() {
        for unit in [
            "m;=1+1;",
            "m,=1+1,",
            "m;\"=1+1\";",
            "=1+1",
            "+1+1",
            "-1+1",
            "@SUM(A1)",
            "\"",
            "\"=1+1",
            "m\",=1+1",
        ] {
            let text = session(unit).table_text();
            for separator in [b',', b';'] {
                let rows = cells(&text, separator);
                let bad: Vec<_> = rows.iter().flatten().filter(|c| is_formula(c)).collect();
                assert!(bad.is_empty(), "{unit}: {bad:?}");
            }
            // Even by a program that takes no notice of quotation marks.
            let pieces = text.lines().flat_map(|line| line.split([',', ';']));
            let bad: Vec<_> = pieces.filter(|c| is_formula(c)).collect();
            assert!(bad.is_empty(), "{unit}: {bad:?}");

            let rows = cells(&text, b',');
            // The unit is really there, with nothing but apostrophes added.
            let headings: Vec<_> = rows[0].iter().map(|cell| cell.replace('\'', "")).collect();
            for name in ["x", "y", "Tape 1"] {
                let heading = format!("{name} / {unit}");
                assert!(headings.contains(&heading), "{heading} in {headings:?}");
            }
            let wide = rows[0].len();
            assert!(rows.len() == 6 && rows.iter().all(|row| row.len() == wide));
        }
    }

    #[test]
    fn the_table_has_the_columns_of_tools_and_says_what_is_left_out() {
        let session = session("m");
        let rows = cells(&session.table_text(), b',');
        let column = |name: &str| {
            let at = rows[0].iter().position(|heading| heading == name);
            let at = at.unwrap_or_else(|| panic!("{name} in {:?}", rows[0]));
            rows[1..].iter().map(|row| row[at].as_str()).collect()
        };
        let lengths: Vec<&str> = column("Tape 1 / m");
        assert_eq!(lengths, ["-1.5", "-2.5", "-3.5", "-4.5", "-5.5"]);
        let halves: Vec<&str> = column("± Tape 1 / m");
        assert_eq!(halves, ["0.5"; 5]);
        let notes: Vec<&str> = column("Notes");
        let covered = session.analysis().coverage().full;
        assert!(
            !covered.is_empty() && notes[0].ends_with(&covered),
            "{notes:?}"
        );
        let headings = rows[0].iter().filter(|heading| *heading == "Notes");
        assert_eq!(headings.count(), 1);
    }

    #[test]
    fn a_tool_stops_only_its_own_work() {
        let mut session = session("m");
        session.start_work(Work::new("lamp", |_, _| Ok(())));
        session.stop_work("tape");
        assert!(session.is_working("lamp") && session.has_work());
        session.stop_work("lamp");
        assert!(!session.is_working("lamp") && !session.has_work());
        let jobs = session.take_jobs();
        let stops = jobs.iter().filter(|job| matches!(job, Job::StopWork));
        assert_eq!(stops.count(), 1, "{jobs:?}");
    }

    /// A point that is left out must not move the lengths beside other times.
    #[test]
    fn the_columns_of_tools_stay_beside_their_frames() {
        let mut session = session("m");
        session.edit("", |project| {
            project.objects[0].left_out.insert(2);
        });
        let used: Vec<usize> = session.analysis().rows.iter().map(|r| r.frame).collect();
        assert_eq!(used, [0, 1, 3, 4]);
        let frames = used.iter().map(|&frame| Value::new(frame as f64, None));
        let words = used.iter().map(|frame| format!("frame {frame}"));
        session.set_tool_columns(vec![
            Column::numbers("Seen in", "", "", frames),
            Column::text("In words", words),
        ]);
        let rows = cells(&session.table_text(), b',');
        let at = |name: &str| rows[0].iter().position(|heading| heading == name).unwrap();
        let (frame, seen) = (at("Frame"), at("Seen in"));
        // The point is still shown, and marked. The tool has nothing for it.
        assert_eq!(rows.len(), 6);
        assert_eq!(
            (rows[3][frame].as_str(), &rows[3][at("left out")][..]),
            ("2", "yes")
        );
        let words: Vec<_> = rows[1..].iter().map(|row| &row[at("In words")]).collect();
        assert_eq!(words, ["frame 0", "frame 1", "", "frame 3", "frame 4"]);
        let beside = rows[1..].iter().filter(|row| !row[seen].is_empty());
        let beside: Vec<_> = beside.map(|row| (&row[frame], &row[seen])).collect();
        assert_eq!(beside.len(), 4);
        assert!(beside.iter().all(|(a, b)| a == b), "{beside:?}");
    }
}
