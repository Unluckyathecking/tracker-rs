//! The tape measure and protractor against exact geometry.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use tracker_core::calibration::{CLICK_SIGMA, Calibration, CalibrationError, Lens, Scale};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::measure::{End, MeasureError, Place, Ruler, by_frame, unwound};
use tracker_core::synth::Noise;

const RUNS: u32 = 2000;

/// 250 pixels to the metre, with axes tilted by 25 degrees about (300, 400).
const TILT: f64 = 25.0 * PI / 180.0;

fn see(world: Point) -> Point {
    let flat = world.rotated(TILT) * 250.0;
    Point::new(300.0 + flat.x, 400.0 - flat.y)
}

fn ruled(a: Point, b: Point) -> Calibration {
    Calibration {
        scale: Some(Scale::Line { a, b, length: 0.8 }),
        origin: see(Point::default()),
        angle: TILT,
        ..Calibration::pixels(1280, 720)
    }
}

/// A made-up pinhole view of a tilted plane, independent of the solver.
fn tilted(p: Point) -> Point {
    let depth = 4.0 + 0.5 * p.x - 0.3 * p.y;
    Point::new(320.0 + 600.0 * p.x / depth, 240.0 - 600.0 * p.y / depth)
}

fn boxed(corners: [Point; 4]) -> Calibration {
    Calibration {
        scale: Some(Scale::Rectangle {
            corners,
            width: 1.0,
            height: 0.8,
        }),
        origin: tilted(Point::default()),
        ..Calibration::pixels(640, 480)
    }
}

const BOX: [Point; 4] = [
    Point::new(0.0, 0.0),
    Point::new(1.0, 0.0),
    Point::new(1.0, 0.8),
    Point::new(0.0, 0.8),
];

fn shaken(p: Point, rng: &mut Noise) -> Point {
    p + Point::new(rng.gaussian(), rng.gaussian()) * CLICK_SIGMA
}

fn holds(m: Measured, truth: f64) -> u32 {
    u32::from((m.value - truth).abs() < 1.96 * m.sigma)
}

fn check(name: &str, inside: u32, runs: u32) {
    let share = f64::from(inside) / f64::from(runs);
    println!("PASSMARK coverage of {name}: {:.1} %", 100.0 * share);
    assert!((0.90..=0.98).contains(&share), "{name} {share}");
}

#[test]
fn lengths_and_angles_are_exact_on_tilted_axes() {
    let at = |x, y| Place::click(see(Point::new(x, y)));
    let ruler = Ruler::new(&ruled(see(Point::new(0.1, 0.1)), see(Point::new(0.1, 0.9))));
    let ruler = ruler.unwrap();
    let tape = ruler.tape(at(0.2, 0.1), at(0.5, 0.5)).unwrap();
    assert!((tape.length.value - 0.5).abs() < 1e-12);
    assert!((tape.angle.unwrap().value - 0.4f64.atan2(0.3)).abs() < 1e-12);
    // Two clicks half a pixel out, at 250 pixels to the metre.
    let click = CLICK_SIGMA * 2f64.sqrt();
    assert!((tape.length.placing - click / 250.0).abs() < 1e-5);
    assert!((tape.length.scale - 0.5 * click / 200.0).abs() < 1e-6);
    assert!(tape.angle.unwrap().scale < 1e-9);

    let (corner, right, up) = (at(0.2, 0.2), at(0.6, 0.2), at(0.2, 0.7));
    let turn = |a, b| ruler.protractor(corner, a, b).unwrap().value;
    assert!((turn(right, up) - PI / 2.0).abs() < 1e-12);
    assert!((turn(up, right) + PI / 2.0).abs() < 1e-12);
    assert!((turn(at(0.0, 0.2), right).abs() - PI).abs() < 1e-9);
}

#[test]
fn a_tilted_camera_and_a_bent_lens_are_undone() {
    let ruler = Ruler::new(&boxed(BOX.map(tilted))).unwrap();
    let at = |x, y| Place::click(tilted(Point::new(x, y)));
    let tape = ruler.tape(at(0.1, 0.2), at(0.7, 1.0)).unwrap();
    assert!((tape.length.value - 1.0).abs() < 1e-9);
    // Placing the corners differently would tilt the plane, and so the angle.
    assert!(tape.angle.unwrap().scale > 1e-4);

    let straight = ruled(Point::new(200.0, 100.0), Point::new(400.0, 100.0));
    let bent = Calibration {
        lens: Lens {
            bulge: -0.1,
            ..straight.lens
        },
        ..straight
    };
    let mapping = bent.mapping().unwrap();
    let place = |x, y| Place::click(mapping.to_pixel(Point::new(x, y)));
    let tape = Ruler::new(&bent)
        .unwrap()
        .tape(place(0.0, 0.0), place(1.2, 0.5))
        .unwrap();
    assert!((tape.length.value - 1.3).abs() < 1e-9);
}

