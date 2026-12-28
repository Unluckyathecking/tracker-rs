//! From what was tracked to a picture of one quantity against time.

use super::fitted::{changing, curve};
use super::picture::short;
use super::picture::{About, Curve, Set, Side, chosen_now};
use super::{BestFit, GraphError, Picture, Point, about_unchecked, to_check};
use crate::analysis::{Analysis, Quantity, Weight};
use crate::export::{explanations, warnings};
use crate::fit::Fit;
use crate::project::{Axis, FitChoice, Reason};
use crate::table::{Decimal, Value};

/// More remarks than this about the points would be longer than anyone reads under a graph.
/// Those that say not to trust them are told all the same.
const MOST_REMARKS: usize = 4;

/// Shorter than the note in [`Analysis::table`], which also says what to do.
const SHARED: &str = "Neighbouring points are worked out from some of the same marks, so a \
    line fitted to them looks more certain than it is.";

/// How the core says that an object is measured from where another one started.
const ELSEWHERE: &str = "from the first mark of another object";

/// An object to draw.
#[derive(Clone, Copy, Debug)]
pub struct Subject<'a> {
    /// How the key calls it. Empty for the only object there is.
    pub name: &'a str,
    /// Which colour and shape it has, counting from 0, as in the window.
    pub look: usize,
    pub analysis: &'a Analysis,
}

