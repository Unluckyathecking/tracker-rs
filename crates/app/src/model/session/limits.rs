//! Which part of a graph is on show.
//!
//! Every graph has limits of its own, under a name of its own. They are kept with what the
//! tools keep in the project. All objects share them, as they share the graph: a click on a
//! point of another object may not make the graph jump.

use super::length::told_in;
use super::tools::WAIT;
use super::{Session, Unit};
use crate::model::length::is_ambiguous;
use crate::model::{Kind, Way, quantity};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tracker_core::calibration::Calibration;
use tracker_core::notation::{typed, written};
use tracker_core::project::{Project, Zero};

/// Where they are in the project.
const KEY: &str = "limits";
/// What undo calls it.
const LABEL: &str = "limits of the graph";

/// Numbers that a graph can still be drawn with.
const LARGEST: f64 = 1e15;
const LEAST_APART: f64 = 1e-11;
/// Ends closer than this part of their size are lost to rounding.
const LEAST_PART: f64 = 1e-9;

/// How much closer and further than all points zooming goes.
const CLOSEST: f64 = 1e-4;
const FURTHEST: f64 = 20.0;
/// How much of the graph the points keep when it is moved.
const KEPT_IN_VIEW: f64 = 0.1;

/// Where an axis starts and ends.
pub type Range = [f64; 2];

/// The ends of both axes of a graph. An axis without any shows all points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    /// Along the bottom.
    pub x: Option<Range>,
    /// Up the side.
    pub y: Option<Range>,
}

type Kept = BTreeMap<String, Limits>;

/// What the project has, read once for each state of it, as the graph is drawn many times
/// a second.
#[derive(Clone, Debug)]
pub(super) struct Read {
    of: Option<u64>,
    kept: Result<Kept, String>,
}

impl Default for Read {
    fn default() -> Self {
        Self {
            of: None,
            kept: Ok(Kept::new()),
        }
    }
}

/// Whether an axis can have these ends.
fn is_sound([low, high]: Range) -> bool {
    let size = low.abs().max(high.abs());
    // Nothing that is not a number is more than another.
    size <= LARGEST && high - low >= LEAST_APART.max(LEAST_PART * size)
}

impl Limits {
    /// Whether nothing is left out.
    pub fn is_none(&self) -> bool {
        self.x.is_none() && self.y.is_none()
    }

    /// Whether a point is in view.
    pub fn hold(&self, [x, y]: [f64; 2]) -> bool {
        let is_in = |range: Option<Range>, at: f64| range.is_none_or(|[a, b]| a <= at && at <= b);
        is_in(self.x, x) && is_in(self.y, y)
    }

    /// Without the ends that no axis can have. They come from a file.
    fn sound(self) -> Self {
        Self {
            x: self.x.filter(|range| is_sound(*range)),
            y: self.y.filter(|range| is_sound(*range)),
        }
    }
}

/// These ends with this many times as much between them. `around` stays where it is. `all`
/// is where the points are, which sets how close and how far it goes.
pub fn zoomed([low, high]: Range, by: f64, around: f64, all: Range) -> Range {
    let (apart, whole) = (high - low, all[1] - all[0]);
    // Ends that somebody typed may be beyond these. Zooming does not jump then.
    let least = (CLOSEST * whole).min(apart);
    let most = (FURTHEST * whole).max(apart);
    let by = (by * apart).clamp(least, most) / apart;
    let ends = [low, high].map(|end| around + by * (end - around));
    tidy(ends).unwrap_or([low, high])
}

/// These ends moved by a part of what is between them. Some of the points stay in view,
/// unless they were out of it before.
pub fn moved([low, high]: Range, by: f64, all: Range) -> Range {
    let apart = high - low;
    let kept = KEPT_IN_VIEW * apart.min(all[1] - all[0]);
    let least = (all[0] - apart + kept).min(low);
    let most = (all[1] - kept).max(low);
    let to = (low + by * apart).clamp(least, most);
    tidy([to, to + apart]).unwrap_or([low, high])
}

/// Without digits that nobody can see, as the ends stand in boxes and in the file.
fn tidy([low, high]: Range) -> Option<Range> {
    let places = (4.0 - (high - low).log10().floor()).clamp(0.0, 17.0) as usize;
    let end = |end: f64| format!("{end:.places$}").parse().unwrap_or(end);
    Some([end(low), end(high)]).filter(|range| is_sound(*range))
}

