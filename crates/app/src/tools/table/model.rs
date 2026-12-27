//! What is on show in the table: which columns, in which order, and which rows are chosen.
//! All of it comes from [`Session::table_to_save`], and nothing here changes the project.

use crate::model::Session;
use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::rc::Rc;
use tracker_core::export::{self, Sheet};
use tracker_core::notation;
use tracker_core::table::{Column, Decimal, Direction, Table};

/// The column that is always there, as it leads to the video.
const FRAME: usize = 0;

/// What the student has chosen for the table. It is forgotten with the clip.
#[derive(Debug, Default)]
pub struct Choices {
    /// Columns that were hidden, by their names.
    hidden: BTreeSet<String>,
    /// The column that the rows are in order of. Otherwise they are as they are saved, in
    /// order of time.
    order: Option<(String, Direction)>,
    chosen: Option<Span>,
    /// How numbers were copied last.
    /// What was chosen here last. Until then it is the choice for the whole program.
    decimal: Option<Decimal>,
    /// Kept until something that it depends on changes.
    view: Option<(Basis, Rc<View>)>,
}

/// Rows next to each other on show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    from: usize,
    /// The one moved last, where the keyboard is.
    pub to: usize,
}

/// What the table is worked out from.
#[derive(Debug, PartialEq)]
struct Basis {
    revision: u64,
    object: u32,
    /// These can change by themselves, when a tool has finished some work.
    of_tools: Vec<Column>,
}

/// A column that can be hidden.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// Its name in the table.
    pub name: String,
    /// The same with its heading, if that is something else.
    pub label: String,
    pub is_shown: bool,
}

/// The table as it is on show.
#[derive(Debug)]
pub struct View {
    table: Table,
    /// Its cells, each uncertainty in a column of its own.
    pub sheet: Sheet,
    /// The frame of each row.
    frames: Vec<usize>,
    pub choices: Vec<Choice>,
}

impl Span {
    pub fn rows(self) -> RangeInclusive<usize> {
        self.from.min(self.to)..=self.from.max(self.to)
    }
}

impl Choices {
    pub fn view(&mut self, session: &Session) -> Rc<View> {
        let (revision, object) = (session.revision(), session.chosen_object().number);
        if let Some((of, view)) = &self.view
            && (of.revision, of.object) == (revision, object)
            && of.of_tools == session.tool_columns()
        {
            return view.clone();
        }
        let table = session.table_to_save();
        let is_shown = |c: &Column| !self.hidden.contains(&c.name);
        // It would come back in that order, and until then no heading would say so.
        let shown = |name: &str| {
            table
                .columns()
                .iter()
                .any(|c| c.name == name && is_shown(c))
        };
        self.order.take_if(|(name, _)| !shown(name));
        self.chosen = None;
        let view = Rc::new(View::new(&table, &self.hidden, self.order.as_ref()));
        let of = Basis {
            revision,
            object,
            of_tools: session.tool_columns().to_vec(),
        };
        self.view = Some((of, view.clone()));
        view
    }

    /// The rows may not be where they were.
    fn rearrange(&mut self) {
        self.view = None;
        self.chosen = None;
    }

    pub fn show_column(&mut self, name: &str, on: bool) {
        if on {
            self.hidden.remove(name);
        } else {
            self.hidden.insert(name.into());
        }
        self.rearrange();
    }

    pub fn show_all(&mut self) {
        self.hidden.clear();
        self.rearrange();
    }

    /// Smallest first, then largest first, then in order of time again.
    pub fn turn(&mut self, name: &str) {
        self.order = match self.direction(name) {
            None => Some((name.into(), Direction::Up)),
            Some(Direction::Up) => Some((name.into(), Direction::Down)),
            Some(Direction::Down) => None,
        };
        self.rearrange();
    }

    /// If the student put the rows in order of this column.
    pub fn direction(&self, name: &str) -> Option<Direction> {
        let (column, direction) = self.order.as_ref()?;
        (column == name).then_some(*direction)
    }

