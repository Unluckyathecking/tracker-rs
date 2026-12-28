//! From marks in a video to motion in real units.

mod bounces;
mod camera;
mod circle;
mod distance;
mod doubt;
mod left_over;
mod marked;
mod notes;
mod proposals;
mod readings;
mod relative;
mod repeats;
mod runs;
mod shared;
mod show;
mod smear;
mod still;
mod swing;
mod table;
mod typed;
mod written;
mod zero;

pub use bounces::{AtBounce, NoRatio, NoSpeed, beside_contact};
pub use distance::{AboutLine, Distance, FARTHEST};
pub use left_over::LeftOver;
pub(crate) use notes::Weight;
pub use proposals::Proposal;
pub use relative::{Apart, Relative};
pub use show::{Quantity, unit};
pub use typed::unit_of;

use crate::calibration::{CalibrationError, Mapping};
use crate::fit::{Curve, Datum, Doubt, Fit, FitError, Together, fit_runs_from};
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::{FOLLOWED_LINK, State, Vector, place_widening};
use crate::project::{
    Axis, FitChoice, Mark, Project, Reason, TrackedObject, is_inside, not_checked,
};
use crate::table::Tilt;
use marked::Marked;
pub use shared::Shift;
use smear::Smear;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use zero::ZeroError;

/// One line of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub frame: usize,
    /// Seconds from the start of the video, as the file tells it.
    pub video_time: f64,
    /// The time is in real seconds from [`Project::zero`]. The
    /// uncertainties are those that differ from point to point, which is what
    /// fitting needs. To show a value, take it from [`Analysis::value`].
    pub state: State,
    pub by_hand: bool,
    /// The error in pixels that its place, speed and acceleration take on trust, where
    /// too few places were clicked to judge it from their scatter. This is only the error of
    /// its own click. [`Analysis::value`] also holds the errors of the clicks that a place
    /// and its zero were followed from, which are always taken on trust.
    pub assumed: Option<f64>,
    /// Following may have got it wrong, and nobody has looked; see [`Project::to_check`].
    pub to_check: bool,
    /// Points with the same number share the error of one click.
    pub run: Option<u32>,
    /// Points with the same number have no marked bounce between them. The first are in 0.
    /// Speeds and accelerations are from points of one part alone.
    pub part: usize,
    /// The error of the click that `run` shares. None for places that share it with no other.
    click: Vector,
    /// The error of its own that its mark was given, before the scatter was looked at.
    given: Vector,
    smear: Smear,
}

impl Row {
    /// The place with all of its own error, which followed places share with their
    /// neighbours and so don't show in their scatter.
    fn whole_place(&self) -> Vector {
        let more = self.run.map_or(1.0, |_| place_widening());
        let wider = |m: Measured| Measured::new(m.value, m.sigma * more);
        Vector {
            x: wider(self.state.position.x),
            y: wider(self.state.position.y),
        }
    }

    /// Whether it lies between the two sides of a marked bounce, and so belongs to neither.
    pub fn is_inside_bounce(&self) -> bool {
        is_inside(self.part)
    }

    fn is_within(&self, (from, to): (f64, f64)) -> bool {
        (from..=to).contains(&self.video_time)
    }

    /// The same place, with all of its own error and that of its click as its own.
    fn alone(&self) -> Self {
        let with_click =
            |own: Measured, click: Measured| Measured::new(own.value, own.sigma.hypot(click.sigma));
        let Vector { x, y } = self.whole_place();
        let position = Vector {
            x: with_click(x, self.click.x),
            y: with_click(y, self.click.y),
        };
        Self {
            state: State {
                position,
                ..self.state
            },
            run: None,
            click: Vector::default(),
            smear: Smear::default(),
            ..*self
        }
    }
}

