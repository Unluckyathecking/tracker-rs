//! Objects that look the same as the one being followed.

mod wider;

use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::{Miss, Object, Tracker};
use wider::wider;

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
    let mut tracker = Tracker::new(&ball, wider(object), 0.0).unwrap();
    let left = stamp(&ball, &empty, (280, 180), (250, 180), 40);
    let both = stamp(&ball, &left, (280, 180), (310, 180), 40);
    assert_eq!(tracker.step(both, 0.1), Err(Miss::Tied));
    // One alone is no better, even back where the object was: it could be either.
    assert_eq!(tracker.step(left, 0.2), Err(Miss::Tied));
    let back = stamp(&ball, &empty, (280, 180), (286, 180), 40);
    assert_eq!(tracker.step(back, 0.3), Err(Miss::Tied));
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
        let mut tracker = Tracker::new(&first, wider(object), 0.0).unwrap();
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
        // Had the object gone further than the twin's distance unseen, the twin
        // could be the one there now, so the user is asked.
        let passed = speed * 10.0 > apart;
        assert_eq!(tracker.misses() > 0, passed, "{apart} apart");
    }
}

#[test]
fn a_twin_already_there_does_not_replace_a_ball_hidden_at_once() {
    let first = twins(0, 42.0, 0.0, false);
    let object = Object::sized(&first, Point::new(300.0, 200.0), 14.0);
    let mut tracker = Tracker::new(&first, wider(object), 0.0).unwrap();
    for k in 1..8 {
        assert!(tracker.step(twins(k, 42.0, 0.0, true), k as f64).is_err());
    }
}

#[derive(Clone, Copy)]
struct Ball {
    at: Point,
    radius: f64,
    angle: f64,
    /// Radius of a black spot that is not there at first.
    spot: f64,
}

fn ball(x: f64) -> Ball {
    Ball {
        at: Point::new(x, 200.0),
        radius: 14.0,
        angle: 0.0,
        spot: 0.0,
    }
}

