//! Swings and vibrations without a window. They go through the whole program, from places in
//! the picture on.

use super::model::{Settings, Source};
use super::work::{Found, Input};
use super::{Frequencies, graph, words};
use crate::model::testing::{circle, project, step, tracked};
use crate::model::{Clip, Job, Opened, Session};
use crate::ui::Plugin;
use std::f64::consts::TAU;
use tracker_core::geom::Point;
use tracker_core::project::{Bounce, Mark, Project};
use tracker_core::synth::Noise;
use tracker_core::track::Miss;

const PIXELS: f64 = 200.0;

#[derive(Clone, Copy, Debug)]
struct Film {
    points: usize,
    rate: f64,
    /// Pixels.
    noise: f64,
    /// How much of its error each frame keeps from the one before.
    link: f64,
}

const FILM: Film = Film {
    points: 180,
    rate: 30.0,
    noise: 0.05,
    link: 0.85,
};

/// Followed with errors, after a person drew a line of one metre with the error that the
/// program takes clicks to have. `place` is in metres.
fn film(film: Film, seed: u64, place: impl Fn(f64) -> (f64, f64)) -> Session {
    let mut chance = Noise::new(seed);
    let mut off = |by: f64| Point::new(chance.gaussian(), chance.gaussian()) * by;
    let mut project = project();
    project.clip.frames = film.points;
    project.clip.rate = film.rate;
    let time = |n: usize| n as f64 / film.rate;
    let mut session = Session::new(Opened {
        clip: Clip {
            name: "clip.mp4".into(),
            width: 640,
            height: 480,
            times: (0..film.points).map(time).collect(),
            sample: false,
        },
        project,
        file: None,
        recovered: None,
    });
    let click = session.project().calibration.click_error();
    let ends = [Point::new(40.0, 420.0), Point::new(40.0, 420.0 - PIXELS)];
    let [a, b] = ends.map(|end| end + off(click));
    session.draw_line(a, b);
    session.length_text = "1".into();
    session.set_length();
    let place = |frame: usize| {
        let (x, y) = place(time(frame));
        Point::new(320.0 + PIXELS * x, 240.0 - PIXELS * y)
    };
    session.track(0, circle(place(0)));
    let run = match session.take_jobs()[..] {
        [.., Job::Follow { run, .. }] => run,
        ref other => panic!("{other:?}"),
    };
    let mut error = off(film.noise);
    for frame in 0..film.points {
        let fresh = off(film.noise * (1.0 - film.link * film.link).sqrt());
        if frame > 0 {
            error = error * film.link + fresh;
        }
        let mark = Mark {
            pixel: place(frame) + error,
            time: time(frame),
            ..tracked(frame, 0, run)
        };
        let mut step = step(frame, Ok::<_, Miss>(mark));
        step.end = film.points - 1;
        session.follow_step(&step);
    }
    session.follow_ended();
    session.caught_up();
    session
}

fn find(session: &Session, source: Source) -> Found {
    Input::of(session, source).unwrap().work(&|| true).unwrap()
}

fn all_said(session: &Session, source: Source, found: &Found) -> String {
    let mut said = words::doubts(session, source, found);
    said.extend(found.waves.iter().flat_map(words::warnings));
    said.extend(words::notes(session, source, found));
    said.join("\n")
}

/// 0.3 m of string more or less, and 12 degrees.
fn pendulum(t: f64) -> (f64, f64) {
    let angle = 0.2 * (TAU * 0.8 * t + 0.4).cos();
    (0.6 * angle.sin(), -0.6 * angle.cos())
}

/// A stated 95 % has to be about that, though errors of neighbouring points go together. It
/// was 29 % to 54 % with the ± for separate errors. What counts is that it is not less.
#[test]
fn the_real_frequency_and_amplitude_are_within_the_stated_range() {
    const RUNS: u64 = 50;
    for (hertz, points) in [(0.6, 150), (2.0, 150), (9.0, 120)] {
        for link in [0.0, 0.85] {
            let settings = Film {
                points,
                link,
                ..FILM
            };
            let (mut frequency, mut amplitude, mut false_ones, mut faint) = (0, 0, 0, 0);
            for seed in 700_000..700_000 + RUNS {
                let wave = |t: f64| (0.15 * (TAU * hertz * t + seed as f64).sin(), 0.0);
                let session = film(settings, seed, wave);
                let found = find(&session, Source::X);
                let first = &found.waves[0];
                let holds = |m: tracker_core::geom::Measured, real: f64| {
                    usize::from((m.value - real).abs() <= 1.96 * m.sigma)
                };
                frequency += holds(first.frequency, hertz);
                amplitude += holds(first.amplitude, 0.15);
                assert!(!first.is_faint);
                false_ones += found.waves.len() - 1;
                faint += found.waves[1..].iter().filter(|w| w.is_faint).count();
            }
            println!(
                "PASSMARK {hertz} Hz, link {link}: frequency {frequency}, amplitude {amplitude} \
                 of {RUNS}; {false_ones} others, {faint} of them called weak"
            );
            assert!(frequency >= 44, "{frequency} at {hertz} Hz, link {link}");
            assert!(amplitude >= 44, "{amplitude} at {hertz} Hz, link {link}");
            // One or two in all these clips may get past.
            assert!(false_ones - faint <= 2, "{faint} of {false_ones} are weak");
        }
    }
}

