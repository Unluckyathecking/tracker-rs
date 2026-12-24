//! How long the camera tools take on a clip with 3,000 points.

use std::time::Instant;
use tracker_app::model::{Clip, Opened, Session, Unit};
use tracker_app::tools;
use tracker_core::geom::Point;
use tracker_core::project::{self, Mark, Project, TrackedObject};

const FRAMES: usize = 3000;

fn session() -> Session {
    let (width, height, rate) = (1920, 1080, 60.0);
    let mut project = Project::new(project::Clip {
        name: "clip.mp4".into(),
        width,
        height,
        frames: FRAMES,
        rate,
    });
    project.objects.push(TrackedObject::new("Ball"));
    for frame in 0..FRAMES {
        let time = frame as f64 / rate;
        let at = Point::new(960.0 + 200.0 * time.sin(), 540.0 + 100.0 * time.cos());
        let mark = Mark {
            run: Some(1),
            ..Mark::by_hand(time, at, 12.0)
        };
        project.put(0, frame, mark);
    }
    Session::new(Opened {
        clip: Clip {
            name: "clip.mp4".into(),
            width,
            height,
            times: (0..FRAMES).map(|n| n as f64 / rate).collect(),
            sample: false,
        },
        project,
        file: None,
        recovered: None,
    })
}

fn timed<T>(what: &str, mut run: impl FnMut() -> T) {
    const TIMES: u32 = 5;
    let start = Instant::now();
    for _ in 0..TIMES {
        std::hint::black_box(run());
    }
    println!("{what}: {:.2?}", start.elapsed() / TIMES);
}

#[test]
fn timing() {
    let mut s = session();
    assert_eq!(s.analysis().rows.len(), FRAMES);
    let ruler = |count: usize| -> Vec<Point> {
        let step = 1600.0 / (count - 1) as f64;
        let at = |k| Point::new(160.0 + step * k as f64, 900.0);
        (0..count).map(at).collect()
    };
    for count in [6, 20, 50] {
        let marks = ruler(count);
        assert!(s.graduated(&marks, 10.0, Unit::Centimetres).is_ok());
        timed(&format!("ruler panel, {count} marks"), || {
            s.graduated(&marks, 10.0, Unit::Centimetres)
        });
    }
    let corners = [
        (300.0, 900.0),
        (1500.0, 850.0),
        (1400.0, 200.0),
        (400.0, 150.0),
    ];
    let corners = corners.map(|(x, y)| Point::new(x, y));
    timed("tilt panel", || {
        s.straightened(corners, (1.2, 0.8), Unit::Metres).unwrap()
    });
    let bend = |k: usize| {
        let x = 100.0 + 90.0 * k as f64;
        Point::new(x, 950.0 - 4e-5 * (x - 960.0) * (x - 960.0))
    };
    for count in [5, 20] {
        let edge: Vec<Point> = (0..count).map(|k| bend(k * 19 / (count - 1))).collect();
        timed(&format!("lens panel, {count} points"), || {
            s.unbent(&edge).is_ok()
        });
    }
    timed("analysis with a line", || {
        s.project().analyse(s.object()).unwrap()
    });
    s.set_rectangle(corners, (1.2, 0.8), Unit::Metres).unwrap();
    timed("analysis with a rectangle", || {
        s.project().analyse(s.object()).unwrap()
    });
    timed("graph of the motion", || s.graph());
    timed("a list of all tools", tools::all);
}