/// Equal balls, and a post in front of them between two columns.
fn cast(balls: &[Ball], post: Option<(usize, usize)>, seed: u64) -> Yuv {
    let scene = Scene {
        noise: 2.0,
        radius: balls[0].radius,
        ..Scene::default()
    };
    let mut picture = scene.render(level(-900.0), seed);
    for (ball, n) in balls.iter().zip(1..) {
        let pose = Pose {
            centre: ball.at,
            angle: ball.angle,
        };
        // Pictures are drawn from the top, so the rows below the ball can be left out.
        let low = (ball.at.y + scene.radius) as usize + 3;
        let shorter = Scene {
            height: low.min(scene.height),
            ..scene.clone()
        };
        let alone = shorter.render(pose, seed + 1000 * n);
        let spot = ball.at + Point::new(3.0, -5.0);
        let reach = (scene.radius + 1.0).max(ball.spot + 5.0);
        let near = |middle: f64, size| {
            (middle - reach).max(0.0) as usize..((middle + reach) as usize + 1).min(size)
        };
        for row in near(ball.at.y, 480) {
            for column in near(ball.at.x, 640) {
                let pixel = Point::new(column as f64 + 0.5, row as f64 + 0.5);
                let k = row * 640 + column;
                if pixel.distance(spot) < ball.spot {
                    picture.data[k] = 20;
                } else if pixel.distance(ball.at) < scene.radius + 1.0 {
                    picture.data[k] = alone.data[k];
                }
            }
        }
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
    let mut tracker = Tracker::new(&first, wider(object), 0.0).unwrap();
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
    never_swapped("both changed", 18, 24, |k| {
        let spot = (0.42 * k as f64).min(4.5);
        let balls = [150.3, 198.3].map(|x| Ball { spot, ..ball(x) });
        (
            150.3,
            cast(&balls, (k >= 18).then_some((126, 172)), k as u64),
        )
    });
}

#[test]
fn a_twin_turned_another_way_is_known() {
    never_swapped("turned", 5, 20, |k| {
        let x = 90.3 + 4.0 * k as f64;
        let balls = [(x, 0.2 * k as f64), (230.3, 2.0)].map(|(x, angle)| Ball { angle, ..ball(x) });
        (x, cast(&balls, (k >= 5).then_some((80, 214)), k as u64))
    });
}

#[test]
fn a_twin_just_past_a_post_is_known_at_once() {
    never_swapped("past a post", 5, 6, |k| {
        let x = 50.3 + 25.0 * k as f64;
        let balls = [ball(x), ball(206.3)];
        (x, cast(&balls, Some((161, 191)), k as u64))
    });
}

#[test]
fn a_twin_that_arrives_while_the_ball_is_hidden_is_not_taken_for_it() {
    never_swapped("enters", 4, 13, |k| {
        let balls = [ball(100.3), ball(300.3)];
        let seen = if k >= 9 { &balls[..] } else { &balls[..1] };
        (100.3, cast(seen, (k >= 4).then_some((80, 121)), k as u64))
    });
    never_swapped("rolls in", 4, 16, |k| {
        let x = (250.3 - 8.0 * k.saturating_sub(3) as f64).max(178.8);
        let balls = [ball(150.3), ball(x)];
        (
            150.3,
            cast(&balls, (k >= 4).then_some((130, 164)), k as u64),
        )
    });
}

#[test]
fn neither_of_two_still_twins_replaces_a_fast_ball_hidden_just_before_them() {
    for shift in [0.1, 0.35, 0.6, 0.85] {
        never_swapped("before two", 5, 7, |k| {
            let x = 40.3 + 30.0 * k as f64;
            let balls = [ball(x), ball(210.3 + shift), ball(239.3 + shift)];
            let post = (x as usize - 16, x as usize + 17);
            (x, cast(&balls, (k >= 5).then_some(post), k as u64))
        });
    }
}

/// One ball rolling into an equal one at rest.
#[derive(Clone, Copy, Debug)]
struct Collision {
    radius: f64,
    /// Pixels a picture.
    speed: f64,
    /// When they touch, in pictures.
    meet: f64,
    /// Coefficient of restitution.
    bounce: f64,
    angle: f64,
    /// Whether a black spot grows on both balls, so that neither looks as it did.
    changing: bool,
}

impl Collision {
    fn at(&self, t: f64) -> [Ball; 2] {
        let Self { speed, meet, .. } = *self;
        let line = Point::new(self.angle.cos(), self.angle.sin());
        let after = (t - meet).max(0.0);
        let given = line * (speed * self.angle.cos() * (1.0 + self.bounce) / 2.0);
        let contact = Point::new(60.3 + speed * meet, 200.0);
        let first = Point::new(60.3 + speed * t.min(meet), 200.0)
            + (Point::new(speed, 0.0) - given) * after;
        let second = contact + line * (2.03 * self.radius) + given * after;
        let spot = if self.changing {
            (0.42 * t).min(4.5)
        } else {
            0.0
        };
        [first, second].map(|at| Ball {
            at,
            radius: self.radius,
            spot,
            ..ball(0.0)
        })
    }

    /// Follow each ball by itself. Returns how many pictures were refused.
    fn follow_each(&self, pictures: usize) -> usize {
        let first = cast(&self.at(0.0), None, 0);
        let mut trackers = [0, 1].map(|followed| {
            let object = Object::sized(&first, self.at(0.0)[followed].at, self.radius);
            Tracker::new(&first, wider(object), 0.0).unwrap()
        });
        let mut refused = 0;
        for k in 1..=pictures {
            let balls = self.at(k as f64);
            let picture = cast(&balls, None, k as u64);
            for (followed, tracker) in trackers.iter_mut().enumerate() {
                match tracker.step(picture.clone(), k as f64 / 30.0) {
                    Ok(fix) => {
                        let off = fix.centre.distance(balls[followed].at);
                        assert!(
                            off < 1.0,
                            "{self:?}, ball {followed}, step {k}: {off:.1} px off"
                        );
                    }
                    Err(_) => refused += 1,
                }
            }
        }
        refused
    }
}

/// Follow the balls of each collision on a thread of its own. Returns how many
/// pictures were refused.
fn follow_all(collisions: &[Collision], pictures: usize) -> usize {
    std::thread::scope(|scope| {
        let runs: Vec<_> = collisions
            .iter()
            .map(|collision| scope.spawn(move || collision.follow_each(pictures)))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).sum()
    })
}

#[test]
fn colliding_twins_are_told_apart() {
    const PICTURES: usize = 12;
    let mut collisions = Vec::new();
    for speed in [18.0, 22.0, 25.0] {
        for (meet, bounce, angle) in [(4.05, 0.95, 0.0), (4.25, 0.6, 0.0), (4.25, 0.8, 0.35)] {
            collisions.push(Collision {
                radius: 14.0,
                speed,
                meet,
                bounce,
                angle,
                changing: false,
            });
        }
    }
    let refused = follow_all(&collisions, PICTURES);
    let steps = 2 * PICTURES * collisions.len();
    println!("PASSMARK colliding twins: {refused} of {steps} refused, none swapped");
    assert!(10 * refused <= steps);
}

#[test]
fn a_struck_ball_is_not_swapped_for_the_one_that_takes_its_place() {
    let mut collisions = Vec::new();
    for speed in [22.0, 25.0] {
        for meet in [4.02, 4.3] {
            for bounce in [0.4, 0.6, 0.95] {
                collisions.push(Collision {
                    radius: 12.0,
                    speed,
                    meet,
                    bounce,
                    angle: 0.0,
                    changing: false,
                });
            }
        }
    }
    let refused = follow_all(&collisions, 15);
    let steps = 30 * collisions.len();
    println!("PASSMARK small fast twins: {refused} of {steps} refused, none swapped");
}

#[test]
fn colliding_twins_are_told_apart_after_both_have_changed_their_look() {
    let mut collisions = Vec::new();
    for speed in [22.0, 24.0] {
        for meet in [16.02, 16.1, 16.3] {
            for bounce in [0.4, 0.6, 0.8] {
                collisions.push(Collision {
                    radius: 12.0,
                    speed,
                    meet,
                    bounce,
                    angle: 0.0,
                    changing: true,
                });
            }
        }
    }
    follow_all(&collisions, 23);
}
