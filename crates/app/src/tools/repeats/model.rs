//! What repeat runs save, and which of them can be averaged.

use super::average::{self, Average};
use crate::model::{Session, Step, curve_name, main_parameter, parameters, tidy_unit, told};
use serde::{Deserialize, Serialize};
use tracker_core::analysis::unit;
use tracker_core::fit::{Doubt, Fit, Model};
use tracker_core::geom::Measured;
use tracker_core::project::Axis;

pub const KEY: &str = "repeats";

/// Far more than anybody films.
const MOST: usize = 50;

/// Warnings kept with a run. No clip has as many.
const MOST_WARNINGS: usize = 20;

/// Characters in a text that a project can keep.
const LONGEST: usize = 255;

/// The unit of a clip without a known length.
const PIXELS: &str = "px";

/// One number of a run's curve.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Number {
    pub value: f64,
    /// Its standard uncertainty without that of the known length, which runs share.
    pub sigma: f64,
}

/// A run as it was when the user went on to the next clip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub clip: String,
    pub axis: Axis,
    pub model: Model,
    pub unit: String,
    /// All of its curve, so that another can be chosen to average.
    pub numbers: Vec<Number>,
    /// Fractional uncertainty of its lengths, from placing the line.
    pub scale_error: f64,
    /// Whether the curve misses the points, so that the uncertainties are too small.
    pub misses: bool,
    /// What to be wary of in this run.
    pub warnings: Vec<String>,
    pub filmed_at: Option<f64>,
    /// Whether its curve was fitted to a part of the motion only.
    pub in_part: bool,
    pub left_out: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Runs {
    /// The runs before the clip that is open. That one is never kept here, as it can
    /// still change.
    pub earlier: Vec<Run>,
    /// Which number of the curve to average, by its place. The main one if not chosen.
    pub chosen: Option<usize>,
    pub this_left_out: bool,
}

/// A run in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub run: Run,
    /// Why it cannot be averaged with the others.
    pub unlike: Option<String>,
}

impl Run {
    /// The clip that is open, or what to do before it can count as a run.
    pub fn now(session: &Session) -> Result<Self, String> {
        if !session.is_done(Step::Object) {
            return Err("This clip has no points yet. Press Done, then follow the object.".into());
        }
        if !session.is_settled() {
            return Err("Wait until the object has been followed to the end.".into());
        }
        let (choice, fit) = match (session.curve_chosen(), session.fit()) {
            (Some(choice), Some((_, Ok(fit)))) => (choice, fit),
            (_, Some((_, Err(why)))) => return Err(why.clone()),
            _ => {
                let what = "Press Done, then choose a best-fit curve under the graph. Its numbers are what can be averaged.";
                return Err(what.into());
            }
        };
        let analysis = session.analysis();
        let error = analysis.scale_error;
        let numbers = choice.model.parameters().iter().zip(&fit.parameters);
        let numbers = numbers.map(|((_, lengths, _), m)| {
            let shared = m.value * error * f64::from(*lengths);
            Number {
                value: m.value,
                sigma: (m.sigma.powi(2) - shared.powi(2)).max(0.0).sqrt(),
            }
        });
        let run = Self {
            clip: session.project().clip.name.clone(),
            axis: choice.axis,
            model: choice.model,
            unit: analysis.unit.clone(),
            numbers: numbers.collect(),
            scale_error: error,
            misses: fit.doubts.contains(&Doubt::Misses),
            warnings: warnings(session),
            filmed_at: session.project().filmed_at,
            in_part: choice.between.is_some(),
            left_out: false,
        };
        if run.is_sound() {
            Ok(run)
        } else {
            Err("How sure the numbers of this clip are is not known, so it cannot be averaged with others.".into())
        }
    }

    fn is_sound(&self) -> bool {
        let is_error = |sigma: f64| sigma.is_finite() && sigma >= 0.0;
        let numbers = &self.numbers;
        numbers.len() == self.model.parameters().len()
            && numbers
                .iter()
                .all(|n| n.value.is_finite() && is_error(n.sigma))
            && is_error(self.scale_error)
            && self.warnings.len() <= MOST_WARNINGS
            && self
                .filmed_at
                .is_none_or(|rate| rate.is_finite() && rate > 0.0)
    }

