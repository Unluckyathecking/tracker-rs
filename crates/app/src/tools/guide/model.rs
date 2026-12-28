//! What the guide saves, which steps are done, and the result of all clips.

use super::momentum;
use crate::model::{Session, Step, Unit};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;
use tracker_core::fit::{Doubt, Fit};
use tracker_core::geom::Measured;
use tracker_core::notation::{self, Turn, Units, typed, typed_mass_places, written};
use tracker_core::practicals::{Found, Kind, Practical, find};
use tracker_core::project::FitChoice;
use tracker_core::stats::average;

pub const KEY: &str = "guide";

/// Far more clips than anybody films, practicals than there are, and warnings than a clip has.
const MOST: usize = 50;

/// Characters in a text that a project can keep.
const LONGEST: usize = 255;

/// Lengths, masses and results that make sense, in metres, kilograms and the like.
pub(super) const SENSIBLE: RangeInclusive<f64> = 1e-9..=1e9;

/// How many standard uncertainties a ± stands for.
pub const HALF: f64 = 1.96;

/// A clip as it was when the student went on to the next one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub clip: String,
    pub value: f64,
    /// Its standard uncertainty without what clips share.
    pub own: f64,
    /// What they share, as a fraction of the value.
    pub shared: f64,
    /// As in [`Found`].
    pub misses: bool,
    pub short: f64,
    pub is_unsure: bool,
    /// Whether something was known that made a comparison unfair.
    pub is_doubtful: bool,
    /// Why its uncertainty may be too small, if the program said so.
    pub doubts: Vec<Doubt>,
    pub filmed_at: Option<f64>,
    pub warnings: Vec<String>,
    pub left_out: bool,
}

/// What belongs to one practical. It is kept while another one is chosen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Own {
    pub practical: String,
    /// In metres or kilograms, with what stands after its ±, or 0 if nothing does.
    pub typed: Option<f64>,
    pub half: f64,
    /// The value to compare with.
    pub known: Option<f64>,
    /// The clips before the one that is open.
    pub earlier: Vec<Kept>,
    pub this_left_out: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guide {
    pub chosen: Option<String>,
    pub own: Vec<Own>,
    /// Older versions can read a project that has none of it.
    #[serde(default, skip_serializing_if = "momentum::Own::is_empty")]
    pub momentum: momentum::Own,
}

impl Kept {
    fn is_sound(&self) -> bool {
        let is_error = |error: f64| (0.0..=1e9).contains(&error);
        SENSIBLE.contains(&self.value)
            && [self.own, self.shared, self.short]
                .into_iter()
                .all(is_error)
            && self.warnings.len() <= MOST
            && self.doubts.len() <= MOST
            && self.filmed_at.is_none_or(|rate| SENSIBLE.contains(&rate))
    }
}

impl Own {
    fn is_sound(&self) -> bool {
        self.typed.is_none_or(|typed| SENSIBLE.contains(&typed))
            && (0.0..self.typed.unwrap_or(f64::MIN_POSITIVE)).contains(&self.half)
            && self.known.is_none_or(|known| SENSIBLE.contains(&known))
            && self.earlier.len() < MOST
            && self.earlier.iter().all(Kept::is_sound)
    }

    fn measured(&self) -> Option<Measured> {
        Some(Measured::new(self.typed?, self.half / HALF))
    }
}

impl Guide {
    pub fn of(session: &Session) -> Result<Self, String> {
        let guide: Self = session.part(KEY)?;
        let is_sound = guide.own.len() <= MOST
            && guide.own.iter().all(Own::is_sound)
            && guide.momentum.is_sound(session.clip.last());
        if is_sound {
            Ok(guide)
        } else {
            Err("What the guide saved in this project is damaged, so it cannot go on.".into())
        }
    }

