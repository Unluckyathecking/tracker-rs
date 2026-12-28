//! An axis for any quantity, and the units that come of two of them.

use super::words::{tidy_unit, told};
use tracker_core::geom::Measured;
use tracker_core::table::Value;

/// One of the axes.
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    /// In words, as on the main graph if that can have it.
    name: String,
    /// The symbol, or the name of a column that has none.
    pub symbol: String,
    /// As it is printed.
    pub unit: String,
    /// The numbers along the axis are in units of this power of ten, as nobody can read
    /// `0.0000012`.
    power: i32,
}

impl Axis {
    /// `largest` is the largest number along it, whatever its sign.
    pub fn new(name: &str, symbol: &str, unit: &str, largest: f64) -> Self {
        Self {
            name: name.into(),
            symbol: symbol.into(),
            unit: tidy_unit(unit),
            power: power_of(largest),
        }
    }

    /// Such as `Position up, y (m)`.
    pub fn label(&self) -> String {
        with_unit(&self.name, &self.unit_drawn())
    }

    /// Such as `y (m)`.
    pub fn short_label(&self) -> String {
        with_unit(&self.symbol, &self.unit_drawn())
    }

    /// Such as `10⁻⁶ J`.
    fn unit_drawn(&self) -> String {
        match self.power {
            0 => self.unit.clone(),
            power => tidy_unit(&format!("10^{power} {}", self.unit)),
        }
    }

    /// Where a number is along the axis.
    pub fn at(&self, value: f64) -> f64 {
        value / 10f64.powi(self.power)
    }

    /// Such as `y = 1.20 ± 0.01 m`.
    pub fn told(&self, value: Value) -> String {
        format!("{} = {}", self.symbol, in_words(value, &self.unit))
    }
}

/// None for numbers that are short as they are.
pub fn power_of(largest: f64) -> i32 {
    if largest == 0.0 || !largest.is_finite() || (1e-2..1e5).contains(&largest) {
        return 0;
    }
    let power = 3 * (largest.log10() / 3.0).floor() as i32;
    // Beyond this the power itself is no number any more.
    power.clamp(-300, 300)
}

fn with_unit(name: &str, unit: &str) -> String {
    match unit {
        "" => name.into(),
        unit => format!("{name} ({unit})"),
    }
}

/// A number with its ±, with a true minus sign.
pub fn in_words(value: Value, unit: &str) -> String {
    if let Some(half) = value.half() {
        return told(Measured::new(value.value(), half / 1.96), unit);
    }
    let text = value.told(unit);
    match text.strip_prefix('-') {
        Some(rest) => format!("−{rest}"),
        None => text,
    }
}

/// The unit of `y` and `x` raised to these powers. `m s⁻¹` over `s` is `m s⁻²`.
pub fn unit_of_powers(up: &str, across: &str, powers: [i32; 2]) -> String {
    let sides = [(up, powers[0]), (across, powers[1])];
    let used = sides
        .into_iter()
        .filter(|(unit, power)| !unit.is_empty() && *power != 0);
    let used: Vec<(&str, i32)> = used.collect();
    if let [(unit, 1)] = used[..] {
        return unit.into();
    }
    if let [(one, 1), (other, -1)] = used[..]
        && one == other
    {
        return String::new();
    }
    let mut all: Vec<(&str, i32)> = Vec::new();
    for (unit, times) in &used {
        let Some(factors) = factors(unit) else {
            return as_typed(&used);
        };
        for (name, power) in factors {
            let power = power * times;
            match all.iter_mut().find(|(other, _)| *other == name) {
                Some((_, sum)) => *sum += power,
                None => all.push((name, power)),
            }
        }
    }
    let written = all.iter().filter(|(_, power)| *power != 0);
    let written: Vec<String> = written.map(|(n, power)| format!("{n}^{power}")).collect();
    tidy_unit(&written.join(" "))
}

/// With units that nobody can take apart, such as `sea miles/h`.
fn as_typed(used: &[(&str, i32)]) -> String {
    let side = |sign: i32| {
        let units = used.iter().filter(|(_, power)| power * sign > 0);
        let units = units.map(|(unit, power)| match power.abs() {
            1 => format!("({unit})"),
            power => format!("({unit})^{power}"),
        });
        units.collect::<Vec<_>>().join(" ")
    };
    match (side(1), side(-1)) {
        (above, below) if below.is_empty() => above,
        (above, below) if above.is_empty() => format!("1/{below}"),
        (above, below) => format!("{above}/{below}"),
    }
}

/// The units in one that is printed as `m s⁻²`, with their powers. None if a person has
/// typed something else.
fn factors(unit: &str) -> Option<Vec<(&str, i32)>> {
    const DIGITS: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹";
    let factor = |factor| {
        let factor: &str = factor;
        let end = factor.find(|c| c == '⁻' || DIGITS.contains(c));
        let (name, power) = factor.split_at(end.unwrap_or(factor.len()));
        if name.is_empty() || !name.chars().all(|c| c.is_alphabetic() || "°%".contains(c)) {
            return None;
        }
        if power.is_empty() {
            return Some((name, 1));
        }
        let plain = |c: char| match c {
            '⁻' => Some('-'),
            c => char::from_digit(DIGITS.chars().position(|d| d == c)? as u32, 10),
        };
        let power: Option<String> = power.chars().map(plain).collect();
        // No real unit has more, and sums of these cannot be too large.
        let power: i32 = power?.parse().ok()?;
        (power.abs() < 100).then_some((name, power))
    };
    unit.split_whitespace().map(factor).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_are_raised_to_powers_and_put_together() {
        for (up, across, powers, unit) in [
            ("m", "s", [1, 0], "m"),
            ("m", "s", [1, -2], "m s⁻²"),
            ("s", "m", [2, -1], "s² m⁻¹"),
            ("m", "m", [1, -1], ""),
            ("m s⁻¹", "s", [1, 1], "m"),
            ("", "s", [1, -1], "s⁻¹"),
            ("m", "", [1, -3], "m"),
            ("m", "s", [0, 0], ""),
            ("sea miles/h", "s", [1, -1], "(sea miles/h)/(s)"),
            ("N/m kg", "s", [0, 1], "s"),
            ("s", "N/m kg", [0, -2], "1/(N/m kg)^2"),
        ] {
            assert_eq!(
                unit_of_powers(up, across, powers),
                unit,
                "{up} {across} {powers:?}"
            );
        }
    }
}
