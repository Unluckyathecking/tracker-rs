//! What the tool for typed curves says.

use super::work::{Found, Question};
use crate::model::{Remark, Session, tidy_unit, told};
use tracker_core::analysis::{Quantity, Row, unit_of};
use tracker_core::custom::CustomError;
use tracker_core::fit::{Doubt, Model};
use tracker_core::geom::Measured;
use tracker_core::notation::{self, typed as typed_number, written};
use tracker_core::project::{Axis, FitChoice};

pub const NO_POINTS: &str = "There are no points to fit a curve to.";

pub const BEGIN: &str = "Type an equation with t for the time and a letter for each number to \
     find. Or begin with one of these:";

/// For the usual curves that are not among the ready-made ones, or that somebody may want to
/// change.
pub const EXAMPLES: [&str; 5] = [
    "A*exp(-k*t) + c",
    "A*sin(w*t + p) + c",
    "A*exp(-k*t)*sin(w*t + p) + c",
    "a*t^2 + b*t + c",
    "A*t^n + c",
];

pub const WORKING: &str = "Fitting the curve…";

pub const KEPT: &str = "The last equation that worked is still used.";

pub const ABOUT_BOXES: &str = "In a box you can type where to start looking for a number. Tick Hold \
     to keep it at that value instead.";

pub const NOT_A_NUMBER: &str =
    "That is not a number. Type one such as 9.81, or leave the box empty.";

pub const STALE: &str = "The unit of length has changed since you typed numbers for this curve, so \
     check them.";

pub const HELD: &str = "A number that you hold stays as it is if you change the zero, the axes or \
     the length. The ± of the others does not cover an error in it.";

pub const RADIANS: &str = "Angles are in radians. For degrees write sin(x*pi/180).";

/// For speeds and accelerations. Two doubts of the core would say that a ± may be too small,
/// where it is far more often too wide.
pub const ROUGH: &str = "Each ± is rough here: it can be more than ten times too wide, or a \
     little too small if speeds are smoothed over most of the points. For a ± to quote, fit the \
     positions.";

/// What the core says, in the words that stand on the buttons here.
pub fn why(error: &CustomError) -> String {
    match error {
        CustomError::Inseparable(names) => format!(
            "{} cannot be told apart: changing one can be made up for by the others. Hold one of \
             them, or make the equation simpler.",
            names.join(" and ")
        ),
        CustomError::NoValue(t) => format!(
            "The equation has no value or no slope at t = {}. Type other starting values, or \
             leave that point out.",
            {
                let turn = notation::now().units.turn("s");
                tidy_number(turn.value(*t)) + "\u{a0}" + &turn.unit
            }
        ),
        CustomError::NotSettled => "No curve like this was found near the points. Check the \
             equation, or type a starting value for some of its numbers."
            .into(),
        CustomError::NoEffect(names) => format!(
            "Changing {} makes no difference to how well the curve fits. Check the equation, or \
             type other starting values.",
            names.join(" or ")
        ),
        other => other.to_string(),
    }
}

/// A number with five digits that matter, and no zeros to fill it up. It can be typed again.
pub fn typed(value: f64) -> String {
    const DIGITS: i32 = 5;
    if value == 0.0 {
        return "0".into();
    }
    let text = format!("{value:.*e}", (DIGITS - 1) as usize);
    let (number, power) = text.split_once('e').unwrap_or((&text, "0"));
    // From the rounded one, so that 0.99999999 is 1.
    let size: i32 = power.parse().unwrap_or_default();
    if (-5..7).contains(&size) {
        let places = (DIGITS - 1 - size).max(0) as usize;
        written(trimmed(&format!("{value:.places$}")))
    } else {
        written(&format!("{}e{power}", trimmed(number)))
    }
}

fn tidy_number(value: f64) -> String {
    typed(value).replace('-', "−")
}

fn trimmed(number: &str) -> &str {
    if number.contains('.') {
        number.trim_end_matches('0').trim_end_matches('.')
    } else {
        number
    }
}