/// Every click is made again in each run, the scale's as well as the tool's.
fn coverage(name: &str, see: fn(Point) -> Point, calibrate: impl Fn(&mut Noise) -> Calibration) {
    let mut rng = Noise::new(21);
    let world = [(0.15, 0.2), (0.9, 0.3), (0.4, 0.75)].map(|(x, y)| Point::new(x, y));
    let [a, b, c] = world;
    let (ab, ac) = (b - a, c - a);
    let heading = |p: Point| p.y.atan2(p.x);
    let truth = [ab.length(), heading(ab), heading(ac) - heading(ab)];
    let mut inside = [0; 3];
    for _ in 0..RUNS {
        let ruler = Ruler::new(&calibrate(&mut rng)).unwrap();
        let [a, b, c] = world.map(|p| Place::click(shaken(see(p), &mut rng)));
        let tape = ruler.tape(a, b).unwrap();
        let turn = ruler.protractor(a, b, c).unwrap();
        let found = [tape.length, tape.angle.unwrap(), turn];
        for k in 0..3 {
            inside[k] += holds(found[k].measured(), truth[k]);
        }
    }
    for (k, tool) in ["length", "direction", "angle"].iter().enumerate() {
        check(&format!("{tool} with {name}"), inside[k], RUNS);
    }
}

#[test]
fn stated_intervals_hold_the_truth() {
    coverage("a scale line", see, |rng| {
        let ends = [Point::new(0.1, 0.1), Point::new(0.1, 0.9)];
        let [a, b] = ends.map(|p| shaken(see(p), rng));
        ruled(a, b)
    });
    coverage("a scale rectangle", tilted, |rng| {
        boxed(BOX.map(|p| shaken(tilted(p), rng)))
    });
}

#[test]
fn a_short_scale_shows_in_the_uncertainty() {
    // A 30 pixel scale under a 500 pixel line: nearly all the error is shared.
    let mut rng = Noise::new(4);
    let mut inside = 0;
    for _ in 0..RUNS {
        let scale = Scale::Line {
            a: shaken(Point::new(100.0, 100.0), &mut rng),
            b: shaken(Point::new(130.0, 100.0), &mut rng),
            length: 0.1,
        };
        let ruler = Ruler::new(&Calibration {
            scale: Some(scale),
            ..Calibration::pixels(1280, 720)
        });
        let [a, b] = [100.0, 600.0].map(|x| Place::click(shaken(Point::new(x, 300.0), &mut rng)));
        let length = ruler.unwrap().tape(a, b).unwrap().length;
        assert!(length.scale > 10.0 * length.placing);
        inside += holds(length.measured(), 0.1 * 500.0 / 30.0);
    }
    check("a long line with a short scale", inside, RUNS);
}

#[test]
fn ends_that_nearly_touch_have_a_length_but_no_direction() {
    let ruler = Ruler::new(&Calibration::pixels(640, 480)).unwrap();
    let mut rng = Noise::new(8);
    let middle = Point::new(200.0, 200.0);
    for gap in [0.0, 0.5, 1.5, 3.0] {
        let mut inside = 0;
        for _ in 0..RUNS {
            let a = Place::click(shaken(middle, &mut rng));
            let b = Place::click(shaken(middle + Point::new(gap, 0.0), &mut rng));
            inside += holds(ruler.tape(a, b).unwrap().length.measured(), gap);
        }
        let share = f64::from(inside) / f64::from(RUNS);
        println!(
            "PASSMARK coverage of a {gap} px gap: {:.1} %",
            100.0 * share
        );
        assert!(share > 0.92, "{gap} {share}");
    }
    let (a, b) = (Place::click(middle), Place::click(Point::new(201.0, 200.0)));
    let far = Place::click(Point::new(300.0, 200.0));
    assert_eq!(ruler.tape(a, b).unwrap().angle, None);
    assert_eq!(ruler.protractor(a, b, far), Err(MeasureError::TooClose));
}

