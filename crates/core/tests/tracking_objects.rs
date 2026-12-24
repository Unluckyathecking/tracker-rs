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
            let fix = tracker.step(picture, k as f64 / 30.0);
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
            (k, tracker.step(picture, k as f64 / 30.0))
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
    assert_eq!(tracker.step(both, 0.1), Err(Miss::Ambiguous));
    // One alone is no better: it could be either. Back where it was, it is known.
    assert!(tracker.step(left, 0.2).is_err());
    let back = stamp(&ball, &empty, (280, 180), (286, 180), 40);
    let one = tracker.step(back, 0.3).unwrap();
    assert!(one.centre.distance(Point::new(306.0, 200.0)) < 0.01);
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
            .step(scene.render(pose(k), k as u64), k as f64)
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

fn level(x: f64) -> Pose {
    Pose {
        centre: Point::new(x, 200.0),
        angle: 0.0,
    }
}

/// Two identical balls rolling along together. The one followed starts at x = 300
/// and can be hidden.
fn twins(k: usize, apart: f64, speed: f64, hidden: bool) -> Yuv {
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    let x = speed * k as f64;
    let one = scene.render(level(300.0 + x), k as u64);
    let other = scene.render(level(300.0 + x + apart), 500 + k as u64);
    // Everything right of the line half way between comes from the other picture.
    let line = (300.0 + x + apart / 2.0) as usize;
    let base = if hidden {
        scene.render(level(-900.0), k as u64)
    } else {
        one
    };
    let mut data = base.data;
    for row in 0..480 {
        let (a, b) = (row * 640 + line, (row + 1) * 640);
        data[a..b].copy_from_slice(&other.data[a..b]);
    }
    Yuv::new(640, 480, data).unwrap()
}

#[test]
fn a_hidden_ball_is_not_swapped_for_its_twin() {
    for (apart, speed) in [(48.0, 4.0), (40.0, 0.0), (60.0, 9.0), (90.0, 0.0)] {
        let first = twins(0, apart, speed, false);
        let object = Object::sized(&first, Point::new(300.0, 200.0), 14.0);
        let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
        for k in 1..22 {
            let hidden = (6..16).contains(&k);
            let step = tracker.step(twins(k, apart, speed, hidden), k as f64 / 30.0);
            let truth = Point::new(300.0 + speed * k as f64, 200.0);
            match step {
                Ok(fix) => assert!(
                    !hidden && fix.centre.distance(truth) < 0.2,
                    "{apart} apart, step {k}: {fix:?}"
                ),
                Err(why) => assert!(k >= 6, "{apart} apart, step {k}: {why:?}"),
            }
        }
        assert_eq!(tracker.misses(), 0, "{apart} apart: not picked up again");
    }
}

#[test]
fn a_twin_already_there_does_not_replace_a_ball_hidden_at_once() {
    let first = twins(0, 42.0, 0.0, false);
    let object = Object::sized(&first, Point::new(300.0, 200.0), 14.0);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    for k in 1..8 {
        assert!(tracker.step(twins(k, 42.0, 0.0, true), k as f64).is_err());
    }
}

/// Follow a height given in pixels for each picture, and count the refusals.
fn refusals(name: &str, height: impl Fn(f64) -> f64, count: usize) -> usize {
    let at = |k: f64| Pose {
        centre: Point::new(150.0 + 3.0 * k, 440.0 - height(k)),
        angle: 0.0,
    };
    let first = usual().render(at(0.0), 0);
    let object = Object::sized(&first, at(0.0).centre, usual().radius);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    let mut refused = 0;
    for k in 1..count {
        let pose = at(k as f64);
        match tracker.step(usual().render(pose, k as u64), k as f64 / 30.0) {
            Ok(fix) => assert!(fix.centre.distance(pose.centre) < 0.3),
            Err(_) => refused += 1,
        }
    }
    println!("PASSMARK {name}: {refused} of {} refused", count - 1);
    refused
}

#[test]
fn a_hard_bounce_is_followed() {
    // Falls from 380 pixels up, reaching 30 a picture, and bounces for ever.
    let height = |k: f64| {
        let half = (2.0f64 * 380.0 / 1.2).sqrt();
        let t = (k + half) % (2.0 * half) - half;
        380.0 - 0.6 * t * t
    };
    assert_eq!(refusals("hard bounce", height, 80), 0);
}

#[test]
fn a_ball_kicked_from_rest_is_followed() {
    let height = |k: f64| if k < 6.0 { 0.0 } else { 45.0 * (k - 5.0) };
    assert_eq!(refusals("kicked from rest", height, 13), 0);
}

