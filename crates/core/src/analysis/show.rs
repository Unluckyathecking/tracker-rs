//! Quantities, units and numbers as text.

use super::{Analysis, Row};
use crate::geom::Measured;
use crate::kinematics::State;
use crate::project::FitChoice;
use crate::table::{CHECK, Column, Table, Value};

/// Something that can be drawn against time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    X,
    Y,
    Vx,
    Vy,
    Speed,
    Ax,
    Ay,
    Acceleration,
}

impl Quantity {
    pub const ALL: [Self; 8] = [
        Self::X,
        Self::Y,
        Self::Vx,
        Self::Vy,
        Self::Speed,
        Self::Ax,
        Self::Ay,
        Self::Acceleration,
    ];

    pub fn symbol(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Vx => "vx",
            Self::Vy => "vy",
            Self::Speed => "speed",
            Self::Ax => "ax",
            Self::Ay => "ay",
            Self::Acceleration => "a",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::X => "Position along x",
            Self::Y => "Position along y",
            Self::Vx => "Velocity along x",
            Self::Vy => "Velocity along y",
            Self::Speed => "Speed",
            Self::Ax => "Acceleration along x",
            Self::Ay => "Acceleration along y",
            Self::Acceleration => "Size of the acceleration",
        }
    }

    pub fn unit(self, length: &str) -> String {
        match self {
            Self::X | Self::Y => unit(length, 1, 0),
            Self::Vx | Self::Vy | Self::Speed => unit(length, 1, -1),
            Self::Ax | Self::Ay | Self::Acceleration => unit(length, 1, -2),
        }
    }

    /// Without the errors that neighbouring points share; see [`Analysis::value`].
    pub fn of(self, state: &State) -> Option<Measured> {
        match self {
            Self::X => Some(state.position.x),
            Self::Y => Some(state.position.y),
            Self::Vx => state.velocity.map(|v| v.x),
            Self::Vy => state.velocity.map(|v| v.y),
            Self::Speed => state.velocity.map(|v| v.magnitude()),
            Self::Ax => state.acceleration.map(|a| a.x),
            Self::Ay => state.acceleration.map(|a| a.y),
            Self::Acceleration => state.acceleration.map(|a| a.magnitude()),
        }
    }
}

/// A unit from powers of length and seconds, such as `m/s^2`.
pub fn unit(length: &str, lengths: i32, seconds: i32) -> String {
    let time = match seconds {
        1 | -1 => "s".to_owned(),
        n => format!("s^{}", n.abs()),
    };
    match (lengths, seconds) {
        (0, 0) => "rad".into(),
        (0, 1..) => time,
        (0, _) => format!("1/{time}"),
        (_, 0) => length.into(),
        (_, 1..) => format!("{length} {time}"),
        _ => format!("{length}/{time}"),
    }
}

impl Analysis {
    /// Every row with its whole uncertainties. Show [`Analysis::about_uncertainties`]
    /// with it.
    pub fn table(&self) -> Table {
        let plain =
            |of: fn(&Row) -> f64| self.rows.iter().map(move |row| Value::new(of(row), None));
        let mut columns = vec![
            Column::numbers("Frame", "", "", plain(|row| row.frame as f64)),
            Column::numbers("Video time", "", "s", plain(|row| row.video_time)),
            Column::numbers("Time", "t", "s", plain(|row| row.state.time)),
        ];
        columns.extend(Quantity::ALL.map(|q| {
            let values = self
                .rows
                .iter()
                .map(|row| Value::measured(self.value(row, q)?));
            Column::numbers(q.name(), q.symbol(), &q.unit(&self.unit), values)
        }));
        let by_hand = self
            .rows
            .iter()
            .map(|row| if row.by_hand { "yes" } else { "no" });
        columns.push(Column::text("Placed by hand", by_hand));
        let table = Table::new(columns).expect("every column has an entry for each row");
        let numbered = self.rows.iter().enumerate();
        numbered.fold(table, |table, (k, row)| {
            let marked = table.with_to_check(k, row.to_check);
            marked.expect("the row is there")
        })
    }

    fn any_to_check(&self) -> bool {
        self.rows.iter().any(|row| row.to_check)
    }

