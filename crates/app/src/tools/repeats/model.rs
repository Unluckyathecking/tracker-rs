//! What repeat runs save, and which of them can be averaged.

use crate::model::{Session, Step, Unit, curve_name, main_parameter, parameters, tidy_unit};
use serde::{Deserialize, Serialize};
use tracker_core::analysis::unit;
use tracker_core::fit::{Doubt, Fit, Model};
use tracker_core::geom::Measured;
use tracker_core::project::{Axis, FitChoice};
use tracker_core::stats::{Average, average};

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
    /// The name of what was followed.
    pub object: String,
    pub axis: Axis,
    pub model: Model,
    pub unit: String,
    /// All of its curve, so that another can be chosen to average.
    pub numbers: Vec<Number>,
    /// Fractional uncertainty of its lengths, from placing the line.
    pub scale_error: f64,
    /// What the core doubts about its curve and the uncertainties.
    pub doubts: Vec<Doubt>,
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

/// The curve of the clip that is open, or what to do before it can count as a run.
fn curve(session: &Session) -> Result<(FitChoice, &Fit), String> {
    // Another one is chosen with a click, and the average would change to that without a word.
    if session.has_several() {
        return Err("Only a clip with one object can be a run so far. Press Done, then remove the others with the … button beside each name. Undo brings them back until you open the next clip.".into());
    }
    if !session.is_done(Step::Object) {
        return Err("This clip has no points yet. Press Done, then follow the object.".into());
    }
    if !session.is_settled() {
        return Err("Wait until the object has been followed to the end.".into());
    }
    if let Some(why) = session.needs_still_camera() {
        return Err(why);
    }
    // What corrects the picture has an error that goes into times as well. Runs share it,
    // and nothing tells it apart from the rest.
    if session.analysis().scale_error.is_infinite() {
        return Err(
            "The picture is corrected with a rectangle, a straight edge or marks along a ruler. Such runs cannot be averaged yet.".into(),
        );
    }
    match (session.curve_chosen(), session.fit()) {
        (Some(choice), Some((_, Ok(fit)))) => Ok((choice, fit)),
        (_, Some((_, Err(why)))) => Err(why.clone()),
        _ => Err("Press Done, then choose a best-fit curve under the graph. The average is of its numbers.".into()),
    }
}

impl Run {
    /// The clip that is open, or what to do before it can count as a run.
    pub fn now(session: &Session) -> Result<Self, String> {
        let (choice, fit) = curve(session)?;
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
            object: session.chosen_object().name.clone(),
            axis: choice.axis,
            model: choice.model,
            unit: analysis.unit.clone(),
            numbers: numbers.collect(),
            scale_error: error,
            doubts: fit.doubts.clone(),
            warnings: warnings(session),
            filmed_at: session.project().filmed_at,
            in_part: choice.between.is_some(),
            left_out: false,
        };
        if run.is_sound() {
            Ok(run)
        } else {
            Err("The uncertainty of this clip's numbers is not known, so it cannot be averaged with others.".into())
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
            && self.doubts.len() <= MOST_WARNINGS
            && self
                .filmed_at
                .is_none_or(|rate| rate.is_finite() && rate > 0.0)
    }

