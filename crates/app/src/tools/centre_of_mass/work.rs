//! Where the centre of mass is and how it moves, with all there is to say about it.

use super::model::{Choice, is_listed};
use crate::model::{Kind, Listed, Session, Way, quantity};
use std::collections::BTreeMap;
use tracker_core::analysis::{Analysis, Quantity, Row};
use tracker_core::bodies::{Body, centre_of_mass};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::{Sample, State};
use tracker_core::table::Value;

/// What stands in the table and beside the video.
pub const SHOWN: [Quantity; 6] = [
    Quantity::X,
    Quantity::Y,
    Quantity::Vx,
    Quantity::Vy,
    Quantity::Ax,
    Quantity::Ay,
];

/// The core takes the errors of neighbours as separate, so its uncertainties would be too
/// small.
const FOLLOWED: &str = "The uncertainty is not known, because neighbouring points of a followed \
                        object are often off together. Points that are all marked by hand do \
                        get a ±.";

const CORRECTED: &str = "The uncertainty is not known with marks along a ruler or a camera \
                         correction. With a known length that has two ends, points marked by \
                         hand do get a ±.";

/// What stands in place of what ± leaves out, where there is none.
const SCALE: &str = "The numbers are wrong too if the known length is nearer to the camera or \
                     further away than the objects, or if the lens bends the picture.";

/// How many times the usual step apart two places may be for one curve to go through both.
const FAR: usize = 3;

/// In seconds. The core takes places closer than half of this for the same frame.
const TOO_CLOSE: f64 = 2e-6;

/// Why there is no centre of mass at all.
#[derive(Clone, Debug, PartialEq)]
pub struct Lacking {
    pub words: String,
    pub way_out: Option<WayOut>,
}

/// What one press can do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WayOut {
    /// Go on with the objects that are still there.
    Without,
    /// All is known, but nobody has asked for it.
    Show,
}

/// The centre of mass in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub frame: usize,
    /// Without the errors that all places share.
    pub state: State,
    /// Following may have got one of the objects wrong here, and nobody has looked.
    pub to_check: bool,
    /// Whether a line may go here from the place before, as no frame was missed between
    /// them and nothing was clicked again.
    pub is_joined: bool,
}

pub struct Found {
    pub objects: Vec<(Listed, Measured)>,
    /// Only for frames in which every object has a point.
    pub places: Vec<Place>,
    /// Frames in which only some of them have one.
    pub incomplete: usize,
    /// Why no ± is known, if so.
    pub unknown: Option<&'static str>,
    /// Reasons to put something right before using the numbers.
    pub warnings: Vec<String>,
    /// Unit of length.
    pub unit: String,
    /// As a fraction of every length.
    scale_error: f64,
    /// Of the place that all are measured from.
    zero_error: [f64; 2],
    /// What the ± covers and what it does not.
    pub about: String,
}

/// What the table is made from, for any object with points.
fn analysis<'a>(session: &'a Session, object: &Listed) -> Option<&'a Analysis> {
    if session.chosen_object().number == object.number {
        return Some(session.analysis());
    }
    let mut others = session.other_analyses();
    let found = others.find(|(other, _)| other.number == object.number);
    found.map(|(_, analysis)| analysis)
}

fn row(analysis: &Analysis, frame: usize) -> Option<&Row> {
    let k = analysis.rows.binary_search_by_key(&frame, |row| row.frame);
    k.ok().map(|k| &analysis.rows[k])
}

/// `a, b and c`.
pub fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).into(),
        [most @ .., end] => format!("{} and {end}", most.join(", ")),
    }
}

impl From<String> for Lacking {
    fn from(words: String) -> Self {
        Self {
            words,
            way_out: None,
        }
    }
}

