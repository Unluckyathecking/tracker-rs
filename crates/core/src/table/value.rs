//! A number with how far it might be out, and how to write it down.

use crate::geom::Measured;
use crate::notation::{self, Decimal, Figures, Powers, Style, Turn, superscript};

/// Always a real number: `Value::new` turns anything else into a missing value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    value: f64,
    half: Option<f64>,
    not_known: bool,
}

impl Value {
    /// `half` is half the width of a 95 % interval. One that is unknown, zero or
    /// not a number is no uncertainty at all.
    pub fn new(value: f64, half: Option<f64>) -> Option<Self> {
        value.is_finite().then_some(Self {
            value,
            half: half.filter(|h| h.is_finite() && *h > 0.0),
            not_known: false,
        })
    }

    pub fn measured(m: Measured) -> Option<Self> {
        Self::new(m.value, Some(1.96 * m.sigma))
    }

    /// The same number, if what was worked out for its uncertainty means nothing. That is
    /// then said in words, so that it is not taken for exact.
    pub fn not_known(self) -> Self {
        Self {
            half: None,
            not_known: true,
            ..self
        }
    }

    /// Whether to say that the uncertainty is not known. Where [`Value::half`] stands by
    /// itself, say it there.
    pub fn is_not_known(self) -> bool {
        self.not_known
    }

    pub fn value(self) -> f64 {
        self.value
    }

    /// Half the width of the 95 % interval, if known.
    pub fn half(self) -> Option<f64> {
        self.half
    }

    /// Power of ten of the last digit worth showing. The uncertainty keeps two
    /// figures, and the value stops at the same place. If it is not known the value has
    /// three, which says nothing of how good it is. `None` without one.
    pub fn last_place(self) -> Option<i32> {
        let (number, figures) = match self.half {
            Some(half) => (half, 2),
            None if self.not_known => (self.value.abs(), 3),
            None => return None,
        };
        let last = exponent(number) + 1 - figures;
        // 0.0996 becomes 0.10, not 0.100.
        Some(last + i32::from(scaled(number, -last).round() >= 10f64.powi(figures)))
    }

    /// For reading: `1.234 ± 0.012`, or `(6.67430 ± 0.00015) × 10⁻¹¹`. Without an
    /// uncertainty, up to six figures.
    pub fn rounded(self, decimal: Decimal) -> String {
        self.with_unit(decimal, "")
    }

    /// As [`Value::rounded`], with a unit: `1.406 ± 0.012 s`, or
    /// `1.41 s, uncertainty not known`.
    pub fn with_unit(self, decimal: Decimal, unit: &str) -> String {
        self.styled(Style::with(decimal), unit)
    }

    /// As [`Value::with_unit`], in the way and the units that were chosen. This is the one to
    /// use for whatever people read.
    pub fn told(self, unit: &str) -> String {
        let notation = notation::now();
        let turn = notation.units.turn(unit);
        self.turned(&turn).styled(notation.style, &turn.unit)
    }

    /// As [`Value::told`], for a limit or a ± that stands by itself. With fewer figures or in
    /// another unit it is rounded up, as one that is too small would claim too much.
    pub fn told_up(self, unit: &str) -> String {
        let notation = notation::now();
        let turn = notation.units.turn(unit);
        let figures = match notation.style.figures {
            Figures::AtMost(count) => i32::from(count.get()),
            Figures::FromSpread if turn.is_none() => return self.told(unit),
            // As many as a ± has.
            Figures::FromSpread => 2,
        };
        let value = turn.value(self.value);
        if value == 0.0 {
            return self.told(unit);
        }
        let last = exponent(value) + 1 - figures;
        // What rounding of these sums leaves over is no reason for a larger one.
        let whole = (scaled(value, -last) - 1e-9).ceil();
        let style = Style {
            figures: Figures::FromSpread,
            ..notation.style
        };
        let value = Self {
            value: scaled(whole, last),
            half: None,
            ..self
        };
        value.styled(style, &turn.unit)
    }

