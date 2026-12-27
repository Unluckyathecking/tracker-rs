//! The circle tool against exact circles.

use std::collections::BTreeMap;
use tracker_core::calibration::{CLICK_SIGMA, Calibration, Scale};
use tracker_core::geom::{Cov2, Point};
use tracker_core::measure::{Circle, End, MeasureError, Place, Ruler, by_frame};
use tracker_core::project::{Clip, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const RUNS: u32 = 10_000;
/// Metres to a pixel.
const PIXEL: f64 = 0.002;
const CENTRE: Point = Point::new(640.0, 400.0);

/// Directions evenly along an arc, in degrees.
fn evenly([from, to]: [f64; 2], count: u32) -> Vec<f64> {
    (0..count)
        .map(|i| from + (to - from) * f64::from(i) / f64::from(count - 1))
        .collect()
}

/// Places in the given directions on a circle of `radius` pixels, shaken by
/// `sigma`. They are stated to be as good as clicks can be.
fn places(radius: f64, degrees: &[f64], sigma: f64, rng: &mut Noise) -> Vec<Place> {
    degrees
        .iter()
        .map(|turn| {
            let turn = turn.to_radians();
            let at = Point::new(turn.cos(), -turn.sin()) * radius;
            Place::click(CENTRE + at + shake(rng) * sigma, CLICK_SIGMA)
        })
        .collect()
}

fn shake(rng: &mut Noise) -> Point {
    Point::new(rng.gaussian(), rng.gaussian())
}

/// A 200 pixel scale line, with the origin a known way from the centre.
fn ruler(rng: Option<&mut Noise>) -> Ruler {
    let mut ends = [Point::new(100.0, 100.0), Point::new(100.0, 300.0)];
    if let Some(rng) = rng {
        let error = Calibration::pixels(1280, 720).click_error();
        ends = ends.map(|p| p + shake(rng) * error);
    }
    let origin = CENTRE + Point::new(-100.0, 50.0);
    Ruler::new(&project(ends, Some(origin))).unwrap()
}

fn project(ends: [Point; 2], origin: Option<Point>) -> Project {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 1280,
        height: 720,
        frames: 100,
        rate: 30.0,
    };
    Project {
        calibration: Calibration {
            scale: Some(Scale::Line {
                a: ends[0],
                b: ends[1],
                length: 200.0 * PIXEL,
            }),
            origin,
            ..Calibration::pixels(1280, 720)
        },
        ..Project::new(clip)
    }
}

/// Until the axes are placed, zero is on the first mark.
#[test]
fn a_centre_counts_from_zero_and_a_radius_does_not_depend_on_it() {
    let mut project = project([Point::new(100.0, 100.0), Point::new(100.0, 300.0)], None);
    project.objects.push(TrackedObject::new("A"));
    let rim = places(250.0, &evenly([0.0, 330.0], 12), 0.0, &mut Noise::new(2));
    let mut check = |frame: usize, mark: Point| {
        project.put(0, frame, Mark::by_hand(frame as f64, mark, 5.0));
        let found = Ruler::new(&project).unwrap().circle(&rim).unwrap();
        let expected = Point::new(CENTRE.x - mark.x, mark.y - CENTRE.y) * PIXEL;
        assert!(found.centre.distance(expected) < 1e-8, "{found:?}");
        found.radius
    };
    let (late, early) = (
        check(20, Point::new(700.0, 90.0)),
        check(10, Point::new(30.0, 600.0)),
    );
    assert!((late.value - 0.5).abs() < 1e-8);
    for (a, b) in [
        (late.value, early.value),
        (late.placing, early.placing),
        (late.scale, early.scale),
    ] {
        assert!((a - b).abs() < 1e-7, "{late:?} {early:?}");
    }
}

#[test]
fn exact_points_give_the_exact_circle() {
    let mut rng = Noise::new(1);
    for (degrees, count) in [
        ([0.0, 240.0], 3),
        ([0.0, 330.0], 12),
        ([80.0, 100.0], 6),
        ([-10.0, 200.0], 5),
    ] {
        let found = ruler(None)
            .circle(&places(250.0, &evenly(degrees, count), 0.0, &mut rng))
            .unwrap();
        assert!((found.radius.value - 0.5).abs() < 1e-8, "{found:?}");
        let truth = Point::new(100.0, 50.0) * PIXEL;
        assert!(found.centre.distance(truth) < 1e-8, "{found:?}");
        assert_eq!(found.spread.is_some(), count > 3);
        assert!(found.spread.unwrap_or(0.0) < 1e-8);
    }
}

/// Share of circles whose intervals hold the true radius and centre, and the
/// share of runs that gave a circle at all.
fn coverage(radius: f64, degrees: &[f64], sigma: f64) -> ([f64; 3], f64) {
    let mut rng = Noise::new(31);
    let mut inside = [0u32; 3];
    let mut read = 0;
    for _ in 0..RUNS {
        let points = places(radius, degrees, sigma, &mut rng);
        let Ok(found) = ruler(Some(&mut rng)).circle(&points) else {
            continue;
        };
        read += 1;
        let Circle {
            centre, centre_cov, ..
        } = found;
        let r = found.radius.measured();
        let miss = [
            (r.value - radius * PIXEL) / r.sigma,
            (centre.x - 100.0 * PIXEL) / centre_cov.sigma_x(),
            (centre.y - 50.0 * PIXEL) / centre_cov.sigma_y(),
        ];
        for k in 0..3 {
            inside[k] += u32::from(miss[k].abs() < 1.96);
        }
    }
    (
        inside.map(|n| f64::from(n) / f64::from(read.max(1))),
        f64::from(read) / f64::from(RUNS),
    )
}

