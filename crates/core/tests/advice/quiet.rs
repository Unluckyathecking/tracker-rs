//! Clips with nothing wrong.

use super::clips::{self, Camera, G, Practical, camera, film, moved, rough};
use super::{CLIPS, SEED, kind, notes, rescaled, told};
use std::collections::BTreeMap;
use tracker_core::advice::{Fix, Note};
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::Axis;
use tracker_core::synth::Noise;

const MOON: f64 = 1.62;

/// Clips with any note at all.
fn noted(name: &str, make: impl Fn(&mut Noise) -> Practical) -> usize {
    filmed(name, camera, make)
}

fn filmed(
    name: &str,
    camera: impl Fn(&mut Noise) -> Camera,
    make: impl Fn(&mut Noise) -> Practical,
) -> usize {
    let mut rng = Noise::new(SEED);
    let (mut count, mut kinds) = (0, BTreeMap::new());
    let mut example = None;
    for _ in 0..CLIPS {
        let practical = make(&mut rng);
        let camera = camera(&mut rng);
        let found = notes(&film(&mut rng, &practical, camera));
        count += usize::from(!found.is_empty());
        for note in found {
            *kinds.entry(kind(note.fix)).or_insert(0) += 1;
            example = Some((camera, note));
        }
    }
    println!("ADVICE {name}: {count} of {CLIPS} noted ({})", told(&kinds));
    if let Some((camera, note)) = example {
        println!("  such as {note:?} with {camera:?}");
    }
    count
}

/// Balls that air hardly slows, from a tennis ball up.
fn heavy(rng: &mut Noise) -> f64 {
    clips::between(rng, 20.0, 60.0)
}

#[test]
fn good_clips_of_the_usual_practicals_are_left_alone() {
    let counts = [
        noted("free fall", |rng| {
            let limit = heavy(rng);
            clips::drop(rng, G, limit)
        }),
        noted("throw", |rng| {
            let limit = heavy(rng);
            clips::throw(rng, G, limit)
        }),
        noted("ramp", |rng| clips::ramp(rng, (2.0, 35.0))),
        noted("pendulum", |rng| clips::pendulum(rng, G)),
        noted("spring", |rng| clips::spring(rng, (1.5, 8.0))),
        noted("collision", clips::collision),
    ];
    // A camera held by hand is now and then more than three degrees off.
    assert!(counts.iter().all(|n| n * 100 <= 2 * CLIPS), "{counts:?}");
}

/// Points put by hand, a new click half way, a bulging lens, and a click off the
/// middle of something that turns.
#[test]
fn rough_clips_are_mostly_left_alone() {
    let counts = [
        filmed("rough free fall", rough, |rng| clips::drop(rng, G, 40.0)),
        filmed("rough throw", rough, |rng| clips::throw(rng, G, 40.0)),
        filmed("rough ramp", rough, |rng| clips::ramp(rng, (2.0, 35.0))),
        filmed("rough pendulum", rough, |rng| clips::pendulum(rng, G)),
        filmed("rough spring", rough, |rng| clips::spring(rng, (1.5, 8.0))),
        filmed("rough collision", rough, clips::collision),
    ];
    assert!(counts.iter().all(|n| n * 100 <= 5 * CLIPS), "{counts:?}");
}

#[test]
fn unusual_but_right_clips_are_mostly_left_alone() {
    let counts = [
        noted("table tennis throw", |rng| clips::throw(rng, G, 9.0)),
        noted("table tennis drop", |rng| clips::drop(rng, G, 9.0)),
        noted("paper cases", |rng| {
            let mut practical = clips::drop(rng, G, 1.5);
            practical.fit = None;
            practical
        }),
        noted("steep ramp", |rng| clips::ramp(rng, (35.0, 65.0))),
        noted("part of a spring's swing", |rng| {
            clips::spring(rng, (0.3, 1.0))
        }),
        // A sine is now and then said to fade too much here, which is true.
        noted("swing on the Moon", |rng| clips::pendulum(rng, MOON)),
        noted("drop on the Moon", |rng| clips::drop(rng, MOON, 1e9)),
        noted("throw on the Moon", |rng| clips::throw(rng, MOON, 1e9)),
        noted("still", still),
    ];
    assert!(counts.iter().all(|n| n * 100 <= 6 * CLIPS), "{counts:?}");
    // Some of these fall just as something does in slow motion, so the note only asks.
    let pulley = noted("weight on a pulley", clips::pulley);
    assert!(pulley * 100 <= 12 * CLIPS, "{pulley}");
}