impl Found {
    pub fn of(session: &Session) -> Result<Self, Lacking> {
        let choice = Choice::of(session)?;
        let objects = objects(session, &choice)?;
        let each: Vec<&Analysis> = objects
            .iter()
            .filter_map(|(object, _)| analysis(session, object))
            .collect();
        let rows = shared(&each);
        let never = "The objects chosen never have a point in the same frame, so there is no \
                     centre of mass.";
        if rows.is_empty() || each.len() < objects.len() {
            return Err(never.to_owned().into());
        }
        let time = |row: &[&Row]| row[0].state.time;
        if rows
            .windows(2)
            .any(|w| time(&w[1]) - time(&w[0]) < TOO_CLOSE)
        {
            let why = "The frames are too close in time to tell them apart. Check the rate at \
                       which this was filmed.";
            return Err(why.to_owned().into());
        }
        let places = places(&objects, &rows, session.project().window)?;
        let is_followed = rows.iter().flatten().any(|row| row.run.is_some());
        let scale_error = each[0].scale_error;
        let unknown = if is_followed {
            Some(FOLLOWED)
        } else {
            (!scale_error.is_finite()).then_some(CORRECTED)
        };
        let mut found = Self {
            incomplete: seen(&each) - rows.len(),
            unknown,
            warnings: warnings(session, &objects, &each, &rows),
            unit: each[0].unit.clone(),
            scale_error,
            zero_error: zero_error(&each),
            about: String::new(),
            objects,
            places,
        };
        found.about = found.words(each[0], &rows);
        Ok(found)
    }

    pub fn at(&self, frame: usize) -> Option<&Place> {
        let k = self.places.binary_search_by_key(&frame, |at| at.frame);
        k.ok().map(|k| &self.places[k])
    }

    /// With the whole of its uncertainty, which means nothing if [`Self::unknown`] says so.
    pub fn measured(&self, place: &Place, quantity: Quantity) -> Option<Measured> {
        let Measured { value, sigma } = quantity.of(&place.state)?;
        let zero = match quantity {
            Quantity::X => self.zero_error[0],
            Quantity::Y => self.zero_error[1],
            _ => 0.0,
        };
        let sigma = sigma.hypot(value * self.scale_error).hypot(zero);
        Some(Measured::new(value, sigma))
    }

    /// The same for the table, which says so where no uncertainty is known.
    pub fn value(&self, place: &Place, quantity: Quantity) -> Option<Value> {
        let value = self.measured(place, quantity)?;
        match self.unknown {
            Some(_) => Value::new(value.value, None).map(Value::not_known),
            None => Value::measured(value),
        }
    }

    /// For the graph, with a value that is not a number where the line breaks.
    pub fn line(&self, kind: Kind, way: Way) -> Vec<[f64; 2]> {
        let quantity = quantity(kind, way);
        let mut line = Vec::with_capacity(self.places.len());
        for place in &self.places {
            let time = place.state.time;
            if !place.is_joined {
                line.push([time, f64::NAN]);
            }
            let value = quantity.of(&place.state);
            line.push([time, value.map_or(f64::NAN, |value| value.value)]);
        }
        line
    }

    /// Why there is no centre of mass in a frame.
    pub fn why_none(&self, session: &Session, frame: usize) -> String {
        let without = |is_marked: bool| -> Vec<&str> {
            let lacks = self.objects.iter().filter(|(object, _)| {
                let row = analysis(session, object).and_then(|analysis| row(analysis, frame));
                let marks = &session.project().objects[object.place].marks;
                row.is_none() && marks.contains_key(&frame) == is_marked
            });
            lacks.map(|(object, _)| object.name.as_str()).collect()
        };
        let mut why = Vec::new();
        match &without(false)[..] {
            [] => {}
            [one] => why.push(format!("{one} has no point here")),
            all => why.push(format!("{} have no point here", listed(all))),
        }
        match &without(true)[..] {
            [] => {}
            [one] => why.push(format!("the point of {one} here is not used")),
            all => why.push(format!("the points of {} here are not used", listed(all))),
        }
        if why.is_empty() {
            why.push("the points here are not of the same moment".into());
        }
        let why = why.join(", and ");
        format!("There is no centre of mass in this frame, because {why}.")
    }

    fn words(&self, analysis: &Analysis, rows: &[Vec<&Row>]) -> String {
        let mut told: Vec<String> = Vec::new();
        if let Some(why) = self.unknown {
            told.extend([why.into(), SCALE.into()]);
            return told.join(" ");
        }
        told.push(
            "± allows for small errors in placing the points and the known length, and for the \
             ± of the masses."
                .into(),
        );
        let exact = self.objects.iter().filter(|(_, mass)| mass.sigma == 0.0);
        let exact: Vec<&str> = exact.map(|(object, _)| object.name.as_str()).collect();
        match &exact[..] {
            [] => {}
            [one] => told.push(format!(
                "The mass of {one} has no ±, so it is taken as exact."
            )),
            all => told.push(format!(
                "The masses of {} have no ±, so they are taken as exact.",
                listed(all)
            )),
        }
        if rows.iter().flatten().any(|row| row.assumed.is_some()) {
            told.push(
                "There are too few points to see how well they were placed, so that is taken on \
                 trust."
                    .into(),
            );
        }
        told.push(analysis.not_covered.clone());
        told.push(analysis.beyond_uncertainties());
        told.retain(|text| !text.is_empty());
        told.join(" ")
    }
}

