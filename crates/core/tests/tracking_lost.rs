//! Finding an object again after it could not be seen for a while.

use tracker_core::follow::{Follower, GIVE_UP, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::Miss;

fn scene() -> Scene {
    Scene {
        height: 240,
        noise: 2.0,
        ..Scene::default()
    }
}

fn ball(x: f64, seed: usize) -> Yuv {
    let pose = Pose {
        centre: Point::new(x, 120.3),
        angle: 0.0,
    };
    scene().render(pose, seed as u64)
}

fn dark(seed: usize) -> Yuv {
    let black = Scene {
        background: [16.0, 128.0, 128.0],
        texture: 0.0,
        ..scene()
    };
    let nowhere = Pose {
        centre: Point::new(-900.0, 0.0),
        angle: 0.0,
    };
    black.render(nowhere, seed as u64)
}

/// Follow the ball from picture 0. `x` is where it really is, and `picture` what the
/// camera shows. Gives what each later picture brought, having checked every place.
fn follow(
    name: &str,
    count: usize,
    x: impl Fn(usize) -> f64,
    picture: impl Fn(usize) -> Yuv,
) -> Vec<Option<Miss>> {
    let target = Target {
        at: Point::new(x(0), 120.3),
        radius: Some(14.0),
    };
    let (mut follower, _) = Follower::start(&picture(0), 0.0, target, 0).unwrap();
    (1..count)
        .map(|k| {
            assert!(!follower.gave_up(), "{name}, picture {k}: gave up");
            match follower.step(picture(k), k as f64 / 30.0) {
                Ok(mark) => {
                    let off = mark.pixel.distance(Point::new(x(k), 120.3));
                    assert!(off < 0.5, "{name}, picture {k}: {off:.1} px off");
                    None
                }
                Err(why) => Some(why),
            }
        })
        .collect()
}

/// A repeated picture makes the ball seem to stop. The next one may not show it.
#[test]
fn a_repeated_picture_does_not_lose_a_ball_in_steady_motion() {
    for speed in [9.0, 22.0, 40.0] {
        for dark_after in [0, 1, 3] {
            // Picture 6 shows what picture 5 did.
            let shown = |k: usize| 40.3 + speed * if k == 6 { 5.0 } else { k as f64 };
            let is_dark = |k: usize| k > 6 && k <= 6 + dark_after;
            let name = format!("{speed} px a picture, {dark_after} dark");
            let found = follow(&name, 14, shown, |k| {
                if is_dark(k) {
                    dark(k)
                } else {
                    ball(shown(k), k)
                }
            });
            for (k, miss) in (1..).zip(&found) {
                assert_eq!(miss.is_some(), is_dark(k), "{name}, picture {k}: {miss:?}");
            }
        }
    }
}

/// It moves off so fast that nothing is known of its speed when it is next seen.
#[test]
fn a_ball_unseen_just_after_the_click_is_found_further_on() {
    let x = |k: usize| 40.3 + 60.0 * k as f64;
    let found = follow("fast start", 6, x, |k| {
        if k == 1 { dark(k) } else { ball(x(k), k) }
    });
    assert_eq!(found.iter().filter(|m| m.is_some()).count(), 1, "{found:?}");
}

#[test]
fn a_bob_that_leaves_the_picture_is_found_when_it_comes_back() {
    // Out of sight for longer than the usual patience.
    let x = |k: usize| 440.3 + 260.0 * (0.11 * k as f64).sin();
    let found = follow("out and back", 45, x, |k| ball(x(k), k));
    let whole = |k: usize| x(k) < 640.0 - 14.0;
    assert!((1..45).filter(|k| !whole(*k)).count() > GIVE_UP);
    for (k, miss) in (1..).zip(&found) {
        if !whole(k) {
            assert_eq!(*miss, Some(Miss::Edge), "picture {k}");
        }
    }
    let late = (1..).zip(&found).filter(|(k, m)| whole(*k) && m.is_some());
    assert!(late.count() <= 3, "{found:?}");
}

/// The second ball comes into view while a post hides the first, further off than
/// the first can have gone.
#[test]
fn another_ball_out_of_reach_is_not_taken_for_the_hidden_one() {
    let scene = |k: usize| Scene {
        post: (k >= 6).then_some((50.0, 130.0)),
        ..scene()
    };
    let x = |k: usize| 40.3 + 4.0 * k as f64;
    let found = follow("another", 14, x, |k| {
        let pose = |x| Pose {
            centre: Point::new(x, 120.3),
            angle: 0.0,
        };
        let mut picture = scene(k).render(pose(x(k)), k as u64);
        if k >= 9 {
            let other = scene(k).render(pose(400.3), k as u64);
            for row in 0..240 {
                let right = row * 640 + 320..(row + 1) * 640;
                picture.data[right.clone()].copy_from_slice(&other.data[right]);
            }
        }
        picture
    });
    assert!(found[..5].iter().all(Option::is_none), "{found:?}");
    assert!(found[5..].iter().all(Option::is_some), "{found:?}");
}
