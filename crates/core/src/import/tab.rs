//! One tab of Tracker's window, which is what a `.trk` holds: its clip, its axes and
//! its tracks.

use super::xml::Object;
use super::{ImportError, Opened, Steps, axes, damaged, named, tracks};
use crate::project::{cleaned, plain_name, quoted};
use roxmltree::Document;
use std::collections::BTreeSet;
use std::num::NonZeroUsize;

const PANEL: &str = "org.opensourcephysics.cabrillo.tracker.TrackerPanel";
const CLIP: &str = "org.opensourcephysics.media.core.VideoClip";
const CONTROL: &str = "org.opensourcephysics.media.core.StepperClipControl";

const READ: [&str; 11] = [
    "semantic_version",
    "width",
    "height",
    "videoclip",
    "clipcontrol",
    "coords",
    "length_unit",
    "mass_unit",
    "time_unit",
    "radians",
    "tracks",
];

const LAYOUT: [&str; 16] = [
    "magnification",
    "center_x",
    "center_y",
    "selectedtrack",
    "dividers",
    "views",
    "selected_views",
    "selected_view_types",
    "selected_track_views",
    "toolbar",
    "track_control_x",
    "track_control_y",
    "units_visible",
    "drawings_visible",
    "hide_description",
    "drawing_scenes",
];

const CLIP_PARTS: [&str; 8] = [
    "video",
    "video_framecount",
    "startframe",
    "stepsize",
    "stepcount",
    "starttime",
    "readout",
    "playallsteps",
];

const VIDEO_PARTS: [&str; 9] = [
    "path",
    "paths",
    "start_times",
    "duration",
    "frame_count",
    "frame_rate",
    "platform",
    "delta_t",
    "filters",
];

/// The video's own times, length and rate, as Tracker found them.
const VIDEO_TIMES: [&str; 5] = [
    "start_times",
    "duration",
    "frame_count",
    "frame_rate",
    "delta_t",
];

/// The clip as far as it is understood.
#[derive(Default)]
struct Clip {
    video: Option<String>,
    frames: Option<usize>,
    start: Option<usize>,
    steps: Option<Steps>,
    start_time: Option<f64>,
    is_filtered: bool,
    unknown: BTreeSet<String>,
    left_out: Vec<String>,
}

pub fn read(document: &Document) -> Result<Opened, ImportError> {
    let panel = Object::root(document).filter(|root| root.class() == PANEL);
    let panel = panel.ok_or(ImportError::NotTracker)?;
    let clip = match panel.object("videoclip")? {
        Some(clip) if clip.class() == CLIP => read_clip(clip)?,
        clip => Clip {
            unknown: clip
                .map(|clip| quoted(&cleaned(clip.kind())))
                .into_iter()
                .collect(),
            ..Clip::default()
        },
    };
    let tracks = tracks::read(panel)?;
    let (interval, unknown_time) = interval(panel)?;
    let mut left_out = other_parts(panel)?;
    left_out.extend(clip.left_out);
    if clip.start.is_none() || clip.steps.is_none() {
        left_out.push("Which frames are used, because the file does not say.".into());
    }
    let axes = axes::read(panel, &tracks.sticks, &mut left_out)?;
    left_out.extend(tracks.left_out(usize::from(axes.scale.is_some())));
    let unknown = (!clip.unknown.is_empty()).then(|| {
        format!(
            "The clip has parts that this program does not know: {}. Check that the points lie on \
             the objects all through the video.",
            named(&clip.unknown)
        )
    });
    Ok(Opened {
        video: clip.video,
        size: panel.number("width")?.zip(panel.number("height")?),
        frames: clip.frames,
        start: clip.start,
        steps: clip.steps,
        start_time: clip.start_time,
        interval,
        axes,
        mass_unit: panel.text("mass_unit")?.map(cleaned),
        is_filtered: clip.is_filtered,
        warnings: unknown
            .into_iter()
            .chain(unknown_time)
            .chain(tracks.warnings())
            .collect(),
        bodies: tracks.bodies,
        left_out,
    })
}

