//! One click on a ball in a busy laboratory. What is behind it has edges that are
//! longer and stronger than the ball's own, as in a film of a real experiment.

mod paint;
mod scene;

use scene::{Ball, lab};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::track::Object;

/// What a click finds, unless the program says that it is not sure.
fn found(image: &Yuv, click: Point) -> Option<Object> {
    Some(Object::under(image, click))
}

/// Where people click, in radii from the middle of the ball.
const CLICKS: [(&str, &[(f64, f64)]); 3] = [
    ("in the middle", &[(0.0, 0.0), (0.2, -0.1)]),
    ("near the edge", &[(-0.8, 0.0), (0.5, 0.6), (0.1, -0.8)]),
    ("just off the ball", &[(1.25, 0.0), (-0.9, -0.9)]),
];

/// Whether this circle is the ball, or near enough to follow it and to see that it is
/// right.
fn is_ball(object: &Object, ball: Point, radius: f64) -> bool {
    let away = object.centre.distance(ball);
    let size = object.radius / radius;
    away <= 0.3 * radius + 1.0 && (0.7..1.4).contains(&size)
}

/// No click may give something else than the ball without a word.
fn check(radius: f64) {
    let mut wrong = Vec::new();
    for (ball, seed) in [Ball::Dark, Ball::Light]
        .into_iter()
        .flat_map(|ball| (1..=4).map(move |seed| (ball, seed)))
    {
        let lab = lab(seed, radius, ball);
        for (name, places) in CLICKS {
            for (x, y) in places {
                let click = lab.ball + Point::new(*x, *y) * radius;
                let Some(object) = found(&lab.image, click) else {
                    continue;
                };
                if !is_ball(&object, lab.ball, radius) {
                    let (away, size) = (object.centre.distance(lab.ball), object.radius);
                    wrong.push(format!(
                        "{ball:?} ball in lab {seed}, click {name}: a circle of {size:.0} px, \
                         {away:.0} px from the ball"
                    ));
                }
            }
        }
    }
    let count = wrong.len();
    assert!(count == 0, "{count} wrong:\n{}", wrong.join("\n"));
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
