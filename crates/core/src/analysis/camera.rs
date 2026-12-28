//! A clip whose camera moved.
//!
//! Every mark, the length and the axes are taken back to one frame, as [`crate::steady`] works
//! it out from things that stand still. What comes of that is a project as from a camera that
//! stood still, and all the rest is worked out from it as always.
//!
//! The error of the camera's motion in one frame goes into that of each mark there. What all
//! frames share, such as where the fixed points are, moves many places together. So the whole
//! motion is worked out again with it out one way and the other, as [`Marked`] does for the
//! corners of a rectangle.

use super::marked::Marked;
use super::notes::{Weight, counted};
use super::{Analysis, runs};
use crate::calibration::{Calibration, CalibrationError, Scale};
use crate::geom::{Cov2, Point};
use crate::project::{CameraMoves, Mark, Project, TrackedObject};
use crate::steady::{LEAST, Seen, Slip, Steady, TO_NAME_ONE, Unknown};
use crate::table::Tilt;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

/// What all frames share is left out where it moves no place by this part of a click.
const NOTHING: f64 = 0.02;

/// A click on an object that looks this much larger in the chosen frame has more error there.
const LARGER: f64 = 1.02;

/// Something that is out for many marks together.
enum Doubt {
    Camera(Slip),
    /// The click that a run was followed from, by this much more than any click is.
    Click {
        run: u32,
        by: Point,
    },
}

impl Project {
    /// How the camera moved, if its motion is to be taken out.
    pub fn steady(&self) -> Result<Option<Arc<Steady>>, CalibrationError> {
        self.moving_camera()
            .map(|camera| found(self, camera))
            .transpose()
    }
}

/// What the motion of a camera is worked out from.
#[derive(PartialEq)]
struct Asked {
    camera: CameraMoves,
    calibration: Calibration,
    size: (usize, usize),
}

type Answer = Result<Arc<Steady>, CalibrationError>;

thread_local! {
    /// The last one. Every object of a project asks for the same, and so do its notes.
    static LAST: RefCell<Option<(Asked, Answer)>> =
        const { RefCell::new(None) };
}

fn found(project: &Project, camera: &CameraMoves) -> Answer {
    let size = (project.clip.width, project.clip.height);
    let known = LAST.with_borrow(|last| {
        let (asked, found) = last.as_ref()?;
        let is_same = asked.size == size
            && asked.calibration == project.calibration
            && asked.camera == *camera;
        is_same.then(|| found.clone())
    });
    known.unwrap_or_else(|| {
        let found = work_out(project, camera).map(Arc::new);
        let asked = Asked {
            camera: camera.clone(),
            calibration: project.calibration.clone(),
            size,
        };
        LAST.set(Some((asked, found.clone())));
        found
    })
}

fn work_out(project: &Project, camera: &CameraMoves) -> Result<Steady, CalibrationError> {
    let calibration = &project.calibration;
    if calibration.lens.bulge != 0.0 || !calibration.marks_between.is_empty() {
        return Err(CalibrationError::CameraAndLens);
    }
    if camera.points.len() < LEAST {
        return Err(CalibrationError::FewFixedPoints);
    }
    let seen = |(frame, mark): (&usize, &Mark)| Seen {
        frame: *frame,
        pixel: mark.pixel,
        cov: mark.cov,
        run: mark.run,
    };
    let points = camera.points.iter();
    let points: Vec<Vec<Seen>> = points
        .map(|point| point.marks.iter().map(seen).collect())
        .collect();
    let size = (project.clip.width, project.clip.height);
    Steady::new(size, &points, camera.frame, calibration.click_error()).map_err(|why| match why {
        Unknown::NotInFrame => CalibrationError::FixedPointsUnseen(camera.frame),
        Unknown::NoFit => CalibrationError::NoCameraMotion,
        Unknown::TooMany => CalibrationError::ManyFixedClicks,
    })
}

