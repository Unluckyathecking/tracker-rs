//! A scale from marks along a ruler, seen by a made-up camera with a real lens.

use std::f64::consts::TAU;
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::calibration::{Calibration, CalibrationError, Scale};
use tracker_core::fit::Model;
use tracker_core::geom::{Measured, Point};
use tracker_core::measure::known::{Known, KnownError, from_two_points};
use tracker_core::measure::{Place, Ruler};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const MIDDLE: Point = Point::new(960.0, 540.0);
/// Pixels for each metre where the camera looks, 2 metres away.
const METRE: f64 = 740.0;
const FALL: FitChoice = FitChoice {
    axis: Axis::Y,
    model: Model::Parabola,
    between: None,
};

/// The lens is not the formula that the program fits: two terms, which make things
/// look smaller by the share `drop` a third of the way out.
#[derive(Clone, Copy, Default)]
struct Camera {
    drop: f64,
    /// Degrees that the camera looks up.
    up: f64,
}

impl Camera {
    fn see(self, x: f64, y: f64) -> Point {
        let (sin, cos) = self.up.to_radians().sin_cos();
        let (up, near) = (y * cos, y * sin);
        let flat = Point::new(x, -up) * (2.0 * METRE / (2.0 - near));
        let half = 1920f64.hypot(1080.0) / 2.0;
        let (r2, third) = ((flat.length() / half).powi(2), (373.0 / half).powi(2));
        let k = -self.drop / (3.0 * third - 2.5 * third * third);
        MIDDLE + flat * (1.0 + k * r2 - 0.5 * k * r2 * r2)
    }

    /// Marks at every tenth of a metre up the middle.
    fn marks(self, count: usize) -> Vec<Point> {
        self.marks_every(0.1, count)
    }

    fn marks_every(self, spacing: f64, count: usize) -> Vec<Point> {
        let half = (count - 1) as f64 / 2.0;
        (0..count)
            .map(|i| self.see(0.0, spacing * (i as f64 - half)))
            .collect()
    }
}

/// The same places clicked by hand.
fn shaken(places: &[Point], rng: &mut Noise) -> Vec<Point> {
    let mut click = |p: &Point| *p + Point::new(rng.gaussian(), rng.gaussian()) * 0.5;
    places.iter().map(&mut click).collect()
}

/// A ball that falls 0.8 m in one second, so its acceleration is -1.6 m/s².
fn project(camera: Camera) -> Project {
    moving(|time| camera.see(0.0, 0.4 - 0.8 * time * time))
}

/// One second of a ball that is seen in these places.
fn moving(place: impl Fn(f64) -> Point) -> Project {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 1920,
        height: 1080,
        frames: 31,
        rate: 30.0,
    };
    let mut project = Project::new(clip);
    project.objects.push(TrackedObject::new("Ball"));
    for frame in 0..31 {
        let time = frame as f64 / 30.0;
        let at = place(time);
        project.put(0, frame, Mark::by_hand(time, at, 9.0));
    }
    project
}

