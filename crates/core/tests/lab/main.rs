//! One click on a ball in a busy laboratory. What is behind it has edges that are
//! longer and stronger than the ball's own, as in a film of a real experiment.
//!
//! That film was harder in one way. An older program missed a dark ball of 20 px there,
//! clicked in its middle, but found it in all of these laboratories. Today's asks about
//! such a ball.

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

/// How far from a click a mark may be put without a question: this share of the picture's
/// diagonal, but no more than this share of the radius, which counts for balls smaller
/// than 16 px. The program has the same numbers. They are written out here so that a
/// change to one of them there is noticed.
const AIM: f64 = 0.01;
const WITHIN: f64 = 0.75;

fn limit(radius: f64) -> f64 {
    let diagonal = (WIDTH as f64).hypot(HEIGHT as f64);
    (AIM * diagonal).min(WITHIN * radius)
}

const LABS: u64 = 4;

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

/// A ball, its radius and what is behind it.
type Kind = (Ball, f64, Behind);

struct Click {
    name: String,
    ball: Ball,
    behind: Behind,
    /// From the middle of the ball, in pixels.
    distance: f64,
    radius: f64,
    guess: Guess,
    answer: Answer,
    /// Whether the ball is what was found, or one of the choices.
    has_ball: bool,
    /// Whether something that lies beside the ball is one of them.
    has_other: bool,
    /// Whether a mark was put further from the click than it may be without a question.
    is_moved: bool,
}

impl Click {
    fn new(name: &str, lab: &Lab, (ball, radius, behind): Kind, (x, y): (f64, f64)) -> Self {
        let off = Point::new(x, y) * radius;
        let click = lab.ball + off;
        let guess = Object::guess(&lab.image, click);
        let is_ball = |object: &Object| {
            let size = object.radius / radius;
            let distance = object.centre.distance(lab.ball);
            distance <= 0.1 * radius + 1.0 && (0.9..1.1).contains(&size)
        };
        let is_beside = |o: &Object| o.centre.distance(lab.ball) + o.radius > 1.1 * radius;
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
            behind,
            distance: off.length(),
            radius,
            has_ball: found.iter().any(is_ball),
            has_other: found.iter().any(|o| !is_ball(o) && is_beside(o)),
            is_moved: matches!(&guess, Guess::Clear(object)
                if object.centre.distance(click) > limit(object.radius)),
            answer,
            guess,
        }
    }

    /// A highlight can also be a small thing in front of the ball, and so can a place that
    /// is a little brighter or darker than the rest. One picture cannot say which.
    fn is_uneven(&self) -> bool {
        self.ball.has_highlight() || self.ball.is_shaded()
    }

    fn is_far(&self) -> bool {
        self.distance > limit(self.radius)
    }

    /// The only four reasons to ask about a ball that stands out. The last is that its
    /// shadow lies beside it and is as clear, so that could be meant as well.
    fn may_ask(&self) -> bool {
        self.is_uneven() || self.is_far() || self.ball.is_faint(self.behind)
    }

    /// Whether the ball was found, or offered first for a reason that fits the question.
    fn is_fair(&self) -> bool {
        let has_rival = self.has_other && self.ball.is_faint(self.behind);
        match self.guess {
            Guess::Clear(_) => self.answer == Answer::Right && !self.is_moved,
            Guess::Unclear(_) => {
                self.answer == Answer::BallFirst && (self.is_uneven() || has_rival)
            }
            Guess::Far(_) => self.answer == Answer::BallFirst && self.is_far(),
            Guess::Nothing => false,
        }
    }
}

fn clicks(kind: Kind, places: &[&[(f64, f64)]]) -> Vec<Click> {
    let (ball, radius, behind) = kind;
    let mut clicks = Vec::new();
    for seed in 1..=LABS {
        let lab = lab(seed, radius, ball, behind);
        let name = format!("{ball:?} ball of {radius} px on the {behind:?} in lab {seed}");
        let all = places.iter().copied().flatten();
        clicks.extend(all.map(|at| Click::new(&name, &lab, kind, *at)));
    }
    for c in &clicks {
        let choices = match &c.guess {
            Guess::Unclear(all) => all.len(),
            Guess::Nothing => 0,
            _ => 1,
        };
        println!("COUNT;{behind:?};{radius};{};{:?};{choices};{}", c.name, c.answer, c.has_ball);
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
    let all = balls.map(|ball| clicks((ball, radius, Behind::Board), &[MIDDLE, EDGE, OFF]));
    let is_fault = |c: &&Click| match c.guess {
        Guess::Clear(_) => !c.has_ball || c.is_moved,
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

/// Nobody who sees these pictures would have a doubt, but the program does. Of the 32
/// clicks near the middle of a dark or light ball in laboratories 1 to 4, it answers none
/// without a question: such balls are smoothly shaded, so it always asks and shows the ball
/// first. That is no demand. A rule that safely answers some of them is welcome.
fn clear() -> Vec<Click> {
    let mut all = Vec::new();
    for ball in [Ball::Dark, Ball::Light, Ball::Flat] {
        all.extend(clicks((ball, 60.0, Behind::Board), &[MIDDLE, EDGE]));
        all.extend(clicks((ball, 20.0, Behind::Board), &[EDGE]));
        all.extend(clicks((ball, 20.0, Behind::Wall), &[MIDDLE, EDGE]));
    }
    for radius in [7.0, 12.0, 20.0] {
        let kind = (Ball::Pale, radius, Behind::Wall);
        all.extend(clicks(kind, &[MIDDLE, EDGE]));
    }
    all
}

/// A question would only be in the way. The flat balls are here for this: each of the
/// others gives a reason to ask.
#[test]
fn a_ball_that_stands_out_is_found_without_a_question() {
    let mut all = clear();
    all.retain(|c| !c.may_ask());
    // Both clicks near the middle at 20 px, and at 60 px the one that is not too far off.
    assert_eq!(all.len() as u64, 3 * LABS);
    let is_fault = |c: &&Click| c.answer != Answer::Right;
    none_of(&all.iter().filter(is_fault).collect::<Vec<_>>());
}

/// One more click then confirms it.
#[test]
fn a_question_about_a_ball_that_stands_out_has_a_reason_and_shows_the_ball_first() {
    let all = clear();
    none_of(&all.iter().filter(|c| !c.is_fair()).collect::<Vec<_>>());
}

#[test]
fn a_mark_is_put_no_further_from_a_click_than_the_limit_without_a_question() {
    // The limit is a share of the picture for the first, and of the radius for the second.
    for (radius, behind) in [(60.0, Behind::Board), (14.0, Behind::Wall)] {
        for (more, answer) in [(-1.0, Answer::Right), (1.0, Answer::BallFirst)] {
            let at = [((limit(radius) + more) / radius, 0.0)];
            let all = clicks((Ball::Flat, radius, behind), &[&at]);
            none_of(
                &all.iter()
                    .filter(|c| c.answer != answer)
                    .collect::<Vec<_>>(),
            );
        }
    }
}
