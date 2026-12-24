//! A ball that is clear in brightness but stands out only a little in a colour plane, which
//! has half the detail.

use tracker_core::geom::Point;
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::{Guess, Object};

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
