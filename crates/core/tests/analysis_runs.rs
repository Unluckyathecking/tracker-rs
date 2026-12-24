//! Whether the stated uncertainties hold when an object is clicked again.

use std::collections::BTreeMap;
use tracker_core::analysis::{Analysis, Quantity, Row};
use tracker_core::calibration::Scale;
use tracker_core::fit::{Datum, Model, fit_runs};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::project::{Axis, Clip, ClipRange, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RATE: f64 = 60.0;
const CLICK: f64 = 0.5;
/// Scatter of each tracked point, and what the tracker says it is.
const SCATTER: f64 = 0.05;
const STATED: f64 = 0.02;
/// Pixels a second each second, downwards.
const G: f64 = 2550.0;

const HEIGHT: FitChoice = FitChoice {
    axis: Axis::Y,
    model: Model::Parabola,
    between: None,
};

fn time(frame: usize) -> f64 {
    frame as f64 / RATE
}

/// Right of and above the bottom left corner, in pixels.
fn place(t: f64) -> Point {
    Point::new(80.0 + 416.0 * t, 80.0 + 1275.0 * t - G * t * t / 2.0)
}

fn error(rng: &mut Noise, sigma: f64) -> Point {
    Point::new(rng.gaussian(), rng.gaussian()) * sigma
}

fn mark(frame: usize, off: Point, sigma: f64, run: Option<u32>) -> (usize, Mark) {
    let p = place(time(frame));
    let pixel = Point::new(p.x, 480.0 - p.y) + off;
    let mark = Mark {
        cov: Cov2::round(sigma),
        run,
        ..Mark::by_hand(time(frame), pixel, 14.0)
    };
    (frame, mark)
}

/// Tracking from one click. The clicked place is no better than those that follow, though
/// tracking gives it no error.
fn follow(frames: std::ops::Range<usize>, run: u32, rng: &mut Noise) -> Vec<(usize, Mark)> {
    let click = error(rng, CLICK);
    let first = frames.start;
    let marks = frames.map(|frame| {
        let stated = if frame == first { 0.0 } else { STATED };
        mark(frame, click + error(rng, SCATTER), stated, Some(run))
    });
    marks.collect()
}

fn project(marks: impl IntoIterator<Item = (usize, Mark)>) -> Project {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 100,
        rate: RATE,
    };
    let mut project = Project::new(clip);
    // The bottom left corner, which `place` counts from.
    project.calibration.origin = Some(Point::new(0.0, 480.0));
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, mark) in marks {
        project.put(0, frame, mark);
    }
    project
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

/// Counts how often 95 % intervals hold the truth.
#[derive(Default)]
struct Coverage {
    inside: u32,
    total: u32,
}

impl Coverage {
    fn add(&mut self, found: Measured, truth: f64) {
        self.inside += u32::from((found.value - truth).abs() < 1.96 * found.sigma);
        self.total += 1;
    }

    fn share(&self, name: &str) -> f64 {
        let share = f64::from(self.inside) / f64::from(self.total);
        println!("PASSMARK coverage of {name}: {:.1} %", 100.0 * share);
        share
    }

    fn check(&self, name: &str) {
        let share = self.share(name);
        assert!((0.92..=0.98).contains(&share), "{name}: {share}");
    }
}

#[test]
fn g_is_right_after_carrying_on_from_a_second_click() {
    let mut rng = Noise::new(21);
    let (mut held, mut mistaken) = (Coverage::default(), Coverage::default());
    for _ in 0..1000 {
        let first = follow(0..50, 0, &mut rng);
        let second = follow(50..60, 1, &mut rng);
        let marks: Vec<(usize, Mark)> = [first, second].concat();
        held.add(
            analyse(&project(marks.clone()))
                .fit(HEIGHT)
                .unwrap()
                .parameters[2],
            -G,
        );
        // What happens if the second click is taken for part of the first run.
        let as_one = marks.into_iter().map(|(frame, mark)| {
            let run = Some(0);
            (frame, Mark { run, ..mark })
        });
        mistaken.add(
            analyse(&project(as_one)).fit(HEIGHT).unwrap().parameters[2],
            -G,
        );
    }
    held.check("g across two runs");
    // Otherwise this test would prove nothing.
    assert!(mistaken.share("g if they were one run") < 0.3);
}

