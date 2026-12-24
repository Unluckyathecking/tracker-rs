//! Quantities, units and numbers as text.

use super::Analysis;
use crate::geom::Measured;
use crate::kinematics::State;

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
    /// A table for a spreadsheet. Columns with `95%` are the half widths of 95 %
    /// intervals, and include the error that every length shares from the scale.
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
        text += ",placed by hand\n";
        for row in &self.rows {
            text += &format!("{},{},{}", row.frame, row.video_time, row.state.time);
            for q in Quantity::ALL {
                match self.value(row, q) {
                    Some(m) => text += &format!(",{},{}", m.value, 1.96 * m.sigma),
                    None => text += ",,",
                }
            }
            text += if row.by_hand { ",yes\n" } else { ",no\n" };
        }
        text
    }
}

fn quoted(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}
