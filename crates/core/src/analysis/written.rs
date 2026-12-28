//! The notes that the user wrote about single frames, as a column of the table.

use crate::project::{Note, Project};
use crate::table::{Column, Table, Value};
use std::collections::BTreeSet;

impl Project {
    /// The table with a column for the notes, if there are any in the part of the video that
    /// is used. A frame with a note and no point gets a row, which has nothing but its times.
    /// The table has to begin with the frame and its two times, as that of an analysis does.
    pub fn with_notes(&self, table: Table) -> Table {
        let is_used = |frame: usize| self.range.is_none_or(|range| range.uses(frame));
        let notes = self.notes.iter().filter(|(frame, _)| is_used(**frame));
        let has_text = |(_, note): &(&usize, &Note)| !note.text.trim().is_empty();
        let notes: Vec<(&usize, &Note)> = notes.filter(has_text).collect();
        if notes.is_empty() || table.rows() == 0 {
            return table;
        }
        let frame_of = |table: &Table, row| {
            let frame = table.columns()[0].value(row);
            frame.map(|frame| frame.value() as usize)
        };
        let there: BTreeSet<usize> = (0..table.rows())
            .filter_map(|row| frame_of(&table, row))
            .collect();
        let zero = self.zero().time;
        let missing = notes.iter().filter(|(frame, _)| !there.contains(frame));
        let starts = missing.map(|(frame, note)| {
            let time = (note.time - zero) * self.time_scale();
            let start = [**frame as f64, note.time, time];
            start.map(|n| Value::new(n, None)).to_vec()
        });
        let starts: Vec<_> = starts.collect();
        let table = if starts.is_empty() {
            table
        } else {
            table.with_blank_rows(&starts)
        };
        let text = |row| {
            let note = frame_of(&table, row).and_then(|frame| self.notes.get(&frame));
            note.map_or("", |note| note.text.trim())
        };
        let column = Column::text(Note::HEADING, (0..table.rows()).map(text));
        let wider = table.clone().with_column(column);
        wider.unwrap_or(table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export;
    use crate::geom::Point;
    use crate::project::{Clip, ClipRange, Mark, TrackedObject};
    use crate::table::{Cells, Decimal};
    use std::num::NonZeroUsize;

    fn project() -> Project {
        let mut project = Project::new(Clip {
            name: "clip.mp4".into(),
            width: 640,
            height: 480,
            frames: 30,
            rate: 10.0,
        });
        let mut object = TrackedObject::new("Ball");
        for frame in [2, 3, 5] {
            let at = Point::new(10.0 * frame as f64, 100.0);
            let mark = Mark::by_hand(frame as f64 / 10.0, at, 5.0);
            object.marks.insert(frame, mark);
        }
        project.objects.push(object);
        project
    }

    fn table(project: &Project) -> Table {
        let analysis = project.analyse(&project.objects[0]).unwrap();
        project.with_notes(analysis.table())
    }

    /// Frame, time and note of each row.
    fn rows(project: &Project) -> Vec<(f64, f64, String)> {
        let table = table(project);
        let last = table.columns().last().unwrap();
        assert_eq!(last.name, Note::HEADING);
        let Cells::Text(words) = &last.cells else {
            panic!("{last:?}");
        };
        let number = |column: usize, row| table.columns()[column].value(row).unwrap().value();
        let rows = words.iter().enumerate();
        rows.map(|(row, text)| (number(0, row), number(2, row), text.clone()))
            .collect()
    }

    #[test]
    fn a_note_stands_beside_its_frame_and_makes_a_row_where_there_is_no_point() {
        let mut project = project();
        let without = project.analyse(&project.objects[0]).unwrap().table();
        assert_eq!(table(&project), without);
        project.write_note(3, 0.3, "  leaves the hand ").unwrap();
        project.write_note(4, 0.4, "blurred").unwrap();
        project.write_note(20, 2.0, "lands").unwrap();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let found = rows(&project);
        let expected = [
            (2.0, 0.0, ""),
            (3.0, 0.1, "leaves the hand"),
            (4.0, 0.2, "blurred"),
            (5.0, 0.3, ""),
            (20.0, 1.8, "lands"),
        ];
        assert_eq!(found.len(), expected.len());
        for (row, (frame, time, text)) in found.iter().zip(expected) {
            assert_eq!((row.0, &row.2[..]), (frame, text));
            assert!(near(row.1, time), "{row:?}");
        }
        // Only in the part that is used, as for points.
        project.range = Some(ClipRange {
            start: 1,
            end: 10,
            step: NonZeroUsize::MIN,
        });
        assert_eq!(rows(&project).len(), 4);
        // An empty note is none.
        project.write_note(4, 0.4, " ").unwrap();
        assert_eq!((project.notes.len(), rows(&project).len()), (2, 3));
    }

    #[test]
    fn no_spreadsheet_takes_a_note_for_a_formula() {
        for text in ["=1+1", "+1+1", "-1+1", "@SUM(A1)", "a,=1+1,", "a\";=1+1;\""] {
            let mut project = project();
            project.write_note(3, 0.3, text).unwrap();
            let table = table(&project);
            let texts = [
                (export::csv(&table, Decimal::Point), b','),
                (export::clipboard(&table, Decimal::Point), b'\t'),
            ];
            for (made, separator) in texts {
                let mut reader = csv::ReaderBuilder::new()
                    .delimiter(separator)
                    .has_headers(false)
                    .from_reader(made.trim_start_matches('\u{feff}').as_bytes());
                let cells: Vec<Vec<String>> = reader
                    .records()
                    .map(|row| row.unwrap().iter().map(Into::into).collect())
                    .collect();
                let at = cells[0].iter().position(|cell| cell == Note::HEADING);
                let cell = &cells[2][at.unwrap()];
                assert!(!cell.starts_with(['=', '+', '-', '@']), "{cell}");
                assert_eq!(cell.replace('\'', ""), text);
            }
        }
    }
}
