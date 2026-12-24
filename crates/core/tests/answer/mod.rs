//! Lab: how a made-up student answers when a click brings up a circle or a question.

use tracker_core::follow::Circle;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;
use tracker_core::track::{Guess, Object};

/// The error of an eye and hand in this picture, in x and in y: what the program assumes of a
/// click in it. The picture is 1000 pixels long.
pub const EYE: f64 = 1.25;

/// How wrong a circle must look before it is turned down. Its middle may be this share of the
/// radius away, and its size this many times too small or too large.
const AWAY: f64 = 0.5;
const SIZE: f64 = 1.5;

/// The ball in one picture.
#[derive(Clone, Copy)]
pub struct Ball {
    pub middle: Point,
    pub radius: f64,
    /// How far it moves, up and down, while the shutter is open.
    pub smear: f64,
}

pub struct Answer {
    pub circle: Circle,
    /// What the program found, and what the student did.
    pub found: &'static str,
    pub said: &'static str,
}

fn off(rng: &mut Noise) -> Point {
    Point::new(rng.gaussian(), rng.gaussian()) * EYE
}

/// A circle on show is taken if it looks right: the first that does, in the order the window
/// shows them. If none does, the student draws one.
pub fn answer(picture: &Yuv, click: Point, ball: Ball, rng: &mut Noise) -> Answer {
    if std::env::var("ARM").is_ok_and(|arm| arm == "old") {
        return judged("old", vec![Object::under(picture, click)], ball, rng);
    }
    let guess = Object::guess(picture, click);
    let found = match &guess {
        Guess::Clear(_) => "clear",
        Guess::Far(_) => "far",
        Guess::Unclear(all) if all.len() == 1 => "one",
        Guess::Unclear(_) => "several",
        Guess::Nothing => "nothing",
    };
    let offered = match guess {
        Guess::Clear(one) | Guess::Far(one) => vec![one],
        Guess::Unclear(all) => all,
        Guess::Nothing => Vec::new(),
    };
    judged(found, offered, ball, rng)
}

fn judged(found: &'static str, offered: Vec<Object>, ball: Ball, rng: &mut Noise) -> Answer {
    let seen = ball.middle + off(rng);
    let sizes = ball.radius / SIZE..=SIZE * (ball.radius + 0.5 * ball.smear);
    let looks_right =
        |o: &Object| o.centre.distance(seen) <= AWAY * ball.radius && sizes.contains(&o.radius);
    let (circle, said) = match offered.iter().position(looks_right) {
        Some(n) => (
            Circle::Found(offered[n]),
            ["first", "second", "third"][n.min(2)],
        ),
        None => (drawn(ball, rng), "drew"),
    };
    Answer {
        circle,
        found,
        said,
    }
}

/// Pressed on the middle and dragged to the edge, in any direction. Both ends are a little off.
fn drawn(ball: Ball, rng: &mut Noise) -> Circle {
    let turn = std::f64::consts::TAU * rng.uniform();
    let edge = Point::new(turn.cos(), turn.sin()) * ball.radius
        + Point::new(0.0, 0.5 * ball.smear * turn.sin().signum());
    let centre = ball.middle + off(rng);
    let radius = centre.distance(ball.middle + edge + off(rng));
    Circle::Drawn { centre, radius }
}
