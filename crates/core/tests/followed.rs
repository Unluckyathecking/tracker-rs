//! Places followed from picture to picture are off together, and a short clip doesn't show
//! by how much. Their uncertainties must hold all the same.

mod throw;

use std::f64::consts::TAU;
use throw::{
    CLICK, Coverage, G, HEIGHT, SCATTER, analyse, error, follow_errors, follow_linked,
    linked_errors, mark, place, project, time,
};
use tracker_core::analysis::{Analysis, Quantity, Row};
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::geom::{Measured, Point};
use tracker_core::project::{Axis, FitChoice, Mark};
use tracker_core::stats::{Note, Reading, area, change, gradient, summarise};
use tracker_core::synth::Noise;

const CLIPS: usize = 1200;

const ACROSS: FitChoice = FitChoice {
    axis: Axis::X,
    model: Model::Line,
    between: None,
};

#[derive(Clone, Copy, Debug)]
enum Kind {
    /// Each error keeps this much of the one before.
    Linked(f64),
    /// Half of the noise is separate, and the rest keeps this much.
    Partly(f64),
    /// Half is separate, and the rest is a spot on a ball that turns this much a frame.
    Turning(f64),
}

fn errors(kind: Kind, count: usize, rng: &mut Noise) -> Vec<Point> {
    let slow = match kind {
        Kind::Linked(link) => return linked_errors(count, link, rng),
        Kind::Partly(link) => linked_errors(count, link, rng),
        Kind::Turning(rate) => {
            let start = rng.uniform();
            let spot = |k: usize| {
                let (sin, cos) = (TAU * (start + rate * k as f64)).sin_cos();
                Point::new(cos, sin) * (SCATTER * 2f64.sqrt())
            };
            (0..count).map(spot).collect()
        }
    };
    let half = 0.5f64.sqrt();
    slow.into_iter()
        .map(|slow| slow * half + error(rng, SCATTER * half))
        .collect()
}

const NAMES: [&str; 7] = [
    "last place",
    "speed in the middle",
    "speed at the end",
    "acceleration in the middle",
    "steady speed from a line",
    "speed from a parabola",
    "g",
];

/// How often each of `NAMES` holds, in clips followed from one click. Its own error is
/// not looked at here.
fn held(kind: Kind, count: usize) -> [Coverage; 7] {
    let mut rng = Noise::new(8_100 + count as u64);
    let mut held: [Coverage; 7] = Default::default();
    let (middle, last) = (count / 2, count - 1);
    let speed = |k: usize| 1275.0 - G * time(k);
    for _ in 0..CLIPS {
        let off = errors(kind, count, &mut rng);
        let analysis = analyse(&project(follow_errors(0..count, 0, off.into_iter())));
        let of = |k: usize, what| analysis.value(&analysis.rows[k], what).unwrap();
        let line = analysis.fit(ACROSS).unwrap().parameters;
        let curve = analysis.fit(HEIGHT).unwrap().parameters;
        // The click counts for a place, but only the tracking is off here.
        let mut place_alone = of(last, Quantity::Y);
        place_alone.sigma = (place_alone.sigma.powi(2) - CLICK.powi(2)).sqrt();
        let found = [
            (place_alone, place(time(last)).y),
            (of(middle, Quantity::Vy), speed(middle)),
            (of(last, Quantity::Vy), speed(last)),
            (of(middle, Quantity::Ay), -G),
            (line[1], 416.0),
            (curve[1], 1275.0),
            (curve[2], -G),
        ];
        for (coverage, (m, truth)) in held.iter_mut().zip(found) {
            coverage.add(m, truth);
        }
    }
    held
}

fn check(kinds: &[Kind]) {
    for count in [9, 12, 15, 25, 40, 60] {
        for kind in kinds {
            for (name, coverage) in NAMES.iter().zip(held(*kind, count)) {
                let name = format!("{name}, {kind:?}, {count} frames");
                let share = coverage.share(&name);
                assert!(share >= 0.92, "{name}: {share}");
            }
        }
    }
}

#[test]
fn intervals_hold_whatever_the_link_between_neighbours() {
    check(&[0.0, 0.2, 0.45, 0.7, 0.85].map(Kind::Linked));
}

#[test]
fn intervals_hold_when_only_part_of_the_error_is_linked() {
    check(&[0.8, 0.9].map(Kind::Partly));
}

/// The spot is off the middle of the ball by no more than the scatter. One clicked half a
/// pixel off is a different matter: see `FOLLOWED_LINK`.
#[test]
fn intervals_hold_when_the_place_followed_turns_with_a_ball() {
    check(&[0.02, 0.05, 0.1].map(Kind::Turning));
}