#[test]
fn stated_intervals_hold_the_truth() {
    for (name, radius, degrees, count, sigma) in [
        ("three points", 200.0, [0.0, 240.0], 3, CLICK_SIGMA),
        ("a whole circle", 200.0, [0.0, 330.0], 12, CLICK_SIGMA),
        ("four clicks", 200.0, [0.0, 240.0], 4, CLICK_SIGMA),
        ("a quarter circle", 250.0, [20.0, 110.0], 5, CLICK_SIGMA),
        ("a 30 degree arc", 300.0, [70.0, 100.0], 8, CLICK_SIGMA),
        ("clicks twice as rough", 200.0, [0.0, 330.0], 15, 1.0),
    ] {
        let (found, read) = coverage(radius, &evenly(degrees, count), sigma);
        println!("PASSMARK coverage of radius and centre, {name}: {found:.3?}");
        assert!(read > 0.99, "{name}: only {read} gave a circle");
        for share in found {
            assert!((0.90..=0.98).contains(&share), "{name} {found:?}");
        }
    }
}

#[test]
fn rough_clicks_on_a_circle_are_not_said_to_be_off_it() {
    for (count, sigma, most) in [(4, CLICK_SIGMA, 0.001), (4, 1.0, 0.005), (8, 1.0, 0.005)] {
        let mut rng = Noise::new(8);
        let ruler = ruler(None);
        let mut off = 0;
        for _ in 0..RUNS {
            let points = places(200.0, &evenly([0.0, 240.0], count), sigma, &mut rng);
            off += u32::from(ruler.circle(&points).unwrap().is_off);
        }
        let share = f64::from(off) / f64::from(RUNS);
        println!("PASSMARK {count} clicks, {sigma} px off: {share:.4} said to be off a circle");
        assert!(share < most, "{count} {sigma} {share}");
    }
}

#[test]
fn clicks_round_a_square_or_an_ellipse_are_off_a_circle() {
    let ruler = ruler(None);
    let seen = |at: &dyn Fn(f64) -> Point| {
        let turns = evenly([0.0, 315.0], 8);
        let place = |turn: &f64| Place::click(CENTRE + at(turn.to_radians()), CLICK_SIGMA);
        let places: Vec<Place> = turns.iter().map(place).collect();
        ruler.circle(&places).unwrap()
    };
    let ellipse = seen(&|t| Point::new(200.0 * t.cos(), 150.0 * t.sin()));
    let square =
        seen(&|t| Point::new(t.cos(), t.sin()) * (150.0 / t.cos().abs().max(t.sin().abs())));
    let round = seen(&|t| Point::new(t.cos(), t.sin()) * 200.0);
    assert!(ellipse.is_off && square.is_off && !round.is_off);
    assert!((round.reach.to_degrees() - 315.0).abs() < 1e-6);
}

/// The largest share of attempts that gave a circle whose interval for the radius
/// or a coordinate of the centre misses the truth.
fn wrong((inside, read): ([f64; 3], f64)) -> f64 {
    inside
        .map(|share| (1.0 - share) * read)
        .into_iter()
        .fold(0.0, f64::max)
}

#[test]
fn a_few_rough_clicks_are_not_trusted_too_far() {
    for count in [4, 5, 6, 8] {
        let (found, read) = coverage(200.0, &evenly([0.0, 240.0], count), 1.0);
        println!("PASSMARK coverage of radius and centre, {count} rough clicks: {found:.3?}");
        assert!(read > 0.99, "{count}: only {read} gave a circle");
        for share in found {
            assert!(share >= 0.9, "{count} {found:?}");
        }
    }
}

#[test]
fn short_arcs_are_refused_before_they_mislead() {
    for arc in [
        6.0, 8.0, 10.0, 11.0, 12.0, 13.0, 14.0, 16.0, 18.0, 20.0, 22.0,
    ] {
        let tried = coverage(
            300.0,
            &evenly([90.0 - arc / 2.0, 90.0 + arc / 2.0], 8),
            CLICK_SIGMA,
        );
        let (found, read) = tried;
        println!(
            "PASSMARK {arc} degree arc: shown and wrong {:.3}, shown {read:.3}, \
             coverage of radius and centre {found:.3?}",
            wrong(tried)
        );
        assert!(wrong(tried) < 0.05, "{arc} {tried:?}");
        // Where most are shown, nearly all of those must hold too.
        if arc >= 16.0 {
            for share in found {
                assert!((0.9..=0.98).contains(&share), "{arc} {found:?}");
            }
        }
    }
}