    /// Whether the curve misses the points, so that the uncertainties are not known.
    pub fn misses(&self) -> bool {
        self.doubts.contains(&Doubt::Misses)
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
            doubts: self.doubts.clone(),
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
/// video says that otherwise, but not while a tool is in hand. That the zero has moved
/// tells of a change just made, and nothing is wrong with the run.
fn warnings(session: &Session) -> Vec<String> {
    let (lost, moved) = (session.lost(), session.zero_moved());
    let others = session.warnings().into_iter();
    let others = others.filter(|text| Some(text.as_str()) != lost && Some(text) != moved.as_ref());
    let all = lost.map(str::to_owned).into_iter().chain(others);
    all.map(|text| short(&text)).take(MOST_WARNINGS).collect()
}

/// Cut off if it is too long to keep, after a whole sentence if it has one.
pub fn short(text: &str) -> String {
    if text.chars().count() <= LONGEST {
        return text.to_owned();
    }
    let start: String = text.chars().take(LONGEST - 1).collect();
    let end = start.rfind(". ").map_or(start.len(), |stop| stop + 2);
    format!("{}…", &start[..end])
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
            Err("The list of runs in this project is damaged, so it is not shown.".into())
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
        // One that is left out must not keep the others out.
        let used = runs.iter().filter(|run| !run.left_out);
        let mut units = used.map(|run| run.unit.as_str());
        let real = units.find(|unit| *unit != PIXELS).unwrap_or(PIXELS);
        let list = |(k, run): (usize, &&Run)| Listed {
            run: (*run).clone(),
            unlike: has_lengths
                .then(|| unlike(&run.unit, real, k == self.earlier.len()))
                .flatten(),
        };
        runs.iter().enumerate().map(list).collect()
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

    /// The same if another tool goes on. This clip was in the list too, if there was one, but
    /// need not be a run yet.
    pub fn go_along(session: &mut Session, is_instead: bool) {
        let Ok(runs) = Self::of(session) else {
            return;
        };
        let with_this = (!is_instead && !runs.earlier.is_empty())
            .then(|| runs.and_this(session).ok())
            .flatten();
        session.take_along(KEY, &with_this.unwrap_or_else(|| runs.without_this()));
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

/// Why lengths in `unit` are not averaged with others in `real`, and what to do about it.
fn unlike(unit: &str, real: &str, is_open: bool) -> Option<String> {
    if unit == PIXELS {
        return Some("Not counted: no length was set, so it is in pixels.".into());
    }
    let is_on_menu = |unit| Unit::from_symbol(unit).is_some();
    let what = if !is_open {
        "Earlier runs cannot be changed.".into()
    } else if is_on_menu(unit) && is_on_menu(real) {
        format!("Press Done, then choose {real} in the corner of the graph, where the axes meet.")
    } else {
        "Press Done, then set the length again in that unit.".into()
    };
    (unit != real)
        .then(|| format!("Not counted: it is in {unit}, and the average is in {real}. {what}"))
}

/// The runs that count, by their places in the list.
pub fn counted(list: &[Listed]) -> Vec<usize> {
    let counts = |(place, listed): (usize, &Listed)| {
        (!listed.run.left_out && listed.unlike.is_none()).then_some(place)
    };
    list.iter().enumerate().filter_map(counts).collect()
}

/// Whether the uncertainty of the average is known. It is not if the curve misses the
/// points of any run in it.
pub fn is_known(list: &[Listed]) -> bool {
    counted(list).iter().all(|&k| !list[k].run.misses())
}

/// The average of the runs that count, once there are two, and the same as text.
pub fn result(list: &[Listed], model: Model, place: usize) -> Option<(Average, String)> {
    let (_, lengths, _) = model.parameters()[place];
    let counted = counted(list);
    let runs: Vec<&Run> = counted.iter().map(|&k| &list[k].run).collect();
    let numbers = runs.iter().map(|run| run.numbers[place]);
    let numbers: Vec<Measured> = numbers.map(|n| Measured::new(n.value, n.sigma)).collect();
    let scale_error = runs.iter().map(|run| run.scale_error).fold(0.0, f64::max);
    let average = average(&numbers, scale_error * f64::from(lengths))?;
    let first: &Run = runs.first()?;
    let number = Number {
        value: average.mean,
        sigma: average.random,
    };
    // A run knows how to tell a number whose uncertainty is not known.
    let whole = Run {
        numbers: vec![number; first.numbers.len()],
        scale_error,
        doubts: runs.iter().flat_map(|run| run.doubts.clone()).collect(),
        ..first.clone()
    };
    Some((average, whole.value(place)))
}

/// The unit of the average.
pub fn unit_of(list: &[Listed], model: Model, place: usize) -> String {
    let first = counted(list).first().map(|&k| list[k].run.unit.as_str());
    let (_, lengths, seconds) = model.parameters()[place];
    tidy_unit(&unit(first.unwrap_or_default(), lengths, seconds))
}
