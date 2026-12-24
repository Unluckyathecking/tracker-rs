//! The tape measure and protractor against exact geometry.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use tracker_core::calibration::{CLICK_SIGMA, Calibration, CalibrationError, Lens, Scale};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::measure::{End, MeasureError, Place, Ruler, by_frame, unwound};
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RUNS: u32 = 2000;
/// The error of a click in a picture 1280 pixels wide, and in one of 640.
const WIDE: f64 = 1280.0 / 800.0;
const NARROW: f64 = 640.0 / 800.0;

/// 250 pixels to the metre, with axes tilted by 25 degrees about (300, 400).
const TILT: f64 = 25.0 * PI / 180.0;

fn see(world: Point) -> Point {
    let flat = world.rotated(TILT) * 250.0;
    Point::new(300.0 + flat.x, 400.0 - flat.y)
}

fn ruled(a: Point, b: Point) -> Calibration {
    Calibration {
        scale: Some(Scale::Line { a, b, length: 0.8 }),
        origin: Some(see(Point::default())),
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
        origin: Some(tilted(Point::default())),
        ..Calibration::pixels(640, 480)
    }
}

const BOX: [Point; 4] = [
    Point::new(0.0, 0.0),
    Point::new(1.0, 0.0),
    Point::new(1.0, 0.8),
    Point::new(0.0, 0.8),
];

fn project(calibration: Calibration) -> Project {
    let middle = calibration.lens.centre;
    let clip = Clip {
        name: "a.mp4".into(),
        width: (2.0 * middle.x) as usize,
        height: (2.0 * middle.y) as usize,
        frames: 100,
        rate: 30.0,
    };
    Project {
        calibration,
        ..Project::new(clip)
    }
}

fn ruler_on(calibration: Calibration) -> Result<Ruler, CalibrationError> {
    Ruler::new(&project(calibration))
}

fn shaken(p: Point, error: f64, rng: &mut Noise) -> Point {
    p + Point::new(rng.gaussian(), rng.gaussian()) * error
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
    let at = |x, y| Place::click(see(Point::new(x, y)), WIDE);
    let ruler = ruler_on(ruled(see(Point::new(0.1, 0.1)), see(Point::new(0.1, 0.9))));
    let ruler = ruler.unwrap();
    let tape = ruler.tape(at(0.2, 0.1), at(0.5, 0.5)).unwrap();
    assert!((tape.length.value - 0.5).abs() < 1e-12);
    assert!((tape.angle.unwrap().value - 0.4f64.atan2(0.3)).abs() < 1e-12);
    // Two clicks, at 250 pixels to the metre.
    let click = WIDE * 2f64.sqrt();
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
    let ruler = ruler_on(boxed(BOX.map(tilted))).unwrap();
    let at = |x, y| Place::click(tilted(Point::new(x, y)), NARROW);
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
    let mapping = project(bent.clone()).mapping().unwrap();
    let place = |x, y| Place::click(mapping.to_pixel(Point::new(x, y)), WIDE);
    let tape = ruler_on(bent)
        .unwrap()
        .tape(place(0.0, 0.0), place(1.2, 0.5))
        .unwrap();
    assert!((tape.length.value - 1.3).abs() < 1e-9);
}

