//! One click on a ball in a busy laboratory. What is behind it has edges that are
//! longer and stronger than the ball's own, as in a film of a real experiment.
//!
//! In one way that film is harder. A dark ball of 20 px, clicked in its middle, was
//! missed there by a program that found it in all of these laboratories.

mod paint;
mod scene;

use scene::{Ball, Behind, HEIGHT, Lab, WIDTH, lab};
use tracker_core::geom::Point;
use tracker_core::track::{Guess, Object};

// Where people click, in radii from the middle of the ball.
const MIDDLE: &[(f64, f64)] = &[(0.0, 0.0), (0.2, -0.1)];
const EDGE: &[(f64, f64)] = &[(-0.8, 0.0), (0.5, 0.6), (0.1, -0.8)];
/// Just off the ball. The last of these is on its shadow.
const OFF: &[(f64, f64)] = &[(1.25, 0.0), (-0.9, -0.9), (-0.9, 0.9)];

/// How far from a click a mark may be put without a question, as a share of the picture's
/// diagonal. The program has the same number. It is written out here so that a change to
/// it there is noticed.
const AIM: f64 = 0.01;

/// What came of a click.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    /// The ball, without a question.
    Right,
    /// Something else, without a question.
    Wrong,
    /// A question with the ball as the first choice.
    BallFirst,
    /// A question with something else as the first choice.
    OtherFirst,
    Nothing,
}

struct Click {
    name: String,
    ball: Ball,
    /// From the middle of the ball, in pixels.
    distance: f64,
    radius: f64,
    guess: Guess,
    answer: Answer,
    /// Whether the ball is what was found, or one of the choices.
    has_ball: bool,
}

impl Click {
    fn new(name: &str, lab: &Lab, ball: Ball, radius: f64, (x, y): (f64, f64)) -> Self {
        let off = Point::new(x, y) * radius;
        let guess = Object::guess(&lab.image, lab.ball + off);
        let is_ball = |object: &Object| {
            let size = object.radius / radius;
            let distance = object.centre.distance(lab.ball);
            distance <= 0.1 * radius + 1.0 && (0.9..1.1).contains(&size)
        };
        let found: &[Object] = match &guess {
            Guess::Clear(object) | Guess::Far(object) => std::slice::from_ref(object),
            Guess::Unclear(all) => all,
            Guess::Nothing => &[],
        };
        let is_first = found.first().map(is_ball);
        let answer = match (matches!(guess, Guess::Clear(_)), is_first) {
            (_, None) => Answer::Nothing,
            (true, Some(true)) => Answer::Right,
            (true, Some(false)) => Answer::Wrong,
            (false, Some(true)) => Answer::BallFirst,
            (false, Some(false)) => Answer::OtherFirst,
        };
        Self {
            name: format!("{name}, click at ({x}, {y})"),
            ball,
            distance: off.length(),
            radius,
            has_ball: found.iter().any(is_ball),
            answer,
            guess,
        }
    }

    /// The only three reasons to ask about a ball that stands out.
    fn may_ask(&self) -> bool {
        // A small bright spot can also be a thing in front of the ball, and so can a place
        // that is a little brighter or darker than the rest. One picture cannot say which.
        let is_uneven = self.ball.has_highlight() || self.ball.is_shaded();
        let is_far = self.distance > AIM * (WIDTH as f64).hypot(HEIGHT as f64);
        is_uneven || is_far
    }
}

fn clicks(ball: Ball, radius: f64, behind: Behind, places: &[&[(f64, f64)]]) -> Vec<Click> {
    let mut clicks = Vec::new();
    for seed in 1..=4 {
        let lab = lab(seed, radius, ball, behind);
        let name = format!("{ball:?} ball of {radius} px on the {behind:?} in lab {seed}");
        let all = places.iter().copied().flatten();
        clicks.extend(all.map(|at| Click::new(&name, &lab, ball, radius, *at)));
    }
    for c in &clicks {
        println!("COUNT;{behind:?};{radius};{};{:?}", c.name, c.answer);
    }
    let count = |answer| clicks.iter().filter(|c| c.answer == answer).count();
    println!(
        "{ball:?} ball of {radius} px on the {behind:?}: {} right, {} wrong, {} asked with the \
         ball first, {} asked with something else first, {} found nothing",
        count(Answer::Right),
        count(Answer::Wrong),
        count(Answer::BallFirst),
        count(Answer::OtherFirst),
        count(Answer::Nothing),
    );
    clicks
}

fn none_of(faults: &[&Click]) {
    let list: Vec<_> = faults
        .iter()
        .map(|c| format!("{}: {:?}", c.name, c.guess))
        .collect();
    assert!(
        faults.is_empty(),
        "{} wrong:\n{}",
        list.len(),
        list.join("\n")
    );
}

/// No click may give something else than the ball without a word. If the ball itself is
/// clicked and there are several to choose from, it is one of them.
fn check(radius: f64) {
    let balls = [Ball::Dark, Ball::Light];
    let all = balls.map(|ball| clicks(ball, radius, Behind::Board, &[MIDDLE, EDGE, OFF]));
    let is_fault = |c: &&Click| match c.guess {
        Guess::Clear(_) => !c.has_ball,
        Guess::Unclear(_) => c.distance < c.radius && !c.has_ball,
        Guess::Far(_) | Guess::Nothing => false,
    };
    none_of(&all.iter().flatten().filter(is_fault).collect::<Vec<_>>());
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

/// Nobody who sees these pictures would have a doubt.
fn clear() -> Vec<Click> {
    let mut all = Vec::new();
    for ball in [Ball::Dark, Ball::Light, Ball::Flat] {
        all.extend(clicks(ball, 60.0, Behind::Board, &[MIDDLE]));
        all.extend(clicks(ball, 20.0, Behind::Wall, &[MIDDLE]));
    }
    all
}

/// A question would only be in the way. The flat balls are here for this: each of the
/// others gives a reason to ask.
#[test]
fn a_ball_that_stands_out_is_found_without_a_question() {
    let all = clear();
    assert!(all.iter().any(|c| !c.may_ask()), "nothing left to check");
    let is_fault = |c: &&Click| !c.may_ask() && c.answer != Answer::Right;
    none_of(&all.iter().filter(is_fault).collect::<Vec<_>>());
}

/// One more click then confirms it.
#[test]
fn a_question_about_a_ball_that_stands_out_shows_the_ball_first() {
    let all = clear();
    let is_fault =
        |c: &&Click| c.may_ask() && !matches!(c.answer, Answer::Right | Answer::BallFirst);
    none_of(&all.iter().filter(is_fault).collect::<Vec<_>>());
}

#[test]
fn a_mark_is_put_no_further_from_a_click_than_the_limit_without_a_question() {
    let limit = AIM * (WIDTH as f64).hypot(HEIGHT as f64);
    let radius = 60.0;
    let at = |distance: f64| [(distance / radius, 0.0)];
    let near = clicks(Ball::Flat, radius, Behind::Board, &[&at(limit - 1.0)]);
    let far = clicks(Ball::Flat, radius, Behind::Board, &[&at(limit + 1.0)]);
    none_of(
        &near
            .iter()
            .filter(|c| c.answer != Answer::Right)
            .collect::<Vec<_>>(),
    );
    none_of(
        &far.iter()
            .filter(|c| c.answer != Answer::BallFirst)
            .collect::<Vec<_>>(),
    );
}
