//! From what was tracked to a picture of one quantity against time.

use super::fitted::changing;
use super::picture::{About, Curve, Set, Side};
use super::{BestFit, GraphError, Picture, Point, about_unchecked};
use crate::analysis::{Analysis, Quantity};
use crate::export::{explanations, warnings};
use crate::fit::Fit;
use crate::project::{Axis, FitChoice};
use crate::table::{Decimal, Value};

/// More remarks than this about the points would be longer than anyone reads under a graph.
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
    /// last one is drawn on top. They are listed in the order of their places.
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
        let first = subjects.first().ok_or(GraphError::NoPoints)?;
        if sets.is_empty() {
            return Err(GraphError::NoPoints);
        }
        Ok(Self {
            title: String::new(),
            lines: Vec::new(),
            part: None,
            across: Side::Words {
                label: Analysis::TIME.into(),
                unit: "s".into(),
            },
            up: Side::Words {
                label: quantity.on_axis().into(),
                unit: quantity.unit(&first.1.analysis.unit),
            },
            about: about(subjects, &sets, quantity),
            sets,
            curve: None,
            decimal,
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
        let best = BestFit::new(fit, &analysis.table(), x, y, between, self.decimal)?;
        let order = match (quantity, choice.axis) {
            (Quantity::X, Axis::X) | (Quantity::Y, Axis::Y) => 0,
            (Quantity::Vx, Axis::X) | (Quantity::Vy, Axis::Y) => 1,
            (Quantity::Ax, Axis::X) | (Quantity::Ay, Axis::Y) => 2,
            // The curve says nothing about it.
            _ => return Ok(self),
        };
        let name = self.name_on_top();
        let of = name
            .as_ref()
            .map_or(String::new(), |name| format!(" of {name}"));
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

fn about(subjects: &[(usize, Subject<'_>)], sets: &[Set], quantity: Quantity) -> About {
    let mut about = About {
        is_below: true,
        ..About::default()
    };
    let has_several = sets.len() > 1;
    let of = |name: &str| match has_several {
        true => format!("{name}: "),
        false => String::new(),
    };
    let drawn = || {
        let is_drawn = |place| sets.iter().find(|set| set.place == place);
        let mut drawn: Vec<_> = subjects
            .iter()
            .filter_map(|(place, subject)| Some((*place, subject, is_drawn(*place)?)))
            .collect();
        drawn.sort_by_key(|(place, ..)| *place);
        drawn
    };
    let mut remarks: Vec<(String, String)> = Vec::new();
    for (_, Subject { name, analysis, .. }, set) in drawn() {
        let doubts = analysis.doubts.iter().filter(|doubt| doubt.is_warning());
        let doubts = doubts.map(|doubt| format!("Warning: {}{doubt}", of(name)));
        about.warnings.extend(doubts);
        let unchecked = about_unchecked(&set.points, analysis.reason, &of(name));
        about.warnings.extend(unchecked);
        about.brief.push(analysis.coverage().brief);
        let notes = analysis.notes_on(quantity);
        // Among several, one is always measured from where another one started.
        let notes = notes.filter(|note| !(has_several && note.contains(ELSEWHERE)));
        remarks.extend(notes.map(|note| (of(name), note.to_owned())));
    }
    if !matches!(quantity, Quantity::X | Quantity::Y) {
        about.notes.push(SHARED.into());
    }
    let mut told = Vec::new();
    for (name, note) in &remarks {
        // What is true of all of them, such as that there is no scale, is told once.
        let is_shared = remarks.iter().filter(|(_, other)| other == note).count() == sets.len();
        let note = match is_shared {
            true => note.clone(),
            false => format!("{name}{note}"),
        };
        if !told.contains(&note) {
            told.push(note);
        }
    }
    let more = told.len().saturating_sub(MOST_REMARKS);
    // Not one sentence in the place of one other.
    if more > 1 {
        told.truncate(MOST_REMARKS);
        told.push(format!(
            "The program has {more} more remarks on these points."
        ));
    }
    about.remarks = told;
    about
}