    /// As [`Value::told`], for what somebody typed. Fewer figures would make another number
    /// of it.
    pub fn told_as_typed(self, unit: &str) -> String {
        let notation = notation::now();
        let turn = notation.units.turn(unit);
        let style = Style {
            figures: Figures::FromSpread,
            ..notation.style
        };
        self.turned(&turn).styled(style, &turn.unit)
    }

    /// The same value in another unit.
    pub fn turned(self, turn: &Turn) -> Self {
        Self {
            value: turn.value(self.value),
            half: self.half.map(|half| turn.value(half)),
            ..self
        }
    }

    /// The power of ten of the last digit to show, and the ± to show with it. With fewer
    /// figures than the ± allows, the ± grows by what is rounded away, so that it still
    /// holds.
    fn cut(self, figures: Figures) -> (Option<i32>, f64) {
        let (allowed, half) = (self.last_place(), self.half.unwrap_or(0.0));
        let Figures::AtMost(count) = figures else {
            return (allowed, half);
        };
        if self.value == 0.0 || allowed.is_none() {
            return (allowed, half);
        }
        let count = i32::from(count.get());
        let mut last = exponent(self.value) + 1 - count;
        // 9.99 becomes 10, not 10.0.
        last += i32::from(scaled(self.value, -last).round().abs() >= 10f64.powi(count));
        match allowed {
            Some(allowed) if allowed >= last => (Some(allowed), half),
            // There is no ± to keep right.
            _ if self.half.is_none() => (Some(last), half),
            _ => {
                let shown = scaled(scaled(self.value, -last).round(), last);
                let off = (shown - self.value).abs();
                // What rounding of these sums leaves over is no reason for a larger one.
                let whole = (scaled(half + off, -last) - 1e-9).ceil();
                (Some(last), scaled(whole, last))
            }
        }
    }

    pub fn styled(self, style: Style, unit: &str) -> String {
        let decimal = style.decimal;
        let unit = match unit.trim() {
            "" => String::new(),
            unit => format!(" {unit}"),
        };
        // Beyond sixteen figures there are no more digits to show.
        let (shown, half) = self.cut(style.figures);
        let Some(last) = shown.filter(|last| scaled(self.value, -last).abs() < 1e16) else {
            let value = match style.figures {
                Figures::AtMost(count) => to_figures(self.value, count.get()),
                Figures::FromSpread => self.value,
            };
            return decimal.write(&plain(value, style.powers)) + &unit;
        };
        let (value, half, power) = digits(self.value, half, last, style.powers);
        let (value, half) = (decimal.write(&value), decimal.write(&half));
        if self.not_known {
            format!("{value}{power}{unit}, uncertainty not known")
        } else if power.is_empty() {
            format!("{value} ± {half}{unit}")
        } else {
            format!("({value} ± {half}){power}{unit}")
        }
    }
}

/// A number by itself up to the place of its last useful digit, or as [`Value::rounded`]
/// writes one that has no uncertainty. As it was chosen, but for the number of figures.
pub(crate) fn alone(number: f64, last: Option<i32>) -> String {
    let Style {
        decimal, powers, ..
    } = notation::now().style;
    let shown = last.filter(|last| scaled(number, -last).abs() < 1e16);
    let Some(last) = shown else {
        return decimal.write(&plain(number, powers));
    };
    let (value, _, power) = digits(number, 0.0, last, powers);
    decimal.write(&value) + &power
}

fn to_figures(value: f64, count: u8) -> f64 {
    let places = usize::from(count).saturating_sub(1);
    format!("{value:.places$e}").parse().unwrap_or(value)
}

/// Power of ten of the first digit. Sixteen figures are written so that a
/// rounding error in the last place does not turn 10 into 9.999.
fn exponent(value: f64) -> i32 {
    let text = format!("{value:.15e}");
    text.rsplit_once('e')
        .and_then(|(_, power)| power.parse().ok())
        .unwrap_or(0)
}

