//! Stand-ins for tests, so that they need no video.

use super::{Clip, Job, Opened, Session};
use std::ops::Range;
use tracker_core::follow;
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{self, Mark, Project};
use tracker_core::track::Miss;

pub const FRAMES: usize = 60;
pub const RATE: f64 = 60.0;

pub fn project() -> Project {
    Project::new(project::Clip {
        name: "clip.mp4".into(),
        width: 640,
        height: 480,
        frames: FRAMES,
        rate: RATE,
    })
}

pub fn opened() -> Opened {
    Opened {
        clip: Clip {
            name: "clip.mp4".into(),
            width: 640,
            height: 480,
            times: (0..FRAMES).map(|n| n as f64 / RATE).collect(),
            sample: false,
        },
        project: project(),
        file: None,
        recovered: None,
    }
}

pub fn session() -> Session {
    Session::new(opened())
}

/// Thrown upwards at 5 m/s with 100 pixels to the metre.
pub fn place(frame: usize) -> Point {
    let t = frame as f64 / RATE;
    let height = 5.0 * t - 0.5 * 9.81 * t * t;
    Point::new(100.0 + 150.0 * t, 300.0 - 100.0 * height)
}

/// A mark followed from a click in frame `start`.
pub fn tracked(frame: usize, start: usize, run: u32) -> Mark {
    let sigma = if frame == start { 0.0 } else { 0.02 };
    Mark {
        cov: Cov2::round(sigma),
        run: Some(run),
        ..Mark::by_hand(frame as f64 / RATE, place(frame), 12.0)
    }
}

pub fn step(frame: usize, found: Result<Mark, Miss>) -> follow::Step {
    follow::Step {
        frame,
        found,
        end: FRAMES - 1,
        picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
    }
}

/// Clicked in the first frame, and found in all others but these.
pub fn followed(gone: Range<usize>) -> Session {
    let mut s = session();
    s.skip_length();
    s.click(0, place(0));
    let run = match s.take_jobs()[..] {
        [.., Job::Follow { run, .. }] => run,
        ref other => panic!("{other:?}"),
    };
    for frame in 0..FRAMES {
        let found = match gone.contains(&frame) {
            true => Err(Miss::Unlike),
            false => Ok(tracked(frame, 0, run)),
        };
        s.follow_step(&step(frame, found));
    }
    s.follow_ended();
    s.caught_up();
    s
}