#[test]
fn it_takes_the_position_that_changes_most() {
    let across = film(FILM, 1, pendulum);
    let settings = Settings::of(&across).unwrap();
    assert_eq!(settings.source(&across), Source::X);
    let up = film(FILM, 1, |t| (0.0, 0.1 * (TAU * t).sin()));
    assert_eq!(settings.source(&up), Source::Y);
}

#[test]
fn the_height_of_a_pendulum_gives_half_its_period_and_the_panel_says_so() {
    let session = film(FILM, 2, pendulum);
    let across = find(&session, Source::X);
    let period = across.waves[0].period;
    assert!((period.value - 1.25).abs() < 0.01, "{period:?}");
    assert!(!all_said(&session, Source::X, &across).contains("half of its period"));

    let up = find(&session, Source::Y);
    let period = up.waves[0].period;
    assert!((period.value - 0.625).abs() < 0.01, "{period:?}");
    assert!(up.is_half_a_swing);
    let said = all_said(&session, Source::Y, &up);
    assert!(said.contains("half of its period"), "{said}");
    assert!(said.contains("Position across, x"), "{said}");
}

/// A mass that bounces changes its height once in each cycle.
#[test]
fn a_mass_on_a_spring_gets_no_such_warning() {
    let session = film(FILM, 3, |t| (0.0, 0.1 * (TAU * 1.5 * t).sin()));
    let found = find(&session, Source::Y);
    assert!((found.waves[0].frequency.value - 1.5).abs() < 0.01);
    let said = all_said(&session, Source::Y, &found);
    assert!(!said.contains("twice in each full swing"), "{said}");
}

#[test]
fn two_frequencies_at_once_are_both_found() {
    let session = film(FILM, 4, |t| {
        let slow = 0.2 * (TAU * 1.1 * t).sin();
        (slow + 0.05 * (TAU * 4.3 * t + 1.0).sin(), 0.0)
    });
    let found = find(&session, Source::X);
    let clear: Vec<_> = found.waves.iter().filter(|wave| !wave.is_faint).collect();
    assert_eq!(clear.len(), 2, "{clear:#?}");
    assert!((clear[0].frequency.value - 1.1).abs() < 0.01);
    assert!((clear[1].frequency.value - 4.3).abs() < 0.03);
    assert!(graph::end(&found, false) > 4.3);
}

#[test]
fn a_short_clip_and_far_apart_pictures_are_said() {
    let short = Film { points: 40, ..FILM };
    let session = film(short, 5, |t| (0.2 * (TAU * 1.1 * t).sin(), 0.0));
    let found = find(&session, Source::X);
    let said = all_said(&session, Source::X, &found);
    assert!(said.contains("The clip is short for this"), "{said}");

    // A ruler at 26 Hz looks like one at 4 Hz, and one at 11 Hz has too few pictures.
    let session = film(FILM, 6, |t| (0.2 * (TAU * 26.0 * t).sin(), 0.0));
    let found = find(&session, Source::X);
    let first = &found.waves[0];
    assert!((first.frequency.value - 4.0).abs() < 0.05, "{first:?}");
    let told = words::about(first, "m").join("\n").replace('\u{a0}', " ");
    assert!(told.contains("Could also be: 26.0 Hz"), "{told}");
    let session = film(FILM, 7, |t| (0.2 * (TAU * 11.0 * t).sin(), 0.0));
    let found = find(&session, Source::X);
    let said = all_said(&session, Source::X, &found);
    assert!(
        said.contains("The pictures are far apart in time"),
        "{said}"
    );
}

/// A frame without a point is left out, and never filled in.
#[test]
fn missing_points_are_said_and_do_not_move_the_answer() {
    let mut session = film(FILM, 8, pendulum);
    assert!(!find(&session, Source::X).has_gaps);
    let mut project = session.project().clone();
    project.objects[0]
        .marks
        .retain(|frame, _| frame % 7 != 3 && !(60..75).contains(frame));
    session = Session::new(Opened {
        clip: session.clip.clone(),
        project,
        file: None,
        recovered: None,
    });
    let found = find(&session, Source::X);
    assert!(found.has_gaps);
    assert!((found.waves[0].period.value - 1.25).abs() < 0.01);
    let said = all_said(&session, Source::X, &found);
    assert!(said.contains("uneven in time"), "{said}");
}