#[test]
fn clicks_that_nearly_touch_do_not_make_a_confident_circle() {
    let at = |x: f64, y: f64| Place::click(Point::new(300.0 + x, 300.0 + y), CLICK_SIGMA);
    let corner = [at(0.0, 0.0), at(0.0, 1.0), at(300.0, 0.0)];
    assert_eq!(ruler(None).circle(&corner), Err(MeasureError::TooCrowded));

    for radius in [60.0, 300.0] {
        for third in [60.0, 120.0, 180.0] {
            for gap in [1.0_f64, 3.0, 5.0, 10.0, 20.0, 40.0] {
                let beside = (gap / radius).to_degrees();
                let tried = coverage(radius, &[0.0, beside, third], CLICK_SIGMA);
                println!(
                    "PASSMARK clicks {gap} px apart, third at {third} degrees, radius {radius}: \
                     shown and wrong {:.3}, shown {:.3}",
                    wrong(tried),
                    tried.1
                );
                assert!(wrong(tried) < 0.06, "{radius} {third} {gap} {tried:?}");
            }
        }
    }
    let step = (1.0_f64 / 300.0).to_degrees();
    let clusters = [
        0.0,
        step,
        2.0 * step,
        120.0,
        120.0 + step,
        120.0 + 2.0 * step,
    ];
    let tried = coverage(300.0, &clusters, CLICK_SIGMA);
    println!("PASSMARK two clusters of three clicks: {tried:.3?}");
    assert!(wrong(tried) < 0.05, "{tried:?}");
    for count in [3, 4, 6, 12] {
        // Clicks on one spot make no circle, so any that is shown is wrong.
        let (_, read) = coverage(0.0, &vec![0.0; count], CLICK_SIGMA);
        println!("PASSMARK {count} clicks on one spot: shown {read:.3}");
        assert!(read < 0.05, "{count} {read}");
    }
}

#[test]
fn a_small_circle_in_a_small_picture_is_measured() {
    for (radius, count) in [(12.0, 3), (12.0, 6), (8.0, 6), (8.0, 12)] {
        let round = [0.0, 360.0 - 360.0 / f64::from(count)];
        let (found, read) = coverage(radius, &evenly(round, count), CLICK_SIGMA);
        println!(
            "PASSMARK {count} clicks round a circle of {radius} px: shown {read:.3}, \
             coverage {found:.3?}"
        );
        assert!(read > 0.9, "{radius} {count} {read}");
        for share in found {
            assert!(share >= 0.9, "{radius} {count} {found:?}");
        }
    }
}

#[test]
fn a_circle_rides_on_moving_points() {
    // Four marks on the rim of a wheel that rolls along, one lost in frame 2.
    let middle = |frame: usize| CENTRE + Point::new(12.0 * frame as f64, 0.0);
    let marks: Vec<BTreeMap<usize, Place>> = (0..4)
        .map(|mark| {
            (0..5)
                .filter(|frame| (mark, *frame) != (1, 2))
                .map(|frame| {
                    let turn = 1.4 * f64::from(mark) + 0.12 * frame as f64;
                    let at = Point::new(turn.cos(), turn.sin()) * 100.0;
                    (
                        frame,
                        Place::tracked(middle(frame) + at, Cov2::round(0.05), CLICK_SIGMA),
                    )
                })
                .collect()
        })
        .collect();
    let ends: Vec<End> = marks.iter().map(End::Moving).collect();
    let ruler = ruler(None);
    for (frame, circle) in by_frame(&ends, 0..5, |p| ruler.circle(p)) {
        if frame == 2 {
            assert_eq!(circle, Err(MeasureError::NotSeen));
            continue;
        }
        let circle = circle.unwrap();
        let truth = Point::new(100.0 + 12.0 * frame as f64, 50.0) * PIXEL;
        assert!(circle.centre.distance(truth) < 1e-8);
        assert!((circle.radius.value - 100.0 * PIXEL).abs() < 1e-8);
    }
}

#[test]
fn points_that_make_no_circle_are_refused() {
    let ruler = ruler(None);
    let mut rng = Noise::new(6);
    let two = places(200.0, &[0.0, 90.0], 0.0, &mut rng);
    assert_eq!(ruler.circle(&two), Err(MeasureError::TooFewPoints));

    let line = |y: f64| Place::click(Point::new(100.0 + y, 200.0 + 2.0 * y), CLICK_SIGMA);
    let straight = [0.0, 50.0, 90.0, 200.0].map(line);
    assert_eq!(ruler.circle(&straight), Err(MeasureError::TooStraight));
    assert_eq!(ruler.circle(&[line(3.0); 5]), Err(MeasureError::TooCrowded));

    // Clicks along a straight edge are never exactly straight.
    let mut found = 0;
    for _ in 0..RUNS {
        let edge: Vec<Place> = (0..6)
            .map(|i| Point::new(100.0 + 60.0 * f64::from(i), 300.0) + shake(&mut rng) * CLICK_SIGMA)
            .map(|at| Place::click(at, CLICK_SIGMA))
            .collect();
        found += u32::from(ruler.circle(&edge).is_ok());
    }
    assert!(found < RUNS / 1000, "{found}");
}
