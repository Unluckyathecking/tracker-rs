//! The fixed points, those that wait to be followed, and what is said about them.

use crate::model::Session;
use std::collections::BTreeMap;
use tracker_core::follow::{self, FollowError};
use tracker_core::geom::Point;
use tracker_core::notation::{degrees, written};
use tracker_core::project::{CameraMoves, FixedPoint, Mark};
use tracker_core::steady::{self, LEAST, MOST, TO_NAME_ONE};
use tracker_core::video::Video;

/// The name of the folder. The project keeps the points in a place of their own.
pub const KEY: &str = "steady_camera";

/// How many the program proposes, with those that are there already.
const PROPOSED: usize = 6;

/// Something in the background that was chosen in this frame, and has not been followed yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chosen {
    pub frame: usize,
    pub at: Point,
    pub radius: f64,
}

/// What was followed from each that was chosen, in the same order.
pub struct Followed(pub Vec<BTreeMap<usize, Mark>>);

pub fn points(session: &Session) -> &[FixedPoint] {
    let camera = session.project().camera.as_ref();
    camera.map_or(&[], |camera| &camera.points)
}

pub fn name(number: usize) -> String {
    format!("Fixed point {number}")
}

/// How large a circle to follow a click with.
pub fn radius(session: &Session) -> f64 {
    steady::radius(session.clip.width, session.clip.height)
}

/// Why no more can be chosen.
pub fn is_full(session: &Session, chosen: &[Chosen]) -> Option<String> {
    let all = points(session).len() + chosen.len();
    (all >= MOST).then(|| format!("There are {MOST} fixed points, and more would not help."))
}

/// Things in this picture that can be followed, away from the objects and from what is chosen.
pub fn propose(
    session: &Session,
    chosen: &[Chosen],
    frame: usize,
    picture: &tracker_core::image::Yuv,
) -> Result<Vec<Chosen>, String> {
    let objects = session.project().objects.iter();
    let objects = objects.flat_map(|object| object.marks.iter());
    let objects = objects.filter_map(|(from, mark)| session.seen_in(mark.pixel, *from, frame));
    let fixed = points(session).iter().filter_map(|point| {
        let mark = point.marks.get(&frame)?;
        Some(mark.pixel)
    });
    let here = chosen.iter().filter(|one| one.frame == frame);
    let avoid: Vec<Point> = objects.chain(fixed).chain(here.map(|one| one.at)).collect();
    let all = points(session).len() + chosen.len();
    // In a pan the first ones go out of sight, and others are needed.
    let most = PROPOSED.min(MOST.saturating_sub(all));
    let found = steady::propose(picture, &avoid, most);
    if found.is_empty() {
        return Err(
            "Nothing here has a pattern that is clear enough. Click things yourself, or try \
             another frame."
                .into(),
        );
    }
    let radius = radius(session);
    let chosen = found.into_iter().map(|at| Chosen { frame, at, radius });
    Ok(chosen.collect())
}

/// Follow all of them, those of each frame together.
pub fn follow(
    video: &Video,
    chosen: &[Chosen],
    end: usize,
    is_wanted: &dyn Fn() -> bool,
) -> Result<Followed, String> {
    let mut found = vec![BTreeMap::new(); chosen.len()];
    let mut frames: Vec<usize> = chosen.iter().map(|one| one.frame).collect();
    frames.sort_unstable();
    frames.dedup();
    for frame in frames {
        let here = || {
            let all = chosen.iter().enumerate();
            all.filter(|(_, one)| one.frame == frame)
        };
        let circles: Vec<_> = here().map(|(_, one)| (one.at, one.radius)).collect();
        let marks = follow::together(video, (frame, end), &circles, 0, is_wanted);
        let marks = marks.map_err(|why: FollowError| why.to_string())?;
        for ((place, _), marks) in here().zip(marks) {
            found[place] = marks;
        }
    }
    Ok(Followed(found))
}

/// The frames that have to be looked at for these.
pub fn frames_to_follow(chosen: &[Chosen], end: usize) -> usize {
    let mut frames: Vec<usize> = chosen.iter().map(|one| one.frame).collect();
    frames.sort_unstable();
    frames.dedup();
    frames
        .iter()
        .map(|frame| end.saturating_sub(*frame) + 1)
        .sum()
}