/// Clicks have nothing to link them, and get no wider for it.
#[test]
fn separate_errors_cost_a_known_width_and_clicks_none() {
    let mut rng = Noise::new(8_200);
    let [mut followed, mut clicked] = [Coverage::default(), Coverage::default()];
    for _ in 0..CLIPS {
        let run = follow_linked(0..25, 0, 0.0, &mut rng);
        let cov = run[1].1.cov;
        let by_hand = run.iter().map(|(frame, m)| {
            let mark = Mark {
                run: None,
                cov,
                ..*m
            };
            (*frame, mark)
        });
        let by_hand = by_hand.collect::<Vec<_>>();
        for (coverage, marks) in [(&mut followed, run), (&mut clicked, by_hand)] {
            let curve = analyse(&project(marks)).fit(HEIGHT).unwrap();
            coverage.add(curve.parameters[2], -G);
        }
    }
    followed.check_followed("g from 25 followed places");
    clicked.check("g from 25 clicks");
}

/// The heights of a clip, without the error of the click that they were followed from.
fn heights(analysis: &Analysis) -> (Vec<f64>, Vec<Reading>) {
    let reading = |row: &Row| {
        let place = analysis.value(row, Quantity::Y).unwrap();
        let sigma = (place.sigma.powi(2) - CLICK.powi(2)).sqrt();
        Reading::followed(place.value, sigma, row.run.unwrap())
    };
    let rows = analysis.rows.iter();
    (
        rows.clone().map(|row| row.state.time).collect(),
        rows.map(reading).collect(),
    )
}

#[test]
fn a_gradient_of_followed_places_is_their_speed() {
    let mut rng = Noise::new(8_300);
    // The second click is off by more than the scatter, and no window may reach across.
    let marks = [
        follow_linked(0..25, 0, 0.45, &mut rng),
        follow_linked(25..60, 1, 0.45, &mut rng),
    ];
    let mut project = project(marks.concat());
    for window in [3, 7, 10] {
        project.window = window;
        let analysis = analyse(&project);
        let (times, places) = heights(&analysis);
        for row in &analysis.rows {
            let speed = analysis.value(row, Quantity::Vy).unwrap();
            let found = gradient(&times, &places, row.state.time, window).unwrap();
            let found = found.reading.measured();
            assert!((found.value - speed.value).abs() < 1e-6 * G, "{window}");
            assert!((found.sigma / speed.sigma - 1.0).abs() < 1e-6, "{window}");
        }
    }
}

#[test]
fn sums_over_followed_places_hold_whatever_the_link() {
    let kinds = [
        Kind::Linked(0.0),
        Kind::Linked(0.45),
        Kind::Linked(0.85),
        Kind::Turning(0.02),
    ];
    let names = ["gradient", "area", "mean", "spread", "distance from speeds"];
    let mut separate = Coverage::default();
    for (kind, count) in kinds.into_iter().flat_map(|k| [(k, 12), (k, 40)]) {
        let mut rng = Noise::new(8_400 + count as u64);
        let mut held: [Coverage; 5] = Default::default();
        for _ in 0..CLIPS / 4 {
            let off = errors(kind, count, &mut rng);
            let analysis = analyse(&project(follow_errors(0..count, 0, off.into_iter())));
            let (times, places) = heights(&analysis);
            let exact: Vec<Reading> = times.iter().map(|t| Reading::exact(place(*t).y)).collect();
            let (from, to, at) = (times[0], times[count - 1], times[count / 2] + 0.004);
            let speeds: Vec<Reading> = times
                .iter()
                .map(|t| gradient(&times, &places, *t, 7).unwrap().reading)
                .collect();
            let (found, truth) = (summarise(&places).unwrap(), summarise(&exact).unwrap());
            assert_eq!(
                (found.standard_error, found.note),
                (None, Some(Note::Linked))
            );
            let under = |of: &[Reading]| area(&times, of, from, to).unwrap().reading;
            let slope = gradient(&times, &places, at, 7).unwrap().reading;
            for (coverage, (found, truth)) in held.iter_mut().zip([
                (slope, 1275.0 - G * at),
                (under(&places), under(&exact).value),
                (found.mean, truth.mean.value),
                (found.deviation.unwrap(), truth.deviation.unwrap().value),
                (under(&speeds), place(to).y - place(from).y),
            ]) {
                coverage.add(found.measured(), truth);
            }
            // What the mean would be given if each place were taken for a separate reading.
            if matches!(kind, Kind::Linked(0.85)) && count == 40 {
                let apart = places.iter().enumerate();
                let apart = apart.map(|(i, r)| Reading::new(r.value, SCATTER, i));
                let mean = summarise(&apart.collect::<Vec<_>>()).unwrap().mean;
                separate.add(mean.measured(), truth.mean.value);
            }
        }
        for (name, coverage) in names.iter().zip(&held) {
            // Separate errors cancel in a sum, and there is no telling that they are.
            let widest = if *name == "gradient" { 4.5 } else { 25.0 };
            let name = format!("{name}, {kind:?}, {count} frames");
            let (share, wide) = (coverage.share(&name), coverage.width(&name));
            assert!(share >= 0.92, "{name}: {share}");
            assert!(wide < widest, "{name}: {wide}");
        }
    }
    // Otherwise this test would prove nothing.
    assert!(separate.share("the mean, links ignored") < 0.7);
}