/// The number typed, with a comma for a point if that is how it was meant.
pub fn read(text: &str) -> Option<f64> {
    let text = typed_number(text.trim()).ok()?.replace('−', "-");
    if let Some((whole, rest)) = text.split_once(',') {
        // `1,000` could be either.
        let is_whole = !matches!(whole, "" | "0" | "-0" | "-");
        if rest.len() == 3 && is_whole {
            return None;
        }
    }
    let value: f64 = text.replace(',', ".").parse().ok()?;
    super::model::is_right(value).then_some(value)
}

/// The unit of each number, ready to be shown. Empty for a plain number, and none where
/// nobody can tell.
pub fn units(question: &Question, found: &Found) -> Vec<Option<String>> {
    let unit = |powers| unit_of(&question.length, powers).map(|unit| tidy_unit(&unit));
    let powers = found.fit.powers.iter();
    powers.map(|powers| powers.and_then(unit)).collect()
}

/// Such as `k = 2.31 ± 0.04 s⁻¹`, for each number in the equation.
pub fn numbers(names: &[String], question: &Question, found: &Found) -> Vec<String> {
    let units = units(question, found);
    let each = names.iter().zip(&found.fit.parameters).zip(units);
    let each = each.enumerate().map(|(k, ((name, value), unit))| {
        let unit = unit.unwrap_or_default();
        if question.held[k].is_some() {
            let turn = notation::now().units.turn(&unit);
            let unit = if unit.is_empty() {
                unit
            } else {
                format!(" {}", turn.unit)
            };
            let value = tidy_number(turn.value(value.value));
            return format!("{name} = {value}{unit}, held");
        }
        format!("{name} = {}", told_of(found, *value, &unit))
    });
    each.collect()
}

fn told_of(found: &Found, value: Measured, unit: &str) -> String {
    match found.fit.value(value) {
        Some(value) if value.is_not_known() => {
            let text = value.told(unit);
            match text.strip_prefix('-') {
                Some(rest) => format!("−{rest}"),
                None => text,
            }
        }
        _ => told(value, unit),
    }
}

/// How well the curve fits.
pub fn fit(question: &Question, found: &Found) -> String {
    let unit = tidy_unit(&question.quantity.unit(&question.length));
    let far = told(Measured::new(rounded(found.fit.rms), 0.0), &unit);
    let points = found.fit.count;
    let far = format!("Points are typically {far} from the curve, over {points} points.");
    let is_doubted = found.fit.doubts.contains(&Doubt::Misses);
    match is_doubted {
        true => far,
        false => format!("{far} That alone does not prove the equation: others may fit as well."),
    }
}

/// Two figures are enough for a typical distance.
fn rounded(value: f64) -> f64 {
    format!("{value:.1e}").parse().unwrap_or(value)
}