    pub fn chosen(&self) -> Option<Span> {
        self.chosen
    }

    pub fn choose(&mut self, row: usize) {
        self.chosen = Some(Span { from: row, to: row });
    }

    /// Everything from where the choice began up to this row.
    pub fn extend(&mut self, to: usize) {
        let from = self.chosen.map_or(to, |chosen| chosen.from);
        self.chosen = Some(Span { from, to });
    }

    pub fn choose_all(&mut self, view: &View) {
        self.chosen = view.last().map(|to| Span { from: 0, to });
    }

    pub fn choose_none(&mut self) {
        self.chosen = None;
    }

    /// The rows to copy, if not all. One by itself is only where the keyboard is.
    pub fn to_copy(&self) -> Option<Span> {
        self.chosen.filter(|chosen| chosen.from != chosen.to)
    }

    /// The columns on show for a spreadsheet, with every digit and the notes on them.
    pub fn copy(&mut self, view: &View, decimal: Option<Decimal>) -> String {
        self.decimal = decimal.or(self.decimal);
        let decimal = self.decimal.unwrap_or(notation::now().style.decimal);
        let some = self.to_copy().map(|chosen| {
            let rows: Vec<usize> = chosen.rows().collect();
            view.table.pick(&rows).expect("they are on show")
        });
        export::clipboard(some.as_ref().unwrap_or(&view.table), decimal)
    }
}

impl View {
    fn new(all: &Table, hidden: &BTreeSet<String>, order: Option<&(String, Direction)>) -> Self {
        let columns = all.columns();
        let is_shown = |k: &usize| *k == FRAME || !hidden.contains(&columns[*k].name);
        let sorted = order.and_then(|(name, direction)| {
            let column = columns.iter().position(|column| column.name == *name)?;
            all.sorted_by(column, *direction).ok()
        });
        let shown: Vec<usize> = (0..columns.len()).filter(is_shown).collect();
        let table = sorted.as_ref().unwrap_or(all).choose(&shown);
        let table = table.expect("these columns are there");
        let choices = (0..columns.len()).filter(|k| *k != FRAME);
        let choices = choices.map(|k| Choice {
            name: columns[k].name.clone(),
            label: label(&columns[k]),
            is_shown: is_shown(&k),
        });
        let frame = |row| table.columns()[FRAME].value(row);
        let frames = (0..table.rows()).map(|row| frame(row).map_or(0, |v| v.value() as usize));
        Self {
            sheet: Sheet::new(&table),
            frames: frames.collect(),
            choices: choices.collect(),
            table,
        }
    }

    pub fn rows(&self) -> usize {
        self.frames.len()
    }

    pub fn last(&self) -> Option<usize> {
        self.rows().checked_sub(1)
    }

    pub fn frame(&self, row: usize) -> Option<usize> {
        self.frames.get(row).copied()
    }

    pub fn row_of(&self, frame: usize) -> Option<usize> {
        self.frames.iter().position(|of| *of == frame)
    }

    pub fn is_left_out(&self, row: usize) -> bool {
        self.table.is_left_out(row)
    }

    pub fn is_to_check(&self, row: usize) -> bool {
        self.table.is_to_check(row)
    }

    /// The name of the column that one on show is from.
    pub fn name(&self, column: usize) -> Option<&str> {
        let of = self.sheet.columns()[column].of?;
        Some(&self.table.columns()[of].name)
    }

    /// A whole row in words.
    pub fn words(&self, row: usize) -> String {
        let columns = self.sheet.columns().iter();
        let cells = columns.filter_map(|column| {
            let cell = column.shown(row);
            (!cell.is_empty()).then(|| format!("{}: {cell}", column.heading))
        });
        cells.collect::<Vec<_>>().join(", ")
    }
}

fn label(column: &Column) -> String {
    let column = column.clone().in_units(notation::now().units);
    match column.symbol.trim() {
        "" => column.heading(),
        _ => format!("{}: {}", column.name, column.heading()),
    }
}