/// The motion of an object as from a camera that stands still.
pub(super) fn analyse(
    project: &Project,
    camera: &CameraMoves,
    object: &TrackedObject,
) -> Result<Analysis, CalibrationError> {
    let steady = found(project, camera)?;
    let back = Back {
        project,
        camera,
        steady: &steady,
        doubt: None,
    };
    let objects = project.objects.iter().map(|object| back.object(object));
    let (still, moved) = (back.project(objects.collect())?, back.object(object));
    let mut analysis = still.analyse(&moved)?;

    let placed = match project.calibration.scale {
        Some(Scale::Rectangle { .. }) => "corners of the rectangle and the fixed points",
        Some(Scale::Line { .. }) => "scale and the fixed points",
        None => "fixed points",
    };
    let mut marked = Marked::with(&still, &moved, placed)?;
    let by = marked.step();
    // Of the other objects, only the mark that is zero matters to this one.
    let zero = project.zero_mark(Some(&steady));
    let zero = zero.map(|(owner, frame, mark)| TrackedObject {
        marks: [(frame, *mark)].into(),
        ..TrackedObject::new(&owner.name)
    });
    for doubt in doubts(project, camera, &steady, object) {
        let out = |by: f64| -> Result<Analysis, CalibrationError> {
            let back = Back {
                doubt: Some((&doubt, by)),
                ..back
            };
            let still = back.project(zero.iter().map(|zero| back.object(zero)).collect())?;
            let mapping = still.mapping()?;
            Ok(Marked::motion(&still, &back.object(object), &mapping))
        };
        marked.add([out(by)?, out(-by)?]);
    }
    analysis.marked = marked;
    // Without a length and any doubt that matters, there is none of the scale either.
    let is_exact = analysis.marked.is_empty() && project.calibration.scale.is_none();
    analysis.scale_error = if is_exact { 0.0 } else { f64::INFINITY };
    analysis.tilt = Tilt::Steadied {
        is_level: matches!(project.calibration.scale, Some(Scale::Rectangle { .. })),
    };
    if !analysis.not_covered.is_empty() {
        analysis.not_covered += " Nor does it cover a camera that was carried along.";
    }
    tell(&mut analysis, project, camera, &steady, object);
    Ok(analysis)
}

/// Takes a project back to the chosen frame, perhaps with something out by some of its
/// standard errors.
#[derive(Clone, Copy)]
struct Back<'a> {
    project: &'a Project,
    camera: &'a CameraMoves,
    steady: &'a Steady,
    doubt: Option<(&'a Doubt, f64)>,
}

impl Back<'_> {
    fn place(&self, frame: usize, pixel: Point) -> Option<Point> {
        match self.doubt {
            Some((Doubt::Camera(slip), by)) => self.steady.place_if(frame, pixel, slip, by),
            _ => Some(self.steady.place(frame, pixel, Cov2::default())?.pixel),
        }
    }

    fn project(&self, objects: Vec<TrackedObject>) -> Result<Project, CalibrationError> {
        let mut calibration = self.project.calibration.clone();
        let axes_in = self
            .camera
            .axes_in
            .filter(|frame| *frame != self.camera.frame);
        if let Some(frame) = axes_in {
            let unseen = CalibrationError::AxesUnseen(frame);
            let from = calibration.origin.unwrap_or(calibration.lens.centre);
            let at = self.place(frame, from).ok_or(unseen)?;
            calibration.origin = calibration.origin.map(|_| at);
            // With a rectangle, the angle counts from its bottom side and not from the picture.
            if !calibration.has_rectangle() {
                let (sin, cos) = calibration.angle.sin_cos();
                // Angles go anticlockwise and the picture's y goes down.
                let along = self.place(frame, from + Point::new(cos, -sin));
                let way = along.ok_or(unseen)? - at;
                calibration.angle = (-way.y).atan2(way.x);
            }
        }
        Ok(Project {
            pictures: self.project.pictures.clone(),
            clip: self.project.clip.clone(),
            filmed_at: self.project.filmed_at,
            range: self.project.range,
            time_origin: self.project.time_origin,
            calibration,
            window: self.project.window,
            objects,
            camera: None,
            notes: self.project.notes.clone(),
            tools: self.project.tools.clone(),
        })
    }

    /// Marks in frames where the camera's motion is not known are gone, as no place there means
    /// anything.
    fn object(&self, object: &TrackedObject) -> TrackedObject {
        let click = self.project.calibration.click_error();
        // The latest error in each run, going backwards.
        let mut following: BTreeMap<u32, Cov2> = BTreeMap::new();
        let back = |(frame, mark): (&usize, &Mark)| {
            let own = match mark.run {
                // The clicked place is no better than the next, and tracking says nothing of it.
                Some(run) if mark.cov == Cov2::default() => {
                    following.get(&run).copied().unwrap_or(Cov2::default())
                }
                Some(run) => {
                    following.insert(run, mark.cov);
                    mark.cov
                }
                None => runs::own_error(mark, click),
            };
            let placed = self.steady.place(*frame, mark.pixel, own)?;
            let mut pixel = placed.pixel;
            match self.doubt {
                Some((Doubt::Camera(slip), by)) => {
                    pixel = self.steady.place_if(*frame, mark.pixel, slip, by)?;
                }
                Some((Doubt::Click { run, by: way }, by)) if mark.run == Some(*run) => {
                    pixel = pixel + *way * by;
                }
                _ => {}
            }
            let mark = Mark {
                pixel,
                cov: placed.cov,
                radius: mark.radius * placed.size,
                ..*mark
            };
            Some((*frame, mark))
        };
        TrackedObject {
            marks: object.marks.iter().rev().filter_map(back).collect(),
            ..object.clone()
        }
    }
}