/// A wrong scale moves every place, and so every speed and distance worked out from them.
#[test]
fn a_shared_scale_counts_in_a_gradient_of_followed_places() {
    const SCALE: usize = 0;
    const WRONG: f64 = 0.02;
    let mut rng = Noise::new(8_500);
    let [mut speed, mut distance, mut without]: [Coverage; 3] = Default::default();
    for _ in 0..CLIPS {
        let marks = follow_linked(0..25, 0, 0.45, &mut rng);
        let (times, places) = heights(&analyse(&project(marks)));
        let size = 1.0 + WRONG * rng.gaussian();
        let scaled = |r: &Reading| {
            let Measured { value, sigma } = r.measured();
            Reading::followed(value * size, sigma * size, 0)
        };
        let alone: Vec<Reading> = places.iter().map(scaled).collect();
        let shared = |r: &Reading| r.clone().with(SCALE, WRONG * r.value);
        let shared: Vec<Reading> = alone.iter().map(shared).collect();
        let at = |of: &[Reading], t: f64| gradient(&times, of, t, 7).unwrap().reading;
        let speeds: Vec<Reading> = times.iter().map(|t| at(&shared, *t)).collect();
        let under = area(&times, &speeds, times[0], times[12]).unwrap().reading;
        let truth = 1275.0 - G * times[3];
        speed.add(at(&shared, times[3]).measured(), truth);
        without.add(at(&alone, times[3]).measured(), truth);
        distance.add(under.measured(), place(times[12]).y - place(times[0]).y);
    }
    for (name, coverage) in [("speed", speed), ("distance from speeds", distance)] {
        let share = coverage.share(&format!("{name}, scale 2 % out"));
        assert!(share >= 0.92, "{name}: {share}");
    }
    // Otherwise this test would prove nothing.
    assert!(without.share("speed, scale ignored") < 0.8);
}

/// Two runs and some clicks, measured from the first place and with a scale.
fn measured_from_the_first(rng: &mut Noise) -> Analysis {
    let first = follow_linked(0..20, 0, 0.45, rng);
    let second = follow_linked(20..40, 1, 0.45, rng);
    let clicks = (40..44).map(|frame| mark(frame, error(rng, CLICK), CLICK, None));
    let marks: Vec<(usize, Mark)> = first.into_iter().chain(second).chain(clicks).collect();
    let mut project = project(marks);
    project.calibration.origin = None;
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(400.0, 0.0),
        length: 400.0,
    });
    analyse(&project)
}

#[test]
fn readings_of_a_table_are_as_uncertain_as_the_table_says() {
    let analysis = measured_from_the_first(&mut Noise::new(8_600));
    for quantity in Quantity::ALL {
        let (times, readings) = analysis.readings(quantity);
        assert_eq!(times.len(), analysis.rows.len());
        for (row, reading) in analysis.rows.iter().zip(&readings) {
            let shown = analysis.value(row, quantity).unwrap();
            let apart = (reading.sigma() - shown.sigma).abs();
            assert_eq!(reading.value, shown.value, "{quantity:?}");
            assert!(apart <= 1e-9 * shown.sigma, "{quantity:?} {}", row.frame);
        }
    }
}

/// The place that the others are measured from is off too, but only once.
#[test]
fn a_gradient_of_a_tables_places_is_its_speed() {
    let mut rng = Noise::new(8_700);
    let mut project = project(follow_linked(0..30, 0, 0.45, &mut rng));
    project.calibration.origin = None;
    let analysis = analyse(&project);
    let (times, places) = analysis.readings(Quantity::Y);
    for row in &analysis.rows {
        let speed = analysis.value(row, Quantity::Vy).unwrap();
        let found = gradient(&times, &places, row.state.time, project.window).unwrap();
        let found = found.reading.measured();
        let frame = row.frame;
        assert!((found.value - speed.value).abs() < 1e-3 * G, "{frame}");
        assert!((found.sigma / speed.sigma - 1.0).abs() < 0.02, "{frame}");
    }
}

