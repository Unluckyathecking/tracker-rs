//! From a clip to a result with a tilted camera or a bulging lens, with the correction and
//! without it.

mod filmed;

use filmed::{ACROSS, BOARD, Camera, FRAMES, G, Lens};
use std::fs;
use tracker_core::calibration::{Calibration, Scale, go_round, in_order};
use tracker_core::fit::Model;
use tracker_core::follow::{Run, Target};
use tracker_core::geom::{Measured, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Project, TrackedObject};
use tracker_core::synth::Noise;
use tracker_core::video::Video;

/// How often somebody else marks the same clip.
const PEOPLE: u32 = 100;

/// The clip, with the ball followed through all of it.
fn followed(name: &str, camera: Camera) -> Project {
    let folder = std::env::temp_dir().join(format!("tracker-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("throw.mp4");
    camera.film(&path, 77);
    let video = Video::open(&path).unwrap();
    let target = Target {
        at: camera.see_ball(0.0),
        radius: None,
    };
    let mut project = Project::new(Clip::of(&video));
    project.objects = vec![TrackedObject::new("Ball")];
    for step in Run::start(&video, 0, FRAMES - 1, target, 0).unwrap() {
        project.record(0, &step.unwrap());
    }
    drop(video);
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(project.objects[0].marks.len(), FRAMES);
    project
}

#[derive(Clone, Copy, PartialEq)]
struct Uses {
    rectangle: bool,
    edge: bool,
}

/// The scale is a line along the bottom of the board, unless its corners are used.
fn marked(camera: Camera, uses: Uses, mut slip: impl FnMut() -> Point) -> Calibration {
    let corners = camera.corners().map(|corner| corner + slip());
    let mut calibration = Calibration::pixels(640, 480);
    calibration.scale = Some(Scale::Line {
        a: corners[0],
        b: corners[1],
        length: camera.board.0,
    });
    if uses.edge {
        let edge: Vec<Point> = camera.edge().iter().map(|at| *at + slip()).collect();
        calibration = calibration.with_straight_edge(&edge).unwrap().calibration;
    }
    if uses.rectangle {
        calibration = calibration
            .with_rectangle(corners, camera.board)
            .unwrap()
            .calibration;
    }
    calibration
}

/// The acceleration downwards and the speed across.
fn results(project: &Project) -> [Measured; 2] {
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let fitted = |axis, model: Model, which: usize| {
        let choice = FitChoice {
            axis,
            model,
            between: None,
        };
        analysis.fit(choice).unwrap().parameters[which]
    };
    let fall = fitted(Axis::Y, Model::Parabola, 2);
    let across = fitted(Axis::X, Model::Line, 1);
    [Measured::new(-fall.value, fall.sigma), across]
}

/// How far out a result is, as a share of the truth.
#[derive(Debug)]
struct Off {
    /// With perfect marks.
    perfect: [f64; 2],
    /// Usual size over many people's marks.
    usual: [f64; 2],
    /// How many of them have the truth within their ±.
    holds: [u32; 2],
    /// The usual ±.
    half: [f64; 2],
}

fn off(clip: &Project, camera: Camera, uses: Uses) -> Off {
    const TRUTH: [f64; 2] = [G, ACROSS];
    let measure = |calibration: Calibration| {
        results(&Project {
            calibration,
            ..clip.clone()
        })
    };
    let found = measure(marked(camera, uses, Point::default));
    let mut off = Off {
        perfect: [0, 1].map(|k| found[k].value / TRUTH[k] - 1.0),
        usual: [0.0; 2],
        holds: [0; 2],
        half: [0.0; 2],
    };
    let error = Calibration::pixels(640, 480).click_error();
    let mut rng = Noise::new(901);
    for _ in 0..PEOPLE {
        let slip = || Point::new(rng.gaussian(), rng.gaussian()) * error;
        let found = measure(marked(camera, uses, slip));
        for k in 0..2 {
            let by = found[k].value - TRUTH[k];
            off.usual[k] += (by / TRUTH[k]).powi(2) / f64::from(PEOPLE);
            off.holds[k] += u32::from(by.abs() < 1.96 * found[k].sigma);
            off.half[k] += 1.96 * found[k].sigma / TRUTH[k] / f64::from(PEOPLE);
        }
    }
    off.usual = off.usual.map(f64::sqrt);
    off
}

/// Without the correction and with it.
fn both(name: &str, camera: Camera, uses: Uses) -> [Off; 2] {
    let clip = followed(name, camera);
    let nothing = Uses {
        rectangle: false,
        edge: false,
    };
    [nothing, uses].map(|uses| {
        let off = off(&clip, camera, uses);
        let which = match uses {
            uses if uses == nothing => "line only",
            Uses { edge: false, .. } => "rectangle",
            Uses { rectangle: false, .. } => "line, edge",
            _ => "rectangle, edge",
        };
        for (k, what) in ["g", "speed across"].into_iter().enumerate() {
            println!(
                "{name:20} {which:16} {what:13} {:+6.1} %, usually {:4.1} %, ± {:4.1} %, holds {:3} of {PEOPLE}",
                100.0 * off.perfect[k], 100.0 * off.usual[k], 100.0 * off.half[k], off.holds[k],
            );
        }
        off
    })
}

fn camera(aside: f64, above: f64, lens: Lens) -> Camera {
    Camera {
        aside,
        above,
        before: 0.0,
        lens,
        board: BOARD,
    }
}

const RECTANGLE: Uses = Uses {
    rectangle: true,
    edge: false,
};
const EDGE: Uses = Uses {
    rectangle: false,
    edge: true,
};
const TOGETHER: Uses = Uses {
    rectangle: true,
    edge: true,
};

/// Right with perfect marks, near with those of people, and with a ± that holds the truth
/// and is not much wider than it has to be.
fn is_right(off: &Off) {
    for k in 0..2 {
        assert!(off.perfect[k].abs() < 0.004, "{off:?}");
        assert!(off.usual[k] < 0.015, "{off:?}");
        assert!(off.holds[k] >= 90, "{off:?}");
        assert!(off.half[k] < 4.0 * off.usual[k], "{off:?}");
    }
}

#[test]
fn a_rectangle_corrects_a_tilted_camera() {
    let [without, with] = both(
        "tilted 30, 20",
        camera(30.0, 20.0, Lens::Straight),
        RECTANGLE,
    );
    is_right(&with);
    assert!(without.perfect.iter().all(|by| by.abs() > 0.05));
    let [without, with] = both(
        "tilted 45, 10",
        camera(45.0, 10.0, Lens::Straight),
        RECTANGLE,
    );
    is_right(&with);
    assert!(without.perfect[1].abs() > 0.1);
}

/// From aside and above, an upright side of a wide board is the lowest one in the picture.
/// Taken for the width, it gave no fall at all.
#[test]
fn a_wide_board_keeps_its_width_in_any_order_of_the_corners() {
    let camera = Camera {
        board: (2.0, 0.2),
        ..camera(30.0, 15.0, Lens::Straight)
    };
    let clip = followed("wide", camera);
    let [a, b, c, d] = camera.corners();
    for corners in [[a, b, c, d], [c, a, d, b], [d, c, b, a]] {
        let ordered = in_order(corners);
        assert_eq!(ordered, [a, b, c, d]);
        let calibration = Calibration::pixels(640, 480);
        let found = calibration.with_rectangle(ordered, camera.board).unwrap();
        let [fall, across] = results(&Project {
            calibration: found.calibration,
            ..clip.clone()
        });
        assert!((fall.value / G - 1.0).abs() < 0.01, "{fall:?}");
        assert!((across.value / ACROSS - 1.0).abs() < 0.01, "{across:?}");
    }
}

/// An upright rectangle, and a camera that is held level.
#[test]
fn the_width_is_found_from_every_side() {
    let shapes = [
        (2.0, 0.2),
        (2.0, 0.5),
        (3.0, 1.0),
        (2.4, 1.2),
        (1.0, 1.0),
        (0.8, 2.0),
        (0.2, 1.8),
    ];
    for board in shapes {
        for aside in (-60..=60).step_by(5) {
            for above in (-60..=60).step_by(5) {
                let camera = Camera {
                    board,
                    ..camera(aside.into(), above.into(), Lens::Straight)
                };
                let [a, b, c, d] = camera.corners();
                // Nobody films with a part of it beside the camera.
                if go_round([a, b, c, d]) {
                    let found = in_order([b, d, a, c]);
                    assert_eq!(found, [a, b, c, d], "{board:?} {aside} {above}");
                }
            }
        }
    }
}

/// The ball looks bigger where the wall is nearer. That is a warning only if nothing allows
/// for it.
#[test]
fn a_size_that_the_view_explains_is_no_warning() {
    let camera = camera(35.0, 20.0, Lens::Bulging(-0.2));
    let clip = followed("sizes", camera);
    let warns = |uses| {
        let calibration = marked(camera, uses, Point::default);
        let project = Project {
            calibration,
            ..clip.clone()
        };
        let notes = project.analyse(&project.objects[0]).unwrap().notes;
        notes
            .iter()
            .any(|note| note.contains("bigger in some frames"))
    };
    assert!(warns(EDGE));
    assert!(!warns(TOGETHER));
}

/// Somebody who did not need it is not worse off.
#[test]
fn a_rectangle_does_no_harm_to_a_clip_that_is_square_on() {
    let clips = both("square-on", camera(0.0, 0.0, Lens::Straight), RECTANGLE);
    clips.iter().for_each(is_right);
}

#[test]
fn an_edge_corrects_a_bulging_lens() {
    let [without, with] = both("bulging", camera(0.0, 0.0, Lens::Bulging(-0.2)), EDGE);
    is_right(&with);
    assert!(without.perfect[1].abs() > 0.015 && without.holds[1] < 80);
    // Bent by another formula than the one that corrects it.
    let [without, with] = both("fisheye", camera(0.0, 0.0, Lens::Fisheye), EDGE);
    is_right(&with);
    assert!(without.perfect[1].abs() > 0.01);
}

#[test]
fn both_together_correct_both() {
    let camera = camera(30.0, 20.0, Lens::Bulging(-0.2));
    let [without, with] = both("tilted, bulging", camera, TOGETHER);
    is_right(&with);
    assert!(without.perfect.iter().all(|by| by.abs() > 0.05));
}

/// What the program says that it cannot do.
#[test]
fn motion_in_front_of_the_rectangle_stays_wrong() {
    let camera = Camera {
        before: 0.3,
        ..camera(30.0, 20.0, Lens::Straight)
    };
    let [_, with] = both("0.3 m in front", camera, RECTANGLE);
    assert!(with.perfect.iter().all(|by| *by > 0.05) && with.holds[0] < 50);
}
