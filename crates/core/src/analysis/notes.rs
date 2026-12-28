//! What the user should know before trusting the numbers.

use super::runs::{ENOUGH, Point, Used, in_hundredths, is_wanted};
use super::{Analysis, Quantity, Row, camera, repeats};
use crate::calibration::Scale;
use crate::measure::Ruler;
use crate::notation::written;
use crate::project::{Bounce, Project, TrackedObject, is_inside, quoted};
use crate::table::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Growth of the object that is worth a warning.
const RESIZED: f64 = 1.1;

/// A followed object with a smaller radius than this, in pixels, is worth a warning. In made-up
/// falls of balls below it, 3 clips in 4 had a place more than half a radius off, and so had all
/// those where the true `g` was outside its ±.
const SMALL: f64 = 8.0;

/// Error of the scale that is worth a warning.
const LOOSE: f64 = 0.01;

/// Bounces to name one by one.
const TOLD: usize = 5;

pub(super) const NONE_IN_STRETCH: &str =
    "The stretch chosen for the curve has no points in use, so all points in use are fitted.";

/// The uncertainty takes the shutter to be open for half the time between pictures.
pub(super) const STREAK: &str = "In some pictures used for the curve, the object moved more \
    than twice its own width since the picture before. If it is a long streak there, the ± may \
    be too small. Check that each circle is on the middle of the streak. Filming closer, or \
    with more light, helps.";

pub(super) fn notes(
    project: &Project,
    object: &TrackedObject,
    used: &Used,
    rows: &[Row],
) -> Vec<(Weight, String)> {
    if object.marks.is_empty() {
        return Vec::new();
    }
    // The most serious first, as there may be room to show only one. Those with `true` say
    // that the points or their uncertainties cannot be trusted as they are.
    let all = [
        (true, project.distance_doubt()),
        (true, unscaled(project)),
        (true, unknown_rate(project)),
        (true, repeats::note(&used.points)),
        (true, small(used)),
        (true, resized(project, used)),
        (true, loose_scale(project)),
        (true, loose_correction(project, used)),
        (true, project.calibration.about_marks()),
        (true, project.calibration.about_edge().map(Into::into)),
        (true, beyond_marks(project, used)),
        (true, misplaced(used)),
        (true, few_clicks(rows)),
        (false, lost_at_end(project, object, rows)),
        (false, gaps(project, object, rows)),
        (true, restarted(rows, project.calibration.click_error())),
        (false, zero_elsewhere(project, object, rows)),
        (false, left_out(object)),
        (false, without_speed(rows)),
    ];
    let all = all.into_iter().enumerate();
    let told =
        all.filter_map(|(place, (is_serious, note))| Some((Weight { is_serious, place }, note?)));
    told.collect()
}

/// How much a note matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Weight {
    /// Whether it says that the points or their ± cannot be trusted as they are.
    pub is_serious: bool,
    /// Its place among all that there could be, the most serious first.
    pub place: usize,
}

impl Analysis {
    /// Those of [`Analysis::notes`] that matter for a graph of this quantity.
    pub(crate) fn notes_on(&self, quantity: Quantity) -> impl Iterator<Item = (Weight, &str)> {
        let is_place = matches!(quantity, Quantity::X | Quantity::Y);
        let no_speed = without_speed(&self.rows).filter(|_| is_place);
        let notes = self.notes.iter().map(String::as_str);
        let notes = self.weights.iter().copied().zip(notes);
        notes.filter(move |(_, note)| no_speed.as_deref() != Some(*note))
    }
}

/// How near the filming speed comes to that of the clip when they are the same. The clip has
/// the mean of its frames, and the nearest that differ are 24 and 25.
const SAME: f64 = 0.99;
const SLOWER: &str = "The filming speed is slower than the clip plays. That is right for a \
    time-lapse, but not for slow motion.";

/// Phones film up to 960 frames a second, and a few up to 1920.
const FASTEST: f64 = 2000.0;
const FASTER: &str =
    "The filming speed is faster than most cameras can film. Check that it is right.";