    fn has_curve_of(&self, other: &Self) -> bool {
        (self.axis, self.model) == (other.axis, other.model)
    }

    /// Words, symbol, and value with its whole uncertainty and unit, for each number,
    /// as they stand under the graph.
    fn told(&self) -> Vec<(&'static str, String, String)> {
        let powers = self.model.parameters().iter();
        let whole = self.numbers.iter().zip(powers).map(|(n, (_, lengths, _))| {
            let shared = n.value * self.scale_error * f64::from(*lengths);
            Measured::new(n.value, n.sigma.hypot(shared))
        });
        let fit = Fit {
            model: self.model,
            start: 0.0,
            parameters: whole.collect(),
            rms: 0.0,
            offsets: Vec::new(),
            doubts: self.misses.then_some(Doubt::Misses).into_iter().collect(),
        };
        parameters(&fit, self.axis, &self.unit)
    }

    /// The number at `place` with its uncertainty and unit.
    pub fn value(&self, place: usize) -> String {
        let told = self.told().into_iter().nth(place);
        told.map_or(String::new(), |(_, _, value)| value)
    }

    /// What can be averaged: the place, and the name with its symbol.
    pub fn choices(&self) -> Vec<(usize, String)> {
        let told = self.told().into_iter().enumerate();
        let name = |(place, (words, symbol, _)): (usize, (&str, String, String))| {
            (place, format!("{}, {symbol}", words.trim_end_matches(':')))
        };
        told.filter(|(place, _)| can_choose(self.model, *place))
            .map(name)
            .collect()
    }
}

/// A phase starts again after each turn, so its average can mean nothing.
fn can_choose(model: Model, place: usize) -> bool {
    let power = model.parameters().get(place);
    power.is_some_and(|(_, lengths, seconds)| (*lengths, *seconds) != (0, 0))
}

/// All that is said about the clip, and that the object was lost. The strip above the
/// video says that otherwise, but not while a tool is in hand.
fn warnings(session: &Session) -> Vec<String> {
    let lost = session.lost();
    let others = session.warnings().into_iter();
    let others = others.filter(|text| Some(text.as_str()) != lost);
    let all = lost.map(str::to_owned).into_iter().chain(others);
    all.map(|text| short(&text)).take(MOST_WARNINGS).collect()
}

/// Cut off if it is too long to keep.
pub fn short(text: &str) -> String {
    if text.chars().count() <= LONGEST {
        return text.to_owned();
    }
    let start = text.chars().take(LONGEST - 1);
    start.chain(['…']).collect()
}

/// The name of a run by its place in the list.
pub fn name(place: usize) -> String {
    format!("Run {}", place + 1)
}

impl Runs {
    pub fn of(session: &Session) -> Result<Self, String> {
        let runs: Self = session.part(KEY)?;
        let first = runs.earlier.first();
        let alike = |run: &Run| run.is_sound() && first.is_some_and(|f| run.has_curve_of(f));
        let is_place = |place| first.is_none_or(|f| can_choose(f.model, place));
        if runs.earlier.len() < MOST
            && runs.earlier.iter().all(alike)
            && runs.chosen.is_none_or(is_place)
        {
            Ok(runs)
        } else {
            Err("The runs in this project make no sense, so they are not shown.".into())
        }
    }

    /// The clip that is open as a run like the others, or what to do about it.
    pub fn this(&self, session: &Session) -> Result<Run, String> {
        let run = Run::now(session)?;
        match self.earlier.first() {
            Some(first) if !run.has_curve_of(first) => {
                let axis = match first.axis {
                    Axis::X => "x",
                    Axis::Y => "y",
                };
                Err(format!(
                    "The other runs have the curve “{}” through {axis}. Press Done, then choose the same one for this clip.",
                    curve_name(first.model)
                ))
            }
            _ => Ok(Run {
                left_out: self.this_left_out,
                ..run
            }),
        }
    }

