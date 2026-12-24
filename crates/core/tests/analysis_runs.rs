//! Whether the stated uncertainties hold when an object is clicked again.

use tracker_core::analysis::{Analysis, Quantity, Row};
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
