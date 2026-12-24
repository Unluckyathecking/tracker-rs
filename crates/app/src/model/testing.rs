//! Stand-ins for tests, so that they need no video.

use super::{Clip, Opened, Session};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Mark, Project};

pub const FRAMES: usize = 60;

pub fn project() -> Project {
    let json = r#"{
        "version": 1, "video": "clip.mp4", "rate": 60.0, "filmed_at": null,
        "calibration": {
            "lens": {"centre": {"x": 320.0, "y": 240.0}, "half_diagonal": 400.0, "bulge": 0.0},
            "scale": null, "origin": {"x": 0.0, "y": 480.0}, "angle": 0.0, "unit": "m"
        },
        "window": 7, "marks": {}, "fit": null
    }"#;
    serde_json::from_str(json).unwrap()
}

pub fn clip() -> Clip {
    Clip {
        name: "clip.mp4".into(),
        width: 640,
        height: 480,
        times: (0..FRAMES).map(|n| n as f64 / 60.0).collect(),
        sample: false,
    }
}

pub fn opened() -> Opened {
    Opened {
        clip: clip(),
        project: project(),
        file: None,
    }
}

pub fn session() -> Session {
    Session::new(opened())
}

/// Thrown upwards at 5 m/s with 100 pixels to the metre.
pub fn mark(frame: usize) -> Mark {
    let t = frame as f64 / 60.0;
    let height = 5.0 * t - 0.5 * 9.81 * t * t;
    Mark {
        time: t,
        pixel: Point::new(100.0 + 150.0 * t, 300.0 - 100.0 * height),
        cov: if frame == 0 {
            Cov2::default()
        } else {
            Cov2::round(0.02)
        },
        radius: 12.0,
        by_hand: false,
    }
}
