//! The table beside the graph: which columns are on show, in which order, and which
//! cells are selected. Nothing here changes the project.

mod copy;
#[cfg(test)]
mod tests;

use super::Session;
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::rc::Rc;
use tracker_core::analysis::{Analysis, Gap, Quantity};
use tracker_core::table::{CHECK, Cells, Column, Decimal, Direction, Table};

pub use copy::Style;

/// What the user has chosen for the table.
#[derive(Debug, Default)]
pub struct Sheet {
    /// Columns that were shown or hidden by hand, by their names.
    ticked: BTreeMap<String, bool>,
    /// The column that the rows are in order of. Otherwise they are in order of time.
    order: Option<(String, Direction)>,
    selection: Option<Selection>,
    /// Whether the spreadsheet writes 9,81 and not 9.81.
    pub comma: bool,
    /// Kept until something that it depends on changes.
    view: Option<(Key, Rc<View>)>,
}

/// The state of the session's table, and what the graph is of.
type Key = ((Option<u64>, u64), Quantity);

/// A cell by its place on show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub line: usize,
    pub column: usize,
}

/// All the cells between two corners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    from: Cell,
    /// The one moved last, where the keyboard is.
    pub to: Cell,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// A row of [`View::table`].
    Row(usize),
    /// Frames without a point, between the rows above and below.
    Gap(Gap),
}

/// A column that can be shown or hidden.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub name: String,
    pub label: String,
    pub is_shown: bool,
}

/// What stands beside the time of a place to check.
const TO_CHECK: &str = "to check";

/// The table as it is on show.
#[derive(Debug)]
pub struct View {
    /// The columns on show, time first, with the rows in the order asked for.
    pub table: Table,
    pub lines: Vec<Line>,
    /// Every column but time, which is always there.
    pub choices: Vec<Choice>,
    /// What no uncertainty covers, which has to stay in sight.
    pub not_covered: String,
    /// What else there is to know about the numbers and the columns on show.
    pub notes: Vec<String>,
    gaps: Vec<Gap>,
    /// The frame of each row.
    frames: Vec<usize>,
    /// Which column of [`Session::table`] each one is.
    sources: Vec<usize>,
    /// How many of those are not from tools.
    own: usize,
    /// How many decimals tell the time of a frame from the next.
    digits: usize,
}

impl Selection {
    pub fn lines(&self) -> RangeInclusive<usize> {
        self.from.line.min(self.to.line)..=self.from.line.max(self.to.line)
    }

    pub fn columns(&self) -> RangeInclusive<usize> {
        self.from.column.min(self.to.column)..=self.from.column.max(self.to.column)
    }

    pub fn has(&self, cell: Cell) -> bool {
        self.lines().contains(&cell.line) && self.columns().contains(&cell.column)
    }

    /// One cell by itself is only where the keyboard is.
    pub fn is_range(&self) -> bool {
        self.from != self.to
    }
}

impl Sheet {
    pub fn view(&mut self, session: &Session) -> Rc<View> {
        let now = (session.edition(), session.quantity());
        if let Some((key, view)) = &self.view
            && *key == now
        {
            return view.clone();
        }
        self.selection = None;
        let view = Rc::new(View::new(session, self));
        // It would come back in that order, and until then no heading would say so.
        let is_shown = |name: &str| view.table.columns().iter().any(|c| c.name == name);
        self.order.take_if(|(name, _)| !is_shown(name));
        self.view = Some((now, view.clone()));
        view
    }

    /// The cells may not be where they were.
    fn rearrange(&mut self) {
        self.view = None;
        self.selection = None;
    }

    pub fn show_column(&mut self, name: &str, on: bool) {
        self.ticked.insert(name.into(), on);
        self.rearrange();
    }

    /// Put the rows in order of a column, or of time.
    pub fn sort(&mut self, order: Option<(&str, Direction)>) {
        self.order = order
            .filter(|order| *order != (Analysis::TIME, Direction::Up))
            .map(|(name, direction)| (name.into(), direction));
        self.rearrange();
    }

    /// Smallest first, then largest first, then in order of time again.
    pub fn turn(&mut self, name: &str) {
        let next = match self.direction(name) {
            None => Some((name, Direction::Up)),
            Some(Direction::Up) => Some((name, Direction::Down)),
            Some(Direction::Down) => None,
        };
        self.sort(next);
    }

