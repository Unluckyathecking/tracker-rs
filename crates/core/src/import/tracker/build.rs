//! From what a Tracker file says to a project of our own, once the video is there.

use super::tracks::Body;
use super::{ImportError, Imported, Opened, TIMES_A_CLICK, counted, damaged, named, short};
use crate::calibration::Scale;
use crate::geom::{Cov2, Measured};
use crate::project::{Clip, ClipRange, Mark, Project, TrackedObject, quoted};
use crate::video::Video;
use std::collections::BTreeSet;

/// In pixels. The file does not say how large things are, and following one from its
/// mark needs a size to begin with.
const RADIUS: f64 = 12.0;

/// How far apart two frame rates can be and count as the same. Programs round the
/// times in a file differently.
const SAME_RATE: f64 = 1e-3;

/// The mass that Tracker gives to every new point mass.
const USUAL_MASS: f64 = 1.0;

impl Opened {
    /// The project, on the video that the user or the zip gave. That has to be the
    /// one it was made with, or every point would be in the wrong place or frame.
    pub fn project(&self, video: &Video) -> Result<Imported, ImportError> {
        self.check(video)?;
        let mut made = Imported {
            project: Project::new(Clip::of(video)),
            colours: self.bodies.iter().map(|body| body.colour).collect(),
            brought: Vec::new(),
            warnings: self.warnings.clone(),
            left_out: self.left_out.clone(),
        };
        if self.size.is_none() || self.frames.is_none() {
            made.warnings.push(
                "The file does not say enough about its video to tell whether this is the right one."
                    .into(),
            );
        }
        self.set_rate(&mut made);
        self.set_range(video, &mut made);
        self.set_zero(video, &mut made);
        if self.is_filtered {
            made.left_out.insert(
                0,
                "Every point, the axes and the scale. The video has filters on it in Tracker, \
                 which can move things in the picture. To bring the points, take the filters off \
                 in Tracker, check the points, and save the project again."
                    .into(),
            );
        } else {
            self.set_axes(&mut made);
        }
        self.add_objects(video, &mut made);
        // Whatever is still impossible is found here, before anyone sees a number.
        made.project
            .to_bytes()
            .map_err(|why| damaged(why.to_string()))?;
        Ok(made)
    }

    fn check(&self, video: &Video) -> Result<(), ImportError> {
        let (width, height) = (video.width as f64, video.height as f64);
        // Filters can turn the picture, and the file has its size after them. Nothing
        // that has a place in it comes across then.
        let wanted_size = self.size.filter(|_| !self.is_filtered);
        let is_same = wanted_size.is_none_or(|size| size == (width, height))
            && self.frames.is_none_or(|n| n == video.frame_count());
        if is_same {
            return Ok(());
        }
        let size = wanted_size.map(|(w, h)| shape(w, h));
        let frames = self.frames.map(|n| counted(n, "frame"));
        let wanted: Vec<String> = size.into_iter().chain(frames).collect();
        Err(ImportError::OtherVideo(format!(
            "This video does not match the project. It may be another one, or one that has been \
             changed since. The project's has {}. This one has {} and {}.",
            wanted.join(" and "),
            shape(width, height),
            counted(video.frame_count(), "frame")
        )))
    }

    fn set_rate(&self, made: &mut Imported) {
        let rate = made.project.clip.rate;
        let Some(interval) = self.interval else {
            made.warnings.push(
                "The file does not say how long a frame takes, so the video's own times are used."
                    .into(),
            );
            return;
        };
        let filmed = 1.0 / interval;
        if (filmed - rate).abs() <= SAME_RATE * rate {
            let brought = format!("The frame rate, {} frames a second.", short(filmed));
            made.brought.push(brought);
            return;
        }
        made.project.filmed_at = Some(filmed);
        made.warnings.push(format!(
            "In Tracker this video had {} frames a second, but the video itself says {}. \
             Tracker's number is used, as the rate it was filmed at. Every speed depends on it, \
             so check that it is right.",
            short(filmed),
            short(rate)
        ));
    }