    /// The one chosen, unless only a newer version of the program has it.
    pub fn practical(&self) -> Option<&'static Practical> {
        find(self.chosen.as_deref()?)
    }

    pub fn own(&self, practical: &Practical) -> Own {
        let own = self.own.iter().find(|own| own.practical == practical.key);
        own.cloned().unwrap_or_else(|| Own {
            practical: practical.key.into(),
            ..Own::default()
        })
    }

    fn with(mut self, own: Own) -> Self {
        self.own.retain(|other| other.practical != own.practical);
        self.own.push(own);
        self
    }

    /// Choose a practical, or go back to the list. Nothing of any is lost.
    pub fn choose(session: &mut Session, key: Option<&str>) -> Result<(), String> {
        let mut guide = Self::of(session)?;
        guide.chosen = key.map(str::to_owned);
        session.set_part(KEY, "choice of practical", &guide)
    }

    /// Change what belongs to the chosen practical.
    pub fn change(
        session: &mut Session,
        label: &'static str,
        change: impl FnOnce(&mut Own) -> Result<(), String>,
    ) -> Result<(), String> {
        let guide = Self::of(session)?;
        let Some(practical) = guide.practical() else {
            return Ok(());
        };
        let before = guide.own(practical);
        let mut own = before.clone();
        change(&mut own)?;
        if own == before {
            return Ok(());
        }
        session.set_part(KEY, label, &guide.with(own))
    }

    /// What the next clip starts with if the one that is open is no use.
    pub fn without_this(mut self) -> Self {
        for own in &mut self.own {
            own.this_left_out = false;
        }
        // The next clip has other objects, which may be clicked in another order.
        self.momentum = momentum::Own::default();
        self
    }

    /// What the next clip starts with: this one's result added to those before it. All is
    /// read from the project now, as something may just have been typed.
    pub fn and_this(session: &Session) -> Result<Self, String> {
        let now = Now::of(session).ok_or("Choose a practical first.")?;
        let mut own = now.own.clone();
        own.earlier.push(now.kept(session)?);
        // One place is for the clip that is open.
        if own.earlier.len() >= MOST {
            return Err(format!("There is no room for more than {MOST} clips."));
        }
        Ok(Self::of(session)?.with(own).without_this())
    }

    /// The same if another tool goes on. This clip was in the list too, if there was one, but
    /// need not have a result yet.
    pub fn go_along(session: &mut Session, is_instead: bool) {
        let Ok(guide) = Self::of(session) else {
            return;
        };
        let practical = guide.practical().filter(|_| !is_instead);
        let has_list = practical.is_some_and(|p| !guide.own(p).earlier.is_empty());
        let with_this = has_list.then(|| Self::and_this(session).ok()).flatten();
        session.take_along(KEY, &with_this.unwrap_or_else(|| guide.without_this()));
    }
}

/// One thing to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Length,
    Object,
    Part,
    Curve,
    Typed,
}

impl Stage {
    /// Where it is done, for those that are not done in the guide itself.
    pub fn place(self) -> Option<Step> {
        match self {
            Self::Length => Some(Step::Length),
            Self::Object => Some(Step::Object),
            Self::Part => Some(Step::Graph),
            Self::Curve | Self::Typed => None,
        }
    }
}

/// How far the chosen practical is. Everything is read from the project, so a step is done
/// wherever it was done, and undone with Undo.
pub struct Now {
    pub practical: &'static Practical,
    pub own: Own,
    pub steps: Vec<(Stage, bool)>,
    /// Whether the right curve is there but misses the points.
    pub misses: bool,
    /// The result of the clip that is open.
    pub found: Option<Result<Found, String>>,
}

impl Now {
    pub fn of(session: &Session) -> Option<Self> {
        let guide = Guide::of(session).ok()?;
        let practical = guide.practical()?;
        let own = guide.own(practical);
        let curve = curve(session, practical);
        let typed = own.measured().filter(|_| practical.typed.is_some());
        let calibration = &session.project().calibration;
        let found = curve.map(|(choice, fit)| {
            practical.work_out(session.analysis(), choice, fit, typed, calibration)
        });
        let misses = curve.is_some_and(|(choice, fit)| {
            let main = crate::model::main_parameter(choice.model);
            let value = fit.value(fit.parameters[main]);
            value.is_none_or(|value| value.is_not_known())
        });
        let fits = curve.is_some() && !misses;
        let stages = [
            practical
                .length
                .map(|_| (Stage::Length, has_length(session))),
            Some((Stage::Object, has_points(session))),
            // A curve that goes through all the points shows that they are one motion.
            Some((Stage::Part, fits || (!misses && is_a_part(session)))),
            Some((Stage::Curve, fits)),
            practical.typed.map(|_| (Stage::Typed, own.typed.is_some())),
        ];
        Some(Self {
            practical,
            own,
            steps: stages.into_iter().flatten().collect(),
            misses,
            found,
        })
    }