/// The end of an axis as it was typed, or what to type instead. The unit is that of the axis,
/// so one behind the number would be passed over.
pub fn read_end(text: &str) -> Result<f64, String> {
    let text = typed(text.trim())?.replace('−', "-");
    if is_ambiguous(text.trim_start_matches('-')) {
        let (without, point) = (text.replace(',', ""), text.replace(',', "."));
        return Err(format!(
            "{text} could mean {without} or {point}. Type the one you mean."
        ));
    }
    let end: Option<f64> = text.replace(',', ".").parse().ok();
    let end = end.filter(|end| end.abs() <= LARGEST);
    end.ok_or_else(|| written("Type a number without a unit, such as 1.5."))
}

/// The name that a graph of the main window has its limits under.
pub(super) fn name(kind: Kind, way: Way) -> &'static str {
    quantity(kind, way).symbol()
}

/// Every graph of the main window.
pub(super) fn graphs() -> impl Iterator<Item = (Kind, Way)> {
    let kinds = Kind::ALL.into_iter();
    kinds.flat_map(|kind| kind.ways().iter().map(move |way| (kind, *way)))
}

/// What all the numbers on the graphs depend on, besides the points themselves.
struct Measure {
    zero: Zero,
    time_scale: f64,
    calibration: Calibration,
}

impl Measure {
    fn of(project: &Project) -> Self {
        Self {
            zero: project.zero(),
            time_scale: project.time_scale(),
            calibration: project.calibration.clone(),
        }
    }

    /// The same place on an axis for a length once `self` has become `now`. None if lengths
    /// are measured in another way than before.
    fn length_in(&self, now: &Self, place: f64) -> Option<f64> {
        let new = &now.calibration;
        // Where zero is and which way the axes point makes nothing longer.
        let old = Calibration {
            origin: new.origin,
            angle: new.angle,
            ..self.calibration.clone()
        };
        if old == *new {
            return Some(place);
        }
        let from = Unit::from_symbol(&old.unit)?;
        let into = Unit::from_symbol(&new.unit)?;
        let turned = Calibration {
            scale: Some(told_in(old.scale?, from, into)?),
            unit: new.unit.clone(),
            ..old
        };
        (turned == *new).then(|| from.turn_any(place, into))?
    }
}

/// What the limits of a graph are once the numbers have changed. Those that would show
/// another part of the motion are dropped.
fn kept_up(limits: Limits, (kind, way): (Kind, Way), old: &Measure, now: &Measure) -> Limits {
    let Limits { mut x, mut y } = limits.sound();
    let is_same_speed = old.time_scale == now.time_scale;
    let later = (now.zero.time - old.zero.time) * now.time_scale;
    if !is_same_speed {
        x = None;
    } else if later != 0.0 {
        x = x.and_then(|ends| tidy(ends.map(|end| end - later)));
    }
    y = y.and_then(|[low, high]| {
        let ends = [old.length_in(now, low)?, old.length_in(now, high)?];
        if ends == [low, high] {
            Some(ends)
        } else {
            tidy(ends)
        }
    });
    let is_moved = kind == Kind::Position && old.zero.place != now.zero.place;
    let is_turned = way != Way::Overall && old.calibration.angle != now.calibration.angle;
    if is_moved || is_turned || (kind != Kind::Position && !is_same_speed) {
        y = None;
    }
    Limits { x, y }
}

/// This change to a project, after which its limits still are around the same part of the
/// motion, or gone. Every change that a graph depends on goes through here.
pub(super) fn keeping_up(change: impl FnOnce(&mut Project)) -> impl FnOnce(&mut Project) {
    |project| {
        let old = (project.tools.contains_key(KEY)).then(|| Measure::of(project));
        change(project);
        let Some(old) = old else {
            return;
        };
        let now = Measure::of(project);
        let is_same = old.zero == now.zero
            && old.time_scale == now.time_scale
            && old.calibration == now.calibration;
        let Some(kept) = (!is_same).then(|| project.part::<Kept>(KEY).ok()).flatten() else {
            return;
        };
        // Nobody knows here what a graph of another name shows, so it shows everything.
        let graphs = graphs().filter_map(|graph| {
            let name = name(graph.0, graph.1);
            let limits = kept_up(*kept.get(name)?, graph, &old, &now);
            (!limits.is_none()).then(|| (name.to_owned(), limits))
        });
        let kept: Kept = graphs.collect();
        // There is always room for less, and the graph says how many points are in view.
        let _ = project.set_part(KEY, &kept);
    }
}