impl Picture {
    /// One quantity of these objects against time, each with its place in the project. The
    /// last one is the chosen one, which a curve and a part belong to, and is drawn on top.
    /// They are listed in the order of their places.
    ///
    /// Points left out of the results are not drawn, but it says that there are some.
    pub fn of_motion(
        subjects: &[(usize, Subject<'_>)],
        quantity: Quantity,
        decimal: Decimal,
    ) -> Result<Self, GraphError> {
        let sets = subjects.iter().map(|&(place, subject)| Set {
            name: subject.name.into(),
            place,
            look: subject.look,
            points: points(subject.analysis, quantity),
            are_estimates: false,
        });
        let sets: Vec<Set> = sets.filter(|set| !set.points.is_empty()).collect();
        let (_, chosen) = subjects.last().ok_or(GraphError::NoPoints)?;
        if sets.is_empty() {
            return Err(GraphError::NoPoints);
        }
        Ok(Self {
            title: String::new(),
            lines: Vec::new(),
            part: None,
            under: Vec::new(),
            limits: [None; 2],
            across: Side::Words {
                label: Analysis::TIME.into(),
                unit: "s".into(),
            },
            up: Side::Words {
                label: quantity.on_axis().into(),
                unit: quantity.unit(&chosen.analysis.unit),
            },
            about: about(subjects, &sets, quantity),
            sets,
            chosen: chosen.name.into(),
            curve: None,
            notation: chosen_now(decimal),
        })
    }

    /// Add the curve that was fitted to the positions of one object, or what it means for
    /// the speed or acceleration along the same axis. `notes` are those that came with it,
    /// as from [`Analysis::fit_with_notes`].
    pub fn with_curve(
        mut self,
        (analysis, choice, quantity): (&Analysis, FitChoice, Quantity),
        fit: &Fit,
        notes: &[String],
    ) -> Result<Self, GraphError> {
        let (x, y) = (Analysis::TIME_COLUMN, choice.quantity().column());
        let between = analysis.fitted_between(choice);
        let mut best = BestFit::new(
            fit,
            &analysis.table(),
            x,
            y,
            between,
            self.notation.style.decimal,
        )?;
        if let Some([low, high]) = self.limits[0]
            && let [(first, _), .., (last, _)] = best.curve[..]
            && first.max(low) < last.min(high)
        {
            // Or it would have corners from close by.
            best.curve
                .extend(curve(fit, first.max(low), last.min(high)));
            best.curve.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let order = match (quantity, choice.axis) {
            (Quantity::X, Axis::X) | (Quantity::Y, Axis::Y) => 0,
            (Quantity::Vx, Axis::X) | (Quantity::Vy, Axis::Y) => 1,
            (Quantity::Ax, Axis::X) | (Quantity::Ay, Axis::Y) => 2,
            // The curve says nothing about it.
            _ => return Ok(self),
        };
        let of = match self.chosen.as_str() {
            "" => String::new(),
            name => format!(" of {}", short(name)),
        };
        let equation = best.printed();
        self.curve = Some(Curve {
            label: match order {
                0 => format!("Best fit{of}: {equation}"),
                1 => format!("Slope of the curve fitted to the positions{of}, {equation}"),
                _ => format!(
                    "How fast the slope changes of the curve fitted to the positions{of}, \
                     {equation}"
                ),
            },
            points: changing(fit, order, &best.curve),
            values: best.values,
        });
        // Those that hold without a curve have been told.
        let doubts = fit.doubts.iter().copied();
        let doubts: Vec<_> = doubts.filter(|doubt| !doubt.is_about_object()).collect();
        let mut told = warnings(&doubts);
        told.extend(notes.iter().map(|note| format!("Warning: {note}")));
        self.about.warnings.extend(told);
        self.about.notes.extend(explanations(&fit.doubts));
        Ok(self)
    }
}

fn points(analysis: &Analysis, quantity: Quantity) -> Vec<Point> {
    let points = analysis.rows.iter().filter_map(|row| {
        Some(Point {
            x: Value::new(row.state.time, None)?,
            // With the errors that points share, as each is read by itself.
            y: Value::measured(analysis.value(row, quantity)?)?,
            left_out: false,
            to_check: row.to_check,
            by_hand: row.by_hand,
        })
    });
    points.collect()
}

/// Something to tell, with those that it is told of.
struct Told<'a> {
    text: String,
    names: Vec<&'a str>,
}

impl<'a> Told<'a> {
    /// The same of several objects is told once.
    fn add(all: &mut Vec<Self>, name: &'a str, text: String) {
        match all.iter_mut().find(|told| told.text == text) {
            Some(told) => told.names.push(name),
            None => all.push(Self {
                text,
                names: vec![name],
            }),
        }
    }
}

/// `Ball: `, `Ball, Cart: ` or `Ball, Cart and 3 others: `, or `all` if it is all of them.
fn of(names: &[&str], count: usize, all: &str) -> String {
    const MOST: usize = 3;
    if count == 1 {
        return String::new();
    }
    if names.len() == count {
        return all.into();
    }
    let listed = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|name| short(name)).collect();
        names.join(", ")
    };
    match names.len() {
        0..=MOST => format!("{}: ", listed(names)),
        n => format!(
            "{} and {} others: ",
            listed(&names[..MOST - 1]),
            n + 1 - MOST
        ),
    }
}

/// Of one of several objects that every one has.
const ALL: &str = "All objects: ";