impl Project {
    /// What to say of a filming speed that is more likely a slip than meant. It is used all
    /// the same, for every time and all that comes from one.
    pub fn speed_doubt(&self) -> Option<&'static str> {
        let speed = self.filmed_at?;
        // A time between pictures can be anything.
        if self.pictures.is_some() {
            return None;
        }
        if speed < SAME * self.clip.rate {
            Some(SLOWER)
        } else {
            (speed > FASTEST).then_some(FASTER)
        }
    }

    /// Those of [`Analysis::notes`](super::Analysis::notes) that are about the scale or the
    /// video, and so the same for every object.
    pub fn notes_for_all(&self) -> Vec<String> {
        [
            self.distance_doubt(),
            unscaled(self),
            unknown_rate(self),
            loose_scale(self),
            self.calibration.about_marks(),
            self.calibration.about_edge().map(Into::into),
        ]
        .into_iter()
        .flatten()
        .chain(camera::notes_for_all(self))
        .collect()
    }
}

/// `1 frame` or `2 frames`.
pub(super) fn counted(n: usize, thing: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {thing}{s}")
}

fn unscaled(project: &Project) -> Option<String> {
    let scaled = project.calibration.scale.is_some();
    (!scaled).then(|| "No scale is set, so lengths are in pixels.".into())
}

fn unknown_rate(project: &Project) -> Option<String> {
    let ignored =
        project.filmed_at.is_some() && project.clip.rate <= 0.0 && project.pictures.is_none();
    ignored.then(|| {
        "This video does not say how fast it plays, so the rate it was filmed at was not used."
            .into()
    })
}

fn small(used: &Used) -> Option<String> {
    let is_small = |p: &Point| p.mark.run.is_some() && p.mark.radius < SMALL;
    used.points.iter().any(is_small).then(|| {
        "This object is small in the picture, so it may have been followed to the wrong place. \
         Check every place before you trust its ±."
            .into()
    })
}

fn misplaced(used: &Used) -> Option<String> {
    (used.misplaced > 0).then(|| {
        let points = counted(used.misplaced, "point");
        format!("{points} could not be placed on the axes, so they are not used. Check the scale.")
    })
}

fn left_out(object: &TrackedObject) -> Option<String> {
    let marks = &object.marks;
    let n = object
        .left_out
        .iter()
        .filter(|f| marks.contains_key(f))
        .count();
    (n > 0).then(|| format!("You left out {}.", counted(n, "point")))
}

/// Why the table does not start from nothing, if the user did not choose that.
fn zero_elsewhere(project: &Project, object: &TrackedObject, rows: &[Row]) -> Option<String> {
    let (owner, frame, first) = project.first_mark()?;
    let start = rows.first()?.frame;
    let is_there = start == frame && object.marks[&start].pixel == first.pixel;
    let time = project.time_origin.is_none() && start != frame;
    let place = project.calibration.origin.is_none() && !is_there;
    let what = match (time, place) {
        (true, true) => "Time and place count",
        (true, false) => "Time counts",
        (false, true) => "Place counts",
        (false, false) => return None,
    };
    Some(if owner == object {
        format!("{what} from the first point, in frame {frame}, though you left it out.")
    } else {
        let name = quoted(&owner.name);
        format!("{what} from the first mark of another object, {name}, in frame {frame}.")
    })
}

fn gaps(project: &Project, object: &TrackedObject, rows: &[Row]) -> Option<String> {
    let missing: usize = rows
        .windows(2)
        .map(|pair| missing_between(project, object, pair[0], pair[1]))
        .sum();
    (missing > 0).then(|| {
        let (frames, have) = (
            counted(missing, "frame"),
            if missing == 1 { "has" } else { "have" },
        );
        format!("{frames} between the first and last point {have} no position.")
    })
}

