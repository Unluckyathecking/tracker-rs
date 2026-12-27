//! What the model tool says.

use super::work::{HALF, Work};
use crate::model::Session;
use tracker_core::notation::{seconds, typed as typed_number, written};
use tracker_core::predict::{Law, Stopped, Verdict};

pub const NOT_MEASURED: &str = "The dashed line and the hollow square are the model. Nothing \
     measured is in them, and no curve, average or saved table uses them.";

pub const EXACT: &str = "The start is taken as exact, as it was typed.";

pub const TURNED: &str = "The axes are turned. These formulas take y as straight up.";
pub const ALONG_RECTANGLE: &str = "The axes run along the rectangle. These formulas are right \
    only if its height is straight up.";

pub const STALE: &str = "The zero, the axes, the length or the filming speed has changed since \
     numbers of this model were typed or chosen. The points have moved and those numbers have \
     not, so check them.";

pub const KEPT: &str = "The last formulas that worked are still drawn.";

pub const NOT_A_NUMBER: &str = "That is not a number, so the old one is still there. Type one such \
     as 9.81.";

/// A number with these digits that matter, and no zeros to fill it up.
fn digits(value: f64, count: i32) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let size = value.abs().log10().floor() as i32;
    let text = if (-5..7).contains(&size) {
        let places = (count - 1 - size).max(0) as usize;
        format!("{value:.places$}")
    } else {
        let text = format!("{value:.*e}", (count - 1) as usize);
        let (number, power) = text.split_once('e').unwrap_or((&text, "0"));
        return format!("{}e{power}", trimmed(number));
    };
    trimmed(&text).into()
}

fn trimmed(number: &str) -> &str {
    if number.contains('.') {
        number.trim_end_matches('0').trim_end_matches('.')
    } else {
        number
    }
}

/// For a box, where it can be typed again.
pub fn typed(value: f64) -> String {
    written(&digits(value, 5))
}

/// For a sentence.
fn told(value: f64) -> String {
    written(&digits(value, 2)).replace('-', "−")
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

pub fn law(law: Law) -> &'static str {
    match law {
        Law::Place => "Formulas for the position",
        Law::Acceleration => "Formulas for the acceleration",
        Law::Force => "Formulas for the force",
    }
}

pub fn left_side(law: Law) -> [&'static str; 2] {
    match law {
        Law::Place => ["x =", "y ="],
        Law::Acceleration => ["ax =", "ay ="],
        Law::Force => ["Fx =", "Fy ="],
    }
}

pub fn names(law: Law, length: &str) -> String {
    let start = "t0, x0, y0, vx0 and vy0 for the start";
    let own = "Any other name becomes a number that you can change. Multiply with * and write \
               powers with ^. Angles are in radians.";
    match law {
        Law::Place => {
            format!("Use t for the time and {start}. {own} Lengths are in {length} and times in s.")
        }
        Law::Acceleration => format!(
            "Use t for the time, x and y for the place, vx and vy for the velocity, v for the \
             speed, and {start}. {own} Lengths are in {length} and times in s."
        ),
        Law::Force => format!(
            "Give the whole force in N. Use t for the time, x and y for the place, vx and vy for \
             the velocity, v for the speed, m for the mass in kg, and {start}. A \
             weight is m*g, with g in N/kg. {own} Lengths are \
             in {length} and times in s. Nothing checks that your units fit."
        ),
    }
}

/// How often it is inside the ±, and what that means.
pub fn verdict(work: &Work) -> Vec<(String, bool)> {
    let Some(apart) = &work.apart else {
        let why = "The model has no point to be compared with. Start it at an earlier time.";
        return vec![(why.into(), true)];
    };
    let along = apart.along.iter().zip(["x", "y"]);
    let along = along.filter(|(along, _)| along.judged > 0);
    let along: Vec<String> = along
        .map(|(a, name)| format!("{name} at {} of {}", a.within, a.judged))
        .collect();
    if along.is_empty() {
        let why = match work.is_from_point && work.pairs.len() > 1 {
            true => {
                "There is no telling here what the ± of the start does, so only the distances \
                     are given."
            }
            false => "No point has a ± to compare the model with.",
        };
        return vec![(why.into(), false)];
    }
    let of = match work.is_from_point {
        true => "the points and the start",
        false => "the points",
    };
    let counted = format!("The model is within the ± of {of}: {}.", along.join(", "));
    let worst = match apart.worst / HALF {
        far if far > 100.0 => "more than 100".into(),
        far => told(far),
    };
    match apart.verdict() {
        Verdict::Explained => {
            let fits = "The ± can explain the rest. That does not prove the model: others may \
                        fit as well.";
            vec![(format!("{counted} {fits}"), false)]
        }
        Verdict::TooFew => {
            let few = "That is too few points to say if the model fits.";
            vec![(format!("{counted} {few}"), false)]
        }
        Verdict::Unclear => {
            let unclear = format!(
                "None is far off: at most {worst} times the ±. But more are off than usual. The \
                 model may be a little wrong, or the points share an error."
            );
            vec![(format!("{counted} {unclear}"), false)]
        }
        Verdict::Beyond => {
            let far = format!(
                "At worst it is {worst} times the ± away, which is more than the ± can explain."
            );
            let hint = match work.is_stale {
                // It says itself what to do.
                true => "",
                false => {
                    " Change a number, the start or the formulas, or check the length that you \
                     set."
                }
            };
            vec![(counted, false), (format!("{far}{hint}"), true)]
        }
    }
}

