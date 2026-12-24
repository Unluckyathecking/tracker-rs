//! Stand-ins for tests, so that they need no video.

use tracker_core::project::{self, Project};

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