/// Paper cases reach a steady speed, which is for the student to find. A note may ask
/// what happened, and no more.
#[test]
fn a_falling_paper_case_with_a_parabola_is_only_asked_about() {
    let mut rng = Noise::new(SEED);
    let (mut looks, mut others) = (0, 0);
    for _ in 0..CLIPS {
        let mut practical = clips::drop(&mut rng, G, 1.5);
        while practical.fit.is_none() {
            practical = clips::drop(&mut rng, G, 1.5);
        }
        let camera = camera(&mut rng);
        let mut project = film(&mut rng, &practical, camera);
        let mut found = notes(&project);
        project.objects[0].fit = Some(clips::fitted(Axis::Y, Model::Parabola));
        found.extend(notes(&project));
        for note in found {
            let asks = note.text.ends_with("Did the motion change?");
            looks += usize::from(asks);
            others += usize::from(!asks);
        }
    }
    println!("ADVICE paper cases with a parabola: asked in {looks}, other notes {others}");
    assert!(others * 100 <= 6 * CLIPS, "{others}");
}

/// Something that moves for a second and a half at most under a steady acceleration,
/// filmed at 30 frames a second. The one note that most of the clips have.
fn asked(speed: Point, acceleration: Point) -> Note {
    let time = (2.0 / acceleration.length()).sqrt();
    let practical = Practical {
        paths: vec![moved(time, Point::default(), speed, move |_, _| {
            acceleration
        })],
        radius: 0.02,
        fit: Some(clips::fitted(Axis::Y, Model::Parabola)),
        axes: 0.0,
    };
    let mut rng = Noise::new(SEED);
    let camera = Camera {
        filmed: 30.0,
        played: 30.0,
        declared: false,
        tilt: 0.0,
        ..camera(&mut rng)
    };
    let mut films = (0..20).map(|_| notes(&film(&mut rng, &practical, camera)));
    let first = films.find(|found| !found.is_empty()).unwrap();
    assert_eq!(first.len(), 1, "{first:?}");
    let same = films.filter(|found| *found == first).count();
    assert!(same >= 15, "{same} more like {first:?}");
    first[0].clone()
}

/// Two weights on a pulley, in grams.
fn weights(heavy: f64, light: f64) -> Point {
    Point::new(0.0, -G * (heavy - light) / (heavy + light))
}

/// These are right as they are, and the points can't tell them from a mistake.
#[test]
fn right_clips_that_look_like_a_mistake_are_only_asked_about() {
    // A quarter of g, just as in slow motion at half speed.
    let quarter = asked(Point::default(), weights(250.0, 150.0));
    let text = "Was this filmed in slow motion? Check the camera's setting.";
    assert_eq!(
        (quarter.text.as_str(), quarter.fix),
        (text, Fix::CheckFilmedAt)
    );

    // A tenth of g, just as with mm for cm.
    let tenth = asked(Point::default(), weights(110.0, 90.0));
    let text = "Check the length that you typed for the scale. Is its unit right?";
    assert_eq!((tenth.text.as_str(), tenth.fix), (text, Fix::CheckScale));

    // Pushed sideways as it falls, just as with a tilted camera.
    let pushed = asked(Point::new(0.5, 0.0), Point::new(0.15 * G, -G));
    let text = "The camera may have been tilted. Line up the y axis with something upright in the \
                picture, such as a door frame.";
    assert_eq!((pushed.text.as_str(), pushed.fix), (text, Fix::CheckAxes));
}

fn still(rng: &mut Noise) -> Practical {
    let nothing = |_, _| Point::default();
    Practical {
        paths: vec![moved(2.0, Point::default(), Point::default(), nothing)],
        radius: 0.03,
        fit: clips::chance(rng, 0.7).then_some(clips::fitted(Axis::X, Model::Line)),
        axes: 0.0,
    }
}

#[test]
fn nothing_is_said_about_lengths_in_an_unknown_unit() {
    let mut rng = Noise::new(SEED);
    let practical = clips::throw(&mut rng, G, 40.0);
    let camera = camera(&mut rng);
    let long = rescaled(&film(&mut rng, &practical, camera), 100.0);
    assert_eq!(notes(&long).len(), 1);

    let mut unscaled = long.clone();
    unscaled.calibration.scale = None;
    assert_eq!(notes(&unscaled), []);
    let mut paces = long.clone();
    paces.calibration.unit = "paces".into();
    assert_eq!(notes(&paces), []);
    // As many centimetres as there were metres.
    let mut right = long.clone();
    right.calibration.unit = "cm".into();
    assert_eq!(notes(&right), []);
    let mut empty = long;
    empty.objects[0].marks.clear();
    assert_eq!(notes(&empty), []);
}