/// A place that the user left out. It is shown, but nothing is worked out from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeftOut {
    pub frame: usize,
    /// As in [`Row`].
    pub video_time: f64,
    /// As in [`Row::state`].
    pub time: f64,
    pub place: Point,
    pub by_hand: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// In order of time.
    pub rows: Vec<Row>,
    /// In order of time. They are in no fit and no other number.
    pub left_out: Vec<LeftOut>,
    /// Unit of length.
    pub unit: String,
    /// Things the user should know before trusting the numbers, the most serious first.
    pub notes: Vec<String>,
    /// One for each of the notes.
    weights: Vec<Weight>,
    /// What makes every number here doubtful, with or without a curve. Show the warnings among
    /// them before anything else. They are the first in [`Fit::doubts`] too.
    pub doubts: Vec<Doubt>,
    /// How far out every length may be together, as a fraction, from placing the
    /// scale. Infinite when marks along a ruler, a rectangle or a straight edge correct the
    /// picture, as then no one fraction will do.
    pub scale_error: f64,
    /// Used in its place then.
    marked: Marked,
    /// What the marked bounces show.
    bounces: Vec<bounces::Found>,
    zero: ZeroError,
    /// The error of a click, in pixels of the video.
    click_error: f64,
    /// How many places each speed was worked out from.
    window: usize,
    tilt: Tilt,
    /// Why places are to check, if any are.
    pub reason: Reason,
    /// One sentence on what no uncertainty here covers. Show it in sight beside any value
    /// that a scale changes, and not beside others, such as a period. Empty without a scale.
    pub not_covered: String,
    /// Why every length is wrong, if the user said that the scale was not as far from the
    /// camera as the object. It is the first of the notes too.
    pub distance_doubt: Option<String>,
    /// As [`Project::speed_doubt`]. It is not one of the notes, as it may well be meant.
    pub speed_doubt: Option<&'static str>,
}

impl Project {
    /// The motion of one of the project's objects. An error too if nothing tells its times.
    pub fn analyse(&self, object: &TrackedObject) -> Result<Analysis, CalibrationError> {
        self.has_times()?;
        // This is the one place that knows of a moving camera. All else is worked out as if it
        // had stood still.
        if let Some(camera) = self.moving_camera() {
            return camera::analyse(self, camera, object);
        }
        let mapping = self.mapping()?;
        let used = runs::used(self, object, &mapping);
        let motions = runs::motions(self, object, &used.points);
        let rows = runs::rows(object, &used.points, &motions, &mapping);
        let notes = notes::notes(self, object, &used, &rows);
        let (weights, notes) = camera::left_in(self).into_iter().chain(notes).unzip();
        let is_still = still::hardly_moved(object, self.calibration.click_error());
        Ok(Analysis {
            doubts: is_still.then_some(Doubt::HardlyMoved).into_iter().collect(),
            notes,
            weights,
            zero: ZeroError::new(self, object, &mapping, &rows),
            left_out: runs::left_out(self, object, &mapping),
            bounces: bounces::found(object, &used.points, &motions, &mapping),
            rows,
            unit: self.calibration.unit().to_owned(),
            scale_error: self
                .calibration
                .scale_uncertainty()
                .unwrap_or(f64::INFINITY),
            marked: Marked::new(self, object)?,
            click_error: self.calibration.click_error(),
            window: self.window,
            tilt: show::tilt(&self.calibration),
            reason: object.reason(),
            not_covered: self.not_covered(),
            distance_doubt: self.distance_doubt(),
            speed_doubt: self.speed_doubt(),
        })
    }
}

/// Standard errors that chance hardly ever reaches. For two clicks these are at least two
/// pixels, and ten at 1920 pixels across.
const UNLIKELY: f64 = 3.0;

/// An error in the picture, in real units.
fn place_error(mapping: &Mapping, at: Point, error: Cov2) -> Vector {
    let cov = mapping.covariance(at, error);
    Vector {
        x: Measured::new(0.0, cov.sigma_x()),
        y: Measured::new(0.0, cov.sigma_y()),
    }
}

/// The error of the click that a mark was followed from.
fn click_error(mapping: &Mapping, mark: &Mark) -> Vector {
    match mark.run {
        Some(_) => place_error(mapping, mark.pixel, Cov2::round(mapping.click_error())),
        None => Vector::default(),
    }
}