fn marked(camera: Camera, marks: &[Point]) -> Project {
    let mut project = project(camera);
    project.calibration = project
        .calibration
        .with_marks(marks, 0.1)
        .unwrap()
        .calibration;
    project
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

fn acceleration(project: &Project) -> Measured {
    analyse(project).fit(FALL).unwrap().parameters[2]
}

/// The same scale from the first and last marks alone.
fn plain(project: &Project) -> Project {
    let mut plain = project.clone();
    plain.calibration.marks_between.clear();
    plain
}

#[test]
fn marks_undo_a_bent_lens_and_say_so() {
    let bent = Camera {
        drop: 0.08,
        up: 0.0,
    };
    let marked = marked(bent, &bent.marks(8));
    let (with, without) = (acceleration(&marked), acceleration(&plain(&marked)));
    assert!((without.value / -1.6 - 1.0).abs() > 0.01, "{without:?}");
    assert!((with.value / -1.6 - 1.0).abs() < 0.003, "{with:?}");
    let notes = analyse(&marked).notes.join("\n");
    assert!(
        notes.contains("unevenly") && notes.contains("check those two") && notes.contains("zoom"),
        "{notes}"
    );
    assert_eq!(
        marked.calibration.about_marks().map(|n| notes.contains(&n)),
        Some(true)
    );

    let square = Camera::default();
    let even = self::marked(square, &square.marks(8));
    assert_eq!(even.calibration.about_marks(), None);
    assert!((acceleration(&even).value / -1.6 - 1.0).abs() < 1e-6);
}

#[test]
fn a_swing_keeps_its_period_and_phase() {
    let bent = Camera {
        drop: 0.08,
        up: 0.0,
    };
    // Its phase is zero, which could as well be a whole turn.
    let mut swing = moving(|time| bent.see(0.2 * (TAU * time / 0.8).sin(), -0.1));
    swing.calibration = swing
        .calibration
        .with_marks(&bent.marks(8), 0.1)
        .unwrap()
        .calibration;
    let choice = FitChoice {
        axis: Axis::X,
        model: Model::Sine,
        between: None,
    };
    let [with, without] =
        [&swing, &plain(&swing)].map(|p| analyse(p).fit(choice).unwrap().parameters);
    println!("{with:?} {without:?}");
    let [_, size, phase, period] = with[..] else {
        panic!()
    };
    assert!((size.value / 0.2 - 1.0).abs() < 1.96 * size.sigma / 0.2);
    assert!(size.sigma / size.value < 0.05);
    assert!((period.value - 0.8).abs() < 0.001);
    // A length cannot change either of these by much.
    for (marked, plain) in [(phase, without[2]), (period, without[3])] {
        assert!(marked.sigma < 1.5 * plain.sigma, "{marked:?} {plain:?}");
    }
}

/// Every click on the ruler is made again in each run.
#[test]
fn the_uncertainty_holds_the_truth_and_is_shared() {
    const RUNS: u32 = 300;
    for (name, camera, count) in [
        ("a perfect lens", Camera::default(), 8),
        (
            "a bent lens",
            Camera {
                drop: 0.08,
                up: 0.0,
            },
            8,
        ),
        (
            "a bent lens and 5 marks",
            Camera {
                drop: 0.08,
                up: 0.0,
            },
            5,
        ),
        (
            "a tilted camera",
            Camera {
                drop: 0.04,
                up: 2.0,
            },
            8,
        ),
    ] {
        let mut rng = Noise::new(77);
        let (mut inside, mut read) = ([0u32; 2], 0);
        for _ in 0..RUNS {
            let spacing = 0.7 / (count - 1) as f64;
            let clicks = shaken(&camera.marks_every(spacing, count), &mut rng);
            let start = project(camera);
            let Ok(found) = start.calibration.with_marks(&clicks, spacing) else {
                continue;
            };
            let project = Project {
                calibration: found.calibration,
                ..start
            };
            read += 1;
            // The table counts from the first mark, which is where the ball starts.
            let analysis = analyse(&project);
            let last = analysis.rows.last().unwrap();
            let fallen = analysis.value(last, Quantity::Y).unwrap();
            let own = last.state.position.y.sigma;
            let fallen = Measured::new(fallen.value, (fallen.sigma.powi(2) - own * own).sqrt());
            for (k, (found, truth)) in [(acceleration(&project), -1.6), (fallen, -0.8)]
                .into_iter()
                .enumerate()
            {
                inside[k] += u32::from((found.value - truth).abs() < 1.96 * found.sigma);
            }
        }
        println!("{name}: {inside:?} of {read}");
        assert!(read > RUNS * 95 / 100, "{name}: {read}");
        assert!(
            inside.iter().all(|n| *n > read * 92 / 100),
            "{name}: {inside:?}"
        );
    }
}

#[test]
fn few_marks_give_the_plain_line_and_ask_for_more() {
    let bent = Camera {
        drop: 0.08,
        up: 0.0,
    };
    for (count, more) in [(3, "Two more marks are"), (4, "One more mark is")] {
        let marked = marked(bent, &bent.marks(count));
        assert_eq!(acceleration(&marked), acceleration(&plain(&marked)));
        let about = marked.calibration.about_marks().unwrap();
        assert!(about.contains(more), "{about}");
    }
    let five = marked(Camera::default(), &Camera::default().marks_every(0.1, 5));
    let about = five.calibration.about_marks().unwrap();
    assert!(about.starts_with("With only five marks"), "{about}");
    let two = marked(bent, &bent.marks(2));
    assert!(two.calibration.marks_between.is_empty());
    assert_eq!(two.calibration.about_marks(), None);
}

/// So few pixels can seem to bend by any amount, which is nobody's mistake.
#[test]
fn good_clicks_on_a_short_ruler_are_not_blamed() {
    let bent = Camera {
        drop: 0.08,
        up: 0.0,
    };
    let mut rng = Noise::new(78);
    for spacing in [0.05, 0.1] {
        let marks = bent.marks_every(spacing, 5);
        let tries = (0..300).map(|_| shaken(&marks, &mut rng));
        let refused = tries.filter(|clicks| {
            let found = Calibration::pixels(1920, 1080).with_marks(clicks, spacing);
            found.is_err()
        });
        let refused = refused.count();
        assert!(refused <= 6, "{spacing}: {refused}");
    }
}

#[test]
fn marks_that_cannot_be_right_are_refused() {
    let camera = Camera {
        drop: 0.08,
        up: 0.0,
    };
    let set = |marks: &[Point]| {
        let found = Calibration::pixels(1920, 1080).with_marks(marks, 0.1);
        found.map(|_| ()).unwrap_err()
    };
    let good = camera.marks(8);
    for missed in 1..7 {
        let mut marks = good.clone();
        marks.remove(missed);
        assert_eq!(set(&marks), CalibrationError::UnevenMarks, "{missed}");
    }
    let mut swapped = good.clone();
    swapped.swap(3, 4);
    assert_eq!(set(&swapped), CalibrationError::UnevenMarks);
    for by in [Point::new(0.0, 12.0), Point::new(12.0, 0.0)] {
        let mut slipped = good.clone();
        slipped[3] = slipped[3] + by;
        assert_eq!(set(&slipped), CalibrationError::StrayMark, "{by:?}");
    }
    assert_eq!(set(&good[..1]), CalibrationError::NoLine);
    assert_eq!(set(&[good[0]; 6]), CalibrationError::NoLine);
    assert_eq!(set(&good.repeat(30)), CalibrationError::TooManyMarks);
    let far = Calibration::pixels(1920, 1080).with_marks(&good, f64::NAN);
    assert_eq!(far.unwrap_err(), CalibrationError::BadLength);
}

#[test]
fn an_end_that_is_moved_away_is_refused_and_not_ignored() {
    let camera = Camera::default();
    let mut project = marked(camera, &camera.marks(8));
    let Some(Scale::Line { a, b, length }) = project.calibration.scale else {
        panic!()
    };
    let b = b + Point::new(0.0, -200.0);
    project.calibration.scale = Some(Scale::Line { a, b, length });
    let refused = project.analyse(&project.objects[0]).unwrap_err();
    assert_eq!(refused, CalibrationError::UnevenMarks);
    // It can still be saved, and put right later.
    assert!(Project::from_bytes(&project.to_bytes().unwrap()).unwrap() == project);
    project.calibration.scale = None;
    let refused = project.analyse(&project.objects[0]).unwrap_err();
    assert_eq!(refused, CalibrationError::LooseMarks);
}

/// Five points along the top of a door, bent by the lens.
fn edge(camera: Camera) -> Vec<Point> {
    (-2..=2)
        .map(|i| camera.see(0.5 * f64::from(i), 0.5))
        .collect()
}

#[test]
fn marks_and_a_straight_edge_replace_each_other() {
    let bent = Camera {
        drop: 0.08,
        up: 0.0,
    };
    let bare = Calibration::pixels(1920, 1080);
    let edged = bare.with_straight_edge(&edge(bent)).unwrap();
    assert_eq!(edged.note, None);
    let edged = edged.calibration;
    assert!(edged.lens.bulge != 0.0);

    let by_marks = edged.with_marks(&bent.marks(8), 0.1).unwrap();
    assert!(by_marks.note.unwrap().contains("no longer used"));
    assert_eq!(
        by_marks.calibration,
        bare.with_marks(&bent.marks(8), 0.1).unwrap().calibration
    );

    let back = by_marks
        .calibration
        .with_straight_edge(&edge(bent))
        .unwrap();
    assert!(back.note.unwrap().contains("were removed"));
    assert!(back.calibration.marks_between.is_empty());
    assert_eq!(back.calibration.lens, edged.lens);

    // Too few to correct the lens, so the edge has to stay.
    let few = edged.with_marks(&bent.marks(4), 0.1).unwrap();
    assert!(few.note.unwrap().contains("still corrects"));
    assert!(few.calibration.lens == edged.lens && few.calibration.marks_between.is_empty());
}

#[test]
fn known_points_do_not_throw_marks_away() {
    let marked = marked(Camera::default(), &Camera::default().marks(8));
    let known = |x: f64| Known {
        pixel: Point::new(100.0 + 500.0 * x, 300.0),
        world: Point::new(x, 0.0),
    };
    let found = from_two_points(&marked.calibration, known(0.0), known(1.0));
    assert_eq!(found.unwrap_err(), KnownError::MarksInUse);
}

/// From half a swing in the clip to a few.
#[test]
fn a_period_is_right_however_little_of_the_swing_is_seen() {
    let bent = Camera {
        drop: 0.08,
        up: 1.0,
    };
    for period in [1.9, 1.1, 0.95, 0.45] {
        for phase in [0.0, 1.0, 2.5] {
            let turn = |time: f64| TAU * time / period + phase;
            let mut swing = moving(|time| bent.see(0.25 * turn(time).sin(), -0.1));
            let found = swing.calibration.with_marks(&bent.marks(8), 0.1).unwrap();
            swing.calibration = found.calibration;
            let choice = FitChoice {
                axis: Axis::X,
                model: Model::Sine,
                between: None,
            };
            let found = analyse(&swing).fit(choice).unwrap().parameters[3];
            println!("{period} {phase}: {found:?}");
            assert!((found.value - period).abs() < 1.96 * found.sigma, "{phase}");
            assert!(found.sigma < 0.05 * period, "{period} {phase}: {found:?}");
        }
    }
}

/// The marks on the ruler move the zero too, so nothing is uncertain there, and next to it
/// only the clicks are.
#[test]
fn the_zero_and_the_clicks_count_once() {
    let square = Camera::default();
    for run in [None, Some(0)] {
        let mut with = marked(square, &square.marks(8));
        for mark in with.objects[0].marks.values_mut() {
            mark.run = run;
        }
        let [with, without] = [&with, &plain(&with)].map(analyse);
        let error = |a: &Analysis, k: usize| a.value(&a.rows[k], Quantity::Y).unwrap().sigma;
        assert_eq!(error(&with, 0), 0.0);
        assert!((error(&with, 1) / error(&without, 1) - 1.0).abs() < 0.01);
        assert!(error(&with, 30) > error(&with, 1));
    }
}

#[test]
fn what_marks_cover_is_said_and_what_they_do_not() {
    let square = Camera::default();
    let swing = FitChoice {
        model: Model::Sine,
        ..FALL
    };
    let settled = analyse(&marked(square, &square.marks(8)));
    let not_covered = "The uncertainty does not cover a scale nearer to the camera or further away \
                       than the object.";
    assert_eq!(settled.not_covered, not_covered);
    for about in [settled.about_uncertainties(), settled.about_fit(swing)] {
        assert!(about.contains("placing the marks on the ruler"), "{about}");
        assert!(about.contains(not_covered) && !about.contains("cannot change"));
    }
    // Four do not settle a correction.
    let few = analyse(&marked(square, &square.marks(4)));
    assert!(few.not_covered.contains("lens"));
    assert!(few.about_uncertainties().contains("placing the scale"));
}

/// The error differs over the picture, so tools that take one number must get none.
#[test]
fn there_is_no_one_error_for_a_scale_from_marks() {
    let square = Camera::default();
    let with = |count| marked(square, &square.marks(count));
    assert_eq!(with(8).calibration.scale_uncertainty(), None);
    assert_eq!(analyse(&with(8)).scale_error, f64::INFINITY);
    // The plain line has one, also when it is only fallen back on.
    assert!(with(4).calibration.scale_uncertainty().unwrap() < 0.01);
}

#[test]
fn a_damaged_list_of_marks_is_refused() {
    let camera = Camera {
        drop: 0.08,
        up: 0.0,
    };
    let marked = marked(camera, &camera.marks(8));
    let bytes = marked.to_bytes().unwrap();
    assert!(Project::from_bytes(&bytes).unwrap() == marked);
    let file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let with = |marks: serde_json::Value| {
        let mut file = file.clone();
        file["calibration"]["marks_between"] = marks;
        Project::from_bytes(file.to_string().as_bytes())
    };
    let good = file["calibration"]["marks_between"].clone();
    let far = serde_json::json!({"x": 1e9, "y": 0.0});
    for bad in [
        serde_json::json!(null),
        serde_json::json!("marks"),
        serde_json::json!([{"x": 1.0}]),
        serde_json::json!([far]),
        serde_json::Value::Array(vec![good[0].clone(); 199]),
    ] {
        assert!(with(bad.clone()).is_err(), "{bad}");
    }
    // One lost from the list, and two the wrong way round.
    let (mut lost, mut swapped) = (good.clone(), good.clone());
    lost.as_array_mut().unwrap().remove(2);
    swapped.as_array_mut().unwrap().swap(2, 3);
    for bad in [lost, swapped] {
        let opened = with(bad).unwrap();
        let refused = opened.analyse(&opened.objects[0]).unwrap_err();
        assert_eq!(refused, CalibrationError::UnevenMarks);
    }
    // The first and last marks in the same place.
    let mut closed = file.clone();
    let line = &mut closed["calibration"]["scale"]["Line"];
    line["b"] = line["a"].clone();
    let opened = Project::from_bytes(closed.to_string().as_bytes()).unwrap();
    let refused = opened.analyse(&opened.objects[0]).unwrap_err();
    assert_eq!(refused, CalibrationError::NoLine);
    // Both corrections at once, and marks without their line.
    for (name, value) in [
        (
            "lens",
            serde_json::json!({"centre": {"x": 960.0, "y": 540.0}, "half_diagonal": 1101.0, "bulge": 0.1}),
        ),
        ("scale", serde_json::Value::Null),
    ] {
        let mut file = file.clone();
        file["calibration"][name] = value;
        assert!(
            Project::from_bytes(file.to_string().as_bytes()).is_err(),
            "{name}"
        );
    }
    // A plain line is written as it always was.
    let text = String::from_utf8(plain(&marked).to_bytes().unwrap()).unwrap();
    assert!(!text.contains("marks_between"));
}

#[test]
fn motion_far_beyond_the_marks_is_pointed_out() {
    let camera = Camera::default();
    let near = marked(camera, &camera.marks(9));
    let warns = |project: &Project| analyse(project).notes.iter().any(|n| n.contains("further"));
    assert!(!warns(&near));
    // The ball goes out to 0.4 m, and these reach 0.25 m.
    assert!(warns(&marked(camera, &camera.marks(6))));
}

#[test]
fn motion_far_inside_the_marks_is_pointed_out() {
    let camera = Camera::default();
    let along = |x: f64| -> Vec<Point> {
        let mark = |i: i32| camera.see(x, 0.1 * f64::from(i - 4));
        (0..9).map(mark).collect()
    };
    let warns = |marks: &[Point]| {
        let notes = analyse(&marked(camera, marks)).notes;
        notes
            .iter()
            .any(|n| n.contains("nearer to the middle") && n.contains("beside the motion"))
    };
    // The ball falls through the middle. One ruler is beside it, one near the edge.
    assert!(!warns(&along(0.1)));
    assert!(warns(&along(0.75)));
}

/// Marks, then lengths of tapes between two places with their uncertainty as a share,
/// worked out apart from this program by the script that the method was tried out with.
type Golden = ([(f64, f64); 8], [([f64; 4], f64, f64); 4]);
const GOLDEN: [Golden; 2] = [
    (
        [
            (961.2, 798.6),
            (960.1, 727.7),
            (959.6, 654.6),
            (960.4, 580.0),
            (959.9, 500.9),
            (960.3, 425.6),
            (959.5, 353.3),
            (960.8, 281.3),
        ],
        [
            ([960.0, 800.0, 955.0, 300.0], 0.6758202709, 0.0045359811),
            ([800.0, 500.0, 1100.0, 520.0], 0.3971844411, 0.0059328522),
            ([1300.0, 700.0, 1250.0, 300.0], 0.5712934315, 0.0249942480),
            ([400.0, 650.0, 420.0, 750.0], 0.1645345175, 0.0682944082),
        ],
    ),
    (
        [
            (627.7, 910.3),
            (649.8, 806.6),
            (670.8, 705.6),
            (688.4, 607.4),
            (707.0, 514.0),
            (723.5, 418.5),
            (738.7, 327.9),
            (755.0, 233.4),
        ],
        [
            ([960.0, 800.0, 955.0, 300.0], 0.5202379991, 0.0331883775),
            ([800.0, 500.0, 1100.0, 520.0], 0.3152300331, 0.0404662281),
            ([1300.0, 700.0, 1250.0, 300.0], 0.4161561752, 0.0429335953),
            ([400.0, 650.0, 420.0, 750.0], 0.1008948126, 0.0336780611),
        ],
    ),
];

#[test]
fn a_tape_agrees_with_the_method_as_tried_out() {
    for (marks, tapes) in GOLDEN {
        let marks = marks.map(|(x, y)| Point::new(x, y));
        let ruler = Ruler::new(&marked(Camera::default(), &marks)).unwrap();
        for ([a, b, c, d], length, share) in tapes {
            let ends = [Point::new(a, b), Point::new(c, d)].map(Place::click);
            let found = ruler.tape(ends[0], ends[1]).unwrap().length;
            println!("{found:?} {length} {share}");
            assert!((found.value / length - 1.0).abs() < 1e-6);
            assert!((found.scale / found.value / share - 1.0).abs() < 0.01);
        }
    }
}

fn swing(camera: Camera, frames: usize, clicks: &[Point], noise: f64, rng: &mut Noise, place: impl Fn(f64) -> (f64, f64)) -> Project {
    let clip = Clip { name: "a.mp4".into(), width: 1920, height: 1080, frames, rate: 30.0 };
    let mut project = Project::new(clip);
    project.objects.push(TrackedObject::new("Ball"));
    for frame in 0..frames {
        let time = frame as f64 / 30.0;
        let (x, y) = place(time);
        let at = camera.see(x, y) + Point::new(rng.gaussian(), rng.gaussian()) * noise;
        let mut mark = Mark::by_hand(time, at, 9.0);
        mark.cov = tracker_core::geom::Cov2::round(noise.max(0.02));
        mark.run = Some(0);
        project.put(0, frame, mark);
    }
    if let Ok(found) = project.calibration.with_marks(clicks, 0.1) {
        project.calibration = found.calibration;
    }
    project
}

#[test]
#[ignore]
fn lab_agree() {
    let mut rng = Noise::new(4242);
    for (model, label) in [(Model::Sine, "sine"), (Model::DampedSine, "damped"), (Model::Parabola, "parabola"), (Model::Line, "line"), (Model::Exponential, "exponential")] {
      for turns in [0.5, 0.75, 0.95, 1.05, 1.5, 3.0, 8.0] {
        if !matches!(model, Model::Sine | Model::DampedSine) && turns > 0.5 { continue; }
        let (mut worst_sigma, mut worst_value, mut held, mut n, mut odd, mut failed) = (0.0f64, 0.0f64, 0, 0, 0, 0);
        let mut worst_plain = 0.0f64;
        for scene in 0..40 {
            let camera = Camera { drop: 0.02 * (scene % 5) as f64, up: (scene % 3) as f64 };
            let clicks = shaken(&camera.marks(8), &mut rng);
            let frames = 60;
            let period = 2.0 / turns;
            let phase = TAU * rng.uniform();
            let project = swing(camera, frames, &clicks, 0.1, &mut rng, |t| match model {
                Model::Sine => (0.25 * (TAU * t / period + phase).sin(), -0.1),
                Model::DampedSine => (0.25 * (-0.3 * t).exp() * (TAU * t / period + phase).sin(), -0.1),
                Model::Parabola => (-0.3 + 0.1 * t + 0.1 * t * t, -0.1),
                Model::Line => (-0.3 + 0.3 * t, -0.1),
                Model::Exponential => (0.3 - 0.5 * (-1.5 * t).exp(), -0.1),
            });
            if project.calibration.scale_uncertainty().is_some() { failed += 1; continue; }
            let choice = FitChoice { axis: Axis::X, model, between: None };
            let analysis = analyse(&project);
            let near = analysis.fit(choice);
            tracker_core::analysis::LAB.store(true, std::sync::atomic::Ordering::Relaxed);
            let fresh = analysis.fit(choice);
            tracker_core::analysis::LAB.store(false, std::sync::atomic::Ordering::Relaxed);
            let (Ok(near), Ok(fresh)) = (near, fresh) else { odd += 1; println!("ODD {label} {turns} {scene} no fit"); continue };
            n += 1;
            for (k, (a, b)) in near.parameters.iter().zip(&fresh.parameters).enumerate() {
                worst_value = worst_value.max((a.value - b.value).abs());
                let apart = (a.sigma / b.sigma - 1.0).abs();
                if apart > 1e-3 { odd += 1; println!("ODD {label} {turns} {scene} parameter {k}: near {a:?} fresh {b:?}"); }
                else { worst_sigma = worst_sigma.max(apart); }
            }
            let alone = analyse(&plain(&project)).fit(choice).unwrap();
            if matches!(model, Model::Sine | Model::DampedSine) {
                let found = near.parameters[3];
                held += u32::from((found.value - period).abs() < 1.96 * found.sigma);
                worst_plain = worst_plain.max((alone.parameters[3].value / found.value - 1.0).abs());
            }
        }
        println!("AGREE {label} turns {turns}: {n} fits, {failed} no marks, value apart {worst_value:e}, +- apart {worst_sigma:e}, over 1e-3: {odd}, period inside {held}, correction moves the period by up to {worst_plain:.4}");
      }
    }
}

#[test]
#[ignore]
fn lab_time() {
    let camera = Camera { drop: 0.04, up: 1.0 };
    let mut rng = Noise::new(5);
    let clicks = camera.marks(8);
    for frames in [300, 3000, 10_000, 20_000, 500_000] {
        let project = swing(camera, frames, &clicks, 0.1, &mut rng, |t| (0.25 * (TAU * t / 1.7).sin(), -0.1));
        for (name, project) in [("marks", project.clone()), ("plain", plain(&project))] {
            let start = std::time::Instant::now();
            let analysis = analyse(&project);
            println!("TIME {frames} {name} analysis {:.4} s", start.elapsed().as_secs_f64());
            for model in Model::ALL {
                let choice = FitChoice { axis: Axis::X, model, between: None };
                let start = std::time::Instant::now();
                let found = analysis.fit(choice).map(|f| f.parameters.last().copied());
                println!("TIME {frames} {name} {} {:.4} s {found:?}", model.name(), start.elapsed().as_secs_f64());
            }
            let start = std::time::Instant::now();
            let size = analysis.csv().len();
            println!("TIME {frames} {name} csv {:.4} s {size} bytes", start.elapsed().as_secs_f64());
        }
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        println!("TIME {frames} memory {}", status.lines().find(|l| l.starts_with("VmHWM")).unwrap());
    }
}
