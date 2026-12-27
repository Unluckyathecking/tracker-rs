//! When there are too few marks to judge how well someone clicks.

use tracker_core::analysis::{Analysis, Quantity, Row};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::project::{Clip, ClipRange, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RATE: f64 = 60.0;
/// Pixels a second each second, downwards.
const G: f64 = 2550.0;
/// The error of a click in a picture 640 pixels wide.
const CLICK: f64 = 640.0 / 800.0;
/// Clicks three times as rough as assumed.
const ROUGH: f64 = 3.0 * CLICK;

const NOTE: &str = "Too few marks to judge your clicking, so positions, speeds and \
                    accelerations assume 0.8 px. Mark at least 5 frames by hand.";

fn time(frame: usize) -> f64 {
    frame as f64 / RATE
}

fn mark(frame: usize, off: Point) -> Mark {
    let t = time(frame);
    let place = Point::new(80.0 + 416.0 * t, 400.0 - 1275.0 * t + G * t * t / 2.0);
    Mark::by_hand(t, place + off, 14.0)
}

fn error(rng: &mut Noise, sigma: f64) -> Point {
    Point::new(rng.gaussian(), rng.gaussian()) * sigma
}

/// Marks by hand, `off` pixels out.
fn clicked(frames: &[usize], off: f64, rng: &mut Noise) -> Vec<(usize, Mark)> {
    let put = |frame: &usize| (*frame, mark(*frame, error(rng, off)));
    frames.iter().map(put).collect()
}

/// Tracking from one click, with an error of its own that is known.
fn followed(frames: std::ops::Range<usize>, run: u32, rng: &mut Noise) -> Vec<(usize, Mark)> {
    let (click, first) = (error(rng, CLICK), frames.start);
    let put = |frame| {
        let sigma = if frame == first { 0.0 } else { 0.05 };
        let mark = Mark {
            cov: Cov2::round(sigma),
            run: Some(run),
            ..mark(frame, click + error(rng, sigma))
        };
        (frame, mark)
    };
    frames.map(put).collect()
}

fn project(marks: impl IntoIterator<Item = (usize, Mark)>) -> Project {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 100,
        rate: RATE,
    });
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, mark) in marks {
        project.put(0, frame, mark);
    }
    project
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

fn is_noted(project: &Project) -> bool {
    analyse(project).notes.iter().any(|note| note == NOTE)
}

/// How often 95 % intervals for the speed at a mark by hand hold the truth, and
/// whether the note was there. `others` are followed.
fn held(frames: &[usize], others: &[std::ops::Range<usize>]) -> (f64, bool) {
    let mut rng = Noise::new(31);
    let (mut inside, mut total, mut noted) = (0, 0, 0);
    for _ in 0..1500 {
        let mut marks = clicked(frames, ROUGH, &mut rng);
        for (run, range) in others.iter().enumerate() {
            marks.extend(followed(range.clone(), run as u32, &mut rng));
        }
        let project = project(marks);
        let analysis = analyse(&project);
        noted += usize::from(is_noted(&project));
        for row in analysis.rows.iter().filter(|row| row.by_hand) {
            let found: Measured = analysis.value(row, Quantity::Vy).unwrap();
            let truth = 1275.0 - G * time(row.frame);
            inside += usize::from((found.value - truth).abs() < 1.96 * found.sigma);
            total += 1;
        }
    }
    assert!(noted == 0 || noted == 1500, "{noted}");
    (inside as f64 / total as f64, noted > 0)
}

