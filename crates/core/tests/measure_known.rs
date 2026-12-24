//! Measuring with axes set from known points, against exact geometry.

use std::f64::consts::PI;
use tracker_core::calibration::Calibration;
use tracker_core::geom::Point;
use tracker_core::measure::known::{Known, from_one_point, from_two_points};
use tracker_core::measure::{Place, Ruler};
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RUNS: u32 = 2000;
const TILT: f64 = -0.35;
/// The error of a click in a picture 1280 pixels wide.
const CLICK: f64 = 1280.0 / 800.0;

/// 180 pixels to the metre, on tilted axes whose origin is off the picture.
fn see(world: Point) -> Point {
    let flat = world.rotated(TILT) * 180.0;
    Point::new(-150.0 + flat.x, 520.0 - flat.y)
}

fn shaken(p: Point, rng: &mut Noise) -> Point {
    p + Point::new(rng.gaussian(), rng.gaussian()) * CLICK
}

fn plain() -> Calibration {
    Calibration::pixels(1280, 720)
}

/// Coverage of a line's length and direction and of a circle's centre and radius,
/// with every click made again in each run.
fn check(name: &str, ruler: impl Fn(&mut Noise) -> Ruler) {
    let mut rng = Noise::new(9);
    let (from, to) = (Point::new(1.0, 2.0), Point::new(3.6, 2.9));
    let (centre, radius) = (Point::new(3.5, 1.5), 0.55);
    let line = to - from;
    let mut inside = [0u32; 5];
    for _ in 0..RUNS {
        let ruler = ruler(&mut rng);
        let [a, b] = [from, to].map(|p| Place::click(shaken(see(p), &mut rng), CLICK));
        let tape = ruler.tape(a, b).unwrap();
        let rim: Vec<Place> = (0..12)
            .map(|i| centre + Point::new(radius, 0.0).rotated(PI * f64::from(i) / 6.0))
            .map(|p| Place::click(shaken(see(p), &mut rng), CLICK))
            .collect();
        let circle = ruler.circle(&rim).unwrap();
        let (length, angle) = (tape.length.measured(), tape.angle.unwrap().measured());
        let size = circle.radius.measured();
        let (middle, cov) = (circle.centre, circle.centre_cov);
        for (k, (value, truth, sigma)) in [
            (length.value, line.length(), length.sigma),
            (angle.value, line.y.atan2(line.x), angle.sigma),
            (middle.x, centre.x, cov.sigma_x()),
            (middle.y, centre.y, cov.sigma_y()),
            (size.value, radius, size.sigma),
        ]
        .into_iter()
        .enumerate()
        {
            inside[k] += u32::from((value - truth).abs() < 1.96 * sigma);
        }
    }
    let shares = inside.map(|n| f64::from(n) / f64::from(RUNS));
    println!(
        "PASSMARK coverage of length, direction, centre and radius, axes from {name}: {shares:.3?}"
    );
    for share in shares {
        assert!((0.90..=0.98).contains(&share), "{name} {shares:?}");
    }
}

fn known(world: Point, rng: &mut Noise) -> Known {
    Known {
        pixel: shaken(see(world), rng),
        world,
    }
}

#[test]
fn stated_intervals_allow_for_the_clicks_that_set_the_axes() {
    // 121 pixels apart, under a line of 495.
    check("two points", |rng| {
        let [a, b] = [Point::new(2.0, 1.0), Point::new(2.6, 1.3)].map(|p| known(p, rng));
        from_two_points(&plain(), a, b).unwrap().ruler().unwrap()
    });
    check("a point and the origin", |rng| {
        let placed = Calibration {
            origin: Some(shaken(see(Point::default()), rng)),
            ..plain()
        };
        let point = known(Point::new(1.2, 0.7), rng);
        from_one_point(&placed, point).unwrap().ruler().unwrap()
    });
}

#[test]
fn the_axes_stay_where_known_points_put_them() {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 1280,
        height: 720,
        frames: 100,
        rate: 30.0,
    });
    project.objects.push(TrackedObject::new("A"));
    let mark = |project: &mut Project, frame: usize, x: f64| {
        let at = Point::new(x, 300.0);
        project.put(0, frame, Mark::by_hand(frame as f64, at, 5.0));
    };
    // Until now zero is on this mark.
    mark(&mut project, 20, 700.0);
    let exact = |x: f64, y: f64| Known {
        pixel: see(Point::new(x, y)),
        world: Point::new(x, y),
    };
    let points = [exact(2.0, 1.0), exact(2.6, 1.3)];
    let placed = from_two_points(&project.calibration, points[0], points[1]).unwrap();
    project.calibration = placed.calibration.clone();
    mark(&mut project, 10, 90.0);

    assert!(project.zero().place.distance(see(Point::default())) < 1e-9);
    let mapping = project.mapping().unwrap();
    let elsewhere = Point::new(3.3, -0.7);
    assert!(mapping.to_world(see(elsewhere)).distance(elsewhere) < 1e-9);

    let [a, b] = [Point::new(1.0, 2.0), Point::new(3.6, 2.9)].map(|p| Place::click(see(p), CLICK));
    let tapes =
        [placed.ruler(), Ok(Ruler::new(&project).unwrap())].map(|r| r.unwrap().tape(a, b).unwrap());
    let angles = tapes.map(|tape| tape.angle.unwrap());
    let truth = Point::new(2.6, 0.9);
    for (tape, angle) in tapes.iter().zip(angles) {
        assert!((tape.length.value - truth.length()).abs() < 1e-9);
        assert!((angle.value - truth.y.atan2(truth.x)).abs() < 1e-9);
    }
    // Only the ruler that comes with the points knows that they set the direction.
    assert!(angles[0].scale > 1e-3 && angles[1].scale < 1e-9);
}

#[test]
fn coordinates_that_grow_downwards_show_as_a_tilt() {
    // Level axes, as on a page: the first point is higher and has the smaller y.
    let at = |x: f64, y: f64| Known {
        pixel: Point::new(1000.0 * x, 1000.0 * y),
        world: Point::new(x, y),
    };
    let placed = from_two_points(&plain(), at(0.1, 0.1), at(0.4, 0.3)).unwrap();
    // Twice the slope of the line between them, rather than none.
    let expected = -2.0 * 0.2_f64.atan2(0.3);
    assert!((placed.tilt.value - expected).abs() < 1e-12);
    assert!(placed.tilt.sigma < 0.01);
}
