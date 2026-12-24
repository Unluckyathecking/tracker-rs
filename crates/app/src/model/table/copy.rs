//! What goes to the clipboard from the table.

use super::{Line, Sheet, View};
use std::ops::RangeInclusive;
use tracker_core::export;
use tracker_core::table::{Column, Decimal, Table};

/// How numbers are copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// With every digit, and each uncertainty in a column of its own.
    Full,
    /// Rounded, with the uncertainty beside the number, as words to read.
    AsShown,
}

impl Sheet {
    /// The lines and the columns to copy.
    fn to_copy(&self, view: &View) -> (RangeInclusive<usize>, RangeInclusive<usize>) {
        match self.selection.filter(|selection| selection.is_range()) {
            Some(selection) => (selection.lines(), selection.columns()),
            None => (0..=view.last().line, 0..=view.last().column),
        }
    }

    /// Whether there is a point in what would be copied.
    pub fn can_copy(&self, view: &View) -> bool {
        let lines = view.lines.get(self.to_copy(view).0);
        lines.is_some_and(|lines| lines.iter().any(|line| row(line).is_some()))
    }

    /// The selected cells, or the whole table on show if there are none, as text for a
    /// spreadsheet.
    pub fn copy(&self, view: &View, style: Style) -> Option<String> {
        let (lines, columns) = self.to_copy(view);
        let rows: Vec<usize> = view.lines.get(lines)?.iter().filter_map(row).collect();
        if rows.is_empty() {
            return None;
        }
        let decimal = if self.comma {
            Decimal::Comma
        } else {
            Decimal::Point
        };
        let shown = columns.clone();
        let columns: Vec<usize> = columns.collect();
        let picked = view.table.pick(&rows).and_then(|t| t.choose(&columns));
        let picked = picked.expect("what is selected is on show");
        let table = match style {
            Style::Full => picked,
            Style::AsShown => view.as_shown(&picked, &rows, shown, decimal),
        };
        Some(export::clipboard(&view.with_gaps(table, &rows), decimal))
    }
}

fn row(line: &Line) -> Option<usize> {
    match line {
        Line::Row(row) => Some(*row),
        Line::Gap(_) => None,
    }
}

impl View {
    /// The export explains numbers and not text, so what it would say goes with it.
    fn as_shown(
        &self,
        picked: &Table,
        rows: &[usize],
        columns: RangeInclusive<usize>,
        decimal: Decimal,
    ) -> Table {
        let words = |column: usize| {
            let cells = rows.iter().map(|&row| self.text(row, column, decimal));
            Column::text(&self.heading(column), cells)
        };
        let table = Table::new(columns.map(words).collect()).expect("all have these rows");
        let marked = rows.iter().enumerate();
        let table = marked.fold(table, |table, (k, &row)| {
            let (left_out, to_check) = (self.table.is_left_out(row), self.table.is_to_check(row));
            let table = table.with_left_out(k, left_out);
            let table = table.and_then(|table| table.with_to_check(k, to_check));
            table.expect("the row is there")
        });
        let about = format!("± gives a 95 % interval. {}", picked.coverage().full);
        let about = [&[about.trim_end()], &picked.column_notes()[..]].concat();
        let about = std::iter::once(about.join(" ")).chain(std::iter::repeat(String::new()));
        let about = Column::text("About the numbers", about.take(rows.len()));
        let table = table.with_column(about).expect("it has these rows");
        table.with_doubts(picked.doubts().to_vec())
    }

    /// Gaps have no row, so the one after says it. The rows may be in any order.
    fn with_gaps(&self, table: Table, rows: &[usize]) -> Table {
        let before = |row: &usize| {
            let frame = self.frames[*row];
            let gap = self.gaps.binary_search_by_key(&frame, |gap| gap.before);
            gap.map_or(0, |k| self.gaps[k].missing)
        };
        let missing: Vec<usize> = rows.iter().map(before).collect();
        if missing.iter().all(|n| *n == 0) {
            return table;
        }
        let words = missing.into_iter().map(|n| match n {
            0 => String::new(),
            1 => "1 frame without a point".into(),
            n => format!("{n} frames without a point"),
        });
        let wider = table.with_column(Column::text("Gap before this time", words));
        wider.expect("there is one for each row")
    }
}
