//! The smallest made-up clips that show what goes wrong on real footage.
//!
//! Sizes, steps and brightness are close to those measured in the footage. Each clip
//! is also run without its fault, to show that the fault is what matters.

use tracker_core::follow::{Follower, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Colour, Noise};
use tracker_core::track::Object;

const GREY: f64 = 128.0;

/// A picture from the colour at each point, with a little camera noise.
fn picture(size: (usize, usize), seed: usize, colour: impl Fn(Point) -> Colour) -> Yuv {
    const SUB: usize = 3;
    let mut noise = Noise::new(seed as u64);
    let mut data = Vec::with_capacity(Yuv::byte_len(size.0, size.1));
    for (plane, side) in [(0, 1), (1, 2), (2, 2)] {
        for j in 0..size.1.div_ceil(side) {
            for i in 0..size.0.div_ceil(side) {
                let along = |k: usize, s: usize| (k * side) as f64 + place_in(s, side, SUB);
                let sum: f64 = (0..SUB * SUB)
                    .map(|s| colour(Point::new(along(i, s % SUB), along(j, s / SUB)))[plane])
                    .sum();
                let value = sum / (SUB * SUB) as f64 + 2.0 * noise.gaussian();
                data.push(value.round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    Yuv::new(size.0, size.1, data).unwrap()
}

fn place_in(sample: usize, side: usize, count: usize) -> f64 {
    (sample as f64 + 0.5) * side as f64 / count as f64
}

#[derive(Debug, PartialEq)]
struct Tally {
    found: usize,
    refused: usize,
    /// Worst distance from the true place, in pixels.
    worst: f64,
    /// Largest standard error it stated, in pixels.
    stated: f64,
}

/// Click on the object in the first picture and follow it through the rest, until
/// the follower gives up. `None` for a place is a picture without the object.
fn follow(name: &str, radius: f64, clip: impl Iterator<Item = (Yuv, Option<Point>)>) -> Tally {
    let mut clip = clip.enumerate();
    let (_, (first, at)) = clip.next().unwrap();
    let target = Target {
        at: at.unwrap(),
        radius: Some(radius),
    };
    let (mut follower, _) = Follower::start(&first, 0.0, target, 0).unwrap();
    let mut tally = Tally {
        found: 0,
        refused: 0,
        worst: 0.0,
        stated: 0.0,
    };
    for (k, (image, at)) in clip {
        let step = if follower.gave_up() {
            None
        } else {
            follower.step(image, k as f64 / 30.0).ok()
        };
        match (step, at) {
            (Some(mark), Some(at)) => {
                tally.found += 1;
                tally.worst = tally.worst.max(mark.pixel.distance(at));
                tally.stated = tally.stated.max(mark.cov.sigma_max());
            }
            (Some(_), None) => tally.worst = f64::INFINITY,
            (None, Some(_)) => tally.refused += 1,
            (None, None) => {}
        }
    }
    println!("PASSMARK {name}: {tally:?}");
    tally
}

/// A dark shiny ball: brightness at a place measured from its centre.
fn shiny(p: Point, radius: f64) -> f64 {
    let glint = |x: f64, y: f64| p.distance(Point::new(x, y) * radius) < 0.16 * radius;
    if glint(0.1, -0.25) || glint(0.45, 0.05) {
        230.0
    } else {
        80.0 - 35.0 * (p.y - p.x) / radius
    }
}

// A steel ball on a wide pale panel. The panel's edge is fainter than the ball's, but
// much longer.
fn guessed(panel: f64) -> Object {
    let ball = Point::new(400.0, 270.0);
    let wall = picture((900, 600), 1, |p| {
        let y = if p.distance(ball) < 20.0 {
            shiny(p - ball, 20.0)
        } else if p.distance(Point::new(450.0, 300.0)) < 160.0 {
            170.0
        } else {
            170.0 - panel
        };
        [y, GREY, GREY]
    });
    let object = Object::under(&wall, ball);
    println!("PASSMARK size of a ball on a panel {panel} brighter: {object:?}");
    object
}

fn is_the_ball(object: &Object) -> bool {
    object.centre.distance(Point::new(400.0, 270.0)) < 5.0 && (object.radius - 20.0).abs() < 5.0
}

#[test]
fn the_size_of_a_ball_on_a_plain_wall() {
    assert!(is_the_ball(&guessed(0.0)));
}

#[test]
fn the_size_of_a_ball_on_a_large_panel() {
    assert!(is_the_ball(&guessed(50.0)));
}

/// A fast ball just in front of a wall. Its shadow can go round it, and its glints
/// shift, as it passes under the room's light.
struct Drop {
    lamp: bool,
    shadow_moves: bool,
}

impl Drop {
    fn colour(&self, k: usize, from: Point) -> Colour {
        let t = if self.shadow_moves {
            k as f64 / 6.0
        } else {
            0.0
        };
        if from.length() >= 20.0 {
            let shadow = Point::new(-25.0 + 37.0 * t, 29.0);
            let y = if from.distance(shadow) < 18.0 {
                110.0
            } else {
                160.0
            };
            return [y, GREY, GREY];
        }
        let lamp = Point::new((from.x + 6.0) / 11.0, (from.y + 13.0) / 7.0);
        if self.lamp && k == 1 && lamp.length() < 1.0 {
            return [175.0, 100.0, 220.0];
        }
        let glint = |x: f64, y: f64| {
            let near = from - Point::new(x, y);
            (near.x / (3.5 + 4.0 * t)).hypot(near.y / (3.5 - 1.0 * t)) < 1.0
        };
        let bright = glint(3.0 - 4.0 * t, -5.0) || glint(9.0 - 5.0 * t, 1.0 + 1.0 * t);
        let y = if bright { 230.0 } else { 70.0 };
        [y, GREY, GREY]
    }

    fn follow(&self, name: &str) -> Tally {
        // Steps of 100 to 300 pixels, as in the footage.
        let places = [1840.0, 1740.0, 1610.0, 1445.0, 1240.0, 990.0, 700.0];
        let clip = places.into_iter().enumerate().map(|(k, x)| {
            let at = Point::new(x, 60.0);
            let image = picture((1920, 130), k, |p| self.colour(k, p - at));
            (image, Some(at))
        });
        follow(name, 20.0, clip)
    }
}

#[test]
fn a_fast_ball_is_followed_from_the_click() {
    let drop = Drop {
        lamp: false,
        shadow_moves: false,
    };
    let tally = drop.follow("fast ball");
    assert!(tally.refused == 0 && tally.worst < 2.0, "{tally:?}");
}

#[test]
fn a_ball_is_not_lost_for_good_when_a_lamp_lights_it() {
    let drop = Drop {
        lamp: true,
        shadow_moves: false,
    };
    let tally = drop.follow("lamp");
    // Refusing the lit picture is fair. Those after it are as clear as the first.
    assert!(tally.refused <= 1 && tally.worst < 5.0, "{tally:?}");
}

#[test]
fn a_ball_is_not_misplaced_as_its_glints_and_shadow_move() {
    let drop = Drop {
        lamp: false,
        shadow_moves: true,
    };
    let tally = drop.follow("moving shadow");
    assert!(tally.refused == 0 && tally.worst < 1.0, "{tally:?}");
}

/// A long dark block sliding down a ramp along its own length. Its front face starts
/// out paler, and can fade to match the rest as it moves into other light.
fn sliding(name: &str, front: impl Fn(f64) -> f64) -> Tally {
    let along = Point::new(1.0, 0.0).rotated(0.4);
    let clip = (0..22).map(|k| {
        let t = k as f64;
        let at = Point::new(180.0, 150.0) + along * (0.35 * t * t);
        let front = front(t);
        let image = picture((480, 360), k, |p| {
            let own = (p - at).rotated(-0.4);
            let y = if own.y > 43.0 {
                125.0
            } else if own.y > 40.0 {
                235.0
            } else if own.x.abs() > 110.0 || own.y < -40.0 {
                215.0
            } else if own.x > 40.0 {
                front
            } else {
                20.0
            };
            [y, GREY, GREY]
        });
        (image, Some(at))
    });
    follow(name, 58.0, clip)
}

#[test]
fn a_sliding_block_with_a_pale_front_is_followed() {
    let tally = sliding("block with a pale front", |_| 75.0);
    assert!(tally.refused == 0 && tally.worst < 5.0, "{tally:?}");
}

#[test]
fn a_sliding_block_that_turns_plain_is_never_misplaced() {
    let tally = sliding("fading block", |t| {
        75.0 - 45.0 * ((t - 2.0) / 6.0).clamp(0.0, 1.0)
    });
    // Its long edges look the same all the way along, so refusing is fair.
    assert!(tally.worst < 10.0, "{tally:?}");
}

/// A ball swinging away from rest, up to nearly a radius in each picture. The shutter
/// stays open for part of the time between pictures.
fn speeding_up(open: f64, ruler: bool) -> Tally {
    const SAMPLES: usize = 9;
    let place = |t: f64| Point::new(80.0 + 330.0 * (1.0 - (0.1 * t).cos()), 80.0);
    let clip = (0..15).map(|k| {
        let image = picture((480, 160), k, |p| {
            let sum: f64 = (0..SAMPLES)
                .map(|s| {
                    let late = open * (place_in(s, 1, SAMPLES) - 0.5);
                    let from = p - place(k as f64 + late);
                    // A thin ring, open in the middle, in front of a ruler's marks.
                    let mark = ruler && p.x % 14.0 < 3.0 && p.y < 75.0;
                    match from.length() {
                        d if (16.0..23.0).contains(&d) => 180.0,
                        _ if mark => 50.0,
                        _ => 105.0,
                    }
                })
                .sum();
            [sum / SAMPLES as f64, GREY, GREY]
        });
        (image, Some(place(k as f64)))
    });
    follow(
        &format!("speeding up, open {open}, ruler {ruler}"),
        35.0,
        clip,
    )
}

#[test]
fn a_ring_is_followed_over_a_ruler_with_a_short_shutter() {
    let tally = speeding_up(0.05, true);
    assert!(tally.refused == 0 && tally.worst < 2.0, "{tally:?}");
}

#[test]
fn a_blurred_ring_is_followed_over_a_plain_wall() {
    let tally = speeding_up(0.95, false);
    assert!(tally.refused == 0 && tally.worst < 2.0, "{tally:?}");
}

#[test]
fn a_blurred_ring_is_followed_over_a_ruler() {
    let tally = speeding_up(0.95, true);
    assert!(tally.refused == 0 && tally.worst < 5.0, "{tally:?}");
}

/// A soft bob swinging steadily to and fro. `shown` gives the moment each picture was
/// taken.
fn swinging(name: &str, width: usize, black: Option<usize>, shown: impl Fn(usize) -> f64) -> Tally {
    let clip = (0..60).map(|k| {
        let swing = 0.12 * shown(k);
        let at = Point::new(300.0 + 240.0 * swing.sin(), 100.0);
        let image = picture((width, 200), k, |p| {
            let from = (p - at).rotated(-0.5 * swing.sin());
            let seam = (from.y + 0.3 * from.x + 25.0).abs() < 1.5;
            let y = match from.length() {
                _ if black == Some(k) => 16.0,
                d if d >= 58.0 => 155.0,
                _ if seam => 80.0,
                _ => 105.0 - 0.35 * from.x,
            };
            [y, GREY, GREY]
        });
        let inside = at.x + 58.0 < width as f64;
        (image, inside.then_some(at))
    });
    follow(name, 58.0, clip)
}

#[test]
fn a_black_picture_does_not_lose_the_bob() {
    let tally = swinging("black picture", 600, Some(26), |k| k as f64);
    assert!(tally.refused == 1 && tally.worst < 2.0, "{tally:?}");
}

#[test]
fn a_black_picture_after_a_repeated_one_does_not_lose_the_bob() {
    // Picture 25, at full speed, repeats the one before, so the bob seems to have stopped.
    let shown = |k: usize| if k == 25 { 24.0 } else { k as f64 };
    let tally = swinging("repeated, then black", 600, Some(26), shown);
    assert!(tally.refused <= 3 && tally.worst < 2.0, "{tally:?}");
}

#[test]
fn a_bob_that_swings_out_of_the_picture_is_found_when_it_returns() {
    let tally = swinging("out and back", 480, None, |k| k as f64);
    assert!(tally.refused <= 2 && tally.worst < 2.0, "{tally:?}");
}
