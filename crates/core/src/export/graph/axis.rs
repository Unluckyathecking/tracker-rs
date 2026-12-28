//! Where an axis starts and ends, and the numbers along it.

use crate::notation::{Powers, Style};
use crate::table::scaled;

#[derive(Clone)]
pub(super) struct Tick {
    pub at: f64,
    pub label: String,
}

#[derive(Clone)]
pub(super) struct Axis {
    pub low: f64,
    pub high: f64,
    /// The labels are to be multiplied by ten to this power.
    pub power: i32,
    pub ticks: Vec<Tick>,
}

/// More steps than this make a graph look crowded.
const MOST_STEPS: i64 = 9;

impl Axis {
    /// An axis that covers `low` to `high` in steps of 1, 2 or 5 times a power of
    /// ten, with as many labels as `fit`. `None` if the numbers are too large or
    /// too small to work with.
    pub fn new(low: f64, high: f64, style: Style, fit: impl Fn(&[Tick]) -> bool) -> Option<Self> {
        let largest = low.abs().max(high.abs());
        if !(largest == 0.0 || (1e-280..1e280).contains(&largest)) {
            return None;
        }
        // A single value still needs an axis with some length. So does one whose
        // spread is lost in rounding.
        let (low, high) = if high - low > 1e-11 * largest {
            (low, high)
        } else {
            let room = if largest == 0.0 { 1.0 } else { 0.1 * largest };
            (low - room, high + room)
        };
        let axes = (2..=MOST_STEPS).rev();
        let mut axes = axes.map(|most| Self::with_steps(low, high, most, style));
        axes.find(|axis| axis.ticks.len() <= 3 || fit(&axis.ticks))
    }

    /// An axis that ends exactly here, with numbers only between its ends.
    pub fn between(
        [low, high]: [f64; 2],
        style: Style,
        fit: impl Fn(&[Tick]) -> bool,
    ) -> Option<Self> {
        if !(low < high && low.is_finite() && high.is_finite()) {
            return None;
        }
        let mut axis = Self::new(low, high, style, fit)?;
        let slack = 1e-9 * (high - low);
        axis.ticks
            .retain(|tick| (low - slack..=high + slack).contains(&tick.at));
        Some(Self { low, high, ..axis })
    }

    fn with_steps(low: f64, high: f64, most: i64, style: Style) -> Self {
        let mut place = ((high - low) / most as f64).log10().floor() as i32;
        let mut digit = 1;
        // The small allowance keeps 0.1 + 0.2 from needing a step beyond 0.3.
        let ends = |digit: i64, place: i32| {
            let step = scaled(digit as f64, place);
            let first = (low / step + 1e-6).floor() as i64;
            let last = (high / step - 1e-6).ceil() as i64;
            (first, last)
        };
        let (first, last) = loop {
            let (first, last) = ends(digit, place);
            if last - first <= most {
                break (first, last);
            }
            (digit, place) = match digit {
                1 => (2, place),
                2 => (5, place),
                _ => (1, place + 1),
            };
        };
        // Whole numbers of `place`, so that labels are exact and all different.
        let numbers: Vec<i64> = (first..=last).map(|k| k * digit).collect();
        let largest = scaled((first.abs().max(last.abs()) * digit) as f64, place);
        let power = shared_power(largest, style.powers);
        let places = (power - place).max(0) as usize;
        let ticks: Vec<Tick> = numbers
            .into_iter()
            .map(|n| {
                let label = format!("{:.places$}", scaled(n as f64, place - power));
                Tick {
                    at: scaled(n as f64, place),
                    label: style.decimal.write(&label).replace('-', "−"),
                }
            })
            .collect();
        Self {
            low: ticks.first().map_or(low, |t| t.at),
            high: ticks.last().map_or(high, |t| t.at),
            power,
            ticks,
        }
    }

    /// How far along the axis a value is, from 0 to 1.
    pub fn along(&self, value: f64) -> f64 {
        (value - self.low) / (self.high - self.low)
    }
}

