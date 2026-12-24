//! When following asks for a new click instead of carrying on.

use tracker_core::follow::{FollowError, Follower, GIVE_UP, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::Mark;
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::Miss;

fn at(x: f64) -> Point {
    Point::new(x, 200.0)
}

fn picture(radius: f64, x: Option<f64>, seed: usize) -> Yuv {
    let scene = Scene {
        radius,
        noise: 2.0,
        ..Scene::default()
    };
    let pose = Pose {
        centre: at(x.unwrap_or(-500.0)),
        angle: 0.0,
    };
    scene.render(pose, seed as u64)
}

/// Follow a ball that is at these places, or hidden. It ends as a run does.
fn follow(radius: f64, places: &[Option<f64>]) -> Vec<Result<Mark, Miss>> {
    let target = Target {
        at: at(places[0].unwrap()),
        radius: Some(radius),
    };
    let (mut follower, _) =
        Follower::start(&picture(radius, places[0], 0), 0.0, target, 0).unwrap();
    let mut steps = Vec::new();
    for (k, x) in places.iter().enumerate().skip(1) {
        let found = follower.step(picture(radius, *x, k), k as f64 / 30.0);
        if let (Ok(mark), Some(x)) = (found, x) {
            let off = mark.pixel.distance(at(*x));
            assert!(off < 0.5, "picture {k} is {off} px out");
        }
        steps.push(found);
        if follower.gave_up() {
            break;
        }
    }
    steps
}

/// Rolling at a steady pace, and hidden in some of the pictures.
fn rolling(pace: f64, hidden: std::ops::Range<usize>) -> Vec<Option<f64>> {
    (0..20)
        .map(|k| (!hidden.contains(&k)).then_some(60.0 + pace * k as f64))
        .collect()
}

#[test]
fn a_large_slow_ball_is_found_again_after_a_short_gap() {
    let steps = follow(14.0, &rolling(5.0, 8..11));
    let missed: Vec<usize> = (1..20).filter(|k| steps[k - 1].is_err()).collect();
    assert_eq!(missed, [8, 9, 10]);
    let gone = follow(14.0, &rolling(5.0, 8..20));
    assert_eq!(gone.len(), 7 + GIVE_UP);
}

#[test]
fn a_ball_that_could_be_mistaken_is_asked_about_at_the_first_miss() {
    for (name, radius, pace, hidden) in [
        ("small", 8.0, 3.0, 8..11),
        ("fast", 14.0, 20.0, 8..11),
        ("not found since the click", 14.0, 5.0, 1..4),
    ] {
        let first = hidden.start;
        let steps = follow(radius, &rolling(pace, hidden));
        assert_eq!(steps.len(), first, "{name}");
        assert!(steps[first - 1].is_err(), "{name}");
        assert!(steps[..first - 1].iter().all(Result::is_ok), "{name}");
    }
}

#[test]
fn a_ball_that_gets_too_fast_is_not_placed() {
    // Moves of 8, 24, 40 and then 56 pixels, which is 4 times its radius.
    let places: Vec<_> = (0..7)
        .map(|k| Some(40.0 + 8.0 * f64::from(k * k)))
        .collect();
    let steps = follow(14.0, &places);
    assert_eq!(steps.len(), 4);
    assert!(steps[..3].iter().all(Result::is_ok));
    assert_eq!(steps[3], Err(Miss::Fast));
}

/// It may be something else that has just come into sight.
#[test]
fn a_small_ball_that_turns_back_at_once_is_asked_about() {
    // Moves of 16 pixels one way and then the other.
    let places: Vec<_> = [100.0, 116.0, 132.0, 116.0, 100.0].map(Some).into();
    let steps = follow(8.0, &places);
    assert_eq!(steps.len(), 3);
    assert!(steps[..2].iter().all(Result::is_ok));
    assert_eq!(steps[2], Err(Miss::Ambiguous));
    // A larger one can be told from other things.
    assert!(follow(14.0, &places).iter().all(Result::is_ok));
    // Nor does a small one that turns back slowly look like anything else.
    let slow: Vec<_> = [100.0, 106.0, 112.0, 106.0, 100.0].map(Some).into();
    assert!(follow(8.0, &slow).iter().all(Result::is_ok));
}

#[test]
fn a_circle_inside_a_block_is_refused_at_the_click() {
    let mut block = picture(14.0, None, 0);
    for row in 170..230 {
        block.data[row * 640 + 240..row * 640 + 360].fill(200);
    }
    let start = |radius: f64| {
        let target = Target {
            at: at(300.0),
            radius: Some(radius),
        };
        Follower::start(&block, 0.0, target, 0).err()
    };
    assert!(matches!(start(20.0), Some(FollowError::Cut)));
    assert!(start(72.0).is_none());
}
