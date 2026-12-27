//! How often what the tool says about a model is right, in made-up throws whose truth is
//! known. They go through the whole program, from places in the picture on.

use super::model::{Begin, adjust, choose, made};
use super::work::Work;
use crate::model::testing::{RATE, circle, project, step, tracked};
use crate::model::{Clip, Job, Opened, Session, Unit};
use tracker_core::geom::Point;
use tracker_core::predict::{READY, Start, Verdict};
use tracker_core::project::Mark;
use tracker_core::synth::Noise;
use tracker_core::track::Miss;

const PIXELS: f64 = 200.0;

#[derive(Clone, Copy, Debug)]
struct Trial {
    points: usize,
    /// Pixels.
    noise: f64,
    /// How much of its error each frame keeps from the one before.
    link: f64,
    /// Seen at an angle, with a rectangle in place of the line.
    is_tilted: bool,
}

/// Where a tilted camera sees a place on the wall, in metres.
fn at_an_angle(x: f64, y: f64) -> Point {
    let far = 1.0 + 0.15 * x + 0.1 * y;
    Point::new(100.0 + 230.0 * x + 10.0 * y, 380.0 - 20.0 * x - 210.0 * y) * (1.0 / far)
}

/// A ball thrown at 1.2 m/s across and 4.5 m/s up, followed with errors, after a person
/// drew a line of one metre with the error that the program takes clicks to have.
fn throw(trial: Trial, seed: u64) -> Session {
    let mut chance = Noise::new(seed);
    let mut off = |by: f64| Point::new(chance.gaussian(), chance.gaussian()) * by;
    let mut session = Session::new(Opened {
        clip: Clip {
            name: "clip.mp4".into(),
            width: 640,
            height: 480,
            times: (0..trial.points).map(|n| n as f64 / RATE).collect(),
            sample: false,
        },
        project: {
            let mut project = project();
            project.clip.frames = trial.points;
            project
        },
        file: None,
        recovered: None,
    });
    let click = session.project().calibration.click_error();
    if trial.is_tilted {
        let corners = [(0.0, 0.0), (1.2, 0.0), (1.2, 0.8), (0.0, 0.8)];
        let corners = corners.map(|(x, y)| at_an_angle(x, y) + off(click));
        session
            .set_rectangle(corners, (1.2, 0.8), Unit::Metres)
            .unwrap();
    } else {
        let ends = [Point::new(40.0, 420.0), Point::new(40.0, 420.0 - PIXELS)];
        let [a, b] = ends.map(|end| end + off(click));
        session.draw_line(a, b);
        session.length_text = "1".into();
        session.set_length();
    }
    let place = |frame: usize| {
        let t = frame as f64 / RATE;
        let up = 4.5 * t - 0.5 * 9.81 * t * t;
        if trial.is_tilted {
            return at_an_angle(1.2 * t, up);
        }
        Point::new(100.0 + PIXELS * 1.2 * t, 380.0 - PIXELS * up)
    };
    session.track(0, circle(place(0)));
    let run = match session.take_jobs()[..] {
        [.., Job::Follow { run, .. }] => run,
        ref other => panic!("{other:?}"),
    };
    let mut error = off(trial.noise);
    for frame in 0..trial.points {
        let fresh = off(trial.noise * (1.0 - trial.link * trial.link).sqrt());
        if frame > 0 {
            error = error * trial.link + fresh;
        }
        let mark = Mark {
            pixel: place(frame) + error,
            ..tracked(frame, 0, run)
        };
        let mut step = step(frame, Ok::<_, Miss>(mark));
        step.end = trial.points - 1;
        session.follow_step(&step);
    }
    session.follow_ended();
    session.caught_up();
    let ready = READY.iter().find(|ready| ready.name == "Throw").unwrap();
    choose(&mut session, ready).unwrap();
    session
}

fn with_g(session: &mut Session, g: f64) {
    let mut throw = made(session).unwrap();
    throw.numbers[0].value = g;
    adjust(session, throw).unwrap();
    session.settle();
}

fn work(session: &Session) -> Work {
    Work::of(session, made(session).unwrap()).unwrap()
}

/// How many of these throws get each verdict, in the order of [`Verdict`].
fn told(trial: Trial, g: f64) -> [usize; 4] {
    let mut told = [0; 4];
    for seed in 500_000..500_000 + RUNS {
        let mut session = throw(trial, seed);
        with_g(&mut session, g);
        told[work(&session).apart.unwrap().verdict() as usize] += 1;
    }
    told
}

const RUNS: u64 = 60;

/// The start has an error that grows into the largest one of all, and in a long clip hardly
/// any point is then within its own ±. The errors of tracking also go together.
#[test]
fn a_right_model_is_hardly_ever_called_wrong_and_a_wrong_one_is() {
    for link in [0.0, 0.85, 0.95] {
        for (points, noise) in [(30, 0.05), (30, 0.1), (60, 0.05), (60, 0.1)] {
            let trial = Trial {
                points,
                noise,
                link,
                is_tilted: false,
            };
            let right = told(trial, 9.81);
            println!("PASSMARK link {link}, {points} points, {noise} px: {right:?}");
            assert!(right[Verdict::Beyond as usize] <= 3, "{trial:?}: {right:?}");
            assert!(
                right[Verdict::Explained as usize] >= 48,
                "{trial:?}: {right:?}"
            );
            let wrong = told(trial, 0.9 * 9.81);
            assert_eq!(wrong[Verdict::Beyond as usize], 60, "{trial:?}: {wrong:?}");
        }
    }
}

/// Then the corners have errors, and each moves some places more than others.
#[test]
fn a_right_model_is_not_called_wrong_in_a_corrected_picture() {
    for noise in [0.05, 0.1] {
        let trial = Trial {
            points: 60,
            noise,
            link: 0.85,
            is_tilted: true,
        };
        let right = told(trial, 9.81);
        println!("PASSMARK tilted, {noise} px: {right:?}");
        assert!(right[Verdict::Beyond as usize] <= 3, "{right:?}");
        assert!(right[Verdict::Explained as usize] >= 48, "{right:?}");
        let wrong = told(trial, 0.8 * 9.81);
        println!("PASSMARK tilted, {noise} px, 0.8 g: {wrong:?}");
        assert!(wrong[Verdict::Beyond as usize] >= 57, "{wrong:?}");
    }
}

/// Then only the points have errors, but all of them that of the zero and the scale.
#[test]
fn a_right_model_that_was_typed_is_not_called_wrong() {
    let trial = Trial {
        points: 60,
        noise: 0.1,
        link: 0.85,
        is_tilted: false,
    };
    let mut beyond = 0;
    for seed in 520_000..520_000 + RUNS {
        let mut session = throw(trial, seed);
        let mut typed = made(&session).unwrap();
        typed.begin = Begin::Typed;
        typed.start = Start {
            time: 0.0,
            place: Point::default(),
            velocity: Point::new(1.2, 4.5),
        };
        adjust(&mut session, typed).unwrap();
        let work = work(&session);
        assert_eq!(work.reach, None);
        beyond += usize::from(work.apart.unwrap().verdict() == Verdict::Beyond);
    }
    assert!(beyond <= 3, "{beyond}");
}
