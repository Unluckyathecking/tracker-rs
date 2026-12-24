//! Whether the stated uncertainties hold when an object is clicked again.

use tracker_core::analysis::{Analysis, Quantity, Row};
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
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

/// Tracking from one click, and how far off the click was.
fn follow(
    frames: std::ops::Range<usize>,
    run: u32,
    rng: &mut Noise,
) -> (Point, Vec<(usize, Mark)>) {
    let click = error(rng, CLICK);
    let first = frames.start;
    let marks = frames.map(|frame| {
        if frame == first {
            return mark(frame, click, 0.0, Some(run));
        }
        mark(frame, click + error(rng, SCATTER), STATED, Some(run))
    });
    (click, marks.collect())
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
        let (_, first) = follow(0..50, 0, &mut rng);
        let (_, second) = follow(50..60, 1, &mut rng);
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
        let (click, first) = follow(0..30, 0, &mut rng);
        let (_, second) = follow(30..34, 1, &mut rng);
        let (_, third) = follow(36..56, 2, &mut rng);
        let analysis = analyse(&project([first, second, third].concat()));
        for row in &analysis.rows {
            let run = row.run.unwrap() as usize;
            let t = time(row.frame);
            let get = |q| analysis.value(row, q).unwrap();
            slopes[run][0].add(get(Quantity::Vy), 1275.0 - G * t);
            slopes[run][1].add(get(Quantity::Ay), -G);
        }
        // One place from each, measured from the first click.
        for (k, frame) in [20, 32, 45].into_iter().enumerate() {
            let row = analysis.rows.iter().find(|r| r.frame == frame).unwrap();
            let truth = place(time(frame)).x + click.x;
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
            let (_, first) = follow(0..40, 0, &mut rng);
            let (_, second) = follow(40..60, 1, &mut rng);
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
    let (_, first) = follow(0..40, 0, &mut rng);
    let (_, second) = follow(40..60, 1, &mut rng);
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
    let (_, first) = follow(0..40, 0, &mut rng);
    // One is used from each of these runs.
    let alone = [45, 50, 55].map(|k| moved(follow(k - 1..k + 1, k as u32, &mut rng).1, 9.0));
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
    let (_, first) = follow(0..40, 0, &mut rng);
    let (_, second) = follow(40..60, 1, &mut rng);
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

/// Whether the text says that positions are less certain, and how often the interval of
/// the last one holds. Zero is where the user put it or, without that, the first mark.
fn last_place(zero: Option<Point>, mut clip: impl FnMut() -> Project) -> (bool, f64) {
    const TRIALS: usize = 1000;
    let (mut held, mut said) = (0, 0);
    for _ in 0..TRIALS {
        let mut project = clip();
        project.calibration.origin = zero;
        let analysis = analyse(&project);
        said += usize::from(analysis.about_uncertainties().contains("less certain"));
        let row = analysis.rows.last().unwrap();
        let found = analysis.value(row, Quantity::Y).unwrap();
        let from = zero.map_or(place(project.zero().time).y, |_| 0.0);
        let truth = place(time(row.frame)).y - from;
        held += usize::from((found.value - truth).abs() < 1.96 * found.sigma);
    }
    assert!(said == 0 || said == TRIALS);
    (said > 0, held as f64 / TRIALS as f64)
}

#[test]
fn positions_are_said_to_be_less_certain_just_when_they_are() {
    let mut rng = Noise::new(31);
    let by_hand = |frames: &[usize], rng: &mut Noise| -> Vec<(usize, Mark)> {
        let marks = frames
            .iter()
            .map(|k| mark(*k, error(rng, CLICK), CLICK, None));
        marks.collect()
    };
    // Enough of them for their scatter to be well known.
    let dozen: Vec<usize> = (0..48).step_by(4).collect();
    // The bottom left corner, which `place` counts from.
    let placed = Some(Point::new(0.0, 480.0));
    let right = [
        last_place(None, || project(follow(0..40, 0, &mut rng).1)),
        last_place(None, || {
            let first = follow(0..20, 0, &mut rng).1;
            project([first, follow(20..40, 1, &mut rng).1].concat())
        }),
        last_place(placed, || project(by_hand(&dozen, &mut rng))),
    ];
    let wrong = [
        last_place(placed, || project(follow(0..40, 0, &mut rng).1)),
        last_place(None, || project(by_hand(&dozen, &mut rng))),
        last_place(None, || {
            let first = by_hand(&[0], &mut rng);
            project([first, follow(5..40, 0, &mut rng).1].concat())
        }),
        last_place(None, || {
            let mut project = project(follow(5..40, 1, &mut rng).1);
            let mut other = TrackedObject::new("B");
            other.marks = follow(0..40, 0, &mut rng).1.into_iter().collect();
            project.objects.push(other);
            project
        }),
        // The part that is used starts after the click.
        last_place(None, || {
            let mut project = project(follow(0..40, 0, &mut rng).1);
            project.range = Some(ClipRange {
                start: 5,
                end: 39,
                step: 1.try_into().unwrap(),
            });
            project
        }),
    ];
    println!("PASSMARK right {right:?}, wrong {wrong:?}");
    let is_right = |(said, held): &(bool, f64)| !said && *held > 0.92;
    assert!(right.iter().all(is_right), "{right:?}");
    let is_wrong = |(said, held): &(bool, f64)| *said && *held < 0.9;
    assert!(wrong.iter().all(is_wrong), "{wrong:?}");
}

#[test]
fn a_curve_says_how_well_its_height_is_known() {
    let mut rng = Noise::new(23);
    let mut held: [Coverage; 3] = Default::default();
    for _ in 0..1000 {
        // The curve goes through the longer run, and heights count from the first.
        let (click, first) = follow(0..12, 0, &mut rng);
        let (_, second) = follow(12..60, 1, &mut rng);
        let found = analyse(&project([first, second].concat()));
        let truth = [80.0 - click.y, 1275.0, -G];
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
        let (_, tracked) = follow(0..30, 0, &mut rng);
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
        let runs = (0..8).flat_map(|k| follow(10 * k..10 * k + 10, k as u32, &mut rng).1);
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