#[test]
fn speeds_and_accelerations_say_that_the_position_is_best() {
    let session = film(FILM, 9, pendulum);
    for source in Source::ALL {
        let found = find(&session, source);
        let said = all_said(&session, source, &found);
        let is_said = said.contains("The position is the best quantity");
        assert_eq!(is_said, !source.is_position(), "{source:?}: {said}");
    }
}

#[test]
fn every_note_of_the_core_is_passed_on() {
    let session = film(FILM, 10, |t| (0.2 * t + 0.02 * (TAU * 0.3 * t).sin(), 0.0));
    let found = find(&session, Source::X);
    assert!(!found.notes.is_empty());
    let shown = words::notes(&session, Source::X, &found);
    for note in &found.notes {
        assert!(shown.contains(note), "{note}");
    }
}

#[test]
fn an_object_that_stays_still_has_an_answer_too() {
    let still = Film { noise: 0.0, ..FILM };
    let session = film(still, 11, |_| (0.0, 0.0));
    // Whichever it is, it is a sentence.
    match Input::of(&session, Source::X).unwrap().work(&|| true) {
        Ok(found) => assert!(found.waves.is_empty(), "{:?}", found.waves),
        Err(why) => assert!(why.ends_with('.'), "{why}"),
    }
}

#[test]
fn too_many_points_are_refused_before_the_work() {
    let long = Film {
        points: 3001,
        ..FILM
    };
    let session = film(long, 12, |t| (0.2 * (TAU * t).sin(), 0.0));
    let why = Input::of(&session, Source::X).unwrap_err();
    assert!(why.contains("Drag the ends of the timeline"), "{why}");
}

#[test]
fn work_that_nobody_wants_stops() {
    let session = film(FILM, 13, pendulum);
    let input = Input::of(&session, Source::X).unwrap();
    let why = input.work(&|| false).unwrap_err();
    assert!(why.ends_with('.'), "{why}");
}

#[test]
fn each_choice_is_one_step_to_undo_and_the_other_setting_stays() {
    let mut session = film(FILM, 14, pendulum);
    Settings::choose(&mut session, Source::Vx).unwrap();
    Settings::show_whole(&mut session, true).unwrap();
    let settings = Settings::of(&session).unwrap();
    assert_eq!(settings.source, Some(Source::Vx));
    assert!(settings.is_whole);
    session.undo();
    let settings = Settings::of(&session).unwrap();
    assert_eq!(
        (settings.source, settings.is_whole),
        (Some(Source::Vx), false)
    );
    session.undo();
    assert_eq!(Settings::of(&session).unwrap(), Settings::default());
}

/// A file may come from anybody.
#[test]
fn a_damaged_part_is_named_and_kept() {
    let mut whole = film(FILM, 15, pendulum);
    Settings::choose(&mut whole, Source::X).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    whole.project().save(&file).unwrap();
    let sound = std::fs::read_to_string(&file).unwrap();
    for (from, to) in [
        ("\"X\"", "\"Z\""),
        ("\"X\"", "-5"),
        ("\"is_whole\"", "\"is_half\""),
        ("\"source\"", "\"more\": 5, \"source\""),
    ] {
        assert_eq!(sound.matches(from).count(), 1, "{from} in {sound}");
        std::fs::write(&file, sound.replace(from, to)).unwrap();
        let mut session = Session::new(Opened {
            clip: whole.clip.clone(),
            project: Project::open(&file).unwrap(),
            file: None,
            recovered: None,
        });
        let before = session.project().clone();
        let why = Frequencies::default().why_not(&session).expect(to);
        assert!(why.ends_with('.'), "{why}");
        assert!(Settings::choose(&mut session, Source::Y).is_err(), "{to}");
        assert_eq!(session.project(), &before);
    }
}

#[test]
fn the_curve_keeps_every_peak_when_it_is_thinned_out() {
    let session = film(FILM, 16, pendulum);
    let found = find(&session, Source::X);
    let line = graph::line(&found.curve, found.limits.fastest);
    assert!(line.len() <= 600, "{}", line.len());
    let highest = |all: &mut dyn Iterator<Item = f64>| all.fold(0.0, f64::max);
    let drawn = highest(&mut line.iter().map(|at| at[1]));
    let all = highest(&mut found.curve.iter().map(|at| at.amplitude));
    assert_eq!(drawn, all);
    let end = graph::end(&found, false);
    assert!(end < found.limits.fastest && end > found.waves[0].frequency.value);
}

#[test]
fn waves_across_a_marked_bounce_come_with_a_doubt() {
    let mut session = film(FILM, 1, pendulum);
    let found = find(&session, Source::X);
    let is_told = |session: &Session| {
        let doubts = words::doubts(session, Source::X, &found);
        doubts
            .iter()
            .any(|doubt| doubt.contains("A bounce is marked"))
    };
    assert!(!is_told(&session));
    session.mark_bounce(Bounce::after(90), None).unwrap();
    assert!(is_told(&session));
}