/// Frames between two neighbouring points where the object should have been found.
/// Tracking looks in every frame, but nobody marks every frame by hand.
fn missing_between(project: &Project, object: &TrackedObject, a: Row, b: Row) -> usize {
    let between = a.frame + 1..b.frame;
    let wanted = |frame: &&usize| project.range.is_none_or(|range| range.uses(**frame));
    if a.by_hand && b.by_hand {
        0
    } else if a.by_hand || b.by_hand {
        let missed = object.missed.range(between);
        missed.filter(|f| is_wanted(project, object, **f)).count()
    } else {
        let step = project.range.map_or(1, |range| range.step.get());
        let left_out = object.left_out.range(between).filter(wanted).count();
        // Counted without stepping through them, as the numbers come from a file.
        ((b.frame - a.frame) / step).saturating_sub(1 + left_out)
    }
}

fn lost_at_end(project: &Project, object: &TrackedObject, rows: &[Row]) -> Option<String> {
    let after = rows.last().map_or(0, |row| row.frame);
    let lost = object
        .missed
        .range(after..)
        .filter(|f| !object.marks.contains_key(f) && is_wanted(project, object, **f));
    let n = lost.count();
    (n > 0).then(|| {
        format!(
            "The object was not found in the last {} searched, after frame {after}.",
            counted(n, "frame")
        )
    })
}

fn restarted(rows: &[Row], click: f64) -> Option<String> {
    let runs: BTreeSet<u32> = rows.iter().filter_map(|row| row.run).collect();
    let often = match runs.len() {
        0 | 1 => return None,
        2 => "once".into(),
        n => counted(n - 1, "time"),
    };
    Some(format!(
        "The object was clicked again {often}. Positions can jump there, and assume an \
         error of {} px for each click. Speeds, accelerations and the shape of a curve leave that \
         jump out. The place that a curve starts from can still have the error of a click.",
        written(&in_hundredths(click).to_string())
    ))
}

/// One or two beside tracking get no speed, and to ask for more would be poor advice.
fn few_clicks(rows: &[Row]) -> Option<String> {
    let mut errors: Vec<f64> = rows.iter().filter_map(|row| row.assumed).collect();
    if errors.len() < rows.len().min(3) {
        return None;
    }
    errors.sort_by(f64::total_cmp);
    let (least, most) = (errors.first()?, errors.last()?);
    let up_to = if least < most { "up to " } else { "" };
    let most = written(&most.to_string());
    Some(format!(
        "Too few marks to judge your clicking, so positions, speeds and accelerations assume \
         {up_to}{most} px. Mark at least {ENOUGH} frames by hand."
    ))
}

fn without_speed(rows: &[Row]) -> Option<String> {
    // Those between the sides of a bounce have none however many there are.
    let sides = rows.iter().filter(|row| !is_inside(row.part));
    let n = sides.filter(|row| row.state.velocity.is_none()).count();
    let is_parted = rows.iter().any(|row| row.part > 0);
    let one_side = if is_parted {
        " on one side of a bounce"
    } else {
        ""
    };
    (n > 0).then(|| {
        format!(
            "{} no speed or acceleration. That takes 3 followed from the same click, or 3 \
             placed by hand{one_side}, though it takes {ENOUGH} to judge your clicking.",
            if n == 1 {
                "1 point has".into()
            } else {
                format!("{n} points have")
            }
        )
    })
}

/// Each click judges the size afresh, so sizes are only compared within a run. What a tilted
/// camera or the lens makes of them is no news once it is corrected.
fn resized(project: &Project, used: &Used) -> Option<String> {
    let mapping = project.mapping().ok()?;
    let mut sizes: BTreeMap<u32, (f64, f64)> = BTreeMap::new();
    for point in &used.points {
        if let Some(run) = point.run {
            let r = point.mark.radius * mapping.evens(point.mark.pixel);
            let (small, big) = sizes.entry(run).or_insert((r, r));
            (*small, *big) = (small.min(r), big.max(r));
        }
    }
    let most = sizes
        .values()
        .map(|(small, big)| big / small)
        .fold(1.0, f64::max);
    (most > RESIZED && most.is_finite()).then(|| {
        format!(
            "The object looked {:.0} % bigger in some frames than in others. Check whether it \
             moved towards or away from the camera. A lens can also cause this near the edges of \
             the picture.",
            100.0 * (most - 1.0)
        )
    })
}