    /// Which frames are used.
    fn set_range(&self, video: &Video, made: &mut Imported) {
        let Some((start, steps)) = self.start.zip(self.steps) else {
            return;
        };
        let last = video.frame_count() - 1;
        let length = (steps.count.get() - 1).checked_mul(steps.size.get());
        let end = length.and_then(|length| start.checked_add(length));
        let Some(end) = end.filter(|end| *end <= last) else {
            let what = "Which frames are used, because they go past the end of the video.";
            made.left_out.push(what.into());
            return;
        };
        let range = ClipRange {
            start,
            end,
            step: steps.size,
        };
        let every = match steps.size.get() {
            1 => String::new(),
            n => format!(", one in every {n}"),
        };
        made.brought.push(format!(
            "The frames that are used: {start} to {end}{every}, counting from 0."
        ));
        made.project.range =
            Some(range).filter(|r| (r.start, r.end, steps.size.get()) != (0, last, 1));
    }

    /// Where time is zero. That needs only the first frame that is used, so it can be
    /// known when the others are not.
    fn set_zero(&self, video: &Video, made: &mut Imported) {
        let Some(start_time) = self.start_time else {
            made.warnings.push(
                "The file does not say when its time starts, so time is zero at the first point."
                    .into(),
            );
            return;
        };
        let Some(start) = self.start.filter(|start| *start < video.frame_count()) else {
            made.left_out.push(
                "The zero of time, because the frame it goes with is missing. Time is zero at the \
                 first point instead."
                    .into(),
            );
            return;
        };
        let start_in_file = start_time / made.project.time_scale();
        made.project.time_origin = Some(video.time(start) - start_in_file);
        made.brought.push(format!(
            "The zero of time: frame {start} is at {} s.",
            short(start_time)
        ));
    }

    fn set_axes(&self, made: &mut Imported) {
        let calibration = &mut made.project.calibration;
        if let Some(origin) = self.axes.origin {
            calibration.origin = Some(origin);
            made.brought.push(format!(
                "The place of the axes: {} pixels from the left of the picture and {} from the top.",
                short(origin.x),
                short(origin.y)
            ));
        }
        if let Some(angle) = self.axes.angle {
            calibration.angle = angle.to_radians();
            let tilt = format!("The tilt of the axes: {}° anticlockwise.", short(angle));
            made.brought.push(tilt);
        }
        if let Some(scale) = &self.axes.scale {
            let (stick, unit) = (&scale.stick, &scale.unit);
            calibration.scale = Some(Scale::Line {
                a: stick.a,
                b: stick.b,
                length: stick.length,
            });
            calibration.unit = unit.clone();
            made.brought.push(format!(
                "The scale: a calibration stick {} {unit} long, which is {} pixels in the picture.",
                short(stick.length),
                short(stick.pixels())
            ));
            made.warnings.push(
                "The file does not say how well the calibration stick was placed. Each end counts \
                 as a click by hand. If it was placed less carefully, set the scale again."
                    .into(),
            );
        }
    }

    fn add_objects(&self, video: &Video, made: &mut Imported) {
        let mut masses = Masses::default();
        for body in &self.bodies {
            let mut object = TrackedObject::new(body.name.clone());
            object.mass = masses.read(body, self.mass_unit.as_deref());
            if !self.is_filtered {
                add_points(&mut object, body, video, made);
            }
            made.brought.push(described(&object));
            made.project.objects.push(object);
        }
        if made.project.objects.iter().any(|o| !o.marks.is_empty()) {
            made.warnings.push(format!(
                "The file does not say how its points were made. They may have been clicked, found \
                 by Tracker, or filled in between others. Each counts as put by hand, to within \
                 about {} pixels, until the scatter of the points says more. Points that Tracker \
                 found or filled in can all be off by the same amount, which the uncertainties do \
                 not show. Points that were filled in also scatter too little, which makes the \
                 uncertainties too small.",
                (1.96 * sigma(&made.project)).round()
            ));
            made.warnings.push(
                "Check that the points lie on the objects. Another video, or the same one upside \
                 down, can have the right size and number of frames."
                    .into(),
            );
        }
        if !self.bodies.is_empty() {
            let what = "How the point masses were drawn, and which points were key frames.";
            made.left_out.push(what.into());
        }
        if self.bodies.iter().any(|body| body.colour.is_some()) {
            let what = "The colours of the point masses. Each object gets one of a few set \
                        colours here. You can choose another in the window.";
            made.left_out.push(what.into());
        }
        masses.tell(self.mass_unit.as_deref(), made);
    }
}