/// What to know before trusting the numbers, the most serious first.
pub fn remarks(session: &Session, question: &Question, found: &Found) -> Vec<Remark> {
    let analysis = session.analysis();
    let doubts = analysis.doubts.iter().filter(|doubt| doubt.is_warning());
    let doubts = doubts.map(|doubt| Remark::warning(doubt.to_string()));
    let unchecked = analysis.unchecked(FitChoice {
        axis: Axis::Y,
        model: Model::Line,
        between: reach(session, question),
    });
    let is_advice = session.is_check_advice();
    let unchecked = unchecked.map(|text| match is_advice {
        true => Remark {
            text: format!("Note: {text}"),
            is_warning: false,
            is_advice,
        },
        false => Remark::warning(text),
    });
    let misses = found.fit.doubts.contains(&Doubt::Misses);
    let is_of_places = matches!(question.quantity, Quantity::X | Quantity::Y);
    let rough = (!is_of_places && !misses).then(|| Remark::warning(ROUGH.into()));
    let is_right =
        |doubt: &&Doubt| is_of_places || !matches!(doubt, Doubt::Linked | Doubt::TooShort);
    let of_fit = found.fit.doubts.iter().filter(is_right).map(|doubt| {
        let text = doubt
            .to_string()
            .replace("another curve", "another equation");
        let text = match doubt {
            Doubt::Misses => format!("{text} Other starting values may help too."),
            _ => text,
        };
        Remark {
            text,
            is_warning: doubt.is_warning(),
            is_advice: false,
        }
    });
    let (warnings, others): (Vec<_>, Vec<_>) = of_fit.partition(|remark| remark.is_warning);
    let distance = &analysis.distance_doubt;
    let of_points = analysis.notes_on_typed(question.quantity, question.between, &found.fit);
    let notes = analysis.notes.iter();
    let notes = notes.filter(|note| distance.as_ref() != Some(*note));
    let notes = of_points.into_iter().chain(notes.cloned());
    let mut all: Vec<Remark> = doubts
        .chain(warnings)
        .chain(rough)
        .chain(unchecked)
        .chain(distance.clone().map(Remark::warning))
        .chain(notes.map(Remark::warning))
        .chain(others)
        .collect();
    let mut seen = Vec::new();
    all.retain(|remark| {
        let is_new = !seen.contains(&remark.text);
        seen.push(remark.text.clone());
        is_new
    });
    all
}

/// The times of all points that the curve goes by. A speed comes from a few points on both
/// sides of it.
fn reach(session: &Session, question: &Question) -> Option<(f64, f64)> {
    let (from, to) = question.between?;
    let beside = match question.quantity {
        Quantity::X | Quantity::Y => 0,
        _ => session.project().window / 2,
    };
    let rows = &session.analysis().rows;
    let place = |time: f64| rows.partition_point(|row: &Row| row.video_time < time);
    let last = rows.len().checked_sub(1)?;
    let start = place(from).saturating_sub(beside).min(last);
    let end = (place(to) + beside).min(last);
    Some((rows[start].video_time, rows[end].video_time))
}

/// What the numbers mean here, and what their units leave open.
pub fn about(names: &[String], question: &Question, found: &Found) -> Vec<String> {
    let mut about = Vec::new();
    let units = units(question, found);
    let none = names.iter().zip(&units).filter(|(_, unit)| unit.is_none());
    let none: Vec<&str> = none.map(|(name, _)| name.as_str()).collect();
    if found.fit.powers.iter().all(Option::is_none) && none.len() > 1 {
        about.push(
            "No units can be worked out. That is usual if a number in the equation has a unit of \
             its own, like the 4.9 in 4.9*t^2."
                .into(),
        );
    } else if !none.is_empty() {
        about.push(format!(
            "No unit can be worked out for {}.",
            none.join(" and ")
        ));
    }
    if question.held.iter().any(Option::is_some) {
        about.push(HELD.into());
    }
    if ["sin", "cos", "tan"]
        .iter()
        .any(|word| question.equation.contains(word))
    {
        about.push(RADIANS.into());
    }
    about
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_written_so_that_it_can_be_typed_again() {
        for (value, text) in [
            (0.0, "0"),
            (9.81, "9.81"),
            (0.99999999, "1"),
            (-0.000123456, "-0.00012346"),
            (120.0, "120"),
            (1.5e12, "1.5e12"),
            (-2.0e-9, "-2e-9"),
        ] {
            assert_eq!(typed(value), text);
            let again = read(text).unwrap();
            assert!((again - value).abs() <= 1e-4 * value.abs(), "{text}");
        }
    }

    #[test]
    fn a_comma_may_be_the_point() {
        assert_eq!(read(" 9,81 "), Some(9.81));
        assert_eq!(read("−0,125"), Some(-0.125));
        assert_eq!(read("1e-3"), Some(0.001));
        for text in ["", "1,000", "1,2,3", "ten", "NaN", "inf", "1e300", "2 m"] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
