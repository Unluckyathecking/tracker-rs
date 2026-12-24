//! Awkward objects: plain, coloured, growing, fading, doubled and very large.

use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::{Miss, Object, Tracker};

fn pose(k: usize) -> Pose {
    let k = k as f64;
    Pose {
        centre: Point::new(120.4 + 8.3 * k, 330.7 - 9.0 * k + 0.2 * k * k),
        angle: 0.02 * k,
    }
}

/// Worst error over forty pictures, each drawn from its own scene.
fn worst(name: &str, scene: impl Fn(usize) -> Scene) -> f64 {
    let first = scene(0).render(pose(0), 0);
    let object = Object::sized(&first, pose(0).centre, scene(0).radius);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    let worst = (1..40)
        .map(|k| {
            let picture = scene(k).render(pose(k), k as u64);
            let fix = tracker.step(&picture, k as f64 / 30.0);
            fix.unwrap().centre.distance(pose(k).centre)
        })
        .fold(0.0, f64::max);
    println!("PASSMARK {name}: worst error {worst:.3} px");
    worst
}

fn usual() -> Scene {
    Scene {
        noise: 3.0,
        ..Scene::default()
    }
}

#[test]
fn a_plain_ball() {
    let plain = |_| Scene {
        marking: usual().ball,
        ..usual()
    };
    assert!(worst("plain ball", plain) < 0.5);
}

#[test]
fn a_ball_that_differs_only_in_colour() {
    let colour = [90.0, 90.0, 200.0];
    let red = |_| Scene {
        ball: colour,
        marking: colour,
        ..usual()
    };
    assert!(worst("colour only", red) < 0.5);
}

#[test]
fn a_ball_coming_closer() {
    let growing = |k| Scene {
        radius: 14.0 * 1.012f64.powi(k as i32),
        ..usual()
    };
    assert!(worst("growing by 60 %", growing) < 0.5);
}

#[test]
fn a_ball_whose_look_changes() {
    let fading = |k| Scene {
        marking: [60.0 + 1.8 * k as f64, 128.0, 128.0],
        ..usual()
    };
    assert!(worst("marking half fades", fading) < 0.5);
}

#[test]
fn a_ball_that_loses_its_marking_is_refused_not_misplaced() {
    let fading = |k: usize| Scene {
        marking: [60.0 + 3.5 * k as f64, 128.0, 128.0],
        ..usual()
    };
    let first = fading(0).render(pose(0), 0);
    let object = Object::sized(&first, pose(0).centre, fading(0).radius);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    let steps: Vec<_> = (1..40)
        .map(|k| {
            let picture = fading(k).render(pose(k), k as u64);
            (k, tracker.step(&picture, k as f64 / 30.0))
        })
        .collect();
    assert!(steps.iter().any(|(_, s)| s.is_err()));
    for (k, step) in &steps {
        if let Ok(fix) = step {
            assert!(fix.centre.distance(pose(*k).centre) < 1.0);
        }
    }
}

#[test]
fn a_ball_as_the_light_dims() {
    let dimming = |k| {
        let dim = |v: f64| 20.0 + (v - 20.0) * (1.0 - 0.012 * k as f64);
        Scene {
            ball: usual().ball.map(dim),
            marking: usual().marking.map(dim),
            background: usual().background.map(dim),
            ..usual()
        }
    };
    assert!(worst("light halves", dimming) < 0.5);
}

/// Copy a square of brightness from one place to another.
fn stamp(
    from: &Yuv,
    onto: &Yuv,
    source: (usize, usize),
    target: (usize, usize),
    side: usize,
) -> Yuv {
    let mut data = onto.data.clone();
    for j in 0..side {
        let a = (source.1 + j) * from.width + source.0;
        let b = (target.1 + j) * onto.width + target.0;
        data[b..b + side].copy_from_slice(&from.data[a..a + side]);
    }
    Yuv {
        data,
        ..onto.clone()
    }
}

#[test]
fn two_equal_balls_are_not_guessed_between() {
    let scene = Scene {
        texture: 0.0,
        ..Scene::default()
    };
    let at = |x: f64| Pose {
        centre: Point::new(x, 200.0),
        angle: 0.0,
    };
    let ball = scene.render(at(300.0), 0);
    let empty = scene.render(at(-500.0), 0);
    let object = Object::sized(&ball, Point::new(300.0, 200.0), scene.radius);
    let mut tracker = Tracker::new(&ball, object, 0.0).unwrap();
    let left = stamp(&ball, &empty, (280, 180), (250, 180), 40);
    let both = stamp(&ball, &left, (280, 180), (310, 180), 40);
    assert_eq!(tracker.step(&both, 0.1), Err(Miss::Ambiguous));
    let one = tracker.step(&left, 0.2).unwrap();
    assert!(one.centre.distance(Point::new(270.0, 200.0)) < 0.01);
}

#[test]
fn a_large_object() {
    let scene = Scene {
        radius: 130.0,
        noise: 3.0,
        ..Scene::default()
    };
    let pose = |k: usize| Pose {
        centre: Point::new(220.3 + 9.0 * k as f64, 240.2),
        angle: 0.03 * k as f64,
    };
    let first = scene.render(pose(0), 0);
    let mut tracker =
        Tracker::new(&first, Object::sized(&first, pose(0).centre, 130.0), 0.0).unwrap();
    for k in 1..12 {
        let fix = tracker
            .step(&scene.render(pose(k), k as u64), k as f64)
            .unwrap();
        assert!(fix.centre.distance(pose(k).centre) < 0.1);
    }
}

#[test]
fn a_flat_patch_cannot_be_followed() {
    let flat = Yuv::new(64, 64, vec![100; Yuv::byte_len(64, 64)]).unwrap();
    let object = Object::under(&flat, Point::new(30.0, 30.0));
    assert!(Tracker::new(&flat, object, 0.0).is_none());
}