fn read_clip(clip: Object) -> Result<Clip, ImportError> {
    let size = clip.whole("stepsize")?.and_then(NonZeroUsize::new);
    let count = clip.whole("stepcount")?.and_then(NonZeroUsize::new);
    let steps = size.zip(count).map(|(size, count)| Steps { size, count });
    let clip = Clip {
        frames: clip.whole("video_framecount")?,
        start: clip.whole("startframe")?,
        steps,
        // In milliseconds, as every time in the file is.
        start_time: clip.number("starttime")?.map(|ms| ms / 1000.0),
        unknown: clip.unknown(|name| CLIP_PARTS.contains(&name)).collect(),
        ..match clip.object("video")? {
            Some(video) => read_video(video)?,
            None => Clip::default(),
        }
    };
    Ok(clip)
}

fn read_video(video: Object) -> Result<Clip, ImportError> {
    let has = |name| Ok::<_, ImportError>(video.property(name)?.is_some());
    let mut left_out = Vec::new();
    if video
        .properties()
        .any(|(name, _)| VIDEO_TIMES.contains(&name))
    {
        left_out.push(
            "The length, frame rate and frame times it gives for the video itself. They are read \
             from the video."
                .into(),
        );
    }
    if has("paths")? {
        left_out.push("The names of the pictures that its video was made of.".into());
    }
    let unknown: BTreeSet<String> = video.unknown(|name| VIDEO_PARTS.contains(&name)).collect();
    if !unknown.is_empty() {
        let unknown = named(&unknown);
        left_out.push(format!(
            "Parts of its video that this program does not know: {unknown}."
        ));
    }
    Ok(Clip {
        video: video.text("path")?.and_then(plain_name).map(cleaned),
        is_filtered: has("filters")?,
        left_out,
        ..Clip::default()
    })
}

/// Seconds from one frame to the next, as Tracker took them to be, and a warning if
/// something that is not known could change them.
fn interval(panel: Object) -> Result<(Option<f64>, Option<String>), ImportError> {
    let control = panel.object("clipcontrol")?;
    let Some(control) = control.filter(|control| control.class() == CONTROL) else {
        return Ok((None, None));
    };
    let interval = match control.number("delta_t")? {
        Some(ms) if ms <= 0.0 => return Err(damaged("Its frames take no time.")),
        ms => ms.map(|ms| ms / 1000.0),
    };
    // It is 1 in every file seen, and no public page says what another number does.
    let is_usual = control.number("rate")?.is_none_or(|rate| rate == 1.0);
    let is_known = |name: &str| matches!(name, "delta_t" | "frame") || name == "rate" && is_usual;
    let unknown: BTreeSet<String> = control.unknown(is_known).collect();
    let warning = (!unknown.is_empty()).then(|| {
        format!(
            "The time between frames is kept with parts that this program does not know: {}. \
             Check the times and the speeds.",
            named(&unknown)
        )
    });
    Ok((interval, warning))
}

/// What the tab holds besides, in words.
fn other_parts(panel: Object) -> Result<Vec<String>, ImportError> {
    let mut left_out = Vec::new();
    let mut left = |is_there: bool, what: &str| {
        if is_there {
            left_out.push(what.to_owned());
        }
    };
    let has = |name: &str| panel.properties().any(|(n, _)| n == name);
    left(has("author"), "The name of its author.");
    left(has("drawing_scenes"), "Drawings on the picture.");
    left(
        has("datatool_tabs"),
        "Tables and fits made in Tracker's data tool. Fit the curves again here.",
    );
    left(
        LAYOUT.iter().any(|name| has(name)),
        "How the window was laid out, and which graphs and tables were open.",
    );
    left(
        has("videoclip") || has("clipcontrol"),
        "How the video player was set, such as the frame it was on.",
    );
    if let Some(unit) = panel.text("time_unit")?.filter(|unit| *unit != "s") {
        let unit = quoted(&cleaned(unit));
        left(
            true,
            &format!("Its name for the unit of time, {unit}. Times here are in seconds."),
        );
    }
    let is_known = |name: &str| {
        READ.contains(&name) || LAYOUT.contains(&name) || matches!(name, "author" | "datatool_tabs")
    };
    let unknown: BTreeSet<String> = panel.unknown(is_known).collect();
    if !unknown.is_empty() {
        let unknown = named(&unknown);
        left(
            true,
            &format!("Parts that this program does not know: {unknown}."),
        );
    }
    Ok(left_out)
}