impl Analysis {
    /// A quantity with its whole uncertainty, including what its neighbours share:
    /// the click that its run was followed from, the mark that is zero, and the scale.
    pub fn value(&self, row: &Row, quantity: Quantity) -> Option<Measured> {
        let own = quantity.of(&row.state)?;
        let placed = match quantity {
            Quantity::X => self.placed(row, |v| v.x),
            Quantity::Y => self.placed(row, |v| v.y),
            _ => own,
        };
        Some(self.with_scale(
            placed,
            quantity.lengths(),
            &self.moved_values(row, quantity)?,
        ))
    }

    /// What a value would be for each pair in [`Marked`].
    fn moved_values(&self, row: &Row, quantity: Quantity) -> Option<Vec<[f64; 2]>> {
        self.marked.each(|moved| {
            // In order of time, so in order of frame.
            let at = moved.rows.binary_search_by_key(&row.frame, |r| r.frame);
            Some(quantity.of(&moved.rows[at.ok()?].state)?.value)
        })
    }

    /// Add the error of the scale to a finished value, by the power of length in it.
    /// All points share it, so it must not go into the errors that a fit weighs them by.
    /// `moved` is what the value would be for each pair in [`Marked`].
    fn with_scale(&self, m: Measured, lengths: i32, moved: &[[f64; 2]]) -> Measured {
        let shared = if moved.is_empty() {
            m.value * self.scale_error * f64::from(lengths)
        } else {
            self.marked.error(moved)
        };
        Measured::new(m.value, m.sigma.hypot(shared))
    }

    fn placed(&self, row: &Row, along: impl Fn(Vector) -> Measured) -> Measured {
        if self.zero.frame == Some(row.frame) {
            return Measured::new(0.0, 0.0);
        }
        let own = along(row.whole_place());
        let zero = along(self.zero.scatter).sigma;
        let clicks = along(self.zero.clicks(row)).sigma;
        Measured::new(own.value, own.sigma.hypot(zero).hypot(clicks))
    }

    /// A curve through one axis. Its `t` counts from [`Project::zero`], as in
    /// the table. Uncertainties include the clicks and the scale. Show
    /// [`Analysis::about_fit`] with it.
    pub fn fit(&self, choice: FitChoice) -> Result<Fit, FitError> {
        self.fit_with_notes(choice).map(|(fit, _)| fit)
    }

    /// As [`Analysis::fit`], with a note on each run of points that lies further from
    /// the curve than its clicks explain. Runs are only compared with each other. A
    /// single run gets no note, even if the curve has quite the wrong shape for it.
    pub fn fit_with_notes(&self, choice: FitChoice) -> Result<(Fit, Vec<String>), FitError> {
        let runs = self.runs(choice);
        let is_zero = |row: &Row| self.zero.frame == Some(row.frame);
        let zero = runs.first().and_then(|run| run.iter().position(is_zero));
        // The errors of separate clicks have nothing to link them.
        let together: Vec<Together> = runs
            .iter()
            .map(|run| Together {
                link: run[0].run.map_or(0.0, |_| FOLLOWED_LINK),
                drift: run
                    .iter()
                    .map(|row| choice.along_axis(row.smear.drift))
                    .collect(),
                is_stated: false,
            })
            .collect();
        let data = data(choice, &runs);
        let (mut found, curve) = fit_runs_from(choice.model, &data, 0.0, zero, &together)?;
        // Separate clicks don't share errors, so few of them hide none. A link that was
        // found still counts: it means the curve is wrong.
        if runs.iter().flatten().all(|row| row.by_hand) {
            found.doubts.retain(|doubt| *doubt != Doubt::TooShort);
        }
        if self.is_half_a_swing(choice, &found) {
            // First, as the others about a curve matter less and only one is always in sight.
            found.doubts.insert(0, Doubt::TwiceEachSwing);
        }
        let doubts = self.doubts.iter().copied().chain(found.doubts).collect();
        found.doubts = doubts;
        // Every model starts with the height it is drawn at. The click of that run and
        // the zero move it up or down, however many points there are.
        let clicks = choice.along(self.zero.clicks(&runs[0][0])).sigma;
        let shift = match zero {
            Some(_) => clicks,
            None => clicks.hypot(choice.along(self.zero.scatter).sigma),
        };
        let moved = self.moved_curves(choice, &curve)?;
        let parameters = found.parameters.iter().zip(choice.model.parameters());
        let parameters = parameters.enumerate().map(|(k, (p, (_, lengths, time)))| {
            let shift = if k == 0 { shift } else { 0.0 };
            let placed = Measured::new(p.value, p.sigma.hypot(shift));
            let is_phase = (*lengths, *time) == (0, 0);
            let near = |q: &Vec<f64>| match q[k] {
                phase if is_phase => nearest_turn(phase, p.value),
                other => other,
            };
            let moved: Vec<_> = moved.iter().map(|[a, b]| [near(a), near(b)]).collect();
            self.with_scale(placed, *lengths, &moved)
        });
        let parameters = parameters.collect();
        let notes = self.notes_on_curve(choice, &runs, &found);
        Ok((
            Fit {
                parameters,
                ..found
            },
            notes,
        ))
    }

