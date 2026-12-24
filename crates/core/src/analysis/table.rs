//! Results as a table, ready to be drawn or saved.

use super::{Analysis, LeftOut, Quantity, Row};
use crate::export::csv;
use crate::table::{Column, Decimal, Table, Value};

/// A line of the table: a point that is used, or one that is only shown.
#[derive(Clone, Copy)]
pub(super) enum Line<'a> {
    Used(&'a Row),
    LeftOut(&'a LeftOut),
}

impl Line<'_> {
    /// Frame, seconds of the video and real seconds.
    fn when(self) -> (usize, f64, f64) {
        match self {
            Self::Used(row) => (row.frame, row.video_time, row.state.time),
            Self::LeftOut(point) => (point.frame, point.video_time, point.time),
        }
    }

    pub(super) fn frame(self) -> usize {
        self.when().0
    }

    fn by_hand(self) -> &'static str {
        let by_hand = match self {
            Self::Used(row) => row.by_hand,
            Self::LeftOut(point) => point.by_hand,
        };
        if by_hand { "yes" } else { "no" }
    }

    fn is_to_check(self) -> bool {
        matches!(self, Self::Used(row) if row.to_check)
    }

    fn is_checked(self) -> bool {
        matches!(self, Self::Used(row) if row.checked)
    }

    /// Points left out have no uncertainty, as nothing is worked out for them.
    fn value(self, analysis: &Analysis, quantity: Quantity) -> Option<Value> {
        match (self, quantity) {
            (Self::Used(row), _) => Value::measured(analysis.value(row, quantity)?),
            (Self::LeftOut(point), Quantity::X) => Value::new(point.place.x, None),
            (Self::LeftOut(point), Quantity::Y) => Value::new(point.place.y, None),
            (Self::LeftOut(_), _) => None,
        }
    }
}

/// In trials with ten marks by hand, 95 % intervals from a spreadsheet's kind of line through
/// the speeds held less than half of the time.
const SHARED_MARKS: &str = "Neighbouring speeds are worked out from some of the same marks, and \
    so are neighbouring accelerations. A line fitted to them in a spreadsheet looks more certain \
    than it is. For a gradient with a more reliable ±, fit a curve to the positions in Open \
    Physics Tracker.";

impl Analysis {
    /// The column of [`Analysis::table`] with real time, which curves use.
    pub const TIME_COLUMN: usize = 2;

    /// What that column is called.
    pub const TIME: &'static str = "Time";

    /// Every point with its whole uncertainties. Those left out by the user have their
    /// place only, and are marked as left out. Show [`Analysis::about_uncertainties`]
    /// with it. Graphs and workbooks made from it say what they need to by themselves.
    pub fn table(&self) -> Table {
        let lines = self.lines();
        let plain = |of: fn((usize, f64, f64)) -> f64| {
            let lines = lines.iter();
            lines.map(move |line| Value::new(of(line.when()), None))
        };
        let mut columns = vec![
            Column::numbers("Frame", "", "", plain(|when| when.0 as f64)),
            Column::numbers("Video time", "", "s", plain(|when| when.1)),
            Column::numbers(Self::TIME, "t", "s", plain(|when| when.2)),
        ];
        columns.extend(Quantity::ALL.map(|q| {
            let values = lines.iter().map(|line| line.value(self, q));
            let column = Column::numbers(q.name(), q.symbol(), &q.unit(&self.unit), values);
            match q {
                Quantity::X | Quantity::Y => column,
                _ => column.with_note(SHARED_MARKS),
            }
        }));
        let by_hand = lines.iter().map(|line| line.by_hand());
        columns.push(Column::text("Placed by hand", by_hand));
        let assumed = lines.iter().map(|line| match line {
            Line::Used(row) => Value::new(row.assumed?, None),
            Line::LeftOut(_) => None,
        });
        columns.push(Column::numbers(
            "Own click error assumed",
            "",
            "px",
            assumed,
        ));
        let table = Table::new(columns).expect("every column has an entry for each line");
        let table = table.with_coverage(self.coverage());
        let left_out = (0..lines.len()).filter(|&k| matches!(lines[k], Line::LeftOut(_)));
        let table = left_out.fold(table, |table, k| {
            table.with_left_out(k, true).expect("the line is there")
        });
        let to_check = (0..lines.len()).filter(|&k| lines[k].is_to_check());
        let table = to_check.fold(table, |table, k| {
            table.with_to_check(k, true).expect("the line is there")
        });
        let checked = lines.iter().map(|line| line.is_checked()).collect();
        table.with_checked(checked, self.checks)
    }

    /// One for each row of [`Analysis::table`].
    pub(super) fn lines(&self) -> Vec<Line<'_>> {
        let used = self.rows.iter().map(Line::Used);
        let mut lines: Vec<Line> = used
            .chain(self.left_out.iter().map(Line::LeftOut))
            .collect();
        lines.sort_by_key(|line| line.frame());
        lines
    }

    /// [`Analysis::table`] as the contents of a file that spreadsheets open.
    pub fn csv(&self) -> String {
        csv(&self.table(), Decimal::Point)
    }
}

impl Quantity {
    /// Its column in [`Analysis::table`].
    pub fn column(self) -> usize {
        Analysis::TIME_COLUMN + 1 + self as usize
    }
}