fn about(subjects: &[(usize, Subject<'_>)], sets: &[Set], quantity: Quantity) -> About {
    let mut about = About {
        is_below: true,
        ..About::default()
    };
    let chosen = subjects.last().map(|(place, _)| *place);
    let points_of = |place| {
        let set = sets.iter().find(|set| set.place == place);
        set.map(|set| set.points.as_slice())
    };
    // The chosen one has a say without points on this graph too, as its curve may be there.
    let shown = subjects.iter().filter_map(|(place, subject)| {
        let points = points_of(*place);
        (points.is_some() || chosen == Some(*place)).then_some((*place, subject, points))
    });
    let mut shown: Vec<_> = shown.collect();
    shown.sort_by_key(|(place, ..)| *place);
    let count = shown.len();

    let speed = subjects.iter().find_map(|(_, s)| s.analysis.speed_doubt);
    about
        .warnings
        .extend(speed.map(|doubt| format!("Note: {doubt}")));
    let mut doubts = Vec::new();
    let mut unchecked: Vec<(Reason, usize, Vec<&str>)> = Vec::new();
    let mut remarks: Vec<(Weight, &str, &str)> = Vec::new();
    for (_, Subject { name, analysis, .. }, points) in &shown {
        for doubt in analysis.doubts.iter().filter(|doubt| doubt.is_warning()) {
            Told::add(&mut doubts, name, doubt.to_string());
        }
        match to_check(points.unwrap_or_default()) {
            0 => {}
            n => match unchecked.iter_mut().find(|(r, ..)| *r == analysis.reason) {
                Some((_, sum, names)) => {
                    *sum += n;
                    names.push(name);
                }
                None => unchecked.push((analysis.reason, n, vec![name])),
            },
        }
        // The notes have this one too, and are there without any uncertainty.
        let distance = analysis.distance_doubt.as_deref().unwrap_or_default();
        let brief = analysis.coverage().brief;
        let brief = brief.strip_prefix(distance).unwrap_or(&brief);
        about.brief.push(brief.trim().to_owned());
        let on_this = |note: &str| analysis.notes_on(quantity).any(|(_, other)| other == note);
        let others = analysis.notes.iter().filter(|note| !on_this(note));
        about.passed_over.extend(others.cloned());
        // Among several, one is always measured from where another one started.
        let notes = analysis.notes_on(quantity);
        let notes = notes.filter(|(_, note)| !(count > 1 && note.contains(ELSEWHERE)));
        remarks.extend(notes.map(|(weight, note)| (weight, *name, note)));
    }
    let doubts = doubts.iter();
    let doubts = doubts.map(|t| format!("Warning: {}{}", of(&t.names, count, ALL), t.text));
    about.warnings.extend(doubts);
    let unchecked = unchecked
        .iter()
        .filter_map(|(reason, n, names)| about_unchecked(*n, *reason, &of(names, count, ALL)));
    about.warnings.extend(unchecked);
    let has_none = |points: &Option<&[Point]>| points.is_none() && !sets.is_empty();
    let empty = shown.iter().filter(|(.., points)| has_none(points));
    let empty = empty.map(|(_, s, _)| format!("{} has no points on this graph.", short(s.name)));
    about
        .warnings
        .extend(empty.map(|text| format!("Note: {text}")));

    if !matches!(quantity, Quantity::X | Quantity::Y) {
        about.notes.push(SHARED.into());
    }
    // The most serious of all the objects first.
    remarks.sort_by_key(|(weight, ..)| (!weight.is_serious, weight.place));
    let (serious, mild): (Vec<_>, Vec<_>) = remarks.into_iter().partition(|(w, ..)| w.is_serious);
    about.remarks = tell(&serious, count)
        .into_iter()
        .map(|(told, _)| told)
        .collect();
    let mild = tell(&mild, count);
    let room = MOST_REMARKS.saturating_sub(about.remarks.len());
    let more = mild.len().saturating_sub(room);
    // Not one sentence in the place of one other.
    let told = if more > 1 { room } else { mild.len() };
    about
        .remarks
        .extend(mild[..told].iter().map(|(told, _)| told.clone()));
    if more > 1 {
        about
            .passed_over
            .extend(mild[told..].iter().map(|(_, text)| text.clone()));
        about.remarks.push(format!(
            "The program has {more} more remarks on these points."
        ));
    }
    about
}

/// Each with the name of its objects in front, and as it is without.
fn tell(remarks: &[(Weight, &str, &str)], count: usize) -> Vec<(String, String)> {
    let mut told = Vec::new();
    for (_, name, text) in remarks {
        Told::add(&mut told, name, (*text).to_owned());
    }
    // What is true of all of them is mostly about the scale or the video.
    let told = told.into_iter();
    told.map(|t| (format!("{}{}", of(&t.names, count, ""), t.text), t.text))
        .collect()
}
