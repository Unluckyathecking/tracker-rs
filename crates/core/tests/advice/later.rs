//! Clips in which the points stop, wobble or do not match the curve.

use super::clips::{self, Camera, G, Practical, between, camera, film, fitted};
use super::mistakes::{Mistake, tally};
use super::{CLIPS, SEED, notes, rescaled};
use tracker_core::advice::Fix;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{Axis, ClipRange, FitChoice};
use tracker_core::synth::Noise;

#[test]
fn a_camera_that_shook() {
    let found = tally("camera shaking by 1 to 4 pixels", |rng| {
        let practical = clips::collision(rng);
        let still = camera(rng);
        let shaking = Camera {
            shake: between(rng, 1.0, 4.0),
            ..still
        };
        Mistake {
            project: film(rng, &practical, shaking),
            fix: Fix::Look,
            mended: film(rng, &practical, still),
        }
    });
    assert!(found.right * 100 >= 90 * CLIPS && found.left == 0);
}

/// Two marks on a mass that bounces on a spring wobble as one with a firm camera.
#[test]
fn joined_marks_are_not_blamed_on_the_camera() {
    let mut rng = Noise::new(SEED);
    let stiff = (std::f64::consts::TAU / 0.4).powi(2);
    let mark = |across: f64| {
        let start = Point::new(across, 0.1);
        clips::moved(3.0, start, Point::default(), |p, _| {
            Point::new(0.0, -stiff * p.y)
        })
    };
    let practical = Practical {
        paths: vec![mark(0.0), mark(0.05)],
        radius: 0.01,
        fit: Some(fitted(Axis::Y, Model::Sine)),
        axes: 0.0,
    };
    let camera = Camera {
        filmed: 30.0,
        played: 30.0,
        declared: false,
        ..camera(&mut rng)
    };
    let found = notes(&film(&mut rng, &practical, camera));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].fix, Fix::Look);
    assert_eq!(
        found[0].text,
        "Two objects wobble together. Unless they are joined, the camera may have shaken. Look at \
         something in the video that stays still. If it wobbles too, film again with the camera \
         on something firm."
    );
}

#[test]
fn an_object_that_left_the_picture() {
    let found = tally("left the picture", |rng| {
        let practical = clips::ramp(rng, (2.0, 35.0));
        let camera = camera(rng);
        let mut project = film(rng, &practical, camera);
        // The picture was narrower.
        let object = &mut project.objects[0];
        let last = *object.marks.keys().nth(2 * object.marks.len() / 3).unwrap();
        let edge = object.marks[&last].pixel.x + object.marks[&last].radius;
        project.clip.width = edge as usize;
        object.marks.retain(|frame, _| *frame <= last);
        object.missed = (last + 1..last + 11).collect();
        let mut mended = project.clone();
        mended.range = Some(ClipRange {
            start: 0,
            end: last,
            step: std::num::NonZeroUsize::MIN,
        });
        Mistake {
            project,
            fix: Fix::EndAt(last),
            mended,
        }
    });
    assert!(found.right * 100 >= 90 * CLIPS && found.left == 0);
}

/// The analysis says so already.
#[test]
fn an_object_that_was_lost_is_not_told_twice() {
    let mut rng = Noise::new(SEED);
    let practical = clips::pendulum(&mut rng, G);
    let camera = camera(&mut rng);
    let mut project = film(&mut rng, &practical, camera);
    let object = &mut project.objects[0];
    let last = object.marks.len() / 2;
    object.marks.retain(|frame, _| *frame <= last);
    object.missed = (last + 1..last + 11).collect();
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let told = format!("after frame {last}.");
    assert!(analysis.notes.iter().any(|note| note.ends_with(&told)));
    assert_eq!(notes(&project), []);
}

/// Practicals of which the user fitted a sensible curve, but with this one instead.
fn misfitted(
    rng: &mut Noise,
    make: impl Fn(&mut Noise) -> Practical,
    wrong: impl Fn(FitChoice) -> FitChoice,
) -> Mistake {
    let mut practical = make(rng);
    while practical.fit.is_none() {
        practical = make(rng);
    }
    let camera = camera(rng);
    let mended = film(rng, &practical, camera);
    let mut project = mended.clone();
    project.objects[0].fit = mended.objects[0].fit.map(wrong);
    Mistake {
        project,
        fix: Fix::Look,
        mended,
    }
}

#[test]
fn a_curve_that_does_not_follow_the_points() {
    let with = |model| move |fit| FitChoice { model, ..fit };
    let everywhere = |fit| FitChoice {
        between: None,
        ..fit
    };
    let found = [
        tally("parabola for a pendulum", |rng| {
            misfitted(rng, |rng| clips::pendulum(rng, G), with(Model::Parabola))
        }),
        tally("line for a ramp", |rng| {
            misfitted(rng, |rng| clips::ramp(rng, (2.0, 35.0)), with(Model::Line))
        }),
        tally("line for a table tennis ball", |rng| {
            misfitted(rng, |rng| clips::drop(rng, G, 9.0), with(Model::Line))
        }),
        tally("line for a whole collision", |rng| {
            misfitted(rng, clips::collision, everywhere)
        }),
        tally("parabola for a drop with a bounce", |rng| {
            let bounces = |rng: &mut Noise| loop {
                let practical = clips::drop(rng, G, 40.0);
                if practical.paths[0].len() > 900 {
                    return practical;
                }
            };
            misfitted(rng, bounces, everywhere)
        }),
    ];
    for found in found {
        assert!(found.right * 100 >= 80 * CLIPS && found.left == 0);
    }
}

/// A trolley on a ramp, with a line fitted. That it speeds up is for the student to see.
#[test]
fn the_student_is_asked_what_happened_where_the_curve_is_furthest_off() {
    let mut rng = Noise::new(SEED);
    let ramp = |rng: &mut Noise| clips::ramp(rng, (10.0, 20.0));
    let line = |fit| FitChoice {
        model: Model::Line,
        ..fit
    };
    let found = notes(&misfitted(&mut rng, ramp, line).project);
    assert_eq!(found.len(), 1, "{found:?}");
    let frame = found[0].frame.unwrap();
    assert_eq!(
        found[0].text,
        format!(
            "The points are furthest from the curve at frame {frame}. Look at the video there. Did \
             the motion change?"
        )
    );
}

#[test]
fn too_few_points_for_a_curve() {
    let mut rng = Noise::new(SEED);
    let practical = clips::throw(&mut rng, G, 40.0);
    let camera = camera(&mut rng);
    let mut project = film(&mut rng, &practical, camera);
    let object = &mut project.objects[0];
    object.marks.retain(|frame, _| *frame < 5);
    object.fit = Some(fitted(Axis::Y, Model::Parabola));
    let found = notes(&project);
    assert_eq!(found[0].fix, Fix::Click(5));
    assert!(
        found[0].text.starts_with("5 points are too few"),
        "{found:?}"
    );
}

#[test]
fn the_worst_mistake_comes_first() {
    let mut rng = Noise::new(SEED);
    let mut practical = clips::ramp(&mut rng, (10.0, 20.0));
    practical.fit = Some(fitted(Axis::X, Model::Line));
    let camera = camera(&mut rng);
    let project = rescaled(&film(&mut rng, &practical, camera), 1000.0);
    let fixes: Vec<Fix> = notes(&project).iter().map(|note| note.fix).collect();
    assert_eq!(fixes, [Fix::CheckScale, Fix::Look]);
}
