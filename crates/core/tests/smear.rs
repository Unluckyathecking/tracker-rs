//! Motion blur draws followed places along, more the faster something falls. A curve takes
//! that for part of the fall, so the ± on g must allow for it unseen.

use tracker_core::analysis::Analysis;
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RATE: f64 = 60.0;
/// Pixels a second each second.
const G: f64 = 8000.0;

const CLIPS: u32 = 600;

const HEIGHT: FitChoice = FitChoice {
    axis: Axis::Y,
    model: Model::Parabola,
    between: None,
};

fn error(rng: &mut Noise, sigma: f64) -> Point {
    Point::new(rng.gaussian(), rng.gaussian()) * sigma
}

/// A ball let go and followed from one click, in a picture 1000 pixels high. Each place is
/// moved on by `drawn` times the square of what it moved in a picture, over the radius.
fn fall(frames: usize, radius: f64, drawn: f64, rng: &mut Noise) -> Vec<(usize, Mark)> {
    let click = error(rng, 1.25);
    let mut off = Point::new(0.0, 0.0);
    let mark = |frame: usize| {
        off = off * 0.45 + error(rng, 0.045);
        let time = frame as f64 / RATE;
        let moved = G * time / RATE;
        let y = 40.0 + G * time * time / 2.0 + drawn * moved * moved / radius;
        let mark = Mark {
            cov: Cov2::round(if frame == 0 { 0.0 } else { 0.02 }),
            run: Some(0),
            ..Mark::by_hand(time, Point::new(100.0, y) + click + off, radius)
        };
        (frame, mark)
    };
    (0..frames).map(mark).collect()
}

fn analyse(marks: impl IntoIterator<Item = (usize, Mark)>) -> Analysis {
    let mut project = Project::new(Clip {
        name: "fall.mp4".into(),
        width: 200,
        height: 1000,
        frames: 40,
        rate: RATE,
    });
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, mark) in marks {
        project.put(0, frame, mark);
    }
    project.analyse(&project.objects[0]).unwrap()
}

#[test]
fn g_holds_when_blur_draws_the_places_along() {
    let mut rng = Noise::new(9_100);
    let (mut held, mut ignored) = (0, 0);
    for _ in 0..CLIPS {
        let drawn = 0.0035 * rng.gaussian();
        let marks = fall(28, 14.0, drawn, &mut rng);
        // Nothing moves far for its size if it is this large.
        let radius = 1e6;
        let large = marks.iter().map(|(f, mark)| (*f, Mark { radius, ..*mark }));
        let large: Vec<_> = large.collect();
        for (count, marks) in [(&mut held, marks), (&mut ignored, large)] {
            let g = analyse(marks).fit(HEIGHT).unwrap().parameters[2];
            *count += u32::from((g.value + G).abs() < 1.96 * g.sigma);
        }
    }
    let share = |count: u32| f64::from(count) / f64::from(CLIPS);
    let (held, ignored) = (share(held), share(ignored));
    println!("PASSMARK g with places drawn along: {held}, and with blur ignored: {ignored}");
    assert!(held >= 0.92, "{held}");
    // Otherwise this test would prove nothing.
    assert!(ignored < 0.85, "{ignored}");
}

#[test]
fn only_a_long_streak_that_was_followed_gets_a_note() {
    let mut rng = Noise::new(9_200);
    let mut is_told = |radius: f64, by_hand: bool| {
        let marks = fall(28, radius, 0.0, &mut rng).into_iter();
        let marks = marks.map(|(frame, mark)| {
            let run = mark.run.filter(|_| !by_hand);
            (frame, Mark { run, ..mark })
        });
        let (_, notes) = analyse(marks).fit_with_notes(HEIGHT).unwrap();
        notes.iter().any(|note| note.contains("long streak"))
    };
    // It moves 60 pixels between the last two pictures.
    assert!(is_told(14.0, false));
    assert!(!is_told(16.0, false));
    assert!(!is_told(14.0, true));
}
