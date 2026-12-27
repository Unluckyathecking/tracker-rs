//! A ball that is clear in brightness but stands out only a little in a colour plane, which
//! has half the detail.

use tracker_core::geom::Point;
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::{Guess, Object, Tracker};

const BALL: Point = Point { x: 300.3, y: 200.8 };

/// The wall is 30 levels away in the first colour plane and 110 in brightness.
fn scene(radius: f64, marking: f64, noise: f64) -> Scene {
    Scene {
        radius,
        ball: [80.0, 91.0, 128.0],
        marking: [80.0, marking, 128.0],
        background: [190.0, 121.0, 128.0],
        texture: 0.0,
        noise,
        ..Scene::default()
    }
}

fn poses(smear: f64) -> Vec<Pose> {
    let along = |k: i32| smear * (f64::from(k) / 7.0 - 1.0) / 2.0;
    let at = |k| BALL + Point::new(along(k), 0.0);
    (0..15)
        .map(|k| Pose {
            centre: at(k),
            angle: 0.0,
        })
        .collect()
}

/// Something in front of a disc that differs from it in that plane only. Brightness shows
/// one clear disc and nothing else.
#[test]
fn what_differs_in_a_weak_plane_only_is_a_question() {
    for radius in [24.0, 40.0, 60.0] {
        for difference in [-30.0, -20.0, 20.0, 30.0] {
            for smear in [0.0, 6.0] {
                for noise in [0.0, 2.0] {
                    let scene = scene(radius, 91.0 + difference, noise);
                    let image = scene.render_blurred(&poses(smear), 4);
                    let in_front = BALL + Point::new(0.45 * radius, 0.0);
                    let found = Object::outlined(&image, in_front);
                    let is_disc = matches!(&found, Guess::Clear(o) if o.radius > 0.6 * radius);
                    assert!(
                        !is_disc,
                        "{radius}, {difference}, {smear}, {noise}: {found:?}"
                    );
                }
            }
        }
    }
}

/// The opposite: nothing is in front, however the noise falls.
#[test]
fn a_ball_weak_in_one_plane_is_no_question() {
    for radius in [10.0, 14.0, 30.0] {
        for seed in 0..20 {
            let image = scene(radius, 91.0, 3.0).render_blurred(&poses(0.0), seed);
            let found = Object::guess(&image, BALL);
            assert!(
                matches!(&found, Guess::Clear(o) if o.centre.distance(BALL) < 1.0),
                "{radius}, {seed}: {found:?}"
            );
        }
    }
}

/// An orange ball leaves a bright table for a dark board. In brightness it is darker than the
/// one and lighter than the other, and the edge between them stands out more than the ball.
#[test]
fn the_edge_of_a_table_is_no_reason_to_follow_a_coloured_ball_by_its_brightness() {
    const EDGE: usize = 200;
    let scene = Scene {
        radius: 12.0,
        ball: [120.0, 100.0, 165.0],
        marking: [120.0, 100.0, 165.0],
        background: [85.0, 128.0, 128.0],
        noise: 2.0,
        ..Scene::default()
    };
    for start in [200.0, 206.0, 212.0] {
        let ball = |k: u64| Point::new(300.0, start - 12.0 * k as f64);
        let picture = |k: u64| {
            let centre = ball(k);
            let mut image = scene.render(Pose { centre, angle: 0.0 }, k);
            for y in EDGE..image.height {
                for x in 0..image.width {
                    let place = Point::new(x as f64 + 0.5, y as f64 + 0.5);
                    if place.distance(centre) > scene.radius {
                        image.data[y * image.width + x] = 150;
                    }
                }
            }
            image
        };
        let first = picture(0);
        let object = Object::sized(&first, ball(0), scene.radius);
        let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
        for k in 1..10 {
            let found = tracker.step(picture(k), k as f64 / 30.0);
            let is_right = found.is_ok_and(|fix| fix.centre.distance(ball(k)) < 3.0);
            assert!(is_right, "from {start}, picture {k}: {found:?}");
        }
    }
}

/// The ball is somewhat brighter than the stripes are on average, and so is every other stripe.
#[test]
fn a_coloured_ball_before_stripes_is_followed_by_its_colour() {
    let scene = Scene {
        radius: 12.0,
        ball: [120.0, 128.0, 160.0],
        marking: [120.0, 128.0, 160.0],
        noise: 2.0,
        ..Scene::default()
    };
    let ball = |k: u64| Point::new(100.0 + 7.0 * k as f64, 200.0);
    let picture = |k: u64| {
        let centre = ball(k);
        let mut image = scene.render(Pose { centre, angle: 0.0 }, k);
        for y in 0..image.height {
            for x in 0..image.width {
                let place = Point::new(x as f64 + 0.5, y as f64 + 0.5);
                if place.distance(centre) > scene.radius {
                    image.data[y * image.width + x] =
                        if (x / 4).is_multiple_of(2) { 60 } else { 140 };
                }
            }
        }
        image
    };
    let first = picture(0);
    let object = Object::sized(&first, ball(0), scene.radius);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    for k in 1..12 {
        let found = tracker.step(picture(k), k as f64 / 30.0);
        let is_right = found.is_ok_and(|fix| fix.centre.distance(ball(k)) < 3.0);
        assert!(is_right, "picture {k}: {found:?}");
    }
}
