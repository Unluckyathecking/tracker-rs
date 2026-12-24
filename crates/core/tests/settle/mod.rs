//! Lab: settling a circle after the student's yes, by one of several methods.

use crate::answer::{Ball, answer};
use tracker_core::follow::Circle;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;
use tracker_core::track::Object;

/// The old last step, the edges in opposite directions, or for comparison the true middle and
/// a size of 1.10 times the ball.
fn method() -> String {
    std::env::var("SETTLE").unwrap_or_default()
}

pub fn shape(circle: Circle) -> (Point, f64) {
    match circle {
        Circle::Found(o) => (o.centre, o.radius),
        Circle::Drawn { centre, radius } => (centre, radius),
    }
}

fn settled(method: &str, picture: &Yuv, object: Object) -> Option<Object> {
    match method {
        "step" => object.settled(picture),
        "edges" => object.centred(picture),
        _ => panic!("unknown SETTLE"),
    }
}

/// The circle to follow. One that the student drew is followed as drawn, and only counted.
pub fn after_the_yes(picture: &Yuv, agreed: Circle, ball: Ball, tell: &dyn Fn(String)) -> Circle {
    let method = method();
    match (method.as_str(), agreed) {
        ("", _) | ("size", Circle::Drawn { .. }) => return agreed,
        ("size", Circle::Found(object)) => {
            return Circle::Found(Object {
                centre: ball.middle,
                radius: 1.1 * ball.radius,
                ..object
            });
        }
        _ => {}
    }
    let (centre, radius) = shape(agreed);
    let object = match agreed {
        Circle::Found(object) => object,
        Circle::Drawn { .. } => Object::sized(picture, centre, radius),
    };
    let new = settled(&method, picture, object);
    tell(line(object, new, ball));
    match (agreed, new) {
        (Circle::Found(_), Some(new)) => Circle::Found(new),
        _ => agreed,
    }
}

/// The ball's radius, how far off the agreed circle is and its size in pixels, whether settling
/// was refused, and the same for the settled one with how far it moved.
fn line(agreed: Object, new: Option<Object>, ball: Ball) -> String {
    let off = |o: Object| o.centre.distance(ball.middle);
    let kept = new.unwrap_or(agreed);
    format!(
        "{:.3}|{:.3}|{:.3}|{}|{:.3}|{:.3}|{:.3}|{:.3}",
        ball.radius,
        off(agreed),
        agreed.radius,
        new.is_none(),
        off(kept),
        kept.radius,
        kept.centre.distance(agreed.centre),
        kept.radius - agreed.radius
    )
}

const WIDTH: usize = 400;
const HEIGHT: usize = 300;
const BEHIND: [&str; 5] = ["plain", "line", "half", "disc", "board"];

/// Prints `STILL|behind|seed|method|who|` and then what [`line`] says.
pub fn stills() {
    const EACH: u64 = 400;
    for (n, behind) in BEHIND.into_iter().enumerate() {
        for seed in 0..EACH {
            let mut rng = Noise::new(90_000 + 1_000 * n as u64 + seed);
            let (picture, ball) = still(behind, &mut rng);
            let click = ball.middle + Point::new(rng.gaussian(), rng.gaussian()) * 1.25;
            let said = answer(&picture, click, ball, &mut rng);
            let (centre, radius) = shape(said.circle);
            let object = match said.circle {
                Circle::Found(object) => object,
                Circle::Drawn { .. } => Object::sized(&picture, centre, radius),
            };
            for method in ["step", "edges"] {
                let new = settled(method, &picture, object);
                let told = line(object, new, ball);
                println!("STILL|{behind}|{seed}|{method}|{}|{told}", said.said);
            }
        }
    }
}

/// A ball up to 1.3 times as long as wide before a wall, a little soft at its edge.
fn still(behind: &str, rng: &mut Noise) -> (Yuv, Ball) {
    let between = |rng: &mut Noise, a: f64, b: f64| a + (b - a) * rng.uniform();
    let wide = between(rng, 8.0, 28.0);
    let long = wide * between(rng, 1.0, 1.3);
    let middle = Point::new(between(rng, 170.0, 230.0), between(rng, 130.0, 170.0));
    let sign = |rng: &mut Noise| if rng.uniform() < 0.5 { -1.0 } else { 1.0 };
    let shade = between(rng, 90.0, 160.0);
    let side = sign(rng);
    let next = shade + side * between(rng, 45.0, 80.0);
    let out = Point::new(1.0, 0.0).rotated(std::f64::consts::TAU * rng.uniform());
    let away = between(rng, 0.5, 1.4) * wide;
    let thick = between(rng, 2.0, 5.0);
    let large = between(rng, 1.8, 3.5) * long;
    let shift = out * (between(rng, 0.0, 0.9) * (large - long));
    // The line stands out from the wall about twice as much as the ball does.
    let strong = (next + side * between(rng, 80.0, 120.0)).clamp(5.0, 250.0);
    let far = (shade - side * between(rng, 45.0, 80.0)).clamp(5.0, 250.0);
    let grain = between(rng, 1.0, 3.0);
    let value = |p: Point| {
        let q = p - middle;
        let along = q.x * out.x + q.y * out.y;
        let r = q - shift;
        let within = |distance: f64| (0.5 - distance / 2.0).clamp(0.0, 1.0);
        let mix = |a: f64, b: f64, share: f64| a + (b - a) * share;
        let wall = match behind {
            "line" => mix(next, strong, within((along - away).abs() - thick)),
            "half" => mix(next, far, within(along - 0.3 * away)),
            "disc" => mix(far, next, within(r.length() - large)),
            "board" => mix(far, next, within(r.x.abs().max(r.y.abs()) - large)),
            _ => next,
        };
        let from_edge = (Point::new(q.x / wide, q.y / long).length() - 1.0) * wide;
        mix(wall, shade, within(from_edge))
    };
    let mut data = Vec::with_capacity(Yuv::byte_len(WIDTH, HEIGHT));
    for j in 0..HEIGHT {
        for i in 0..WIDTH {
            let grey = value(Point::new(i as f64 + 0.5, j as f64 + 0.5));
            data.push((grey + grain * rng.gaussian()).round().clamp(0.0, 255.0) as u8);
        }
    }
    data.resize(Yuv::byte_len(WIDTH, HEIGHT), 128);
    let ball = Ball {
        middle,
        radius: 0.5 * (wide + long),
        smear: 0.0,
    };
    (Yuv::new(WIDTH, HEIGHT, data).unwrap(), ball)
}