/// What many marks share, apart from the scale.
fn doubts(
    project: &Project,
    camera: &CameraMoves,
    steady: &Steady,
    object: &TrackedObject,
) -> Vec<Doubt> {
    let click = project.calibration.click_error();
    let mut places: Vec<(usize, Point)> = object
        .marks
        .iter()
        .map(|(frame, mark)| (*frame, mark.pixel))
        .collect();
    if let Some((_, frame, mark)) = project.zero_mark(Some(steady)) {
        places.push((frame, mark.pixel));
    }
    if let (Some(frame), Some(origin)) = (camera.axes_in, project.calibration.origin) {
        places.push((frame, origin));
    }
    let slips = steady.slips(&places, camera.axes_in, NOTHING * click);

    // An object that is larger in the chosen frame than where it was clicked.
    let mut clicks: BTreeMap<u32, usize> = BTreeMap::new();
    for (frame, mark) in &object.marks {
        if let Some(run) = mark.run.filter(|_| mark.is_click()) {
            clicks.insert(run, *frame);
        }
    }
    let larger = clicks.into_iter().flat_map(|(run, frame)| {
        let size = steady.change(frame).map_or(1.0, |change| 1.0 / change.size);
        let more = click * (size * size - 1.0).max(0.0).sqrt();
        let ways = [Point::new(more, 0.0), Point::new(0.0, more)];
        let ways = ways.into_iter().filter(move |_| size > LARGER);
        ways.map(move |by| Doubt::Click { run, by })
    });
    slips.into_iter().map(Doubt::Camera).chain(larger).collect()
}

/// `1 thing` or `things 1 and 2`, counting from 1.
fn named(points: &[usize]) -> String {
    let numbers: Vec<String> = points.iter().map(|k| (k + 1).to_string()).collect();
    match numbers.as_slice() {
        [one] => format!("Fixed point {one}"),
        [most @ .., last] => format!("Fixed points {} and {last}", most.join(", ")),
        [] => String::new(),
    }
}

fn on_points(steady: &Steady) -> Vec<(bool, String)> {
    let mut told = Vec::new();
    if steady.disagree {
        let which = match steady.used {
            n if n < TO_NAME_ONE => " Mark a fourth, and the program can tell which one is off.",
            _ => "",
        };
        told.push((
            true,
            format!(
                "The fixed points do not move together. One of them may have moved, or the camera \
                 was carried along and they are not all as far away. Do not trust any place here, \
                 as the ± does not cover this.{which} Use points that are as far away as the \
                 motion, or film from one spot."
            ),
        ));
    }
    if !steady.stray.is_empty() {
        let (do_not, was) = match steady.stray.len() {
            1 => ("does", "it was"),
            _ => ("do", "they were"),
        };
        told.push((
            true,
            format!(
                "{} {do_not} not move with the others, so {was} not used. Check that it is on \
                 something that stands still. If the camera was carried along, use only points \
                 that are as far away as the motion.",
                named(&steady.stray)
            ),
        ));
    }
    if steady.used == LEAST {
        told.push((
            false,
            "With only two fixed points, nothing shows if one of them moved. Mark four if you can."
                .into(),
        ));
    }
    told.push((
        false,
        format!(
            "The motion of the camera was taken out with {} fixed points. That is right if it \
             turned or zoomed on one spot, and they are about as far away as the motion. A quick \
             shake can also bend the picture, and that stays in.",
            steady.used
        ),
    ));
    told
}