    /// From the first to the last point that a curve is fitted to, in the curve's `t`.
    pub fn fitted_between(&self, choice: FitChoice) -> Option<(f64, f64)> {
        let runs = self.runs(choice);
        let times = || runs.iter().flatten().map(|row| row.state.time);
        Some((times().reduce(f64::min)?, times().reduce(f64::max)?))
    }

    /// What to show beside a curve, as [`Reason::is_advice`] says, while any place that it
    /// uses is still to be checked.
    pub fn unchecked(&self, choice: FitChoice) -> Option<String> {
        let runs = self.runs(choice);
        // A later run of one point tells the curve nothing.
        let used = runs.iter().enumerate();
        let used = used.filter(|(k, run)| *k == 0 || run.len() > 1);
        let count = used
            .flat_map(|(_, run)| run)
            .filter(|row| row.to_check)
            .count();
        let places = match count {
            0 => return None,
            1 => "an unchecked place".to_owned(),
            n => format!("{n} unchecked places"),
        };
        let told = format!("The curve uses {places}");
        Some(not_checked(&told, count, self.reason))
    }

    /// The parameters of the same curve for each pair in [`Marked`].
    fn moved_curves(
        &self,
        choice: FitChoice,
        curve: &Curve,
    ) -> Result<Vec<[Vec<f64>; 2]>, FitError> {
        let moved = |moved: &Analysis| {
            // A place that is lost when the marks move could be anywhere.
            let is_whole = moved.rows.len() == self.rows.len();
            let data = data(choice, &moved.runs(choice));
            is_whole.then(|| curve.moved_to(&data)).flatten()
        };
        self.marked.each(moved).ok_or(FitError::Undetermined)
    }

    /// The times chosen for the curve. If they hold no point now, they count again once
    /// their points are back.
    fn stretch(&self, choice: FitChoice) -> Option<(f64, f64)> {
        let has_points = |times: &(f64, f64)| self.rows.iter().any(|row| row.is_within(*times));
        choice.between.filter(has_points)
    }

    /// The part of the motion that a curve is for, if a marked bounce leaves it several to
    /// choose from. No one curve is right on both sides, so it takes the part with the most
    /// points among those chosen, or the first of them.
    fn part(&self, choice: FitChoice) -> Option<usize> {
        let between = self.stretch(choice);
        let is_in = |row: &&Row| between.is_none_or(|times| row.is_within(times));
        let mut sizes: BTreeMap<usize, usize> = BTreeMap::new();
        for row in self.rows.iter().filter(is_in) {
            *sizes.entry(row.part).or_default() += 1;
        }
        let sides = sizes.iter().filter(|(part, _)| !is_inside(**part));
        let largest = sides.rev().max_by_key(|(_, size)| **size);
        largest.map(|(part, _)| *part).filter(|_| sizes.len() > 1)
    }