/// Very large and very small numbers share a power of ten, which goes in the
/// heading. Threes match the prefixes kilo, milli, micro and so on.
fn shared_power(largest: f64, powers: Powers) -> i32 {
    let first = largest.log10().floor() as i32;
    let plain = match powers {
        Powers::WhereLong => -3..5,
        Powers::Always => 0..3,
        Powers::Never => -9..12,
    };
    if largest == 0.0 || plain.contains(&first) {
        0
    } else {
        3 * first.div_euclid(3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(low: f64, high: f64) -> (Vec<String>, i32) {
        let axis = Axis::new(low, high, Style::default(), |_| true).unwrap();
        let labels = axis.ticks.iter().map(|t| t.label.clone()).collect();
        (labels, axis.power)
    }

    #[test]
    fn steps_are_round_numbers() {
        assert_eq!(
            labels(0.0, 0.1 + 0.2).0,
            ["0.00", "0.05", "0.10", "0.15", "0.20", "0.25", "0.30"]
        );
        assert_eq!(
            labels(-3.0, 4.1).0,
            ["−3", "−2", "−1", "0", "1", "2", "3", "4", "5"]
        );
        assert_eq!(
            labels(0.0, 1.1e-4),
            (
                ["0", "20", "40", "60", "80", "100", "120"]
                    .map(Into::into)
                    .to_vec(),
                -6
            )
        );
    }

    #[test]
    fn labels_never_repeat_and_always_cover_the_data() {
        let spans = [1e-9, 3.7e-4, 0.02, 0.9999, 1.0, 7.3, 123.4, 9.9e5, 4e12];
        let starts = [0.0, -1.0, 0.1, 9.81, -273.15, 99_999.0, 1.7e9, -4.2e-7];
        for low in starts {
            for span in spans {
                let high = low + span;
                let axis = Axis::new(low, high, Style::default(), |_| true).unwrap();
                let slack = 1e-5 * (axis.high - axis.low);
                assert!(
                    axis.low <= low + slack && axis.high >= high - slack,
                    "{low} {span}"
                );
                assert!((3..=10).contains(&axis.ticks.len()), "{low} {span}");
                for pair in axis.ticks.windows(2) {
                    assert_ne!(pair[0].label, pair[1].label, "{low} {span}");
                }
                // Each label says where it stands.
                for tick in &axis.ticks {
                    let number: f64 = tick.label.replace('−', "-").parse().unwrap();
                    let error = (scaled(number, axis.power) - tick.at).abs();
                    assert!(error <= 1e-9 * (axis.high - axis.low) + 1e-14 * tick.at.abs());
                }
            }
        }
    }

    #[test]
    fn one_value_gets_an_axis_around_it() {
        for value in [0.0, 5.0, -2e-7, 3e8] {
            let axis = Axis::new(value, value, Style::default(), |_| true).unwrap();
            assert!(axis.low < value && value < axis.high);
        }
    }

    #[test]
    fn labels_that_do_not_fit_are_thinned() {
        let fit = |ticks: &[Tick]| ticks.len() <= 4;
        assert_eq!(
            Axis::new(0.0, 10.0, Style::default(), fit)
                .unwrap()
                .ticks
                .len(),
            3
        );
        let never = Axis::new(0.0, 10.0, Style::default(), |_| false).unwrap();
        assert!(never.ticks.len() <= 3);
    }

    #[test]
    fn an_axis_with_limits_ends_there_and_has_numbers_inside() {
        for ends in [
            [0.03, 0.97],
            [-2.5, 2.5],
            [9.81, 9.812],
            [0.0, 1.0],
            [-7e6, -1e6],
        ] {
            let axis = Axis::between(ends, Style::default(), |_| true).unwrap();
            assert_eq!([axis.low, axis.high], ends);
            assert!((2..=10).contains(&axis.ticks.len()), "{ends:?}");
            let along = axis.ticks.iter().map(|tick| axis.along(tick.at));
            assert!(
                along
                    .into_iter()
                    .all(|at| (-1e-8..=1.0 + 1e-8).contains(&at))
            );
        }
        for ends in [
            [1.0, 1.0],
            [2.0, 1.0],
            [f64::NAN, 1.0],
            [0.0, f64::INFINITY],
        ] {
            assert!(Axis::between(ends, Style::default(), |_| true).is_none());
        }
    }

    #[test]
    fn impossible_sizes_are_refused() {
        for (low, high) in [(0.0, 1e300), (1e-300, 2e-300), (0.0, f64::INFINITY)] {
            assert!(Axis::new(low, high, Style::default(), |_| true).is_none());
        }
    }
}