#[test]
fn every_kind_of_run_gives_honest_speeds_accelerations_and_places() {
    let mut rng = Noise::new(22);
    // Speed and acceleration by run, then places.
    let names = ["long", "short", "last"];
    let mut slopes: [[Coverage; 2]; 3] = Default::default();
    let mut places: [Coverage; 3] = Default::default();
    for _ in 0..1500 {
        let first = follow(0..30, 0, &mut rng);
        let second = follow(30..34, 1, &mut rng);
        let third = follow(36..56, 2, &mut rng);
        let analysis = analyse(&project([first, second, third].concat()));
        for row in &analysis.rows {
            let run = row.run.unwrap() as usize;
            let t = time(row.frame);
            let get = |q| analysis.value(row, q).unwrap();
            slopes[run][0].add(get(Quantity::Vy), 1275.0 - G * t);
            slopes[run][1].add(get(Quantity::Ay), -G);
        }
        // One place from each.
        for (k, frame) in [20, 32, 45].into_iter().enumerate() {
            let row = analysis.rows.iter().find(|r| r.frame == frame).unwrap();
            let truth = place(time(frame)).x;
            places[k].add(analysis.value(row, Quantity::X).unwrap(), truth);
        }
    }
    for k in 0..3 {
        slopes[k][0].check(&format!("speed in the {} run", names[k]));
        slopes[k][1].check(&format!("acceleration in the {} run", names[k]));
        places[k].check(&format!("place in the {} run", names[k]));
    }
}

/// `marks`, moved down by some pixels.
fn moved(marks: Vec<(usize, Mark)>, by: f64) -> Vec<(usize, Mark)> {
    let shift = |(frame, mark): (usize, Mark)| {
        let pixel = mark.pixel + Point::new(0.0, by);
        (frame, Mark { pixel, ..mark })
    };
    marks.into_iter().map(shift).collect()
}

fn told(project: &Project, choice: FitChoice) -> Vec<String> {
    analyse(project).fit_with_notes(choice).unwrap().1
}

#[test]
fn an_object_that_moved_between_two_clicks_is_mentioned_but_a_poor_click_is_not() {
    let mut rng = Noise::new(5);
    let mut count = |by: f64| {
        let share = |_| {
            let first = follow(0..40, 0, &mut rng);
            let second = follow(40..60, 1, &mut rng);
            let notes = told(&project([first, moved(second, by)].concat()), HEIGHT);
            let right = |n: &String| n.starts_with("The points from frame 40 to 59 lie ");
            assert!(notes.iter().all(right), "{notes:?}");
            notes.len()
        };
        (0..400).map(share).sum::<usize>()
    };
    // Clicks half a pixel out differ by more than 2.1 pixels 3 times in 1000.
    assert!(count(0.0) <= 6);
    assert!(count(5.0) >= 390);
}

#[test]
fn a_note_names_the_points_that_were_fitted() {
    let mut rng = Noise::new(6);
    let first = follow(0..40, 0, &mut rng);
    let second = follow(40..60, 1, &mut rng);
    let mut project = project([first, moved(second, 9.0)].concat());
    // Neither the click nor the end is used, for two reasons.
    project.objects[0].left_out = [40].into();
    let choice = |axis, to| FitChoice {
        axis,
        between: Some((0.0, time(to))),
        ..HEIGHT
    };
    let notes = told(&project, choice(Axis::Y, 55));
    assert_eq!(notes.len(), 1);
    assert!(
        notes[0].starts_with("The points from frame 41 to 55 lie "),
        "{notes:?}"
    );
    assert!(notes[0].ends_with(
        "px off the curve, more than small errors in clicking would cause. Try another curve, \
         or check that every click was on the same part of the object."
    ));
    // The object moved neither sideways nor in the first part.
    assert_eq!(told(&project, choice(Axis::X, 55)), [""; 0]);
    assert_eq!(told(&project, choice(Axis::Y, 39)), [""; 0]);
}

#[test]
fn a_note_does_not_say_that_tracked_points_were_placed_by_hand() {
    let mut rng = Noise::new(8);
    let first = follow(0..40, 0, &mut rng);
    // One is used from each of these runs.
    let alone = [45, 50, 55].map(|k| moved(follow(k - 1..k + 1, k as u32, &mut rng), 9.0));
    let by_hand = [45, 50, 55].map(|k| mark(k, Point::new(0.0, 9.0), CLICK, None));
    let mut separate = project([first.clone(), alone.concat()].concat());
    separate.objects[0].left_out = [44, 49, 54].into();
    let notes = told(&separate, HEIGHT);
    assert!(
        notes[0].starts_with("The separate points from frame 45 to 55 lie"),
        "{notes:?}"
    );
    let notes = told(&project([first, by_hand.to_vec()].concat()), HEIGHT);
    assert!(
        notes[0].starts_with("The points placed by hand from frame 45 to 55 lie"),
        "{notes:?}"
    );
}

