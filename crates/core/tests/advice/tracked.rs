//! Advice on points that tracking found in rendered pictures.

use super::{notes, rescaled};
use tracker_core::advice::Fix;
use tracker_core::calibration::Scale;
use tracker_core::demo;
use tracker_core::fit::Model;
use tracker_core::follow::{Follower, Target};
use tracker_core::geom::Point;
use tracker_core::project::{Axis, Clip, FitChoice, Project, TrackedObject};
use tracker_core::synth::{Pose, Scene};

const FRAMES: usize = 60;

/// Follow a ball that turns while its middle goes along a path in the picture.
fn followed(path: impl Fn(f64) -> Point) -> Project {
    let scene = Scene {
        noise: 3.0,
        ..Scene::default()
    };
    let picture = |frame: usize| {
        let t = demo::time(frame);
        let pose = Pose {
            centre: path(t),
            angle: 5.0 * t,
        };
        scene.render(pose, frame as u64)
    };
    let mut project = Project::new(Clip {
        name: "ball.mp4".into(),
        width: scene.width,
        height: scene.height,
        frames: FRAMES,
        rate: 60.0,
    });
    project.objects.push(TrackedObject::new("Ball"));
    project.calibration.scale = Some(Scale::Line {
        a: demo::ROD.0,
        b: demo::ROD.1,
        length: 1.0,
    });
    let target = Target {
        at: path(demo::time(0)) + Point::new(3.0, -2.0),
        radius: None,
    };
    let (mut follower, mark) = Follower::start(&picture(0), demo::time(0), target, 0).unwrap();
    project.put(0, 0, mark);
    for frame in 1..FRAMES {
        let mark = follower.step(picture(frame), demo::time(frame)).unwrap();
        project.put(0, frame, mark);
    }
    project
}

#[test]
fn a_tracked_throw_is_left_alone_until_something_is_wrong() {
    let mut throw = followed(demo::pixel);
    throw.objects[0].fit = Some(FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: None,
    });
    assert_eq!(notes(&throw), []);

    let long = rescaled(&throw, 100.0);
    let found = notes(&long);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].fix, Fix::CheckScale);

    // The same pictures, played at half speed.
    let mut slow = throw.clone();
    slow.clip.rate = 30.0;
    for mark in slow.objects[0].marks.values_mut() {
        mark.time *= 2.0;
    }
    let found = notes(&slow);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].fix, Fix::CheckFilmedAt);

    let mut turned = throw;
    turned.calibration.angle = 0.12;
    let found = notes(&turned);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].fix, Fix::CheckAxes);
}

#[test]
fn a_tracked_swing_is_left_alone() {
    let swing = |t: f64| Point::new(320.0 + 150.0 * (6.0 * t).cos(), 250.0);
    let mut project = followed(swing);
    project.objects[0].fit = Some(FitChoice {
        axis: Axis::X,
        model: Model::Sine,
        between: None,
    });
    assert_eq!(notes(&project), []);

    project.objects[0].fit = Some(FitChoice {
        axis: Axis::X,
        model: Model::Parabola,
        between: None,
    });
    let found = notes(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].fix, Fix::Look);
}