/// The objects chosen with their masses, if all of them can be used.
fn objects(session: &Session, choice: &Choice) -> Result<Vec<(Listed, Measured)>, Lacking> {
    let numbers = choice.numbers(session);
    if numbers.iter().any(|number| !is_listed(session, *number)) {
        return Err(Lacking {
            words: "One of the objects chosen has been removed, so there is no centre of mass \
                    of all of them."
                .into(),
            way_out: Some(WayOut::Without),
        });
    }
    if numbers.len() < 2 {
        let why = "Choose two objects or more.";
        return Err(why.to_owned().into());
    }
    let all = session.objects().iter();
    let chosen: Vec<&Listed> = all.filter(|o| numbers.contains(&o.number)).collect();
    let bare = chosen.iter().filter(|object| !object.has_marks);
    let bare: Vec<&str> = bare.map(|object| object.name.as_str()).collect();
    if !bare.is_empty() {
        let has = if bare.len() == 1 { "has" } else { "have" };
        let why = format!(
            "{} {has} no points now, so there is no centre of mass. Follow or mark every object \
             chosen, or leave it out here.",
            listed(&bare)
        );
        return Err(why.into());
    }
    let weighed = chosen
        .iter()
        .map(|object| Some(((*object).clone(), choice.mass(session, object)?)));
    let Some(weighed) = weighed.collect::<Option<Vec<_>>>() else {
        let why = "Type the mass of each object, with its unit. Add ± if you know it.";
        return Err(why.to_owned().into());
    };
    if choice.objects.is_none() {
        return Err(Lacking {
            words: "The masses came with this project.".into(),
            way_out: Some(WayOut::Show),
        });
    }
    Ok(weighed)
}

type Clicks = Vec<(Option<u32>, usize)>;

/// The rows of all of them, for each frame in which all have one at the same time.
fn shared<'a>(each: &[&'a Analysis]) -> Vec<Vec<&'a Row>> {
    let Some((first, others)) = each.split_first() else {
        return Vec::new();
    };
    let together = |one: &'a Row| {
        let others = others.iter().map(|other| {
            // Marks from a file can disagree about when a frame was.
            row(other, one.frame).filter(|other| other.state.time == one.state.time)
        });
        [Some(one)].into_iter().chain(others).collect()
    };
    first.rows.iter().filter_map(together).collect()
}

/// In how many frames at least one of them has a point.
fn seen(each: &[&Analysis]) -> usize {
    let rows = each.iter().flat_map(|analysis| &analysis.rows);
    let mut frames: Vec<usize> = rows.map(|row| row.frame).collect();
    frames.sort_unstable();
    frames.dedup();
    frames.len()
}

/// Which click each of them was followed from, and which side of its marked bounces it is on.
fn clicks(rows: &[&Row]) -> Clicks {
    rows.iter().map(|row| (row.run, row.part)).collect()
}