    pub fn is_done(&self, stage: Stage) -> bool {
        self.steps.contains(&(stage, true))
    }

    /// What to do now. Whether a part has to be chosen shows only once there is a curve, so
    /// both are offered together. A curve that misses gives a value too, so what that needs
    /// can be typed.
    pub fn next(&self) -> Vec<Stage> {
        let mut left = self.steps.iter().filter(|(_, is_done)| !is_done);
        let left = std::iter::from_fn(|| left.next().map(|(stage, _)| *stage));
        let left: Vec<Stage> = left.collect();
        match left[..] {
            [Stage::Part, Stage::Curve, ..] if !self.misses => left[..2].to_vec(),
            [Stage::Part, ..] => left,
            [first, ..] => vec![first],
            [] => left,
        }
    }

    /// The clip that is open as one of several, or why it cannot be.
    pub fn kept(&self, session: &Session) -> Result<Kept, String> {
        let found = match &self.found {
            Some(Ok(found)) => found,
            Some(Err(why)) => return Err(why.clone()),
            None => return Err("This clip has no result yet.".into()),
        };
        // The next clip starts with one object only.
        if session.has_several() {
            return Err("Several clips can be averaged only if each has one object.".into());
        }
        let shared = found.shared.ok_or(
            "The picture is corrected with a rectangle, a straight edge or marks along a ruler. \
             Such clips cannot be averaged yet.",
        )?;
        let warnings = session.warnings().into_iter().chain(found.remarks.clone());
        let kept = Kept {
            clip: session.project().clip.name.clone(),
            value: found.value,
            own: found.own,
            shared,
            misses: found.misses,
            short: found.short,
            is_unsure: found.is_unsure,
            is_doubtful: is_doubtful(session, self.practical),
            doubts: small_doubts(session),
            filmed_at: session.project().filmed_at,
            warnings: warnings.map(|text| short(&text)).take(MOST).collect(),
            left_out: self.own.this_left_out,
        };
        if kept.is_sound() {
            Ok(kept)
        } else {
            Err("The uncertainty of this result is not known.".into())
        }
    }
}

/// What all the clips that count come to.
#[derive(Clone, Debug, PartialEq)]
pub struct Whole {
    pub result: Measured,
    pub misses: bool,
    /// As in [`Found::limit`].
    pub limit: Option<f64>,
    pub is_doubtful: bool,
    /// Whether the ± may be too small, as the program says of a curve in it.
    pub may_be_small: bool,
    /// How many clips are in it, and whether they agree better than their own uncertainties
    /// allow.
    pub count: usize,
    pub is_from_clips: bool,
    /// Half of the ± that more clips do not make smaller.
    pub shared: f64,
}

/// The average of the clips that count, once there are two.
pub fn whole(clips: &[Kept]) -> Option<Whole> {
    let clips: Vec<&Kept> = clips.iter().filter(|clip| !clip.left_out).collect();
    let numbers = clips.iter().map(|clip| Measured::new(clip.value, clip.own));
    let numbers: Vec<Measured> = numbers.collect();
    let most = |of: fn(&Kept) -> f64| clips.iter().map(|clip| of(clip)).fold(0.0, f64::max);
    let average = average(&numbers, most(|clip| clip.shared))?;
    Some(Whole {
        result: Measured::new(average.mean, average.sigma()),
        misses: clips.iter().any(|clip| clip.misses),
        limit: (!clips.iter().any(|clip| clip.is_unsure)).then(|| most(|clip| clip.short)),
        is_doubtful: clips.iter().any(|clip| clip.is_doubtful),
        may_be_small: clips.iter().any(|clip| !clip.doubts.is_empty()),
        count: clips.len(),
        is_from_clips: average.is_from_runs,
        shared: HALF * average.scale,
    })
}

/// The curve on show, if it is one for this practical.
fn curve<'a>(session: &'a Session, practical: &Practical) -> Option<(FitChoice, &'a Fit)> {
    let choice = session.curve_chosen().filter(|c| practical.takes(*c))?;
    let (_, fit) = session.fit()?;
    Some((choice, fit.as_ref().ok()?))
}

fn has_length(session: &Session) -> bool {
    session.is_done(Step::Length) && session.unit().is_some()
}

/// The core gives no speed from fewer, and a curve needs more.
fn has_points(session: &Session) -> bool {
    session.is_settled() && session.analysis().rows.len() >= 3
}