#[test]
fn a_tool_rides_on_a_moving_object() {
    let ruler = Ruler::new(&Calibration::pixels(640, 480)).unwrap();
    let pivot = Point::new(320.0, 100.0);
    // A pendulum hanging from the pivot, lost in frame 3.
    let swing = |frame: usize| 0.4 * (0.3 * frame as f64).cos();
    let bob: BTreeMap<usize, Place> = (0..8)
        .filter(|f| *f != 3)
        .map(|f| {
            let at = Point::new(swing(f).sin(), swing(f).cos()) * 200.0;
            (f, Place::tracked(pivot + at, Cov2::round(0.05)))
        })
        .collect();
    let below = Place::click(pivot + Point::new(0.0, 150.0));
    let ends = [
        End::Fixed(Place::click(pivot)),
        End::Fixed(below),
        End::Moving(&bob),
    ];
    let readings = by_frame(&ends, 0..8, |p| ruler.protractor(p[0], p[1], p[2]));
    assert_eq!(readings.len(), 8);
    for (frame, reading) in readings {
        if frame == 3 {
            assert_eq!(reading, Err(MeasureError::NotSeen));
        } else {
            assert!((reading.unwrap().value - swing(frame)).abs() < 1e-12);
        }
    }
}

#[test]
fn a_turning_arm_does_not_jump_once_unwound() {
    let truth: Vec<f64> = (0..40).map(|i| 0.9 * f64::from(i) - 1.0).collect();
    let shown: Vec<f64> = truth.iter().map(|a| a.sin().atan2(a.cos())).collect();
    assert!(shown.iter().all(|a| a.abs() <= PI));
    for (a, b) in unwound(&shown).iter().zip(&truth) {
        assert!((a - b).abs() < 1e-9);
    }
    assert!(unwound(&[]).is_empty());
}

/// A square metre of floor, seen by a camera tilted down. Its sides meet 257.14
/// pixels down the picture, which is the horizon.
const FLOOR: [Point; 4] = [
    Point::new(200.0, 650.0),
    Point::new(1080.0, 650.0),
    Point::new(800.0, 400.0),
    Point::new(480.0, 400.0),
];

fn on_floor(corners: [Point; 4]) -> Ruler {
    Ruler::new(&Calibration {
        scale: Some(Scale::Rectangle {
            corners,
            width: 1.0,
            height: 1.0,
        }),
        ..Calibration::pixels(1280, 720)
    })
    .unwrap()
}

#[test]
fn nothing_is_measured_past_the_horizon() {
    let ruler = on_floor(FLOOR);
    let near = Place::click(Point::new(640.0, 640.0));
    let to = |y: f64| ruler.tape(near, Place::click(Point::new(640.0, y)));
    // The last is short of the horizon, but by less than a click could slip.
    for y in [100.0, 200.0, 256.0, 257.0, 258.0] {
        assert!(matches!(to(y), Err(MeasureError::OutOfReach)), "{y}");
    }
    let lengths: Vec<f64> = [500.0, 400.0, 300.0, 262.0]
        .iter()
        .map(|y| to(*y).unwrap().length.value)
        .collect();
    assert!(lengths.is_sorted(), "{lengths:?}");
}

#[test]
fn intervals_hold_near_the_horizon() {
    let near = Point::new(640.0, 640.0);
    for y in [300.0, 280.0, 270.0] {
        let far = Point::new(640.0, y);
        let exact = on_floor(FLOOR).tape(Place::click(near), Place::click(far));
        let truth = exact.unwrap().length.value;
        let mut rng = Noise::new(14);
        let (mut inside, mut read) = (0, 0);
        for _ in 0..RUNS {
            let ruler = on_floor(FLOOR.map(|p| shaken(p, &mut rng)));
            let [a, b] = [near, far].map(|p| Place::click(shaken(p, &mut rng)));
            let Ok(tape) = ruler.tape(a, b) else { continue };
            read += 1;
            inside += holds(tape.length.measured(), truth);
        }
        assert!(read > RUNS * 99 / 100, "{y} {read}");
        check(&format!("a length out to {y} px"), inside, read);
    }
}

#[test]
fn bad_places_and_scales_are_refused() {
    let ruler = Ruler::new(&Calibration::pixels(640, 480)).unwrap();
    let good = Place::click(Point::new(5.0, 5.0));
    let bad = Place::click(Point::new(f64::NAN, 5.0));
    assert_eq!(ruler.tape(good, bad), Err(MeasureError::OutOfReach));
    let p = Point::new(9.0, 9.0);
    assert_eq!(
        Ruler::new(&ruled(p, p)).unwrap_err(),
        CalibrationError::NoLine
    );
}
