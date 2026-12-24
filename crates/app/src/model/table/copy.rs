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
    /// The selected cells, or the whole table on show if there are none, as text for a
    /// spreadsheet. Then what to say about it.
    pub fn copy(&self, view: &View, style: Style) -> Option<(String, String)> {
        let selection = self.selection.filter(|selection| selection.is_range());
        let (lines, columns) = match selection {
            Some(selection) => (selection.lines(), selection.columns()),
            None => (0..=view.last().line, 0..=view.last().column),
        };
        let rows: Vec<usize> = view.lines.get(lines)?.iter().filter_map(row).collect();
        if rows.is_empty() {
            return None;
        }
        let decimal = if self.comma {
            Decimal::Comma
        } else {
            Decimal::Point
        };
        let table = match style {
            Style::Full => view.exact(&rows, columns.clone()),
            Style::AsShown => view.as_shown(&rows, columns.clone(), decimal),
        };
        let what = match selection {
            Some(_) => format!(
                "{} from {}",
                counted(columns.count(), "column"),
                counted(rows.len(), "row")
            ),
            None => format!("the whole table, {}", counted(rows.len(), "row")),
        };
        let said = format!("Copied {what}. You can paste it into a spreadsheet.");
        Some((export::clipboard(&table, decimal), said))
    }
}

fn row(line: &Line) -> Option<usize> {
    match line {
        Line::Row(row) => Some(*row),
        Line::Gap(_) => None,
    }
}

fn counted(n: usize, thing: &str) -> String {
    let end = if n == 1 { "" } else { "s" };
    format!("{n} {thing}{end}")
}

impl View {
    fn exact(&self, rows: &[usize], columns: RangeInclusive<usize>) -> Table {
        let columns: Vec<usize> = columns.collect();
        let picked = self.table.pick(rows).and_then(|t| t.choose(&columns));
        let picked = picked.expect("what is selected is on show");
        self.with_gaps(picked, rows)
    }

    /// Text says nothing of what an uncertainty covers, so that goes with it.
    fn as_shown(&self, rows: &[usize], columns: RangeInclusive<usize>, decimal: Decimal) -> Table {
        let words = |column: usize| {
            let cells = rows.iter().map(|&row| self.text(row, column, decimal));
            Column::text(&self.heading(column), cells)
        };
        let table = Table::new(columns.map(words).collect()).expect("all have these rows");
        let marked = rows.iter().enumerate();
        let table = marked.fold(table, |table, (k, &row)| {
            let left_out = self.table.is_left_out(row);
            table.with_left_out(k, left_out).expect("the row is there")
        });
        let table = self.with_gaps(table, rows);
        let about = (0..rows.len()).map(|k| if k == 0 { self.about.as_str() } else { "" });
        let table = table.with_column(Column::text("Notes", about));
        table.expect("the notes have these rows")
    }

    /// Gaps have no row, so the one after says it.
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
            n => format!("{} without a point", counted(n, "frame")),
        });
        let wider = table.with_column(Column::text("Just before this", words));
        wider.expect("there is one for each row")
    }
}