#[test]
fn a_small_distance_has_one_pair_of_brackets() {
    let mut rng = Noise::new(9);
    let first = follow(0..40, 0, &mut rng);
    let second = follow(40..60, 1, &mut rng);
    let mut project = project([first, moved(second, 9.0)].concat());
    for length in [1.0, 0.01] {
        project.calibration.scale = Some(Scale::Line {
            a: Point::new(0.0, 0.0),
            b: Point::new(400.0, 0.0),
            length,
        });
        let notes = told(&project, HEIGHT);
        assert!(notes[0].contains(" m off the curve"), "{notes:?}");
        assert!(
            !notes[0].contains("((") && !notes[0].contains("))"),
            "{notes:?}"
        );
    }
}

/// Clips of one object with every way for a place to share an error with its zero. Zero is
/// the first mark, unless it is placed in the corner that `place` counts from.
fn clips(rng: &mut Noise) -> Vec<(&'static str, Project)> {
    let mut by_hand = |frames: &[usize]| -> Vec<(usize, Mark)> {
        let marks = frames.iter();
        let marks = marks.map(|k| mark(*k, error(rng, CLICK), CLICK, None));
        marks.collect()
    };
    // Enough of them for their scatter to be well known.
    let dozen: Vec<usize> = (0..48).step_by(4).collect();
    let (dozen, one) = (by_hand(&dozen), by_hand(&[0]));
    let whole = follow(0..40, 0, rng);
    let halves = [follow(0..15, 0, rng), follow(15..40, 1, rng)].concat();
    let mixed = [one, follow(5..40, 0, rng)].concat();
    let from_a_mark = |marks: &[(usize, Mark)]| {
        let mut project = project(marks.iter().copied());
        project.calibration.origin = None;
        project
    };
    let mut left_out = from_a_mark(&whole);
    left_out.objects[0].left_out = [0].into();
    let mut later = from_a_mark(&whole);
    later.range = Some(ClipRange {
        start: 10,
        end: 39,
        step: 1.try_into().unwrap(),
    });
    // The same number of its run must not make it the same click.
    let mut beside = from_a_mark(&follow(5..40, 0, rng));
    let mut other = TrackedObject::new("B");
    other.marks = follow(0..40, 0, rng).into_iter().collect();
    beside.objects.push(other);
    vec![
        ("tracked from zero", from_a_mark(&whole)),
        ("tracked from zero, left out", left_out),
        ("tracked from before zero", later),
        ("tracked, clicked again", from_a_mark(&halves)),
        ("tracked, zero by hand", from_a_mark(&mixed)),
        ("tracked, zero of another object", beside),
        ("tracked, zero placed", project(whole)),
        ("by hand", from_a_mark(&dozen)),
        ("by hand, zero placed", project(dozen)),
    ]
}

/// The true time and height of the zero of a clip.
fn true_zero(project: &Project) -> (f64, f64) {
    let start = project.zero().time;
    match project.calibration.origin {
        Some(_) => (start, 0.0),
        None => (start, place(start).y),
    }
}

#[test]
fn places_are_as_certain_as_they_say_whatever_they_are_measured_from() {
    let mut rng = Noise::new(31);
    let mut held: Vec<(&str, Coverage)> = Vec::new();
    for _ in 0..1500 {
        for (k, (name, project)) in clips(&mut rng).into_iter().enumerate() {
            if held.len() == k {
                held.push((name, Coverage::default()));
            }
            let analysis = analyse(&project);
            let row = analysis.rows.last().unwrap();
            let truth = place(time(row.frame)).y - true_zero(&project).1;
            held[k]
                .1
                .add(analysis.value(row, Quantity::Y).unwrap(), truth);
        }
    }
    for (name, coverage) in &held {
        coverage.share(&format!("the last place, {name}"));
    }
    for (name, coverage) in &held {
        coverage.check(&format!("the last place, {name}"));
    }
}