/// A camera that moved, with nothing that shows how.
pub(super) fn left_in(project: &Project) -> Option<(Weight, String)> {
    let is_left_in = project.camera.is_some() && project.moving_camera().is_none();
    let weight = Weight {
        is_serious: true,
        place: 0,
    };
    let told = "The camera moved, but nothing shows how, as there is no fixed point. Its motion is \
                still in every number here. Mark at least two things in the background that stand \
                still.";
    is_left_in.then(|| (weight, told.into()))
}

/// What is the same for every object.
pub(super) fn notes_for_all(project: &Project) -> Vec<String> {
    if let Some((_, told)) = left_in(project) {
        return vec![told];
    }
    let steady = project.steady().ok().flatten();
    let notes = steady.map(|steady| on_points(&steady)).unwrap_or_default();
    notes.into_iter().map(|(_, note)| note).collect()
}

fn on_frames(
    project: &Project,
    camera: &CameraMoves,
    steady: &Steady,
    object: &TrackedObject,
) -> Vec<(bool, String)> {
    let used: Vec<usize> = object
        .marks
        .keys()
        .copied()
        .filter(|frame| runs::is_wanted(project, object, *frame))
        .collect();
    let mut told = Vec::new();
    let lost = |frame: &&usize| steady.change(**frame).is_none();
    let odd = |frame: &&usize| steady.odd.contains(frame);
    let odd = used.iter().filter(lost).filter(odd).count();
    let unseen = used.iter().filter(lost).count() - odd;
    let has = |n: usize| if n == 1 { "has" } else { "have" };
    if unseen > 0 {
        told.push((
            true,
            format!(
                "{} {} no result, as fewer than two fixed points are known there. Mark them \
                 there too, or mark others that stay in sight.",
                counted(unseen, "place"),
                has(unseen)
            ),
        ));
    }
    if odd > 0 {
        told.push((
            true,
            format!(
                "{} {} no result, as the fixed points there do not agree with those in the other \
                 frames.",
                counted(odd, "place"),
                has(odd)
            ),
        ));
    }
    // Those that are lost for good are the ones to look at.
    for (k, point) in camera.points.iter().enumerate() {
        let (last, end) = (point.marks.keys().last(), used.last());
        if let (Some(last), Some(end)) = (last, end)
            && last < end
        {
            told.push((
                false,
                format!("{} was not seen after frame {last}.", named(&[k])),
            ));
        }
    }
    told
}

/// Put what there is to say about the camera beside the other notes.
fn tell(
    analysis: &mut Analysis,
    project: &Project,
    camera: &CameraMoves,
    steady: &Steady,
    object: &TrackedObject,
) {
    if object.marks.is_empty() {
        return;
    }
    let told = on_points(steady)
        .into_iter()
        .chain(on_frames(project, camera, steady, object));
    let (serious, rest): (Vec<_>, Vec<_>) = told.partition(|(is_serious, _)| *is_serious);
    // Nothing is worse than a scale that was not as far away as the motion.
    let first = usize::from(analysis.distance_doubt.is_some());
    let weigh = |place| {
        move |(is_serious, note)| {
            let weight = Weight { is_serious, place };
            (weight, note)
        }
    };
    let (weights, notes): (Vec<_>, Vec<_>) = serious.into_iter().map(weigh(0)).unzip();
    analysis.weights.splice(first..first, weights);
    analysis.notes.splice(first..first, notes);
    let (weights, notes): (Vec<_>, Vec<_>) = rest.into_iter().map(weigh(usize::MAX)).unzip();
    analysis.weights.extend(weights);
    analysis.notes.extend(notes);
}
