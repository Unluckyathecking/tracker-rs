//! How the numbers stand along an axis: in the unit that was chosen, with its decimal sign.
//!
//! What is drawn stays in the units that everything is worked out in. Only the numbers and the
//! places of the lines follow the choice, so a click on a graph needs no turning back.

use super::chart;
use crate::model::tidy_unit;
use egui_plot::{AxisHints, GridInput, GridMark, Plot};
use std::ops::RangeInclusive;
use tracker_core::notation::{self, Decimal, Turn, written};

#[derive(Clone, Debug, PartialEq)]
pub struct Along {
    turn: Turn,
    /// The numbers are in units of this power of ten, as nobody can read `0.0000098`.
    tens: i32,
}

impl Along {
    /// For an axis in this unit that reaches as far as `largest`.
    pub fn new(unit: &str, largest: f64) -> Self {
        let turn = notation::now().units.turn(unit);
        let tens = match turn.is_none() {
            true => 0,
            false => power(turn.value(largest).abs()),
        };
        Self { turn, tens }
    }

    /// For an axis of seconds.
    pub fn time() -> Self {
        Self {
            turn: notation::now().units.turn("s"),
            tens: 0,
        }
    }

    /// Such as `m ms⁻¹`, or `10⁻⁶ m ms⁻²`.
    pub fn unit(&self) -> String {
        match self.tens {
            0 => self.turn.unit.clone(),
            tens => tidy_unit(&format!("10^{tens} {}", self.turn.unit)),
        }
    }

    /// Such as `Time (s)`.
    pub fn label(&self, name: &str) -> String {
        format!("{name} ({})", self.unit())
    }

    /// This value in the unit on show.
    pub fn shown(&self, value: f64) -> f64 {
        match self.tens {
            0 => self.turn.value(value),
            tens => self.turn.value(value) / 10f64.powi(tens),
        }
    }

    /// What a number in the unit on show stands for.
    pub fn back(&self, shown: f64) -> f64 {
        match self.tens {
            0 => self.turn.back(shown),
            tens => self.turn.back(shown * 10f64.powi(tens)),
        }
    }

    /// The number for a line, with as many decimals as the step between lines needs.
    pub fn number(&self, value: f64, step: f64) -> String {
        chart::number(self.shown(value), self.shown(step))
    }

    /// The same line in the unit on show, for who writes the number.
    pub fn mark(&self, mark: GridMark) -> GridMark {
        GridMark {
            value: self.shown(mark.value),
            step_size: self.shown(mark.step_size),
        }
    }

    /// Steps between the lines that are round in the unit on show.
    pub fn steps(&self, least: f64) -> [f64; 3] {
        chart::steps(self.shown(least)).map(|step| self.back(step))
    }

    /// What is seen of an axis, in the unit on show.
    pub fn seen(&self, seen: GridInput) -> GridInput {
        GridInput {
            bounds: (self.shown(seen.bounds.0), self.shown(seen.bounds.1)),
            base_step_size: self.shown(seen.base_step_size),
        }
    }

    /// The lines that `marks` finds, as if the graph were drawn in the unit on show.
    pub fn marks(
        &self,
        seen: GridInput,
        marks: impl FnOnce(GridInput) -> Vec<GridMark>,
    ) -> Vec<GridMark> {
        let marks = marks(self.seen(seen));
        let back = |mark: GridMark| GridMark {
            value: self.back(mark.value),
            step_size: self.back(mark.step_size),
        };
        marks.into_iter().map(back).collect()
    }

    /// The end of an axis for a box to type in, with as many decimals, or with all that it has.
    pub fn end(&self, end: f64, places: Option<usize>) -> String {
        let shown = self.shown(end);
        written(&match places {
            Some(places) => format!("{shown:.places$}"),
            None if self.turn.is_none() => end.to_string(),
            // Without what is left over from turning it.
            None => {
                let short: f64 = format!("{shown:.11e}").parse().unwrap_or(shown);
                short.to_string()
            }
        })
    }

    /// Whether the usual numbers of a graph are right as they are.
    fn is_usual(&self) -> bool {
        self.turn.is_none() && notation::now().style.decimal == Decimal::Point
    }

    /// For the axis of a small graph that has the usual numbers.
    pub fn on<'a>(self, axis: AxisHints<'a>) -> AxisHints<'a> {
        if self.is_usual() {
            return axis;
        }
        axis.formatter(move |mark: GridMark, _: &RangeInclusive<f64>| {
            self.number(mark.value, mark.step_size)
        })
    }

    /// For a small graph with the usual lines and numbers on both of its axes.
    pub fn small<'a>(plot: Plot<'a>, across: (&str, Self), up: (&str, Self)) -> Plot<'a> {
        let plot = plot
            .x_axis_label(across.1.label(across.0))
            .y_axis_label(up.1.label(up.0));
        if across.1.is_usual() && up.1.is_usual() {
            return plot;
        }
        let (on_x, on_y) = (across.1, up.1);
        let (lines_x, lines_y) = (on_x.clone(), on_y.clone());
        plot.x_axis_formatter(move |mark, _| on_x.number(mark.value, mark.step_size))
            .y_axis_formatter(move |mark, _| on_y.number(mark.value, mark.step_size))
            .x_grid_spacer(egui_plot::uniform_grid_spacer(move |seen| {
                lines_x.steps(2.5 * seen.base_step_size)
            }))
            .y_grid_spacer(egui_plot::uniform_grid_spacer(move |seen| {
                lines_y.steps(2.5 * seen.base_step_size)
            }))
    }
}

/// None for numbers that are short as they are.
pub fn power(largest: f64) -> i32 {
    if largest == 0.0 || !largest.is_finite() || (1e-2..1e5).contains(&largest) {
        return 0;
    }
    let power = 3 * (largest.log10() / 3.0).floor() as i32;
    // Beyond this the power itself is no number any more.
    power.clamp(-300, 300)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::notation::{Notation, Style, Time, Units, within};

    fn with<T>(time: Time, decimal: Decimal, work: impl FnOnce() -> T) -> T {
        let units = Units {
            time,
            ..Units::default()
        };
        let style = Style::with(decimal);
        within(Notation { units, style }, work)
    }

    #[test]
    fn without_a_choice_an_axis_is_as_it_was() {
        let time = Along::time();
        assert_eq!(time.label("Time"), "Time (s)");
        for least in [0.013, 0.2, 7.0] {
            assert_eq!(time.steps(least), chart::steps(least));
        }
        assert_eq!(Along::new("m s⁻²", 1e-9).unit(), "m s⁻²");
        assert_eq!(time.number(1.25, 0.05), "1.25");
    }

    #[test]
    fn lines_are_round_in_the_unit_on_show() {
        with(Time::Minutes, Decimal::Comma, || {
            let time = Along::time();
            assert_eq!(time.label("Time"), "Time (min)");
            let [step, ..] = time.steps(5.0);
            assert!((step - 6.0).abs() < 1e-9, "a tenth of a minute, not {step}");
            assert_eq!(time.number(90.0, step), "1,5");
        });
    }

    #[test]
    fn tiny_numbers_have_their_power_of_ten_in_the_unit() {
        with(Time::Milliseconds, Decimal::Point, || {
            let up = Along::new("m s⁻²", 9.81);
            assert_eq!(up.unit(), "10⁻⁶ m ms⁻²");
            assert_eq!(up.number(-7.5, 0.5), "−7.5");
            let [step, ..] = up.steps(1.2);
            assert!((step - 2.0).abs() < 1e-9);
            assert_eq!(Along::time().number(0.25, 0.05), "250");
        });
    }
}