#[test]
fn the_start_of_a_curve_is_as_certain_as_it_says_whatever_it_is_measured_from() {
    let mut rng = Noise::new(32);
    let mut held: Vec<(&str, [Coverage; 3])> = Vec::new();
    for _ in 0..1500 {
        for (k, (name, project)) in clips(&mut rng).into_iter().enumerate() {
            if held.len() == k {
                held.push((name, Default::default()));
            }
            let (start, height) = true_zero(&project);
            let truth = [place(start).y - height, 1275.0 - G * start, -G];
            let found = analyse(&project).fit(HEIGHT).unwrap().parameters;
            for ((coverage, p), truth) in held[k].1.iter_mut().zip(found).zip(truth) {
                coverage.add(p, truth);
            }
        }
    }
    let each = || {
        held.iter().flat_map(|(name, all)| {
            let names = ["height", "speed", "g"];
            let names = names.map(|what| format!("{what} of the curve, {name}"));
            names.into_iter().zip(all)
        })
    };
    for (name, coverage) in each() {
        coverage.share(&name);
    }
    for (name, coverage) in each() {
        if name == "height of the curve, by hand" {
            // How far the curve lies from its zero is then a good part of the scatter
            // that it is judged by, so the allowance for few points is too large.
            assert!((0.92..=0.99).contains(&coverage.share(&name)));
        } else {
            coverage.check(&name);
        }
    }
}

#[test]
fn a_zero_changes_no_uncertainty_but_that_of_places() {
    let mut rng = Noise::new(33);
    for (name, mut project) in clips(&mut rng) {
        let first = analyse(&project);
        project.calibration.origin = Some(Point::new(3.0, 4.0));
        let second = analyse(&project);
        let same = |a: f64, b: f64, by: f64| assert!((a / b - 1.0).abs() < by, "{name}: {a} {b}");
        for (a, b) in first.rows.iter().zip(&second.rows) {
            for q in [Quantity::Vy, Quantity::Ay] {
                // A place left alone has no speed.
                match (first.value(a, q), second.value(b, q)) {
                    (Some(a), Some(b)) => same(a.sigma, b.sigma, 1e-9),
                    (a, b) => assert_eq!(a, b, "{name}"),
                }
            }
        }
        let fit = |of: &Analysis| of.fit(HEIGHT).unwrap().parameters;
        for (a, b) in fit(&first).iter().zip(fit(&second)).skip(1) {
            // The solver finds its slopes from small steps. Those are tiny for a curve that
            // starts near zero, and rounding then shows in the sixth figure.
            same(a.sigma, b.sigma, 1e-5);
        }
    }
}

#[test]
fn speeds_and_g_hold_nothing_but_the_scatter_about_the_curve() {
    let mut rng = Noise::new(35);
    for (name, project) in clips(&mut rng) {
        let analysis = analyse(&project);
        let mut runs: BTreeMap<Option<u32>, Vec<Datum>> = BTreeMap::new();
        for row in &analysis.rows {
            let speed = analysis.value(row, Quantity::Vy);
            assert_eq!(speed, row.state.velocity.map(|v| v.y), "{name}");
            let rate = analysis.value(row, Quantity::Ay);
            assert_eq!(rate, row.state.acceleration.map(|a| a.y), "{name}");
            let height = row.state.position.y;
            runs.entry(row.run).or_default().push(Datum {
                time: row.state.time,
                value: height.value,
                sigma: height.sigma,
            });
        }
        // The curve goes through the longest.
        let mut runs: Vec<Vec<Datum>> = runs.into_values().collect();
        runs.sort_by_key(|run| std::cmp::Reverse(run.len()));
        let alone = fit_runs(HEIGHT.model, &runs, 0.0).unwrap();
        let found = analysis.fit(HEIGHT).unwrap();
        assert_eq!(found.parameters[1..], alone.parameters[1..], "{name}");
        assert_eq!(found.parameters[0].value, alone.parameters[0].value);
    }
}

#[test]
fn the_mark_that_is_zero_is_exactly_zero() {
    let mut rng = Noise::new(34);
    for (name, project) in clips(&mut rng) {
        let analysis = analyse(&project);
        let is_zero = |row: &Row| {
            let place = [Quantity::X, Quantity::Y].map(|q| analysis.value(row, q).unwrap());
            place.iter().all(|m| *m == Measured::new(0.0, 0.0))
        };
        let zeros = analysis.rows.iter().filter(|row| is_zero(row)).count();
        let elsewhere = ["left out", "another", "placed"];
        let expected = usize::from(!elsewhere.iter().any(|what| name.contains(what)));
        assert_eq!(zeros, expected, "{name}");
    }
}