/// Zero is where the axes were placed or else on the first mark, and moves when an
/// earlier frame is marked.
#[test]
fn lengths_and_angles_do_not_depend_on_where_zero_is() {
    let line = Calibration {
        lens: Lens {
            bulge: 0.12,
            ..Lens::perfect(1280, 720)
        },
        ..ruled(Point::new(200.0, 100.0), Point::new(400.0, 130.0))
    };
    let rectangle = Calibration {
        scale: Some(Scale::Rectangle {
            corners: FLOOR,
            width: 1.0,
            height: 1.0,
        }),
        ..Calibration::pixels(1280, 720)
    };
    for calibration in [line, rectangle, Calibration::pixels(1280, 720)] {
        let read = |origin: Option<Point>, marks: &[(usize, Point)]| {
            let mut project = project(Calibration {
                origin,
                ..calibration.clone()
            });
            project.objects.push(TrackedObject::new("A"));
            for (frame, at) in marks {
                project.put(0, *frame, Mark::by_hand(*frame as f64, *at, 5.0));
            }
            let ruler = Ruler::new(&project).unwrap();
            let [a, b, c] = [(500.0, 600.0), (900.0, 500.0), (600.0, 420.0)]
                .map(|(x, y)| Place::click(Point::new(x, y), WIDE));
            let tape = ruler.tape(a, b).unwrap();
            let turn = ruler.protractor(a, b, c).unwrap();
            [tape.length, tape.angle.unwrap(), turn]
        };
        let expected = read(None, &[]);
        assert!(calibration.scale.is_none() || expected[0].scale > 1e-4);
        // The last mark is past the horizon of the rectangle.
        let marks = [30, 20, 10].map(|f| (f, Point::new(40.0 * f as f64, 20.0 * f as f64)));
        let placed = Some(Point::new(1000.0, 700.0));
        for (origin, count) in [(None, 1), (None, 2), (None, 3), (placed, 0), (placed, 3)] {
            let found = read(origin, &marks[..count]);
            for (f, e) in found.iter().zip(&expected) {
                let differences = [f.value - e.value, f.placing - e.placing, f.scale - e.scale];
                let largest = differences
                    .iter()
                    .fold(0.0, |most: f64, d| most.max(d.abs()));
                assert!(
                    largest < 1e-6 * e.value.abs(),
                    "{count} {origin:?} {f:?} {e:?}"
                );
            }
        }
    }
}