    /// The rows that a curve is drawn through, by run. It goes through the first, the
    /// run that says most about where it is.
    fn runs(&self, choice: FitChoice) -> Vec<Vec<Row>> {
        let (between, part) = (self.stretch(choice), self.part(choice));
        let is_in = |row: &&Row| {
            between.is_none_or(|times| row.is_within(times))
                && part.is_none_or(|part| row.part == part)
                && !is_inside(row.part)
        };
        let mut sizes: BTreeMap<Option<u32>, usize> = BTreeMap::new();
        for row in self.rows.iter().filter(is_in) {
            *sizes.entry(row.run).or_default() += 1;
        }
        let mut runs: BTreeMap<Option<u32>, Vec<Row>> = BTreeMap::new();
        for row in self.rows.iter().filter(is_in) {
            // The only place of its run in this part shares its click with no other here.
            let row = if sizes[&row.run] == 1 {
                row.alone()
            } else {
                *row
            };
            runs.entry(row.run).or_default().push(row);
        }
        let mut runs: Vec<Vec<Row>> = runs.into_values().collect();
        runs.sort_by_key(|run| std::cmp::Reverse(run.len()));
        runs
    }

    /// Which side of a marked bounce a curve through these runs is for.
    fn note_on_side(&self, choice: FitChoice, runs: &[Vec<Row>]) -> Option<String> {
        self.part(choice)?;
        let frames = || runs.iter().flatten().map(|row| row.frame);
        Some(notes::one_side(frames().min()?, frames().max()?))
    }

    fn notes_on_curve(&self, choice: FitChoice, runs: &[Vec<Row>], found: &Fit) -> Vec<String> {
        let is_left = choice.between != self.stretch(choice);
        let left = is_left.then(|| notes::NONE_IN_STRETCH.to_owned());
        let one_side = self.note_on_side(choice, runs);
        let click = |run: &[Row]| choice.along(run[0].click).sigma;
        let told = |(run, offset): (&Vec<Row>, &Option<Measured>)| {
            let offset = (*offset)?;
            let clicks = click(run).hypot(click(&runs[0]));
            let far = offset.value.abs() > UNLIKELY * offset.sigma.hypot(clicks);
            let size = found.value(Measured::new(offset.value.abs(), offset.sigma))?;
            far.then(|| notes::off_the_curve(run, size, &self.unit))
        };
        let off = runs.iter().zip(&found.offsets).filter_map(told);
        // A later run of one point tells the curve nothing.
        let used = runs.iter().enumerate();
        let mut used = used.filter(|(k, run)| *k == 0 || run.len() > 1);
        let is_long = used.any(|(_, run)| run.iter().any(|row| row.smear.is_long));
        let streak = is_long.then(|| notes::STREAK.to_owned());
        let first = left.into_iter().chain(one_side).chain(streak);
        first.chain(off).collect()
    }
}

fn data(choice: FitChoice, runs: &[Vec<Row>]) -> Vec<Vec<Datum>> {
    let datum = |row: &Row| {
        let m = choice.along(row.state.position);
        Datum {
            time: row.state.time,
            value: m.value,
            sigma: m.sigma,
        }
    };
    runs.iter()
        .map(|run| run.iter().map(datum).collect())
        .collect()
}

/// A phase just above zero and one just below a whole turn are close.
fn nearest_turn(phase: f64, to: f64) -> f64 {
    phase - TAU * ((phase - to) / TAU).round()
}

impl FitChoice {
    fn along(self, v: Vector) -> Measured {
        match self.axis {
            Axis::X => v.x,
            Axis::Y => v.y,
        }
    }

    fn along_axis(self, p: Point) -> f64 {
        match self.axis {
            Axis::X => p.x,
            Axis::Y => p.y,
        }
    }

    /// The curve as a formula for its own axis.
    pub fn equation(self) -> String {
        self.model.equation_for(self.quantity().symbol())
    }

    /// Name and power of length and time in each parameter's unit.
    pub fn parameters(self) -> Vec<(String, i32, i32)> {
        self.model.parameters_for(self.quantity().symbol())
    }

    /// What the curve goes through.
    pub fn quantity(self) -> Quantity {
        match self.axis {
            Axis::X => Quantity::X,
            Axis::Y => Quantity::Y,
        }
    }
}