fn places(
    objects: &[(Listed, Measured)],
    rows: &[Vec<&Row>],
    window: usize,
) -> Result<Vec<Place>, Lacking> {
    let usual = usual_step(rows);
    // A new click makes a small step, which must not become a speed. Nor does anything show
    // how it moved between places that are far apart, such as a few put right by hand. A marked
    // bounce of any of them parts them too.
    let mut parts: BTreeMap<Clicks, Vec<Vec<&Vec<&Row>>>> = BTreeMap::new();
    for row in rows {
        let parts = parts.entry(clicks(row)).or_default();
        let is_near = |last: &&Vec<&Row>| row[0].frame - last[0].frame <= FAR * usual;
        match parts.last_mut() {
            Some(part) if part.last().is_some_and(is_near) => part.push(row),
            _ => parts.push(vec![row]),
        }
    }
    let mut states: BTreeMap<u64, State> = BTreeMap::new();
    for part in parts.values().flatten() {
        let body = |(k, (object, mass)): (usize, &(Listed, Measured))| {
            let track = part.iter().map(|row| sample(&row[k].state)).collect();
            Body::new(object.name.as_str(), *mass, track)
        };
        let bodies: Vec<Body> = objects.iter().enumerate().map(body).collect();
        let motion = centre_of_mass(&bodies, window).map_err(|why| why.to_string())?;
        let found = motion.states.into_iter();
        let is_inside = part[0].iter().any(|row| row.is_inside_bounce());
        states.extend(found.map(|state| {
            let state = if is_inside {
                State {
                    velocity: None,
                    acceleration: None,
                    ..state
                }
            } else {
                state
            };
            (state.time.to_bits(), state)
        }));
    }
    let mut before: Option<&Vec<&Row>> = None;
    let mut places = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(state) = states.get(&row[0].state.time.to_bits()) else {
            before = None;
            continue;
        };
        places.push(Place {
            frame: row[0].frame,
            state: *state,
            to_check: row.iter().any(|row| row.to_check),
            is_joined: before.is_some_and(|before| {
                row[0].frame - before[0].frame <= usual && clicks(before) == clicks(row)
            }),
        });
        before = Some(row);
    }
    Ok(places)
}

/// How many frames there are from one place to the next, as a rule. Somebody may have
/// marked only every other one.
fn usual_step(rows: &[Vec<&Row>]) -> usize {
    let steps = rows.windows(2).map(|w| w[1][0].frame - w[0][0].frame);
    let mut steps: Vec<usize> = steps.collect();
    steps.sort_unstable();
    steps.get(steps.len() / 2).copied().unwrap_or(1)
}

fn sample(state: &State) -> Sample {
    let place = state.position;
    Sample {
        time: state.time,
        position: Point::new(place.x.value, place.y.value),
        cov: Cov2 {
            xx: place.x.sigma.powi(2),
            xy: 0.0,
            yy: place.y.sigma.powi(2),
        },
    }
}

/// What a place shares with all others besides the scale: the error of the point that they
/// are measured from. Only for places put by hand.
fn zero_error(each: &[&Analysis]) -> [f64; 2] {
    let along = |quantity: Quantity| {
        let rows = each.iter().flat_map(|analysis| {
            let rows = analysis.rows.iter().filter(|row| row.run.is_none());
            rows.filter_map(|row| {
                let own = quantity.of(&row.state)?;
                let whole = analysis.value(row, quantity)?.sigma.powi(2);
                let scale = own.value * analysis.scale_error;
                Some(whole - own.sigma.powi(2) - scale.powi(2))
            })
        });
        rows.fold(0.0, f64::max).sqrt()
    };
    [along(Quantity::X), along(Quantity::Y)]
}

fn warnings(
    session: &Session,
    objects: &[(Listed, Measured)],
    each: &[&Analysis],
    rows: &[Vec<&Row>],
) -> Vec<String> {
    // If a length or an object is wrong, nothing else matters.
    let mut told: Vec<String> = session.project().distance_doubt().into_iter().collect();
    for (k, ((object, _), analysis)) in objects.iter().zip(each).enumerate() {
        let name = &object.name;
        let doubts = analysis.doubts.iter().filter(|doubt| doubt.is_warning());
        told.extend(doubts.map(|doubt| format!("{name}: {doubt}")));
        match rows.iter().filter(|row| row[k].to_check).count() {
            0 => {}
            1 => told.push(format!(
                "{name}: 1 place used here has not been checked, so the centre of mass may be \
                 wrong there."
            )),
            count => told.push(format!(
                "{name}: {count} places used here have not been checked, so the centre of mass \
                 may be wrong there."
            )),
        }
        let is_new = |w: &[Vec<&Row>]| w[0][k].run != w[1][k].run;
        if rows.windows(2).any(is_new) {
            told.push(format!(
                "{name} was clicked again. The centre of mass can make a small step there, so \
                 its speed is worked out on each side by itself."
            ));
        }
        if rows.windows(2).any(|w| w[0][k].part != w[1][k].part) {
            told.push(format!(
                "{name} has a marked bounce, so the speed of the centre of mass is worked out on \
                 each side of it by itself."
            ));
        }
    }
    told
}