fn is_a_part(session: &Session) -> bool {
    let has_stretch = session.curve_chosen().is_some_and(|c| c.between.is_some());
    has_points(session) && (session.is_trimmed() || has_stretch)
}

/// Whether something is known that can put the result out by more than its ±.
pub fn is_doubtful(session: &Session, practical: &Practical) -> bool {
    let fit = session.fit().and_then(|(_, fit)| fit.as_ref().ok());
    let doubts = fit.map_or(&session.analysis().doubts, |fit| &fit.doubts);
    let is_unchecked = !session.to_check().is_empty() && !session.is_check_advice();
    let is_far = practical.reads_length() && session.analysis().distance_doubt.is_some();
    is_far || is_unchecked || doubts.iter().any(|doubt| doubt.is_warning())
}

/// Why the uncertainties of the curve may be too small. Its other doubts are warnings.
pub fn small_doubts(session: &Session) -> Vec<Doubt> {
    let fit = session.fit().and_then(|(_, fit)| fit.as_ref().ok());
    let doubts = fit.into_iter().flat_map(|fit| &fit.doubts);
    doubts
        .filter(|doubt| !doubt.is_warning())
        .copied()
        .collect()
}

/// Cut off if it is too long to keep.
fn short(text: &str) -> String {
    if text.chars().count() <= LONGEST {
        return text.to_owned();
    }
    let start: String = text.chars().take(LONGEST - 1).collect();
    format!("{start}…")
}

/// A length in metres or a mass in kilograms, as people type it. Without a unit a
/// length is in metres, and a mass in the unit that was chosen.
pub fn read(kind: Kind, text: &str, example: &str) -> Result<f64, String> {
    let wrong = || format!("Type a number above zero with its unit, such as {example}.");
    let value = match kind {
        Kind::Length => {
            let (length, unit) = Unit::Metres.read(text)?;
            unit.turn(length, Unit::Metres)
        }
        Kind::Mass => {
            let text = text.trim();
            let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
            let places = match &text[digits.len()..].trim().to_lowercase()[..] {
                "" => typed_mass_places(),
                "kg" => 0,
                "g" => -3,
                "mg" => -6,
                _ => return Err(wrong()),
            };
            // Dividing would make 8.2 g 0.008199999999999999 kg.
            format!("{}e{places}", number(digits).ok_or_else(wrong)??)
                .parse()
                .ok()
        }
    };
    let value = value.filter(|value| SENSIBLE.contains(value));
    value.ok_or_else(wrong)
}

/// A value to compare with, in the unit that stands beside the box. That may be typed too.
pub fn read_known(practical: &Practical, text: &str) -> Result<f64, String> {
    let turn = known_turn(practical);
    let text = text.trim();
    let digits = text.trim_end_matches(&turn.unit);
    let wrong = || {
        let unit = &turn.unit;
        let example = known_example(practical);
        format!("Type a number above zero in {unit}, such as {example}.")
    };
    let value = turn.back(number(digits.trim()).ok_or_else(wrong)??);
    Some(value)
        .filter(|value| SENSIBLE.contains(value))
        .ok_or_else(wrong)
}

/// The unit beside the box for a known value. g is always typed as in every book, as nobody
/// knows it in another unit.
pub fn known_turn(practical: &Practical) -> Turn {
    match practical.unit {
        "m s⁻²" => Units::default().turn(practical.unit),
        unit => notation::now().units.turn(unit),
    }
}

/// A likely value to compare with, in the unit beside the box.
pub fn known_example(practical: &Practical) -> String {
    let turn = known_turn(practical);
    let example = practical.example.parse().map(|value| turn.value(value));
    written(&example.map_or(practical.example.into(), |value: f64| value.to_string()))
}

/// With a comma or a point.
fn number(text: &str) -> Option<Result<f64, String>> {
    let text = &*match typed(text) {
        Ok(text) => text,
        Err(asks) => return Some(Err(asks)),
    };
    if let Some((whole, rest)) = text.split_once(',')
        && !whole.trim_start_matches('0').is_empty()
        && rest.len() == 3
        && rest.bytes().all(|c| c.is_ascii_digit())
    {
        return Some(Err(format!(
            "{text} could mean {whole}{rest} or {whole}.{rest}. Type the one you mean."
        )));
    }
    text.replace(',', ".").parse().ok().map(Ok)
}