/// Take all limits out of a project.
pub(super) fn forget(project: &mut Project) {
    project.tools.remove(KEY);
}

/// Give all these graphs the same times.
pub(super) fn share_times(project: &mut Project, graphs: &[&str], x: Option<Range>) {
    // Those of a newer version stay as they are, and nothing is limited then.
    let Ok(mut kept) = project.part::<Kept>(KEY) else {
        return;
    };
    share(&mut kept, graphs, x);
    // There was room for as much before, or the graphs show all points.
    let _ = project.set_part(KEY, &kept);
}

fn share(kept: &mut Kept, graphs: &[&str], x: Option<Range>) {
    for graph in graphs {
        let limits = Limits {
            x,
            ..kept.get(*graph).copied().unwrap_or_default()
        };
        if limits.is_none() {
            kept.remove(*graph);
        } else {
            kept.insert((*graph).into(), limits);
        }
    }
}

/// Whether two projects differ in nothing but the limits, and whether other tools keep
/// something else.
pub(super) fn differences(before: &Project, now: &Project) -> (bool, bool) {
    let others = |project: &Project| {
        let mut tools = project.tools.clone();
        tools.remove(KEY);
        tools
    };
    let is_other_tool = others(before) != others(now);
    let rest = Project {
        tools: now.tools.clone(),
        ..before.clone()
    };
    let is_only_limits = !is_other_tool && before.tools != now.tools && rest == *now;
    (is_only_limits, is_other_tool)
}

impl Session {
    /// Call this after every change.
    pub(super) fn read_limits(&mut self) {
        let of = Some(self.history.revision());
        if self.limits.of != of {
            let kept = self.project().part::<Kept>(KEY);
            let kept = kept.map(|kept| {
                let kept = kept.into_iter();
                kept.map(|(name, limits)| (name, limits.sound())).collect()
            });
            self.limits = Read { of, kept };
        }
    }

    /// The limits of the graph on show.
    pub fn limits(&self) -> Limits {
        self.limits_of(self.graph_name())
    }

    /// The limits of the graph with this name. While points arrive there are none, so that
    /// every one of them is seen to come.
    pub fn limits_of(&self, graph: &str) -> Limits {
        match self.is_settled() {
            true => self.kept_of(graph),
            false => Limits::default(),
        }
    }

    /// The same, also while they are not used.
    fn kept_of(&self, graph: &str) -> Limits {
        let kept = self.limits.kept.as_ref().ok();
        let of = |graph: &str| {
            let limits = kept.and_then(|kept| kept.get(graph));
            limits.copied().unwrap_or_default()
        };
        // Those under one another have the same times, whatever a file says.
        let first = self.beside(graph).first().copied();
        Limits {
            x: of(first.unwrap_or(graph)).x,
            y: of(graph).y,
        }
    }

    /// The times of the graph on show that are kept, also while points arrive.
    pub(super) fn kept_times(&self) -> Option<Range> {
        self.kept_of(self.graph_name()).x
    }