    /// If the rows are in order of this column.
    pub fn direction(&self, name: &str) -> Option<Direction> {
        match &self.order {
            Some((column, direction)) => (column == name).then_some(*direction),
            None => (name == Analysis::TIME).then_some(Direction::Up),
        }
    }

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    pub fn select(&mut self, cell: Cell) {
        self.selection = Some(Selection {
            from: cell,
            to: cell,
        });
    }

    /// Everything from where the selection began up to this cell.
    pub fn extend(&mut self, to: Cell) {
        let from = self.selection.map_or(to, |selection| selection.from);
        self.selection = Some(Selection { from, to });
    }

    pub fn select_column(&mut self, view: &View, column: usize, extend: bool) {
        let from = match self.selection {
            Some(selection) if extend => selection.from.column,
            _ => column,
        };
        self.select(Cell {
            line: 0,
            column: from,
        });
        self.extend(Cell {
            line: view.last().line,
            column,
        });
    }

    pub fn select_all(&mut self, view: &View) {
        self.select(Cell::default());
        self.extend(view.last());
    }

    pub fn select_none(&mut self) {
        self.selection = None;
    }
}

impl View {
    fn new(session: &Session, sheet: &Sheet) -> Self {
        let table = session.table();
        let columns = table.columns();
        let own = columns.len() - session.tool_columns().len();
        let usual = [Quantity::X, Quantity::Y, session.quantity()].map(Quantity::column);
        let is_shown = |k: usize| {
            let ticked = sheet.ticked.get(&columns[k].name).copied();
            let is_asked_for = k >= own || columns[k].name == Analysis::LEFT_OVER;
            ticked.unwrap_or(is_asked_for || usual.contains(&k))
        };
        let others = || (0..columns.len()).filter(|&k| k != Analysis::TIME_COLUMN);
        let choices = others().map(|k| choice(&columns[k], is_shown(k)));
        let sources: Vec<usize> = [Analysis::TIME_COLUMN]
            .into_iter()
            .chain(others().filter(|&k| is_shown(k)))
            .collect();
        let sorted = sheet.order.as_ref().and_then(|(name, direction)| {
            let column = sources.iter().find(|&&k| columns[k].name == *name)?;
            table.order_by(*column, *direction).ok()
        });
        let in_time = sorted.is_none();
        let rows = sorted.unwrap_or_else(|| (0..table.rows()).collect());
        let frame = |row: &usize| columns[0].value(*row).map_or(0, |v| v.value() as usize);
        let frames: Vec<usize> = rows.iter().map(frame).collect();
        let gaps = session.analysis().gaps.clone();
        let picked = table.pick(&rows).and_then(|table| table.choose(&sources));
        let table = picked.expect("these rows and columns are there");
        Self {
            not_covered: session.analysis().not_covered.clone(),
            notes: notes(session.analysis(), &table),
            table,
            lines: lines(&frames, if in_time { &gaps } else { &[] }),
            choices: choices.collect(),
            gaps,
            frames,
            sources,
            own,
            digits: session.clock_digits(),
        }
    }

    /// The last cell. The lines may be none at all.
    pub fn last(&self) -> Cell {
        Cell {
            line: self.lines.len().saturating_sub(1),
            column: self.sources.len() - 1,
        }
    }

    /// The frame to go to for a line.
    pub fn frame(&self, line: usize) -> Option<usize> {
        match self.lines.get(line)? {
            Line::Row(row) => self.frames.get(*row).copied(),
            Line::Gap(gap) => Some(gap.first),
        }
    }

    /// The line that a frame is in.
    pub fn line_of(&self, frame: usize) -> Option<usize> {
        let row = |line: &Line| matches!(line, Line::Row(row) if self.frames[*row] == frame);
        let gap = |line: &Line| match line {
            Line::Gap(gap) => (gap.first..=gap.last).contains(&frame),
            Line::Row(_) => false,
        };
        let mut lines = self.lines.iter();
        let row = lines.position(row);
        row.or_else(|| self.lines.iter().position(gap))
    }

    pub fn heading(&self, column: usize) -> String {
        self.table.columns()[column].heading()
    }

