//! Rows for moments at which nothing was measured.

use super::{Cells, Column, Table, Value};

/// Where a row comes from: the table, or what is added to it.
#[derive(Clone, Copy)]
enum From {
    Table(usize),
    Added(usize),
}

impl Table {
    /// Add rows that hold only these numbers, in the first columns, and nothing in the
    /// others. They go in by the number in the first column, which has to be in order.
    /// No graph draws them for a column in which they have nothing.
    pub fn with_blank_rows(self, starts: &[Vec<Option<Value>>]) -> Self {
        let key = |from: &From| {
            let value = match *from {
                From::Table(row) => self.columns[0].value(row),
                From::Added(k) => starts[k].first().copied().flatten(),
            };
            value.map_or(f64::NEG_INFINITY, Value::value)
        };
        let old = (0..self.rows()).map(From::Table);
        let mut rows: Vec<From> = old.chain((0..starts.len()).map(From::Added)).collect();
        rows.sort_by(|a, b| key(a).total_cmp(&key(b)));
        let marks = |marks: &[bool]| {
            let marks = rows.iter().map(|from| match *from {
                From::Table(row) => marks[row],
                From::Added(_) => false,
            });
            marks.collect()
        };
        let (left_out, to_check) = (marks(&self.left_out), marks(&self.to_check));
        let columns = self.columns.iter().enumerate();
        let columns = columns.map(|(at, column)| filled(column, at, &rows, starts));
        Self {
            columns: columns.collect(),
            left_out,
            to_check,
            ..self
        }
    }
}

fn filled(column: &Column, at: usize, rows: &[From], starts: &[Vec<Option<Value>>]) -> Column {
    let cells = match &column.cells {
        Cells::Numbers(values) => {
            let values = rows.iter().map(|from| match *from {
                From::Table(row) => values[row],
                From::Added(k) => starts[k].get(at).copied().flatten(),
            });
            Cells::Numbers(values.collect())
        }
        Cells::Text(words) => {
            let words = rows.iter().map(|from| match *from {
                From::Table(row) => words[row].clone(),
                From::Added(_) => String::new(),
            });
            Cells::Text(words.collect())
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

    #[test]
    fn rows_go_in_by_their_first_number_and_keep_their_marks() {
        let number = |n: f64| Value::new(n, None);
        let columns = vec![
            Column::numbers("Frame", "", "", [1.0, 2.0, 5.0].map(number)),
            Column::numbers("Height", "y", "m", [10.0, 20.0, 50.0].map(number)),
            Column::text("Words", ["a", "b", "c"]),
        ];
        let table = Table::new(columns).unwrap();
        let table = table.with_left_out(1, true).unwrap();
        let table = table.with_to_check(2, true).unwrap();
        let starts = [4.0, 3.0, 9.0].map(|n| vec![number(n)]);
        let table = table.with_blank_rows(&starts);

        let numbers = |k: usize| -> Vec<Option<f64>> {
            let rows = 0..table.rows();
            rows.map(|row| table.columns()[k].value(row).map(Value::value))
                .collect()
        };
        assert_eq!(numbers(0), [1.0, 2.0, 3.0, 4.0, 5.0, 9.0].map(Some));
        let heights = [Some(10.0), Some(20.0), None, None, Some(50.0), None];
        assert_eq!(numbers(1), heights);
        let words = ["a", "b", "", "", "c", ""].map(String::from);
        assert_eq!(table.columns()[2].cells, Cells::Text(words.into()));
        let marked = |is: fn(&Table, usize) -> bool| -> Vec<usize> {
            (0..table.rows()).filter(|&row| is(&table, row)).collect()
        };
        assert_eq!(marked(Table::is_left_out), [1]);
        assert_eq!(marked(Table::is_to_check), [4]);
    }
}