    /// The name of the graph on show, for its limits.
    pub fn graph_name(&self) -> &'static str {
        name(self.kind(), self.way())
    }

    /// Why no limits can be set now, if so.
    pub fn why_no_limits(&self) -> Option<&str> {
        match &self.limits.kept {
            Err(why) => Some(why),
            Ok(_) => (!self.is_settled()).then_some(WAIT),
        }
    }

    /// Set the limits of the graph with this name, as one step to undo.
    pub fn set_limits(&mut self, graph: &str, limits: Limits) -> Result<(), String> {
        self.settle();
        let done = self.zoom(graph, limits);
        self.settle();
        done
    }

    /// The same while the graph is zoomed or moved. Everything up to [`Self::settle`] is
    /// one step to undo.
    pub fn zoom(&mut self, graph: &str, limits: Limits) -> Result<(), String> {
        if let Some(why) = self.why_no_limits() {
            return Err(why.into());
        }
        if limits != limits.sound() {
            return Err("The graph cannot be drawn with these limits.".into());
        }
        if limits == self.limits_of(graph) {
            return Ok(());
        }
        let mut kept: Kept = self.project().part(KEY)?;
        if limits.is_none() {
            kept.remove(graph);
        } else {
            kept.insert(graph.into(), limits);
        }
        share(&mut kept, &self.beside(graph), limits.x);
        let mut done = Ok(());
        self.history
            .adjust_look(LABEL, |project| done = project.set_part(KEY, &kept));
        self.work();
        done
    }

    /// Show the graph whose limits undo or redo has changed. Nobody would see it otherwise.
    pub(super) fn turn_to_limits(&mut self, before: &Project) {
        if self.has_stack() {
            // It was one of these.
            return;
        }
        let (Ok(old), Ok(new)) = (before.part::<Kept>(KEY), self.project().part::<Kept>(KEY))
        else {
            return;
        };
        let differs = |(kind, way): &(Kind, Way)| {
            let name = name(*kind, *way);
            old.get(name) != new.get(name)
        };
        let is_here = differs(&(self.kind(), self.way()));
        let Some((kind, way)) = graphs().find(differs).filter(|_| !is_here) else {
            return;
        };
        // A curve is only on the graphs of its own direction.
        let fit = self.object().fit;
        if way.axis().is_none() || fit.is_none_or(|fit| Some(fit.axis) == way.axis()) {
            self.chosen = Some((kind, way));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Range = [0.0, 1.0];

    #[test]
    fn zooming_keeps_its_place_and_has_an_end_both_ways() {
        assert_eq!(zoomed(ALL, 0.5, 0.25, ALL), [0.125, 0.625]);
        let (mut near, mut far) = (ALL, ALL);
        for _ in 0..200 {
            near = zoomed(near, 0.5, 0.3, ALL);
            far = zoomed(far, 2.0, 0.3, ALL);
        }
        assert!((near[1] - near[0] - CLOSEST).abs() < 1e-6, "{near:?}");
        assert!(near[0] < 0.3 && 0.3 < near[1], "{near:?}");
        assert!((far[1] - far[0] - FURTHEST).abs() < 1e-3, "{far:?}");
        // From beyond those ends it only comes back.
        assert_eq!(zoomed([0.0, 100.0], 2.0, 0.0, ALL), [0.0, 100.0]);
        assert_eq!(zoomed([0.0, 100.0], 0.5, 0.0, ALL), [0.0, 50.0]);
    }

    #[test]
    fn a_graph_cannot_be_pushed_out_of_sight() {
        assert_eq!(moved([0.2, 0.4], 0.5, ALL), [0.3, 0.5]);
        assert_eq!(moved([0.2, 0.4], 50.0, ALL), [0.98, 1.18]);
        assert_eq!(moved([0.2, 0.4], -50.0, ALL), [-0.18, 0.02]);
        // Where somebody has put it by hand it stays, or comes back.
        assert_eq!(moved([5.0, 6.0], 1.0, ALL), [5.0, 6.0]);
        assert_eq!(moved([5.0, 6.0], -1.0, ALL), [4.0, 5.0]);
    }

    /// Every point at one time or one value, or numbers of any size.
    #[test]
    fn no_numbers_lead_to_limits_that_cannot_be_drawn() {
        let extremes = [0.0, 1e-11, -3.0, 1e9, -1e15, 1e15, 1e-300];
        for low in extremes {
            for apart in [1e-11, 1e-3, 7.0, 1e15] {
                let ends = [low, low + apart];
                for all in [[0.0, 0.0], ALL, [low, low], [-1e15, 1e15]] {
                    for by in [1e-9, 0.7, 1.3, 1e9] {
                        for after in [zoomed(ends, by, low, all), moved(ends, by, all)] {
                            let is_kept = after == ends;
                            assert!(is_kept || is_sound(after), "{ends:?} {by} {all:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn ends_are_read_as_people_type_them() {
        for (typed, end) in [
            ("1.5", 1.5),
            (" 0,25 ", 0.25),
            ("−2", -2.0),
            ("1e-3", 0.001),
            ("+4", 4.0),
        ] {
            assert_eq!(read_end(typed), Ok(end), "{typed}");
        }
        for typed in [
            "", "-", "2 m", "NaN", "inf", "1e16", "1,234", "-1,234", "1.2.3",
        ] {
            assert!(read_end(typed).is_err(), "{typed}");
        }
    }

    #[test]
    fn only_ends_that_can_be_drawn_are_sound() {
        for ends in [[0.0, 1.0], [-1e15, 1e15], [1e9, 1e9 + 10.0]] {
            assert!(is_sound(ends), "{ends:?}");
        }
        for ends in [
            [1.0, 1.0],
            [1.0, 0.0],
            [f64::NAN, 1.0],
            [0.0, f64::NAN],
            [f64::NEG_INFINITY, 0.0],
            [0.0, 1e16],
            [1e9, 1e9 + 1e-3],
        ] {
            assert!(!is_sound(ends), "{ends:?}");
        }
    }
}
