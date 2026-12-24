//! One click on a ball in a busy laboratory. What is behind it has edges that are
//! longer and stronger than the ball's own, as in a film of a real experiment.
//!
//! In one way that film is harder. A dark ball of 20 px, clicked in its middle, was
//! missed there by a program that finds it in all of these laboratories.

mod paint;
mod scene;

use scene::{Ball, Behind, lab};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::track::{Guess, Object};

/// What a click finds, unless the program says that it is not sure.
fn found(image: &Yuv, click: Point) -> Option<Object> {
    match Object::guess(image, click) {
        Guess::Clear(object) => Some(object),
        _ => None,
    }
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
        let lab = lab(seed, radius, ball, Behind::Board);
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

/// Nobody who sees these pictures would have a doubt, so a question would only be in
/// the way.
#[test]
fn a_ball_that_stands_out_is_found_without_a_question() {
    let mut missed = Vec::new();
    for (radius, behind) in [(60.0, Behind::Board), (20.0, Behind::Wall)] {
        for (ball, seed) in [Ball::Dark, Ball::Light]
            .into_iter()
            .flat_map(|ball| (1..=4).map(move |seed| (ball, seed)))
        {
            let lab = lab(seed, radius, ball, behind);
            let (_, places) = CLICKS[0];
            for (x, y) in places {
                let object = found(&lab.image, lab.ball + Point::new(*x, *y) * radius);
                if !object.is_some_and(|object| is_ball(&object, lab.ball, radius)) {
                    missed.push(format!(
                        "{ball:?} ball of {radius} px on the {behind:?} in lab {seed}: {object:?}"
                    ));
                }
            }
        }
    }
    let count = missed.len();
    assert!(count == 0, "{count} missed:\n{}", missed.join("\n"));
}

/// Only for the count: right, asked and wrong for each size, colour and click.
#[test]
fn counted() {
    let all = [
        (7.0, Behind::Board),
        (20.0, Behind::Board),
        (60.0, Behind::Board),
        (20.0, Behind::Wall),
    ];
    for (radius, behind) in all {
        for ball in [Ball::Dark, Ball::Light] {
            for (name, places) in CLICKS {
                let mut count = [0; 6];
                for seed in 1..=4 {
                    let lab = lab(seed, radius, ball, behind);
                    for (x, y) in places {
                        let click = lab.ball + Point::new(*x, *y) * radius;
                        let kind = match Object::guess(&lab.image, click) {
                            Guess::Clear(o) if is_ball(&o, lab.ball, radius) => 0,
                            Guess::Clear(_) => 1,
                            Guess::Far(_) => 2,
                            Guess::Unclear(all)
                                if all.iter().any(|o| is_ball(o, lab.ball, radius)) =>
                            {
                                3
                            }
                            Guess::Unclear(_) => 4,
                            Guess::Nothing => 5,
                        };
                        count[kind] += 1;
                    }
                }
                let [right, wrong, far, among, other, nothing] = count;
                println!(
                    "COUNT {radius} px {ball:?} {behind:?} {name}: right {right}, wrong {wrong}, asks: far {far}, ball among several {among}, several without the ball {other}, nothing {nothing}"
                );
            }
        }
    }
}

fn say(guess: &Guess, truth: Point, radius: f64) {
    let one = |o: &Object| {
        format!(
            "{:.1},{:.1} off {:.2} size {:.2}",
            o.centre.x,
            o.centre.y,
            o.centre.distance(truth) / radius,
            o.radius / radius
        )
    };
    match guess {
        Guess::Clear(o) => println!("= clear {}", one(o)),
        Guess::Far(o) => println!("= far {}", one(o)),
        Guess::Unclear(all) => println!("= unclear {:?}", all.iter().map(one).collect::<Vec<_>>()),
        Guess::Nothing => println!("= nothing"),
    }
}

/// What it sees, one scene after another.
#[test]
fn told() {
    for (radius, behind) in [
        (20.0, Behind::Wall),
        (60.0, Behind::Board),
        (20.0, Behind::Board),
    ] {
        for ball in [Ball::Dark, Ball::Light] {
            for seed in 1..=4 {
                let lab = lab(seed, radius, ball, behind);
                for (name, places) in &CLICKS[..2] {
                    let (x, y) = places[0];
                    println!("SCENE {radius} {behind:?} {ball:?} {seed} {name}");
                    let click = lab.ball + Point::new(x, y) * radius;
                    say(&Object::guess(&lab.image, click), lab.ball, radius);
                }
            }
        }
    }
}

#[test]
fn sample() {
    use tracker_core::demo;
    use tracker_core::video::{Picture, Video};
    let path = std::env::temp_dir().join(format!("told-{}.mp4", std::process::id()));
    demo::write(&path).unwrap();
    let video = Video::open(&path).unwrap();
    for (k, frame) in video.frames(0, Picture::Yuv).unwrap().enumerate() {
        let image = frame.unwrap().into_yuv().unwrap();
        println!("SCENE sample {k}");
        let at = demo::pixel(demo::time(k));
        say(&Object::guess(&image, at), at, 14.0);
    }
}