#[test]
fn the_note_is_there_just_when_rough_clicks_would_mislead() {
    let frames: [(&str, [usize; 8]); 3] = [
        ("even", [0, 8, 16, 24, 32, 40, 48, 56]),
        // The marks on each side of the gap are too few by themselves.
        ("a gap", [0, 4, 56, 60, 64, 68, 72, 76]),
        ("on both sides of tracking", [0, 5, 10, 55, 60, 65, 70, 75]),
    ];
    let mut wrong = Vec::new();
    for (name, frames) in frames {
        let tracking = 20..45;
        let others = [tracking];
        let others = if name.contains("tracking") {
            &others[..]
        } else {
            &[]
        };
        for n in 3..=8 {
            let (share, noted) = held(&frames[..n], others);
            println!(
                "PASSMARK {n} marks, {name}: {:.1} %, note {noted}",
                100.0 * share
            );
            // A third of the real error stated holds 48.6 %.
            let expected = if noted { 0.42..0.55 } else { 0.93..0.99 };
            if noted != (n < 5) || !expected.contains(&share) {
                wrong.push((name, n, share, noted));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn only_marks_that_are_used_count() {
    let mut rng = Noise::new(32);
    let mut project = project(clicked(&[0, 8, 16, 24, 32, 40], ROUGH, &mut rng));
    assert!(!is_noted(&project));
    project.objects[0].left_out = [8].into();
    assert!(!is_noted(&project));
    project.objects[0].left_out = [8, 40].into();
    assert!(is_noted(&project));
    project.objects[0].left_out = (0..=40).collect();
    assert!(!is_noted(&project));
}

#[test]
fn tracking_that_knows_its_own_error_is_not_doubted() {
    let mut rng = Noise::new(33);
    for lengths in [
        vec![(0, 40)],
        vec![(0, 3)],
        vec![(0, 2), (10, 14), (20, 23)],
    ] {
        let runs = lengths.iter().enumerate();
        let marks = runs.flat_map(|(k, (from, to))| followed(*from..*to, k as u32, &mut rng));
        assert!(
            !is_noted(&project(marks.collect::<Vec<_>>())),
            "{lengths:?}"
        );
    }
    // Nor is it for a place or two put right by hand, which get no speed of their own.
    let tracked = followed(0..40, 0, &mut rng);
    for (frames, noted) in [
        (&[50][..], false),
        (&[50, 55], false),
        (&[50, 55, 60], true),
    ] {
        let marks = [tracked.clone(), clicked(frames, ROUGH, &mut rng)].concat();
        assert_eq!(is_noted(&project(marks)), noted, "{frames:?}");
        // Without tracking there is nothing else to go by.
        assert!(is_noted(&project(clicked(frames, ROUGH, &mut rng))));
    }
    // The only one used from each click is as rough as the click.
    let mut alone = project(
        (0..4)
            .flat_map(|k| followed(10 * k..10 * k + 9, k as u32, &mut rng))
            .collect::<Vec<_>>(),
    );
    alone.objects[0].left_out = (0..40).filter(|frame| frame % 10 != 5).collect();
    assert!(is_noted(&alone));
    // Its own small error adds nothing to see to that of the click.
    let rows = analyse(&alone).rows;
    assert!(
        rows.iter().all(|row| row.assumed == Some(CLICK)),
        "{rows:?}"
    );
}

#[test]
fn only_marks_within_the_chosen_part_count() {
    let mut rng = Noise::new(36);
    let mut project = project(clicked(&[0, 8, 16, 24, 32, 40], ROUGH, &mut rng));
    for (end, enough) in [(40, true), (32, true), (31, false)] {
        project.range = Some(ClipRange {
            start: 0,
            end,
            step: 1.try_into().unwrap(),
        });
        assert_eq!(is_noted(&project), !enough, "to frame {end}");
        let rows = analyse(&project).rows;
        let assumed = (!enough).then_some(CLICK);
        assert!(rows.iter().all(|row| row.assumed == assumed), "{rows:?}");
    }
}

/// Ten clicks on one ball do not show how well three on another were placed.
#[test]
fn each_object_is_judged_by_its_own_marks() {
    let mut rng = Noise::new(37);
    let mut project = project((0..10).map(|k| (k, mark(k, Point::default()))));
    project.objects.push(TrackedObject::new("Cart"));
    for (frame, mark) in clicked(&[0, 8, 16], ROUGH, &mut rng) {
        project.put(1, frame, mark);
    }
    let noted = |object: &TrackedObject| {
        let analysis = project.analyse(object).unwrap();
        let assumes = analysis.rows.iter().all(|row| row.assumed == Some(CLICK));
        let noted = analysis.notes.iter().any(|note| note == NOTE);
        assert_eq!(assumes, noted);
        noted
    };
    assert_eq!(
        project.objects.iter().map(noted).collect::<Vec<_>>(),
        [false, true]
    );
}

/// Nothing judges how far apart two clicks were, so the note has to say what is assumed.
#[test]
fn clicking_again_says_what_places_assume() {
    let mut rng = Noise::new(38);
    let runs = [followed(0..10, 0, &mut rng), followed(20..30, 1, &mut rng)];
    let analysis = analyse(&project(runs.concat()));
    let note = "The object was clicked again once. Positions can jump there, and assume an error \
                of 0.8 px for each click. Speeds, accelerations and the shape of a curve leave that \
                jump out. The place that a curve starts from can still have the error of a click.";
    assert!(
        analysis.notes.iter().any(|n| n == note),
        "{:?}",
        analysis.notes
    );
    // The first is zero itself. Its own error is in every other place.
    let zero = analysis.rows[0].state.position.x.sigma;
    assert!(zero > 0.0);
    let whole = |row: &Row| analysis.value(row, Quantity::X).unwrap().sigma.powi(2);
    let scatter = |row: &Row| row.state.position.x.sigma.powi(2) + zero.powi(2);
    // Followed places are allowed to be off with their neighbours, which their scatter does
    // not show. That is the same for all of them. The number is from 200,000 made-up sets of
    // five errors that each keep 0.85 of the one before.
    let hidden = whole(&analysis.rows[1]) / scatter(&analysis.rows[1]);
    assert!((hidden.sqrt() - 3.005).abs() < 0.01, "{hidden}");
    for row in &analysis.rows[1..] {
        let clicks = whole(row) - hidden * scatter(row);
        // That of the first click, which places are measured from, and that of the second.
        let expected = if row.frame < 20 {
            0.0
        } else {
            2.0 * CLICK * CLICK
        };
        assert!((clicks - expected).abs() < 1e-9, "{row:?}");
        // The column is about places put one by one.
        assert_eq!(row.assumed, None);
    }
}

/// Each row says what it assumes, whether or not there is a note.
#[test]
fn a_row_says_what_it_takes_on_trust() {
    let mut rng = Noise::new(34);
    let assumed = |marks: Vec<(usize, Mark)>| -> Vec<Option<f64>> {
        let rows = analyse(&project(marks)).rows;
        rows.iter().map(|row| row.assumed).collect()
    };
    let tracked = followed(0..6, 0, &mut rng);
    assert_eq!(assumed(tracked.clone()), [None; 6]);
    let corrected = [tracked, clicked(&[8], ROUGH, &mut rng)].concat();
    assert_eq!(assumed(corrected)[5..], [None, Some(CLICK)]);
    assert_eq!(
        assumed(clicked(&[0, 8, 16, 24], ROUGH, &mut rng)),
        [Some(CLICK); 4]
    );
    assert_eq!(
        assumed(clicked(&[0, 8, 16, 24, 32], ROUGH, &mut rng)),
        [None; 5]
    );
}

#[test]
fn the_note_gives_the_error_that_is_used() {
    let noted = |errors: [f64; 3]| {
        // Better than a click can be is what older files say of every place put by hand.
        let least = errors.map(|error| error.max(CLICK));
        let marks = [0, 10, 20].into_iter().zip(errors).map(|(frame, error)| {
            let cov = Cov2::round(error);
            let mark = mark(frame, Point::default());
            (frame, Mark { cov, ..mark })
        });
        let analysis = analyse(&project(marks));
        for (row, error) in analysis.rows.iter().zip(least) {
            assert!((row.state.position.x.sigma - error).abs() < 1e-9);
        }
        analysis.notes
    };
    for (errors, text) in [
        ([1.25; 3], "1.25"),
        ([0.5, 1.25, 0.5], "up to 1.25"),
        ([0.5; 3], "0.8"),
    ] {
        let notes = noted(errors);
        assert!(notes.contains(&NOTE.replace("0.8", text)), "{notes:?}");
    }
}

/// Someone told that three places give a speed should not then be told five.
#[test]
fn the_two_notes_about_marks_agree() {
    let mut rng = Noise::new(35);
    let notes = analyse(&project(clicked(&[0, 8], ROUGH, &mut rng))).notes;
    let speed = notes.iter().find(|note| note.contains("no speed")).unwrap();
    assert!(
        speed.contains("3 placed by hand, though it takes 5"),
        "{speed}"
    );
    assert!(notes.iter().any(|note| note == NOTE), "{notes:?}");
}

/// The separate errors have to make up the ± that is shown.
fn assert_errors_add_up(project: &Project) {
    let analysis = analyse(project);
    let shared = analysis.shared_errors().unwrap();
    for (k, row) in analysis.rows.iter().enumerate() {
        let own = analysis.own_error(row);
        for (axis, quantity) in [Quantity::X, Quantity::Y, Quantity::Vx, Quantity::Vy]
            .into_iter()
            .enumerate()
        {
            let all = shared.iter().map(|shifts| shifts[k]).chain([own]);
            let sum = all.map(|shift| shift.0[axis].powi(2)).sum::<f64>().sqrt();
            let shown = analysis.value(row, quantity).unwrap().sigma;
            assert!(
                (sum - shown).abs() <= 1e-9 * shown,
                "{quantity:?} in frame {}: {sum} and {shown}",
                row.frame
            );
        }
    }
}

#[test]
fn separate_errors_make_up_the_whole() {
    let mut rng = Noise::new(35);
    let mut marks = followed(3..20, 1, &mut rng);
    marks.extend(followed(20..40, 2, &mut rng));
    marks.extend(clicked(&[45, 50, 55, 60, 65], CLICK, &mut rng));
    let mut project = project(marks);
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(20.0, 100.0),
        b: Point::new(20.0, 300.0),
        length: 2.0,
    });
    assert_errors_add_up(&project);
    // From a point that the user chose, and from a mark that is left out.
    let mut chosen = project.clone();
    chosen.calibration.origin = Some(Point::new(5.0, 9.0));
    assert_errors_add_up(&chosen);
    project.objects[0].left_out = [3].into();
    assert_errors_add_up(&project);
    let by_hand = self::project(clicked(&[0, 8, 16, 24, 32], CLICK, &mut rng));
    assert_errors_add_up(&by_hand);
}