/// Every click is made again in each run, the scale's as well as the tool's.
fn coverage(
    name: &str,
    error: f64,
    see: fn(Point) -> Point,
    calibrate: impl Fn(&mut Noise) -> Calibration,
) {
    let mut rng = Noise::new(21);
    let world = [(0.15, 0.2), (0.9, 0.3), (0.4, 0.75)].map(|(x, y)| Point::new(x, y));
    let [a, b, c] = world;
    let (ab, ac) = (b - a, c - a);
    let heading = |p: Point| p.y.atan2(p.x);
    let truth = [ab.length(), heading(ab), heading(ac) - heading(ab)];
    let mut inside = [0; 3];
    for _ in 0..RUNS {
        let ruler = ruler_on(calibrate(&mut rng)).unwrap();
        let [a, b, c] = world.map(|p| Place::click(shaken(see(p), error, &mut rng), error));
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
    coverage("a scale line", WIDE, see, |rng| {
        let ends = [Point::new(0.1, 0.1), Point::new(0.1, 0.9)];
        let [a, b] = ends.map(|p| shaken(see(p), WIDE, rng));
        ruled(a, b)
    });
    coverage("a scale rectangle", NARROW, tilted, |rng| {
        boxed(BOX.map(|p| shaken(tilted(p), NARROW, rng)))
    });
}

#[test]
fn a_short_scale_shows_in_the_uncertainty() {
    // A 30 pixel scale under a 500 pixel line: nearly all the error is shared.
    let mut rng = Noise::new(4);
    let mut inside = 0;
    for _ in 0..RUNS {
        let scale = Scale::Line {
            a: shaken(Point::new(100.0, 100.0), WIDE, &mut rng),
            b: shaken(Point::new(130.0, 100.0), WIDE, &mut rng),
            length: 0.1,
        };
        let ruler = ruler_on(Calibration {
            scale: Some(scale),
            ..Calibration::pixels(1280, 720)
        });
        let [a, b] = [100.0, 600.0]
            .map(|x| Place::click(shaken(Point::new(x, 300.0), WIDE, &mut rng), WIDE));
        let length = ruler.unwrap().tape(a, b).unwrap().length;
        assert!(length.scale > 10.0 * length.placing);
        inside += holds(length.measured(), 0.1 * 500.0 / 30.0);
    }
    check("a long line with a short scale", inside, RUNS);
}

#[test]
fn ends_that_nearly_touch_have_a_length_but_no_direction() {
    let ruler = ruler_on(Calibration::pixels(640, 480)).unwrap();
    let mut rng = Noise::new(8);
    let middle = Point::new(200.0, 200.0);
    for gap in [0.0, 0.5, 1.5, 3.0] {
        let mut inside = 0;
        for _ in 0..RUNS {
            let a = Place::click(shaken(middle, CLICK_SIGMA, &mut rng), CLICK_SIGMA);
            let b = middle + Point::new(gap, 0.0);
            let b = Place::click(shaken(b, CLICK_SIGMA, &mut rng), CLICK_SIGMA);
            inside += holds(ruler.tape(a, b).unwrap().length.measured(), gap);
        }
        let share = f64::from(inside) / f64::from(RUNS);
        println!(
            "PASSMARK coverage of a {gap} px gap: {:.1} %",
            100.0 * share
        );
        assert!(share > 0.92, "{gap} {share}");
    }
    let at = |x: f64| Place::click(Point::new(x, 200.0), CLICK_SIGMA);
    let (a, b, far) = (at(200.0), at(201.0), at(300.0));
    assert_eq!(ruler.tape(a, b).unwrap().angle, None);
    assert_eq!(ruler.protractor(a, b, far), Err(MeasureError::TooClose));
}

#[test]
fn a_tool_rides_on_a_moving_object() {
    let ruler = ruler_on(Calibration::pixels(640, 480)).unwrap();
    let pivot = Point::new(320.0, 100.0);
    // A pendulum hanging from the pivot, lost in frame 3.
    let swing = |frame: usize| 0.4 * (0.3 * frame as f64).cos();
    let bob: BTreeMap<usize, Place> = (0..8)
        .filter(|f| *f != 3)
        .map(|f| {
            let at = Point::new(swing(f).sin(), swing(f).cos()) * 200.0;
            (f, Place::tracked(pivot + at, Cov2::round(0.05), NARROW))
        })
        .collect();
    let below = Place::click(pivot + Point::new(0.0, 150.0), NARROW);
    let ends = [
        End::Fixed(Place::click(pivot, NARROW)),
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
    ruler_on(Calibration {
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
    let near = Place::click(Point::new(640.0, 640.0), WIDE);
    let to = |y: f64| ruler.tape(near, Place::click(Point::new(640.0, y), WIDE));
    // The last is short of the horizon, but by less than a click could slip.
    for y in [100.0, 200.0, 256.0, 257.0, 258.0] {
        assert!(matches!(to(y), Err(MeasureError::OutOfReach)), "{y}");
    }
    let lengths: Vec<f64> = [500.0, 400.0, 300.0, 275.0]
        .iter()
        .map(|y| to(*y).unwrap().length.value)
        .collect();
    assert!(lengths.is_sorted(), "{lengths:?}");
}

#[test]
fn intervals_hold_near_the_horizon() {
    let near = Point::new(640.0, 640.0);
    for y in [380.0, 330.0, 300.0] {
        let far = Point::new(640.0, y);
        let exact = on_floor(FLOOR).tape(Place::click(near, WIDE), Place::click(far, WIDE));
        let truth = exact.unwrap().length.value;
        let mut rng = Noise::new(14);
        let (mut inside, mut read) = (0, 0);
        for _ in 0..RUNS {
            let ruler = on_floor(FLOOR.map(|p| shaken(p, WIDE, &mut rng)));
            let [a, b] = [near, far].map(|p| Place::click(shaken(p, WIDE, &mut rng), WIDE));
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
    let ruler = ruler_on(Calibration::pixels(640, 480)).unwrap();
    let good = Place::click(Point::new(5.0, 5.0), NARROW);
    let bad = Place::click(Point::new(f64::NAN, 5.0), NARROW);
    assert_eq!(ruler.tape(good, bad), Err(MeasureError::OutOfReach));
    let p = Point::new(9.0, 9.0);
    assert_eq!(ruler_on(ruled(p, p)).unwrap_err(), CalibrationError::NoLine);
}
