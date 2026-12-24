//! One click on a ball in a busy laboratory. What is behind it has edges that are
//! longer and stronger than the ball's own, as in a film of a real experiment.
//!
//! In one way that film is harder. A dark ball of 20 px, clicked in its middle, was
//! missed there by a program that found it in all of these laboratories.

mod paint;
mod scene;

use scene::{Ball, Behind, Lab, lab};
use tracker_core::geom::Point;
use tracker_core::track::{Guess, Object};

const MIDDLE: &[(f64, f64)] = &[(0.0, 0.0), (0.2, -0.1)];
const EDGE: &[(f64, f64)] = &[(-0.8, 0.0), (0.5, 0.6), (0.1, -0.8)];
/// The last of these is on the ball's shadow.
const OFF: &[(f64, f64)] = &[(1.25, 0.0), (-0.9, -0.9), (-0.9, 0.9)];

/// Where people click, in radii from the middle of the ball.
const CLICKS: [(&str, &[(f64, f64)]); 3] = [
    ("in the middle", MIDDLE),
    ("near the edge", EDGE),
    ("just off the ball", OFF),
];

fn labs(radius: f64, behind: Behind) -> impl Iterator<Item = (String, Lab)> {
    let balls = [Ball::Dark, Ball::Light].into_iter();
    let all = balls.flat_map(|ball| (1..=2).map(move |seed| (ball, seed)));
    all.map(move |(ball, seed)| {
        let name = format!("{ball:?} ball of {radius} px in lab {seed}");
        (name, lab(seed, radius, ball, behind))
    })
}

fn guess(lab: &Lab, radius: f64, (x, y): (f64, f64)) -> Guess {
    Object::guess(&lab.image, lab.ball + Point::new(x, y) * radius)
}

fn is_ball(object: &Object, ball: Point, radius: f64) -> bool {
    let size = object.radius / radius;
    object.centre.distance(ball) <= 0.1 * radius + 1.0 && (0.9..1.1).contains(&size)
}

/// No click may give something else than the ball without a word. If the ball itself is
/// clicked and there are several to choose from, it is one of them.
fn check(radius: f64) {
    let (mut faults, mut found, mut asked, mut first) = (Vec::new(), 0, 0, 0);
    for (name, lab) in labs(radius, Behind::Board) {
        let is_ball = |object: &Object| is_ball(object, lab.ball, radius);
        for (place, clicks) in CLICKS {
            for click in clicks {
                let is_on_ball = click.0.hypot(click.1) < 1.0;
                let guess = guess(&lab, radius, *click);
                let is_fault = match &guess {
                    Guess::Clear(object) => !is_ball(object),
                    Guess::Unclear(all) => is_on_ball && !all.iter().any(is_ball),
                    Guess::Far(_) | Guess::Nothing => false,
                };
                if is_fault {
                    faults.push(format!("{name}, click {place} at {click:?}: {guess:?}"));
                }
                match &guess {
                    Guess::Clear(_) => found += 1,
                    Guess::Far(object) => first += usize::from(is_ball(object)),
                    Guess::Unclear(all) => first += usize::from(all.first().is_some_and(is_ball)),
                    Guess::Nothing => {}
                }
                asked += usize::from(!matches!(guess, Guess::Clear(_)));
            }
        }
    }
    println!("{radius} px: {found} answered, {asked} asked, {first} with the ball first");
    let count = faults.len();
    assert!(count == 0, "{count} wrong:\n{}", faults.join("\n"));
}

#[test]
fn a_click_on_a_small_ball_never_marks_the_background_without_a_word() {
    check(7.0);
}

#[test]
fn a_click_on_a_ball_never_marks_the_background_without_a_word() {
    check(20.0);
}

#[test]
fn a_click_on_a_large_ball_never_marks_the_background_without_a_word() {
    check(60.0);
}

/// Nobody who sees these pictures would have a doubt, so a question would only be in
/// the way.
#[test]
fn a_ball_that_stands_out_is_found_without_a_question() {
    let mut missed = Vec::new();
    for (radius, behind) in [(60.0, Behind::Board), (20.0, Behind::Wall)] {
        for (name, lab) in labs(radius, behind) {
            for click in MIDDLE {
                let guess = guess(&lab, radius, *click);
                let is_right =
                    matches!(&guess, Guess::Clear(object) if is_ball(object, lab.ball, radius));
                if !is_right {
                    missed.push(format!("{name} on the {behind:?} at {click:?}: {guess:?}"));
                }
            }
        }
    }
    let count = missed.len();
    assert!(count == 0, "{count} missed:\n{}", missed.join("\n"));
}

/// Only for the count.
#[test]
fn counted() {
    let near = |o: &Object, lab: &scene::Lab, radius: f64| {
        o.centre.distance(lab.ball) < 0.1 * radius + 1.0 && (o.radius / radius - 1.0).abs() < 0.1
    };
    for (radius, behind) in [
        (7.0, Behind::Board),
        (20.0, Behind::Board),
        (60.0, Behind::Board),
        (20.0, Behind::Wall),
    ] {
        for ball in [Ball::Dark, Ball::Light] {
            for (x, y) in [
                (0.0, 0.0),
                (0.2, -0.1),
                (-0.8, 0.0),
                (0.5, 0.6),
                (0.1, -0.8),
                (1.25, 0.0),
                (-0.9, -0.9),
                (-0.9, 0.9),
            ] {
                let mut told = Vec::new();
                for seed in 1..=4 {
                    let lab = lab(seed, radius, ball, behind);
                    told.push(
                        match Object::guess(&lab.image, lab.ball + Point::new(x, y) * radius) {
                            Guess::Clear(o) if near(&o, &lab, radius) => "RIGHT".into(),
                            Guess::Clear(o) => format!(
                                "WRONG {:.1} off, size {:.2}",
                                o.centre.distance(lab.ball),
                                o.radius / radius
                            ),
                            Guess::Far(o) => format!("far({})", near(&o, &lab, radius)),
                            Guess::Unclear(all) => format!(
                                "ask{:?}",
                                all.iter()
                                    .map(|o| near(o, &lab, radius))
                                    .collect::<Vec<_>>()
                            ),
                            Guess::Nothing => "nothing".into(),
                        },
                    );
                }
                println!("COUNT {radius} {behind:?} {ball:?} {x},{y}: {told:?}");
            }
        }
    }
}