fn loose_scale(project: &Project) -> Option<String> {
    let calibration = &project.calibration;
    let along_marks = calibration.along_marks_uncertainty();
    let is_marked = along_marks.is_some();
    let error = along_marks.or_else(|| calibration.scale_uncertainty())?;
    let percent = written(&format!("{:.1}", 196.0 * error));
    (error > LOOSE).then(|| {
        if is_marked {
            format!(
                "The scale could be out by {percent} % in part of the picture, judging by the \
                 marks on the ruler. Keep the camera as square to it as you can, and mark more of \
                 it."
            )
        } else {
            format!(
                "The scale is short in the picture, so every length could be out by \
                 {percent} %. Use something longer if you can."
            )
        }
    })
}

/// The error of such a correction grows quickly away from what was placed, so what matters is
/// where the object went.
fn loose_correction(project: &Project, used: &Used) -> Option<String> {
    let calibration = &project.calibration;
    let (by, advice) = match calibration.scale {
        Some(Scale::Rectangle { .. }) => (
            "corners of the rectangle",
            "Use a larger rectangle that reaches around the motion if you can.",
        ),
        _ if !calibration.edge.is_empty() => (
            "scale and the straight edge",
            "Use a longer scale, and more points along a longer edge, if you can.",
        ),
        _ => return None,
    };
    let ruler = Ruler::new(project).ok()?;
    let places = used.points.iter().map(|point| point.mark.pixel);
    let errors = places.map(|at| ruler.scale_error_at(at).unwrap_or(f64::INFINITY));
    let error = errors.fold(0.0, f64::max);
    let far = if error.is_finite() {
        written(&format!("by {:.1} %", 196.0 * error))
    } else {
        "by any amount".into()
    };
    (error > LOOSE).then(|| {
        format!("Lengths could be out {far} in part of the motion, judging by the {by}. {advice}")
    })
}

fn beyond_marks(project: &Project, used: &Used) -> Option<String> {
    let mut places = used.points.iter().map(|point| point.mark.pixel);
    project
        .calibration
        .beyond_marks(&mut places)
        .map(Into::into)
}

/// So that whoever gets a table or a picture knows how its speeds were worked out.
pub(super) fn bounced(marked: &[Bounce]) -> Option<String> {
    let bounces: Vec<String> = marked
        .iter()
        .take(TOLD)
        .map(|bounce| format!("{} and {}", bounce.before, bounce.after))
        .collect();
    let more = match marked.len().saturating_sub(TOLD) {
        0 => String::new(),
        more => format!(" and in {more} more places"),
    };
    (!bounces.is_empty()).then(|| {
        format!(
            "A bounce or knock is marked between frames {}{more}. Each side of it was worked out \
             separately.",
            bounces.join(", ")
        )
    })
}

/// What a curve leaves out if a bounce is marked among its points.
pub(super) fn one_side(from: usize, to: usize) -> String {
    format!(
        "A bounce is marked among these points, and no curve goes across one. This curve uses only \
         frames {from} to {to}, the part with the most points."
    )
}

/// `run` has at least one row, all placed by one click or each by its own.
pub(super) fn off_the_curve(run: &[Row], size: Value, unit: &str) -> String {
    let (first, last) = (&run[0], &run[run.len() - 1]);
    let which = if run.len() == 1 {
        format!("The point in frame {} lies", first.frame)
    } else {
        let kind = if run.iter().all(|row| row.by_hand) {
            "points placed by hand"
        } else if first.run.is_none() {
            "separate points"
        } else {
            "points"
        };
        let (from, to) = (first.frame, last.frame);
        format!("The {kind} from frame {from} to {to} lie")
    };
    let comma = if size.is_not_known() { "," } else { "" };
    let size = size.told(unit);
    format!(
        "{which} {size}{comma} off the curve, more than small errors in clicking would cause. \
         Try another curve, or check that every click was on the same part of the object."
    )
}