/// A value and its uncertainty to the same place, and the power of ten that both need.
fn digits(value: f64, half: f64, last: i32, powers: Powers) -> (String, String, String) {
    // Whole numbers of the last place. Adding zero turns -0 into 0.
    let value = scaled(value, -last).round() + 0.0;
    let half = scaled(half, -last).round();
    let first = last + exponent(value).max(1);
    let (places, step, power) = if powers.is_needed(first) {
        ((first - last) as usize, last - first, Some(first))
    } else {
        ((-last).max(0) as usize, last, None)
    };
    let (value, half) = (scaled(value, step), scaled(half, step));
    let power = power.map_or(String::new(), |power| {
        format!(" × 10{}", superscript(power))
    });
    (
        format!("{value:.places$}"),
        format!("{half:.places$}"),
        power,
    )
}

/// `value` times a power of ten, in two steps so that neither step overflows.
pub(crate) fn scaled(value: f64, power: i32) -> f64 {
    let half = power / 2;
    value * 10f64.powi(half) * 10f64.powi(power - half)
}

fn plain(value: f64, powers: Powers) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 && powers != Powers::Always {
        // Adding zero turns -0 into 0.
        return format!("{}", value + 0.0);
    }
    let text = format!("{value:.5e}");
    let Some((digits, power)) = text.rsplit_once('e') else {
        return text;
    };
    let power: i32 = power.parse().unwrap_or(0);
    if powers.is_needed(power) {
        let digits = digits.trim_end_matches('0').trim_end_matches('.');
        return format!("{digits} × 10{}", superscript(power));
    }
    text.parse::<f64>().map_or(text, |short| format!("{short}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::{Mass, Notation, Time, Units, within};

    fn told(value: f64, half: Option<f64>, unit: &str, notation: Notation) -> String {
        within(notation, || Value::new(value, half).unwrap().told(unit))
    }

    fn style(decimal: Decimal, figures: u8, powers: Powers) -> Notation {
        Notation {
            style: Style {
                decimal,
                figures: Figures::at_most(figures).unwrap_or_default(),
                powers,
            },
            ..Notation::default()
        }
    }

    #[test]
    fn a_limit_is_rounded_up_and_what_was_typed_stays() {
        let up = |value: f64, unit: &str, notation| {
            within(notation, || Value::new(value, None).unwrap().told_up(unit))
        };
        let few = |figures| style(Decimal::Point, figures, Powers::WhereLong);
        for (value, figures, shown) in [
            (0.123, 1, "0.2 J"),
            (0.2, 1, "0.2 J"),
            (0.3, 2, "0.3 J"),
            (0.121, 2, "0.13 J"),
            (0.96, 1, "1 J"),
            (1234.0, 2, "1300 J"),
            (0.0, 1, "0 J"),
        ] {
            assert_eq!(up(value, "J", few(figures)), shown);
        }
        let usual = Notation::default();
        for value in [0.0, 0.123, 0.1234567, 2.5e6, 3e-7] {
            let told = Value::new(value, None).unwrap().told("s");
            assert_eq!(up(value, "s", usual), told);
        }
        let units = Units {
            time: Time::Minutes,
            ..Units::default()
        };
        // 0.02 s is a bit more than 0.00033 min.
        assert_eq!(up(0.02, "s", Notation { units, ..usual }), "3.4 × 10⁻⁴ min");
        let typed = within(few(1), || {
            Value::new(2.45, None).unwrap().told_as_typed("m")
        });
        assert_eq!(typed, "2.45 m");
    }

    #[test]
    fn without_a_choice_it_is_told_as_ever() {
        for (value, half) in [
            (9.81, Some(0.039)),
            (-1.42e-4, Some(3.8e-5)),
            (2.5e6, Some(1e4)),
            (0.0, Some(0.2)),
            (1234.5678, None),
            (1e-9, None),
        ] {
            let of = Value::new(value, half).unwrap();
            for value in [of, of.not_known()] {
                for unit in ["", "s", "m s⁻²", "kg"] {
                    assert_eq!(value.told(unit), value.with_unit(Decimal::Point, unit));
                }
            }
        }
    }

    #[test]
    fn a_value_never_has_more_figures_than_its_spread_allows() {
        use Decimal::Point;
        let of =
            |value, half, count| told(value, half, "m", style(Point, count, Powers::WhereLong));
        assert_eq!(of(9.81, Some(0.039), 6), "9.810 ± 0.039 m");
        assert_eq!(of(9.81, Some(0.039), 4), "9.810 ± 0.039 m");
        // The ± grows by what is rounded away.
        assert_eq!(of(9.81, Some(0.039), 3), "9.81 ± 0.04 m");
        assert_eq!(of(9.81, Some(0.039), 2), "9.8 ± 0.1 m");
        assert_eq!(of(9.76, Some(0.08), 2), "9.8 ± 0.2 m");
        assert_eq!(of(0.01, Some(0.46), 3), "0.01 ± 0.46 m");
        assert_eq!(of(0.0, Some(0.46), 1), "0.00 ± 0.46 m");
        assert_eq!(of(9.99, Some(0.01), 2), "10 ± 1 m");
        // Without a ± no figures are made up either.
        assert_eq!(of(2.0, None, 3), "2 m");
        assert_eq!(of(1234.5678, None, 3), "1230 m");
    }

    #[test]
    fn what_is_shown_with_fewer_figures_still_holds_the_truth() {
        let mut value = 1.0;
        for step in 0..400_u32 {
            value *= 1.037;
            let half = value * f64::from(step % 17 + 1) / 90.0;
            let given = Value::new(value, Some(half)).unwrap();
            for count in 1..=4 {
                let (last, shown) = given.cut(Figures::at_most(count).unwrap());
                let last = last.unwrap();
                let middle = scaled(scaled(value, -last).round(), last);
                let slack = 1e-6 * half + 0.5 * scaled(1.0, given.last_place().unwrap());
                assert!(middle - shown <= value - half + slack, "{value} {count}");
                assert!(middle + shown >= value + half - slack, "{value} {count}");
            }
        }
    }

    #[test]
    fn powers_of_ten_are_written_as_chosen() {
        let of = |value, half, powers| told(value, half, "m", style(Decimal::Point, 0, powers));
        assert_eq!(
            of(1234.0, Some(12.0), Powers::Always),
            "(1.234 ± 0.012) × 10³ m"
        );
        assert_eq!(of(9.81, Some(0.039), Powers::Always), "9.810 ± 0.039 m");
        assert_eq!(of(0.05, None, Powers::Always), "5 × 10⁻² m");
        assert_eq!(of(200.0, None, Powers::Always), "2 × 10² m");
        assert_eq!(
            of(1.42e-4, Some(3.8e-5), Powers::Never),
            "0.000142 ± 0.000038 m"
        );
        assert_eq!(of(2.5e6, Some(1e4), Powers::Never), "2500000 ± 10000 m");
        assert_eq!(of(1.5e-12, None, Powers::Never), "1.5 × 10⁻¹² m");
    }

    #[test]
    fn the_comma_and_the_units_go_with_all_of_it() {
        let units = Units {
            mass: Some(Mass::Grams),
            time: Time::Milliseconds,
            angle: None,
        };
        let notation = Notation {
            units,
            style: Style::with(Decimal::Comma),
        };
        assert_eq!(told(1.406, Some(0.012), "s", notation), "1406 ± 12 ms");
        assert_eq!(told(0.0582, Some(0.0002), "kg", notation), "58,20 ± 0,20 g");
        assert_eq!(told(9.81, Some(0.05), "J", notation), "9,810 ± 0,050 J");
    }
}