/// Such as `Model less point at 0.500 s: x +0.012 m (±0.004), …`. The ± is the one that it
/// is judged by.
pub fn here(session: &Session, work: &Work) -> Option<String> {
    let unit = &session.analysis().unit;
    let frame = session.frame();
    let (.., pair) = work.pairs.iter().find(|(at, ..)| *at == frame)?;
    let off = pair.off();
    let [x, y] = [(off.x, 0), (off.y, 1)].map(|(off, k)| {
        let sign = if off > 0.0 { "+" } else { "" };
        let sure = match pair.sigma.map(|sigma| HALF * sigma[k]) {
            Some(half) if half > 0.0 => format!(" (±{})", told(half)),
            _ => String::new(),
        };
        format!("{sign}{}\u{a0}{unit}{sure}", told(off))
    });
    let time = session.clock(frame);
    Some(format!("Model less point at {time}: x {x}, y {y}."))
}

pub fn distances(session: &Session, work: &Work) -> Option<String> {
    let apart = work.apart.as_ref()?;
    let unit = &session.analysis().unit;
    let (frame, ..) = work.pairs[apart.farthest];
    Some(format!(
        "It is typically {}\u{a0}{unit} away from them, and at most {}\u{a0}{unit}, at {}.",
        told(apart.typical),
        told(apart.largest),
        session.clock(frame)
    ))
}

/// What to know about how it was worked out. Warnings have a `true`.
pub fn notes(session: &Session, work: &Work) -> Vec<(String, bool)> {
    let unit = &session.analysis().unit;
    let mut notes = Vec::new();
    if let Some(stopped) = work.motion.stopped {
        notes.push((why_stopped(stopped, work.made.law), true));
    }
    let points = |n: usize| match n {
        1 => "1 point".to_owned(),
        n => format!("{n} points"),
    };
    if work.before > 0 {
        let points = points(work.before);
        notes.push((format!("{points} before the start not compared."), false));
    }
    if work.after > 0 {
        let points = points(work.after);
        notes.push((format!("{points} after its end not compared."), false));
    }
    if let Some(error) = work.motion.error {
        let error = match error < 1e-6 {
            true => format!("less than 0.000001 {unit}"),
            false => format!("about {} {unit}", told(error)),
        };
        notes.push(match work.is_rough() {
            true => (
                format!(
                    "The model is not worked out well: it can be out by {error}, \
                     which is not small beside the ± of the points."
                ),
                true,
            ),
            false => (
                format!(
                    "It is worked out in small steps, which put it out by {error}. A push shorter than a 300th of the time can be missed."
                ),
                false,
            ),
        });
    }
    if !work.is_from_point {
        notes.push((EXACT.into(), false));
    } else if let Some(reach) = work.reach {
        notes.push((
            format!(
                "The point that it starts from has a ± too. That alone can move the end of the \
                 model by about {} {unit}, which is counted here.",
                told(reach)
            ),
            false,
        ));
    }
    notes
}

fn why_stopped(stopped: Stopped, law: Law) -> String {
    match stopped {
        Stopped::NoValue(at) => format!(
            "The model stops at {}. The formulas have no value there, as when dividing by \
             zero, or it is too large.",
            seconds(at, 3)
        ),
        Stopped::TooQuick(at) | Stopped::TooLong(at) => {
            let rest = match law {
                Law::Place => "",
                _ => " If there is friction in it, it may have come to rest.",
            };
            format!(
                "The model stops at {}. It changes too quickly there, or there is too much \
                 to work out.{rest}",
                seconds(at, 3)
            )
        }
    }
}