    /// What a cell says. Empty if there is nothing in it.
    pub fn text(&self, row: usize, column: usize, decimal: Decimal) -> String {
        let cells = &self.table.columns()[column];
        if let Cells::Text(words) = &cells.cells {
            return words[row].clone();
        }
        let Some(value) = cells.value(row) else {
            return String::new();
        };
        let is_time = (1..=Analysis::TIME_COLUMN).contains(&self.sources[column]);
        let text = if is_time {
            decimal.write(&format!("{:.*}", self.digits, value.value()))
        } else {
            value.rounded(decimal)
        };
        text.replace('-', "−")
    }

    /// Why there is nothing in a cell.
    pub fn why_empty(&self, row: usize, column: usize) -> Option<&'static str> {
        let source = self.sources[column];
        if !self.text(row, column, Decimal::Point).is_empty() {
            None
        } else if self.table.is_left_out(row) {
            Some("This point is left out, so nothing is worked out from it.")
        } else if source >= self.own {
            Some("The tool has nothing for this point.")
        } else if self.table.columns()[column].name == Analysis::LEFT_OVER {
            Some("This point is not compared with the curve.")
        } else if source >= Quantity::Vx.column() && source <= Quantity::Acceleration.column() {
            Some(
                "This needs at least three points that were all tracked from the same click, \
                 or all placed by hand.",
            )
        } else {
            Some("There is nothing to say about this point here.")
        }
    }

    /// What to be wary of in a row, to show beside its time.
    pub fn mark(&self, row: usize) -> Option<&'static str> {
        if self.table.is_left_out(row) {
            Some("left out")
        } else if self.table.is_to_check(row) {
            Some(TO_CHECK)
        } else {
            None
        }
    }

    /// A whole line in words.
    pub fn words(&self, line: usize) -> String {
        match self.lines[line] {
            Line::Gap(gap) => without_point(gap.missing),
            Line::Row(row) => {
                let columns = 0..self.sources.len();
                let cells = columns.filter_map(|column| {
                    let text = self.text(row, column, Decimal::Point);
                    (!text.is_empty()).then(|| format!("{}: {text}", self.heading(column)))
                });
                let mark = self.mark(row).map(str::to_owned);
                let cells: Vec<String> = cells.chain(mark).collect();
                cells.join(", ")
            }
        }
    }

    /// Where the next gap after a frame begins, or the first one if that was the last.
    pub fn next_gap(&self, after: usize) -> Option<usize> {
        let next = self.gaps.iter().find(|gap| gap.first > after);
        next.or(self.gaps.first()).map(|gap| gap.first)
    }
}

fn without_point(frames: usize) -> String {
    match frames {
        1 => "1 frame has no point".into(),
        n => format!("{n} frames have no point"),
    }
}

/// Without what is in sight already. Saved tables have a column for places to check, and
/// here their time says it.
fn notes(analysis: &Analysis, table: &Table) -> Vec<String> {
    let about = analysis.about_uncertainties();
    let about = match analysis.not_covered.as_str() {
        "" => about,
        told => about.replace(&format!(" {told}"), ""),
    };
    let saved = format!("In a saved table they say yes under \"{CHECK}\"");
    let about = about.replace(
        &saved,
        &format!("Here they say \"{TO_CHECK}\" beside their time"),
    );
    let columns = table.column_notes().into_iter().map(str::to_owned);
    [about].into_iter().chain(columns).collect()
}

fn choice(column: &Column, is_shown: bool) -> Choice {
    let is_in_words = column.symbol.is_empty() || column.name == Analysis::LEFT_OVER;
    let label = if is_in_words {
        column.heading()
    } else {
        format!("{} ({})", column.name, column.heading())
    };
    Choice {
        name: column.name.clone(),
        label,
        is_shown,
    }
}

/// The rows, with each gap before the row that ends it.
fn lines(frames: &[usize], gaps: &[Gap]) -> Vec<Line> {
    let mut gaps = gaps.iter().copied().peekable();
    let mut lines = Vec::with_capacity(frames.len() + gaps.len());
    for (row, frame) in frames.iter().enumerate() {
        while let Some(gap) = gaps.next_if(|gap| gap.before <= *frame) {
            lines.push(Line::Gap(gap));
        }
        lines.push(Line::Row(row));
    }
    lines
}