/// Keep what was followed. Gives what to say about those that came to nothing.
pub fn keep(session: &mut Session, followed: &Followed) -> Result<Option<String>, String> {
    let mut camera = session.project().camera.clone().unwrap_or_default();
    let is_first = camera.points.is_empty();
    // One place says nothing about a motion.
    let good = followed.0.iter().filter(|marks| marks.len() > 1);
    let good: Vec<_> = good.cloned().map(|marks| FixedPoint { marks }).collect();
    let lost = followed.0.len() - good.len();
    if is_first {
        // Nobody knows in which frame a length from before was drawn. It is shown on the
        // video, and can be told from there.
        let starts = good.iter().filter_map(|point| point.marks.keys().next());
        camera = CameraMoves {
            frame: starts.min().copied().unwrap_or(0),
            ..CameraMoves::default()
        };
    }
    if !good.is_empty() {
        camera.points.extend(good);
        camera.points.truncate(MOST);
        session.set_camera("fixed points", Some(camera))?;
    }
    let lost = match lost {
        0 => return Ok(None),
        1 => "One of them could not be followed".to_owned(),
        n => format!("{n} of them could not be followed"),
    };
    Ok(Some(format!(
        "{lost}, so it was not kept. Things with clear corners are followed best."
    )))
}

pub fn remove(session: &mut Session, place: usize) -> Result<(), String> {
    let mut camera = session.project().camera.clone();
    if let Some(camera) = &mut camera
        && place < camera.points.len()
    {
        camera.points.remove(place);
    }
    session.set_camera("removing a fixed point", camera)
}

/// The length and the axes were set in this frame.
pub fn set_frame(session: &mut Session, frame: usize) -> Result<(), String> {
    let camera = session.project().camera.clone().map(|camera| CameraMoves {
        frame,
        axes_in: None,
        ..camera
    });
    session.set_camera("frame of the length", camera)
}

/// Which frames a point was seen in, and whether it is any use.
pub fn about(session: &Session, place: usize) -> (String, bool) {
    let marks = &points(session)[place].marks;
    let seen = match (marks.keys().next(), marks.keys().next_back()) {
        (Some(first), Some(last)) => format!("Seen in frames {first} to {last}."),
        _ => "Not seen in any frame.".into(),
    };
    let steady = session
        .camera_motion()
        .and_then(|steady| steady.as_ref().ok());
    if steady.is_some_and(|steady| steady.stray.contains(&place)) {
        (
            format!("Not used, as it does not move with the others. {seen}"),
            true,
        )
    } else {
        (seen, false)
    }
}

/// How the picture has moved in this frame, or why that is not known.
pub fn motion(session: &Session, frame: usize) -> Option<Result<String, String>> {
    let steady = match session.camera_motion()? {
        Ok(steady) => steady,
        Err(why) => return Some(Err(why.clone())),
    };
    let chosen = steady.chosen();
    if frame == chosen {
        return Some(Ok(format!(
            "Every place is taken back to this frame, {chosen}."
        )));
    }
    let Some(change) = steady.change(frame) else {
        return Some(Err(format!(
            "Not known in frame {frame}, so it has no result. At least two fixed points are \
             needed in it. Choose more of them in this frame."
        )));
    };
    let half = |k: usize| 1.96 * change.cov[(k, k)].max(0.0).sqrt();
    let way = |by: f64, on: &str, back: &str| {
        let way = if by < 0.0 { back } else { on };
        written(&format!("{:.1} pixels {way}", by.abs()))
    };
    let turn = change.turn.to_degrees();
    let turned = if turn < 0.0 {
        "clockwise"
    } else {
        "anticlockwise"
    };
    Some(Ok(format!(
        "Since frame {chosen} the picture went {} and {} (± {}), turned {} {turned} \
         (± {}), and things look {} times as large (± {}).",
        way(change.shift.x, "right", "left"),
        way(change.shift.y, "down", "up"),
        written(&format!("{:.1}", half(0).max(half(1)))),
        degrees(turn.abs(), 2),
        degrees(half(2).to_degrees(), 2),
        written(&format!("{:.3}", change.size)),
        written(&format!("{:.3}", half(3))),
    )))
}

/// What to do next.
pub fn hint(session: &Session, chosen: &[Chosen]) -> String {
    let all = points(session).len() + chosen.len();
    match all {
        0 => "Click something in the background that stands still.".into(),
        n if n < LEAST => "Click another one, far from the first.".into(),
        _ if !chosen.is_empty() => "Choose more, or press Follow them.".into(),
        n if n < TO_NAME_ONE => {
            "The motion of the camera is taken out. Four or more points are safer.".into()
        }
        _ => "The motion of the camera is taken out.".into(),
    }
}