    /// What to say beside a table with places to check. `errors_do` is `The ± does`, or the
    /// same in plain ASCII.
    fn about_to_check(&self, errors_do: &str) -> String {
        if !self.any_to_check() {
            return String::new();
        }
        format!(
            " Some places near where the object was lost may be wrong. They say yes under \
             \"{CHECK}\". {errors_do} not allow for that."
        )
    }

    /// What the uncertainties in [`Analysis::table`] stand for.
    pub fn about_uncertainties(&self) -> String {
        let to_check = self.about_to_check("The ± does");
        format!("± gives a 95 % interval.{}{to_check}", self.about_table())
    }

    fn about_table(&self) -> String {
        self.about("lengths, speeds and accelerations", "")
    }

    /// What the uncertainties of a curve's parameters stand for.
    pub fn about_fit(&self, choice: FitChoice) -> String {
        let (with, without): (Vec<_>, Vec<_>) = choice
            .parameters()
            .into_iter()
            .partition(|(_, lengths, _)| *lengths != 0);
        let names = |of: Vec<(String, i32, i32)>, last: &str| {
            let names: Vec<String> = of.into_iter().map(|(name, ..)| name).collect();
            listed(&names, last)
        };
        let them = if without.len() == 1 { "it" } else { "them" };
        let without = match names(without, "or") {
            none if none.is_empty() => none,
            some => format!(" The scale cannot change {some}, so its error is not in {them}."),
        };
        let about = self.about(&names(with, "and"), &without);
        format!("± gives a 95 % interval.{about}")
    }

    /// `with` is what the scale changes, and `without` a sentence on the rest.
    fn about(&self, with: &str, without: &str) -> String {
        let (scale, length) = if self.scale_error > 0.0 {
            let scale = format!(
                " For {with} it includes the error of placing the scale, which shifts them all \
                 together. {}{without}",
                self.not_covered
            );
            (scale, "the length given for the scale, ")
        } else {
            (String::new(), "")
        };
        format!(
            "{scale} Times are taken as exact. Any error in {length}where you put the zero point or \
             how the axes were turned is not included. The uncertainty of a position includes the \
             error of your clicks, taken as 0.5 px for a followed object. Points followed from one \
             click share it, so distances between them are known better."
        )
    }

    /// A table for a spreadsheet. Columns with `95%` are the half widths of 95 %
    /// intervals, and include the error that every length shares from the scale. The
    /// last column says what they cover, once, so that every line has as many cells.
    ///
    /// Nothing here marks the text as UTF-8, and without that Excel misreads any sign
    /// that is not plain ASCII. So only the unit can hold one.
    pub fn csv(&self) -> String {
        let mut text = String::from("frame,video time (s),t (s)");
        for q in Quantity::ALL {
            let (symbol, unit) = (q.symbol(), q.unit(&self.unit));
            let error = format!("{symbol} 95% incl. scale ({unit})");
            text += &format!(
                ",{},{}",
                quoted(&format!("{symbol} ({unit})")),
                quoted(&error)
            );
        }
        text += ",placed by hand";
        let any_to_check = self.any_to_check();
        if any_to_check {
            text += &format!(",{CHECK}");
        }
        text += ",notes\n";
        let about = self.about_table() + &self.about_to_check("The uncertainties do");
        let mut about = quoted(&format!(
            "Each uncertainty is half the width of a 95 % interval.{about}"
        ));
        for row in &self.rows {
            text += &format!("{},{},{}", row.frame, row.video_time, row.state.time);
            for q in Quantity::ALL {
                match self.value(row, q) {
                    Some(m) => text += &format!(",{},{}", m.value, 1.96 * m.sigma),
                    None => text += ",,",
                }
            }
            let by_hand = if row.by_hand { "yes" } else { "no" };
            // Empty rather than "no": a place that is not marked may be wrong too.
            let check = match (any_to_check, row.to_check) {
                (false, _) => "",
                (true, false) => ",",
                (true, true) => ",yes",
            };
            text += &format!(",{by_hand}{check},{}\n", std::mem::take(&mut about));
        }
        text
    }
}

/// `a, b and c`.
fn listed(names: &[String], last: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., end] => format!("{} {last} {end}", most.join(", ")),
    }
}

fn quoted(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}
