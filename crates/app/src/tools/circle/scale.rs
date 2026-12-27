//! A scale from a circle whose real radius is known.

use super::model::{Found, Points, seen};
use crate::model::{Session, Unit, told};
use std::f64::consts::{SQRT_2, TAU};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Measured, Point};

/// A shorter line, in pixels, would leave every length out by several per cent.
const SHORTEST: f64 = 20.0;

/// Ways out from the centre that are tried for the line, besides those to the right and up.
const WAYS: usize = 72;

/// Steps along each of them.
const STEPS: usize = 60;

pub struct Plan {
    pub scale: Scale,
    /// What it takes the place of.
    pub note: String,
}

/// What a real radius would do to the scale, or why it cannot do anything.
pub fn plan(session: &Session, found: &Found, typed: (f64, Unit)) -> Result<Plan, String> {
    let calibration = &session.project().calibration;
    let radius = found.circle.radius;
    if found.circle.is_off {
        return Err("These points are not on a circle, so its radius gives no scale.".into());
    }
    if !calibration.marks_between.is_empty() {
        return Err(
            "The scale comes from marks along a ruler, which correct the lens too. Set a \
             known length first, which takes them away."
                .into(),
        );
    }
    let (real, unit) = typed;
    let times = real / radius.value;
    let told = |length: f64, unit: &str| told(Measured::new(four_figures(length), 0.0), unit);
    match calibration.scale {
        Some(Scale::Rectangle {
            corners,
            width,
            height,
        }) => {
            // The rectangle says how sure every length is, and has to be right about it.
            if radius.placing > radius.scale {
                return Err(
                    "The rectangle gives a surer scale than this circle, so it stays. More \
                     points round the circle can change that."
                        .into(),
                );
            }
            let (wide, high) = (width * times, height * times);
            let (now, new) = (calibration.unit(), unit.symbol());
            Ok(Plan {
                note: format!(
                    "The rectangle becomes {} by {}, instead of {} by {}. It corrects the \
                     camera as before.",
                    told(wide, new),
                    told(high, new),
                    told(width, now),
                    told(height, now)
                ),
                scale: Scale::Rectangle {
                    corners,
                    width: wide,
                    height: high,
                },
            })
        }
        now => {
            let scale = line(session, found, real)?;
            let before = match now {
                Some(Scale::Line { length, .. }) => {
                    let length = told(length, calibration.unit());
                    format!("It takes the place of your line of {length}.")
                }
                _ => "Lengths are in pixels now.".into(),
            };
            Ok(Plan {
                scale,
                note: format!("{before} A line along the radius will keep the new scale."),
            })
        }
    }
}

/// A line from the edge of the circle towards its centre, which is as sure of its length as
/// the circle is of its radius, or less so.
fn line(session: &Session, found: &Found, real: f64) -> Result<Scale, String> {
    let (circle, radius) = (&found.circle, found.circle.radius);
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    let place = |turn: f64, deep: f64| {
        let out = Point::new(radius.value - deep, 0.0).rotated(turn);
        let at = seen(&found.mapping, circle.centre + out)?;
        let is_inside = (0.0..=w).contains(&at.x) && (0.0..=h).contains(&at.y);
        is_inside.then_some(at)
    };
    // How much of the radius shows, from the edge inwards.
    let shown = |turn: f64| {
        let steps = 0..=STEPS;
        let deep = |step: usize| radius.value * step as f64 / STEPS as f64;
        steps
            .map(deep)
            .take_while(|deep| place(turn, *deep).is_some())
            .last()
    };
    let turns = (0..WAYS).map(|k| TAU * k as f64 / WAYS as f64);
    let mut best: Option<(f64, f64)> = None;
    for turn in turns {
        if let Some(deep) = shown(turn)
            && best.is_none_or(|(_, most)| deep > most)
        {
            best = Some((turn, deep));
        }
    }
    let little = "Too little of this circle is in the picture to keep a scale by.";
    let (turn, most) = best.ok_or(little)?;
    // Clicks on both ends of a line this long would be just as unsure as the radius.
    let click = session.project().calibration.click_error();
    let pixels = |deep: f64| Some(place(turn, 0.0)?.distance(place(turn, deep)?));
    let share = radius.placing / radius.value;
    let sure = SQRT_2 * click / share;
    let shown = pixels(most).ok_or(little)?;
    let deep = most * (sure / shown).min(1.0);
    let length = match deep >= radius.value {
        true => real,
        // It is shown to the user, so it should not have a dozen digits.
        false => three_figures_down(real * deep / radius.value),
    };
    let deep = radius.value * length / real;
    let ends = place(turn, 0.0).zip(place(turn, deep.min(radius.value)));
    let (a, b) = ends.ok_or(little)?;
    if a.distance(b) < SHORTEST {
        return Err(
            "This circle is not sure enough to keep a scale by. Take more points, further \
             round it."
                .into(),
        );
    }
    Ok(Scale::Line { a, b, length })
}

fn four_figures(value: f64) -> f64 {
    let step = 10f64.powi(value.abs().log10().floor() as i32 - 3);
    let rounded = (value / step).round() * step;
    if rounded.is_finite() { rounded } else { value }
}

fn three_figures_down(value: f64) -> f64 {
    let digits = 2 - value.log10().floor() as i32;
    let step = 10f64.powi(digits.abs());
    match digits >= 0 {
        true => (value * step).floor() / step,
        false => (value / step).floor() * step,
    }
}

impl Plan {
    /// The circle has to have the radius that was typed afterwards, whatever corrects the
    /// camera.
    pub fn check(&self, session: &Session, points: &Points, typed: f64) -> Result<(), String> {
        const NO: &str = "This radius cannot be the scale here. Check the number.";
        let mut trial = session.project().clone();
        trial.calibration.scale = Some(self.scale);
        let object = session.chosen_object().place;
        let analysis = trial.analyse(&trial.objects[object]).map_err(|_| NO)?;
        let found = points.fit(&trial, &analysis).map_err(|_| NO)?;
        let is_right = (found.radius.value / typed - 1.0).abs() < 1e-3;
        is_right.then_some(()).ok_or_else(|| NO.into())
    }
}