/// The error of a point, in pixels, before its scatter is looked at.
fn sigma(project: &Project) -> f64 {
    TIMES_A_CLICK * project.calibration.click_error()
}

fn shape(width: f64, height: f64) -> String {
    format!("pictures of {} x {} pixels", short(width), short(height))
}

fn add_points(object: &mut TrackedObject, body: &Body, video: &Video, made: &mut Imported) {
    let name = quoted(&body.name);
    let cov = Cov2::round(sigma(&made.project));
    let there = body.points.range(..video.frame_count());
    object.marks = there
        .map(|(frame, at)| {
            let mark = Mark {
                cov,
                ..Mark::by_hand(video.time(*frame), *at, RADIUS)
            };
            (*frame, mark)
        })
        .collect();
    let beyond = body.points.len() - object.marks.len();
    if beyond > 0 {
        let points = counted(beyond, "point");
        made.left_out.push(format!(
            "{points} of {name}, in frames that the video does not have."
        ));
    }
    let is_unused = |frame: &&usize| made.project.range.is_some_and(|r| !r.uses(**frame));
    let unused = object.marks.keys().filter(is_unused).count();
    if unused > 0 {
        let points = counted(unused, "point");
        made.warnings.push(format!(
            "{points} of {name} came across but will not be used, because of which frames are used."
        ));
    }
}

fn described(object: &TrackedObject) -> String {
    let points = match object.marks.len() {
        0 => "no points".into(),
        n => counted(n, "point"),
    };
    let mass = object
        .mass
        .map(|mass| format!(", mass {} kg", short(mass.value)));
    format!(
        "{}: {points}{}.",
        quoted(&object.name),
        mass.unwrap_or_default()
    )
}

/// Which masses can be used, and the names of those whose cannot.
#[derive(Default)]
struct Masses {
    is_any_used: bool,
    usual: BTreeSet<String>,
    unusable: BTreeSet<String>,
}

impl Masses {
    fn read(&mut self, body: &Body, unit: Option<&str>) -> Option<Measured> {
        let mass = body.mass?;
        if mass == USUAL_MASS {
            self.usual.insert(quoted(&body.name));
            return None;
        }
        let kilograms = match unit {
            Some("kg") => Some(mass),
            Some("g") => Some(mass / 1000.0),
            _ => None,
        };
        let kilograms = kilograms.filter(|mass| *mass > 0.0);
        if kilograms.is_none() {
            self.unusable.insert(quoted(&body.name));
        }
        self.is_any_used |= kilograms.is_some();
        Some(Measured::new(kilograms?, 0.0))
    }

    fn tell(&self, unit: Option<&str>, made: &mut Imported) {
        if self.is_any_used {
            made.warnings.push(
                "Masses count as exact, because the file does not say how well they are known."
                    .into(),
            );
        }
        if !self.usual.is_empty() {
            let unit = unit.filter(|unit| matches!(*unit, "kg" | "g"));
            made.left_out.push(format!(
                "The mass of {}. It is {USUAL_MASS} {}, which Tracker gives to every new point \
                 mass. If it was measured, put it in again.",
                named(&self.usual),
                unit.unwrap_or("in the file")
            ));
        }
        if !self.unusable.is_empty() {
            made.left_out.push(format!(
                "The mass of {}, because it is not a mass in kg or g.",
                named(&self.unusable)
            ));
        }
    }
}
