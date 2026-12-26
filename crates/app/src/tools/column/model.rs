//! What a calculated column saves, and what is wrong with it if it cannot be read.

use super::sheet::{Sheet, is_taken};
use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::expr::can_be_name;

pub const KEY: &str = "column";

/// More would make the table hard to read, and the work long.
pub const MOST: usize = 10;

/// In characters, as all of these. Enough for anything that fits on one line of a book.
pub const LONGEST_FORMULA: usize = 200;
const LONGEST_NAME: usize = 30;
const LONGEST_UNIT: usize = 20;

/// The project's own unit, which another program may have made long.
const LONGEST_LENGTHS_IN: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Calculated {
    /// Kept when another is deleted.
    pub number: u32,
    pub name: String,
    /// Written beside the numbers. Nothing checks that it fits the formula.
    pub unit: String,
    pub formula: String,
    /// The unit of length that the formula was written for. With another, its numbers would
    /// no longer be in `unit`.
    pub lengths_in: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Columns {
    pub all: Vec<Calculated>,
}

/// Why a column was not saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Refused {
    pub why: String,
    /// The character of the formula to look at, if it is about one.
    pub at: Option<usize>,
}

impl From<String> for Refused {
    fn from(why: String) -> Self {
        Self { why, at: None }
    }
}

impl Calculated {
    /// What it is called in a formula, where a space would end the name.
    pub fn word(&self) -> String {
        word(&self.name)
    }

    fn check(&self) -> Result<(), String> {
        check_name(&self.name)?;
        check_unit(&self.unit)?;
        if self.formula.chars().nth(LONGEST_FORMULA).is_some() {
            return Err(format!(
                "A formula can be at most {LONGEST_FORMULA} characters long here. Work out a part of it in a column of its own."
            ));
        }
        if self.lengths_in.chars().nth(LONGEST_LENGTHS_IN).is_some() {
            return Err("The name of the project's unit of length is too long.".into());
        }
        Ok(())
    }
}

/// How a name is written in a formula.
pub fn word(name: &str) -> String {
    name.trim().replace(' ', "_")
}

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Give the column a name, such as KE.".into());
    }
    if name.chars().nth(LONGEST_NAME).is_some() {
        return Err(format!(
            "A name can be at most {LONGEST_NAME} characters long."
        ));
    }
    let is_plain = |c: char| c.is_alphanumeric() || matches!(c, '_' | ' ');
    let is_plain = |c: char| is_plain(c) && !name.ends_with(' ');
    if !name.starts_with(char::is_alphabetic) || !name.chars().all(is_plain) {
        return Err(
            "Begin the name with a letter, and use only letters, digits and spaces.".into(),
        );
    }
    let word = word(name);
    if is_taken(&word) {
        return Err(format!(
            "The table already has a column called {name}. Choose another name."
        ));
    }
    if !can_be_name(&word) {
        return Err(format!(
            "{name} already means something in formulas. Choose another name."
        ));
    }
    Ok(())
}

fn check_unit(unit: &str) -> Result<(), String> {
    if unit.chars().nth(LONGEST_UNIT).is_some() {
        return Err(format!(
            "A unit can be at most {LONGEST_UNIT} characters long."
        ));
    }
    let is_plain = |c: char| c.is_alphanumeric() || " /^-*·.()%°²³⁻¹".contains(c);
    if !unit.chars().all(is_plain) {
        return Err("Write the unit with letters, digits, / and ^, as in kg m/s^2.".into());
    }
    Ok(())
}

/// Whether two words would be taken for each other. A single `t` and `T` are not.
pub fn is_same(a: &str, b: &str) -> bool {
    a == b || (a.chars().nth(1).is_some() && a.to_lowercase() == b.to_lowercase())
}

impl Columns {
    /// A formula that cannot be worked out is no reason to refuse them all: it may only use
    /// something that has been deleted.
    pub fn of(session: &Session) -> Result<Self, String> {
        let columns: Self = session.part(KEY)?;
        let all = &columns.all;
        let is_right = |(k, column): (usize, &Calculated)| {
            let last = k.checked_sub(1).map_or(0, |k| all[k].number);
            let mut before = all[..k].iter();
            column.number > last
                && column.check().is_ok()
                && !before.any(|other| is_same(&other.word(), &column.word()))
        };
        if all.len() <= MOST && all.iter().enumerate().all(is_right) {
            Ok(columns)
        } else {
            Err(
                "The calculated columns in this project make no sense, so they are not shown."
                    .into(),
            )
        }
    }

    /// Add a column, or put it in the place of the one with this number.
    pub fn save(
        session: &mut Session,
        number: Option<u32>,
        [name, unit, formula]: [&str; 3],
    ) -> Result<(), Refused> {
        let mut columns = Self::of(session)?;
        let old = number.and_then(|n| columns.all.iter().position(|c| c.number == n));
        let last = columns.all.last().map_or(0, |column| column.number);
        let name: Vec<&str> = name.split_whitespace().collect();
        let mut column = Calculated {
            number: 0,
            name: name.join(" "),
            unit: unit.trim().into(),
            formula: formula.trim_end().into(),
            lengths_in: session.project().calibration.unit().into(),
        };
        column.check()?;
        let mut others = columns
            .all
            .iter()
            .enumerate()
            .filter(|(k, _)| old != Some(*k));
        if others.any(|(_, other)| is_same(&other.word(), &column.word())) {
            return Err(format!(
                "There is already a column called {}. Choose another name.",
                column.name
            )
            .into());
        }
        let place = if let Some(k) = old {
            column.number = columns.all[k].number;
            columns.all[k] = column;
            k
        } else {
            let number = last.checked_add(1).filter(|_| columns.all.len() < MOST);
            let why =
                || format!("There can be at most {MOST} calculated columns. Delete one first.");
            column.number = number.ok_or_else(why)?;
            columns.all.push(column);
            columns.all.len() - 1
        };
        if let Err(refused) = &Sheet::new(session, &columns.all).ready[place] {
            return Err(refused.clone());
        }
        session.set_part(KEY, "calculated column", &columns)?;
        Ok(())
    }

    pub fn delete(session: &mut Session, number: u32) -> Result<(), String> {
        let mut columns = Self::of(session)?;
        columns.all.retain(|column| column.number != number);
        session.set_part(KEY, "deleting a calculated column", &columns)
    }
}