    /// Every run, with the clip that is open last.
    pub fn all(&self, this: Option<&Run>) -> Vec<Listed> {
        let runs: Vec<&Run> = self.earlier.iter().chain(this).collect();
        let place = self.place(this);
        let has_lengths = place.is_some_and(|(model, place)| model.parameters()[place].1 != 0);
        let real = runs.iter().find(|run| run.unit != PIXELS);
        let unlike = |run: &Run| {
            let same = real.is_some_and(|real| real.unit == run.unit);
            if !has_lengths || same {
                None
            } else if run.unit == PIXELS {
                Some("Not counted: no length was set, so it is in pixels.".to_owned())
            } else {
                Some(format!(
                    "Not counted: it is in {}, unlike the first.",
                    run.unit
                ))
            }
        };
        let list = |run: &&Run| Listed {
            run: (*run).clone(),
            unlike: unlike(run),
        };
        runs.iter().map(list).collect()
    }

    /// The curve of the runs and the place of the number to average.
    pub fn place(&self, this: Option<&Run>) -> Option<(Model, usize)> {
        let model = self.earlier.first().or(this)?.model;
        let chosen = self.chosen.filter(|place| can_choose(model, *place));
        Some((model, chosen.unwrap_or(main_parameter(model))))
    }

    /// What the next clip starts with if the one that is open is no use.
    pub fn without_this(&self) -> Self {
        Self {
            this_left_out: false,
            ..self.clone()
        }
    }

    /// What the next clip starts with: these runs and the clip that is open.
    pub fn and_this(&self, session: &Session) -> Result<Self, String> {
        let this = self.this(session)?;
        // One place is for the clip that is open.
        if self.earlier.len() + 2 > MOST {
            return Err(format!("There is no room for more than {MOST} runs."));
        }
        let mut next = self.without_this();
        next.earlier.push(this);
        Ok(next)
    }

    /// Take a run out of the average, or put it back.
    pub fn leave_out(session: &mut Session, place: usize, out: bool) -> Result<(), String> {
        let mut runs = Self::of(session)?;
        match runs.earlier.get_mut(place) {
            Some(run) => run.left_out = out,
            None => runs.this_left_out = out,
        }
        let label = if out {
            "leaving out a run"
        } else {
            "using a run"
        };
        session.set_part(KEY, label, &runs)
    }

    pub fn choose(session: &mut Session, place: usize) -> Result<(), String> {
        let mut runs = Self::of(session)?;
        runs.chosen = Some(place);
        session.set_part(KEY, "number to average", &runs)
    }
}

/// The runs that count, by their places in the list.
pub fn counted(list: &[Listed]) -> Vec<usize> {
    let counts = |(place, listed): (usize, &Listed)| {
        (!listed.run.left_out && listed.unlike.is_none()).then_some(place)
    };
    list.iter().enumerate().filter_map(counts).collect()
}

/// The average of the runs that count, once there are two.
fn average(list: &[Listed], model: Model, place: usize) -> Option<Average> {
    let (_, lengths, _) = model.parameters()[place];
    let counted = counted(list);
    let runs = counted.iter().map(|&k| &list[k].run);
    let numbers: Vec<Number> = runs.clone().map(|run| run.numbers[place]).collect();
    let error = runs.map(|run| run.scale_error).fold(0.0, f64::max);
    average::of(&numbers, error * f64::from(lengths))
}

/// The average and what its uncertainty is made of, as text.
pub fn result(list: &[Listed], model: Model, place: usize) -> Option<(Average, String)> {
    let average = average(list, model, place)?;
    let whole = Measured::new(average.mean, average.sigma());
    Some((average, told(whole, &unit_of(list, model, place))))
}

/// The unit of the average.
pub fn unit_of(list: &[Listed], model: Model, place: usize) -> String {
    let first = counted(list).first().map(|&k| list[k].run.unit.as_str());
    let (_, lengths, seconds) = model.parameters()[place];
    tidy_unit(&unit(first.unwrap_or_default(), lengths, seconds))
}