#[test]
fn motion_blur_as_a_ball_falls() {
    // A drop filmed at 60 a second, 480 pixels to 2.4 metres, for three shutters.
    for (open, limit) in [(0.1, 0), (0.25, 0), (0.5, 0)] {
        let scene = Scene {
            width: 96,
            ..usual()
        };
        let at = |k: f64| Pose {
            centre: Point::new(48.0, 40.0 + 0.5 * 9.81 * 200.0 * (k / 60.0).powi(2)),
            angle: 0.0,
        };
        let picture = |k: usize| {
            let poses: Vec<_> = (0..9)
                .map(|i| at(k as f64 + open * (f64::from(i) - 4.0) / 9.0))
                .collect();
            scene.render_blurred(&poses, k as u64)
        };
        let first = picture(0);
        let object = Object::sized(&first, at(0.0).centre, usual().radius);
        let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
        let (mut refused, mut worst) = (0, 0.0f64);
        for k in 1..38 {
            match tracker.step(picture(k), k as f64 / 60.0) {
                Ok(fix) => worst = worst.max(fix.centre.distance(at(k as f64).centre)),
                Err(_) => refused += 1,
            }
        }
        println!(
            "PASSMARK blur, shutter open {open}: {refused} of 37 refused, worst {worst:.3} px"
        );
        assert!(refused <= limit && worst < 1.0);
    }
}

/// Several balls, each with its place, turn and brightness of marking, and a
/// post in front of them between two columns.
fn cast(balls: &[(f64, f64, f64)], post: Option<(usize, usize)>, seed: u64) -> Yuv {
    const HALF: usize = 24;
    let scene = |marking: f64| Scene {
        noise: 2.0,
        marking: [marking, 128.0, 128.0],
        ..Scene::default()
    };
    let mut picture = scene(60.0).render(level(-900.0), seed);
    for (n, (x, angle, marking)) in balls.iter().enumerate() {
        let pose = Pose {
            angle: *angle,
            ..level(*x)
        };
        let alone = scene(*marking).render(pose, seed + 1000 * (n as u64 + 1));
        let corner = (*x as usize - HALF, 200 - HALF);
        picture = stamp(&alone, &picture, corner, corner, 2 * HALF);
    }
    if let Some((left, right)) = post {
        for row in 0..picture.height {
            picture.data[row * 640 + left..row * 640 + right].fill(150);
        }
    }
    picture
}

/// Follow the first ball from where it stands in picture 0. It must be found
/// before picture `hidden` and must not be found from there on.
fn never_swapped(name: &str, hidden: usize, count: usize, at: impl Fn(usize) -> (f64, Yuv)) {
    let (x, first) = at(0);
    let object = Object::sized(&first, Point::new(x, 200.0), 14.0);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    for k in 1..count {
        let (x, picture) = at(k);
        match tracker.step(picture, k as f64 / 30.0) {
            Ok(fix) => {
                let off = fix.centre.distance(Point::new(x, 200.0));
                assert!(k < hidden && off < 0.5, "{name}, step {k}: {off:.1} px off");
            }
            Err(why) => assert!(k >= hidden, "{name}, step {k}: {why:?}"),
        }
    }
}

#[test]
fn a_twin_is_known_though_both_have_changed_their_look() {
    never_swapped("both faded", 24, 30, |k| {
        let marking = 60.0 + 3.0 * k.min(24) as f64;
        let balls = [(150.3, 0.0, marking), (198.3, 0.0, marking)];
        let post = (k >= 24).then_some((126, 172));
        (150.3, cast(&balls, post, k as u64))
    });
}

#[test]
fn a_twin_turned_another_way_is_known() {
    never_swapped("turned", 5, 20, |k| {
        let x = 90.3 + 4.0 * k as f64;
        let balls = [(x, 0.2 * k as f64, 60.0), (230.3, 2.0, 60.0)];
        (x, cast(&balls, (k >= 5).then_some((80, 214)), k as u64))
    });
}

#[test]
fn a_twin_just_past_a_post_is_known_at_once() {
    never_swapped("past a post", 5, 6, |k| {
        let x = 50.3 + 25.0 * k as f64;
        let balls = [(x, 0.0, 60.0), (206.3, 0.0, 60.0)];
        (x, cast(&balls, Some((161, 191)), k as u64))
    });
}

#[test]
fn a_twin_that_arrives_while_the_ball_is_hidden_is_not_taken_for_it() {
    never_swapped("enters", 4, 13, |k| {
        let balls = [(100.3, 0.0, 60.0), (300.3, 0.0, 60.0)];
        let seen = if k >= 9 { &balls[..] } else { &balls[..1] };
        (100.3, cast(seen, (k >= 4).then_some((80, 121)), k as u64))
    });
    never_swapped("rolls in", 4, 16, |k| {
        let x = (250.3 - 8.0 * k.saturating_sub(3) as f64).max(178.8);
        let balls = [(150.3, 0.0, 60.0), (x, 0.0, 60.0)];
        (
            150.3,
            cast(&balls, (k >= 4).then_some((130, 164)), k as u64),
        )
    });
}