#[test]
fn a_mean_and_an_area_of_a_tables_places_hold_over_several_runs() {
    let mut rng = Noise::new(8_800);
    let [mut mean, mut under]: [Coverage; 2] = Default::default();
    for _ in 0..CLIPS / 2 {
        let analysis = measured_from_the_first(&mut rng);
        let (times, places) = analysis.readings(Quantity::Y);
        let real = |t: &f64| Reading::exact(place(*t).y - place(0.0).y);
        let real: Vec<Reading> = times.iter().map(real).collect();
        let whole = |of: &[Reading]| area(&times, of, times[0], times[43]).unwrap().reading;
        let of_all = |of: &[Reading]| summarise(of).unwrap().mean;
        mean.add(of_all(&places).measured(), of_all(&real).value);
        under.add(whole(&places).measured(), whole(&real).value);
    }
    for (name, coverage) in [("mean height", mean), ("area under heights", under)] {
        let share = coverage.share(name);
        assert!(share >= 0.92, "{name}: {share}");
    }
}

/// One bad click makes every place look rough, but not the speeds away from it. Those are
/// then surer than the places suggest, and the scale is as uncertain as before.
#[test]
fn a_shared_scale_stays_whole_beside_a_bad_click() {
    const LENGTH: f64 = 35.0;
    const BAD: usize = 20;
    // What separate errors of 1 in seven even places do to the speed in their middle.
    let unit = 1.0 / (time(1) * 28f64.sqrt());
    let mut rng = Noise::new(8_900);
    let [mut held, mut shrunk]: [Coverage; 2] = Default::default();
    for _ in 0..CLIPS {
        let marks = (0..40).map(|frame| {
            let slip = if frame == BAD { 5.0 } else { 0.0 };
            let off = error(&mut rng, CLICK) + Point::new(slip, 0.0);
            mark(frame, off, CLICK, None)
        });
        let mut project = project(marks.collect::<Vec<_>>());
        // Two clicks this close leave the scale 2 % uncertain.
        let ends = error(&mut rng, CLICK * 2f64.sqrt());
        project.calibration.scale = Some(Scale::Line {
            a: Point::new(0.0, 0.0),
            b: Point::new(LENGTH + ends.x, 0.0),
            length: LENGTH,
        });
        let analysis = analyse(&project);
        let (times, places) = analysis.readings(Quantity::X);
        for row in &analysis.rows[3..37] {
            let own = row.state.position.x.sigma * unit;
            let speed = row.state.velocity.unwrap().x;
            if speed.sigma > 0.75 * own {
                continue;
            }
            let found = gradient(&times, &places, row.state.time, 7).unwrap();
            held.add(found.reading.measured(), 416.0);
            let whole = own.hypot(speed.value * analysis.scale_error);
            let all = Measured::new(speed.value, whole * speed.sigma / own);
            shrunk.add(all, 416.0);
        }
    }
    let share = held.share("gradient of clicks, one bad, scale 2 % out");
    assert!(share >= 0.92, "{share}");
    // Otherwise this test would prove nothing.
    assert!(shrunk.share("the same, scale shrunk too") < 0.9);
}

/// These are the areas under a velocity and an acceleration.
#[test]
fn changes_from_one_end_to_the_other_hold_and_are_not_far_too_wide() {
    let kinds = [
        Kind::Linked(0.0),
        Kind::Linked(0.45),
        Kind::Linked(0.85),
        Kind::Turning(0.02),
    ];
    for (kind, count) in kinds.into_iter().flat_map(|k| [(k, 12), (k, 40)]) {
        let mut rng = Noise::new(8_900 + count as u64);
        let mut held: [Coverage; 2] = Default::default();
        for _ in 0..CLIPS / 2 {
            let off = errors(kind, count, &mut rng);
            let mut project = project(follow_errors(0..count, 0, off.into_iter()));
            project.calibration.origin = None;
            let analysis = analyse(&project);
            let (from, to) = (2, count - 3);
            let truths = [
                place(time(to)).y - place(time(from)).y,
                -G * (time(to) - time(from)),
            ];
            let quantities = [Quantity::Y, Quantity::Vy];
            for ((coverage, quantity), truth) in held.iter_mut().zip(quantities).zip(truths) {
                let (_, readings) = analysis.readings(quantity);
                coverage.add(change(&readings[from], &readings[to]).measured(), truth);
            }
        }
        for (name, coverage) in ["place", "speed"].iter().zip(&held) {
            let name = format!("change in {name}, {kind:?}, {count} frames");
            let (share, wide) = (coverage.share(&name), coverage.width(&name));
            assert!(share >= 0.92, "{name}: {share}");
            assert!(wide < 8.0, "{name}: {wide}");
        }
    }
}