#[test]
fn a_curve_says_how_well_its_height_is_known() {
    let mut rng = Noise::new(23);
    let mut held: [Coverage; 3] = Default::default();
    for _ in 0..1000 {
        // The curve goes through the longer run.
        let first = follow(0..12, 0, &mut rng);
        let second = follow(12..60, 1, &mut rng);
        let found = analyse(&project([first, second].concat()));
        let truth = [80.0, 1275.0, -G];
        for (k, p) in found.fit(HEIGHT).unwrap().parameters.iter().enumerate() {
            held[k].add(*p, truth[k]);
        }
    }
    for (coverage, name) in held.iter().zip(["height", "speed", "g"]) {
        coverage.check(&format!("{name} from the longer run"));
    }
}

#[test]
fn places_put_by_hand_are_judged_by_themselves() {
    let mut rng = Noise::new(24);
    let mut held: [Coverage; 3] = Default::default();
    for _ in 0..1000 {
        let tracked = follow(0..30, 0, &mut rng);
        // A click that nothing was followed from is no better than any other.
        let by_hand = (30..60).step_by(2).map(|frame| {
            let run = (frame % 4 == 0).then_some(frame as u32);
            let sigma = if run.is_some() { 0.0 } else { CLICK };
            mark(frame, error(&mut rng, CLICK), sigma, run)
        });
        let marks: Vec<(usize, Mark)> = tracked.into_iter().chain(by_hand).collect();
        let analysis = analyse(&project(marks.clone()));
        held[0].add(analysis.fit(HEIGHT).unwrap().parameters[2], -G);
        let row = analysis.rows.iter().find(|row| row.frame == 44).unwrap();
        held[1].add(
            analysis.value(row, Quantity::Vy).unwrap(),
            1275.0 - G * time(44),
        );
        let alone = analyse(&project(marks.into_iter().skip(30)));
        held[2].add(alone.fit(HEIGHT).unwrap().parameters[2], -G);
    }
    held[0].check("g from tracking and places by hand");
    held[1].check("speed from places by hand");
    held[2].check("g from places by hand alone");
}

#[test]
fn a_tracked_place_left_alone_is_no_better_than_its_click() {
    let mut rng = Noise::new(26);
    let mut held: [Coverage; 4] = Default::default();
    for _ in 0..1500 {
        let runs = (0..8).flat_map(|k| follow(10 * k..10 * k + 10, k as u32, &mut rng));
        let mut project = project(runs.collect::<Vec<_>>());
        // Using every tenth frame leaves one place from each click.
        for (end, places) in [(35, 4), (75, 8)] {
            project.range = Some(ClipRange {
                start: 5,
                end,
                step: 10.try_into().unwrap(),
            });
            let analysis = analyse(&project);
            assert_eq!(analysis.rows.len(), places);
            let g = analysis.fit(HEIGHT).unwrap().parameters[2];
            if places == 8 {
                held[1].add(g, -G);
                continue;
            }
            held[3].add(g, -G);
            for row in &analysis.rows {
                let speed = analysis.value(row, Quantity::Vy).unwrap();
                held[0].add(speed, 1275.0 - G * time(row.frame));
            }
        }
        // The same when all but three marks from three runs are left out.
        project.range = None;
        project.objects[0].left_out = (0..80).filter(|k| ![3, 18, 31].contains(k)).collect();
        let analysis = analyse(&project);
        let speed = analysis.value(&analysis.rows[1], Quantity::Vy).unwrap();
        held[2].add(speed, 1275.0 - G * time(18));
    }
    held[0].check("speed from every tenth frame");
    held[1].check("g from every tenth frame");
    held[2].check("speed from three marks left in");
    held[3].check("g from four marks");
}

#[test]
fn a_file_full_of_runs_is_still_quick() {
    let mut rng = Noise::new(25);
    let marks: Vec<(usize, Mark)> = (0..20_000)
        .map(|k| mark(k, error(&mut rng, CLICK), 0.0, Some(k as u32 / 2)))
        .collect();
    let mut project = project([]);
    project.clip.frames = 20_000;
    project.objects[0].marks = marks.into_iter().collect();
    let began = std::time::Instant::now();
    let analysis = analyse(&project);
    let rows: Vec<&Row> = analysis.rows.iter().collect();
    assert_eq!(rows.len(), 20_000);
    assert!(analysis.fit(HEIGHT).is_ok());
    println!("10,000 runs in {:.2} s", began.elapsed().as_secs_f64());
    assert!(began.elapsed().as_secs() < 20);
}
