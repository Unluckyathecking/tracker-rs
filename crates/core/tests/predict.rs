//! Models against motions that are known exactly, and what they do with bad formulas.

use std::f64::consts::PI;
use std::time::{Duration, Instant};
use tracker_core::geom::{Measured, Point};
use tracker_core::predict::*;

const G: f64 = 9.81;

fn start() -> Start {
    Start {
        time: 0.5,
        place: Point::new(0.2, 1.5),
        velocity: Point::new(3.0, 4.0),
    }
}

/// As a graph asks for them: 300 even times, the first of which is the start.
fn times(from: f64, seconds: f64) -> Vec<f64> {
    (0..=300)
        .map(|k| from + seconds * f64::from(k) / 300.0)
        .collect()
}

fn case(numbers: &[f64]) -> Case {
    Case {
        start: start(),
        numbers: numbers.to_vec(),
        metres: 1.0,
        precision: 1e-6,
    }
}

/// Run it for 2 s and give the largest distance from the exact place.
fn worst(law: Law, formulas: [&str; 2], case: &Case, exact: impl Fn(f64) -> Point) -> f64 {
    let model = Model::parse(law, formulas).unwrap();
    let motion = model.run(case, &times(case.start.time, 2.0));
    assert_eq!(motion.stopped, None);
    assert_eq!(motion.moments.len(), 301);
    let off = |m: &Moment| m.place.distance(exact(m.time - case.start.time));
    let worst = motion.moments.iter().map(off).fold(0.0, f64::max);
    if let Some(error) = motion.error {
        // The estimate may not flatter. Below 1e-12 there is only rounding.
        assert!(worst <= error + 1e-12, "{worst:e}, said to be {error:e}");
        assert!(error < 2e-5, "{error:e}");
    }
    worst
}

#[test]
fn a_throw_is_exact_in_both_ways_to_say_it() {
    let exact = |t: f64| Point::new(0.2 + 3.0 * t, 1.5 + 4.0 * t - 0.5 * G * t * t);
    let throw = &READY[2];
    let as_places = worst(throw.law, throw.formulas, &case(&[G]), exact);
    let as_steps = worst(Law::Acceleration, ["0", "-g"], &case(&[G]), exact);
    let as_force = worst(Law::Force, ["0", "-m*g"], &case(&[0.3, G]), exact);
    assert!(as_places < 1e-13, "{as_places:e}");
    assert!(as_steps < 1e-12, "{as_steps:e}");
    assert!(as_force < 1e-12, "{as_force:e}");
}

#[test]
fn a_spring_is_followed_closely() {
    let (m, k, xr, yr): (f64, f64, f64, f64) = (0.25, 40.0, 0.1, 1.0);
    let w = (k / m).sqrt();
    let exact = |t: f64| {
        let (sin, cos) = (w * t).sin_cos();
        Point::new(
            xr + 0.1 * cos + 3.0 / w * sin,
            yr + 0.5 * cos + 4.0 / w * sin,
        )
    };
    let spring = &READY[4];
    let model = Model::parse(spring.law, spring.formulas).unwrap();
    assert_eq!(model.numbers(), ["m", "k", "xr", "yr"]);
    let off = worst(spring.law, spring.formulas, &case(&[m, k, xr, yr]), exact);
    assert!(off < 1e-7, "{off:e}");
}

#[test]
fn a_fall_with_linear_drag_is_followed_closely() {
    let b = 1.3;
    let exact = |t: f64| {
        let gone = (1.0 - (-b * t).exp()) / b;
        Point::new(0.2 + 3.0 * gone, 1.5 - G / b * t + (4.0 + G / b) * gone)
    };
    let formulas = ["-b*vx", "-g - b*vy"];
    let off = worst(Law::Acceleration, formulas, &case(&[b, G]), exact);
    assert!(off < 1e-7, "{off:e}");
}

#[test]
fn a_fall_through_air_from_rest_is_followed_closely() {
    let fall = &READY[3];
    let vmax: f64 = 5.0;
    let mut case = case(&[G, vmax]);
    case.start.velocity = Point::default();
    let exact = |t: f64| Point::new(0.2, 1.5 - vmax * vmax / G * (G * t / vmax).cosh().ln());
    let off = worst(fall.law, fall.formulas, &case, exact);
    assert!(off < 1e-7, "{off:e}");
}

/// A swing of any size takes `2 π sqrt(L/g) / M(1, cos(A/2))`, with the mean of Gauss.
#[test]
fn a_large_swing_takes_as_long_as_it_should() {
    let angle: f64 = 60.0_f64.to_radians();
    let (mut a, mut b) = (1.0, (angle / 2.0).cos());
    for _ in 0..8 {
        (a, b) = (0.5 * (a + b), f64::sqrt(a * b));
    }
    let period = 2.0 * PI * (1.0 / G).sqrt() / a;
    // The place along the arc stands in for the angle.
    let model = Model::parse(Law::Acceleration, ["-g*sin(x)", "0"]).unwrap();
    let mut case = case(&[G]);
    case.start = Start {
        place: Point::new(angle, 0.0),
        ..Start::default()
    };
    let motion = model.run(&case, &[0.0, period / 4.0, period]);
    let [_, quarter, whole] = motion.moments[..] else {
        panic!("{motion:?}");
    };
    assert!(quarter.place.x.abs() < 1e-7, "{quarter:?}");
    assert!((whole.place.x - angle).abs() < 1e-7, "{whole:?}");
}

#[test]
fn what_the_pendulum_says_about_large_swings_is_true() {
    let longer = |degrees: f64| {
        let (mut a, mut b) = (1.0, (degrees.to_radians() / 2.0).cos());
        for _ in 0..8 {
            (a, b) = (0.5 * (a + b), f64::sqrt(a * b));
        }
        100.0 * (1.0 / a - 1.0)
    };
    assert_eq!(format!("{:.1}", longer(20.0)), "0.8");
    assert_eq!(format!("{:.0}", longer(40.0)), "3");
    assert!(
        READY[5]
            .about
            .contains("at 20° a real one takes 0.8 % longer")
    );
    assert!(READY[5].about.contains("at 40° 3 %"));
}

#[test]
fn speeds_and_accelerations_belong_to_the_places() {
    let formulas = ["x0 + sin(3*t)", "y0 + t^3"];
    let model = Model::parse(Law::Place, formulas).unwrap();
    let motion = model.run(&case(&[]), &times(0.5, 2.0));
    for m in motion.moments {
        let (v, a) = (m.velocity.unwrap(), m.acceleration.unwrap());
        assert!((v.x - 3.0 * (3.0 * m.time).cos()).abs() < 1e-12);
        assert!((a.x + 9.0 * (3.0 * m.time).sin()).abs() < 1e-5, "{a:?}");
        assert!((a.y - 6.0 * m.time).abs() < 1e-5, "{a:?}");
    }
}

#[test]
fn newtons_know_the_unit_of_length() {
    let model = Model::parse(Law::Force, ["1", "0"]).unwrap();
    let mut case = case(&[2.0]);
    case.metres = 0.01;
    // 1 N on 2 kg is 0.5 m/s², which is 50 cm/s².
    let motion = model.run(&case, &[0.5, 1.5]);
    let a = motion.moments[0].acceleration.unwrap();
    assert!((a.x - 50.0).abs() < 1e-9);
    for mass in [0.0, -1.0, f64::NAN] {
        case.numbers = vec![mass];
        let motion = model.run(&case, &[0.5, 1.5]);
        assert_eq!(motion.stopped, Some(Stopped::NoValue(0.5)), "{mass}");
    }
}

#[test]
fn a_model_begins_at_its_start() {
    for (law, formulas) in [(Law::Place, ["t", "t"]), (Law::Acceleration, ["0", "0"])] {
        let model = Model::parse(law, formulas).unwrap();
        let motion = model.run(&case(&[]), &[0.0, 0.4, 0.5, 0.7]);
        let times: Vec<f64> = motion.moments.iter().map(|m| m.time).collect();
        assert_eq!(times, [0.5, 0.7]);
        assert!(model.run(&case(&[]), &[]).moments.is_empty());
    }
}

#[test]
fn it_says_where_a_motion_has_no_value() {
    let stops = |law, formulas, numbers: &[f64]| {
        let model = Model::parse(law, formulas).unwrap();
        let motion = model.run(&case(numbers), &times(0.5, 2.0));
        assert!(motion.moments.len() < 301);
        motion.stopped.unwrap()
    };
    let Stopped::NoValue(at) = stops(Law::Place, ["sqrt(1 - t)", "0"], &[]) else {
        panic!();
    };
    assert!((at - 1.0).abs() < 0.01, "{at}");
    let ends = stops(Law::Acceleration, ["sqrt(1 - t)", "0"], &[]);
    let (Stopped::NoValue(at) | Stopped::TooQuick(at)) = ends else {
        panic!("{ends:?}");
    };
    assert!((at - 1.0).abs() < 1e-3, "{at}");
    // It runs away to no end within the time: v = 1/(1/3 - t).
    let ends = stops(Law::Acceleration, ["vx^2", "0"], &[]);
    let (Stopped::NoValue(at) | Stopped::TooQuick(at)) = ends else {
        panic!("{ends:?}");
    };
    assert!((at - 0.5 - 1.0 / 3.0).abs() < 0.01, "{at}");
}

#[test]
fn a_push_that_comes_and_goes_is_not_lost() {
    // 10 m/s² from 1.0 s to 1.1 s, which gives 1 m/s.
    let push = "10*(abs(t-1)/(t-1) - abs(t-1.1)/(t-1.1))/2";
    let model = Model::parse(Law::Acceleration, [push, "0"]).unwrap();
    let mut case = case(&[]);
    case.start.velocity = Point::default();
    let motion = model.run(&case, &times(0.5, 1.9999));
    let last = motion.moments.last().unwrap();
    let exact = 0.2 + 0.05 + (last.time - 1.1);
    let off = (last.place.x - exact).abs();
    assert!(off < 1e-5, "{off:e} {:?}", motion.error);
}

/// Formulas that would take for ever, or nearly. A test runs beside others, so the time
/// allowed is far more than it takes.
#[test]
fn hard_formulas_end_soon() {
    let long = format!("sin(1e9*t{})", " + sin(x)".repeat(100));
    let deep = format!("{}1e9*t*x{}", "sin(".repeat(40), ")".repeat(40));
    for formulas in [
        ["1e12*sin(1e9*t)", "1e12*cos(1e9*x)"],
        ["-1e9*vx", "-1e12*y"],
        // Friction that turns round without end.
        ["-1e4*vx/abs(vx)", "0"],
        [&long, &long],
        [&deep, &deep],
        ["x^x^x", "1/y"],
        ["1e300*x", "-1e300*y"],
    ] {
        let begun = Instant::now();
        let model = Model::parse(Law::Acceleration, formulas).unwrap();
        let motion = model.run(&case(&[]), &times(0.5, 100.0));
        let took = begun.elapsed();
        println!("{took:?} {:?} {:.20}", motion.stopped, formulas[0]);
        assert!(motion.stopped.is_some(), "{formulas:?}");
        assert!(took < Duration::from_secs(10), "{took:?} for {formulas:?}");
    }
    let many: Vec<f64> = (0..1_000_000).map(f64::from).collect();
    let place = Model::parse(Law::Place, [&long.replace('x', "t"), "0"]).unwrap();
    let begun = Instant::now();
    let motion = place.run(&case(&[]), &many);
    println!("{:?} places", begun.elapsed());
    assert!(matches!(motion.stopped, Some(Stopped::TooLong(_))));
    assert!(begun.elapsed() < Duration::from_secs(10));
}

#[test]
fn numbers_out_of_all_measure_do_no_harm() {
    let model = Model::parse(Law::Acceleration, ["-k*x", "vy"]).unwrap();
    for bad in [0.0, 1e300, -1e300, f64::NAN, f64::INFINITY] {
        for k in 0..4 {
            let mut case = case(&[1.0]);
            match k {
                0 => case.numbers = vec![bad],
                1 => case.start.place.x = bad,
                2 => case.start.velocity.y = bad,
                _ => case.precision = bad,
            }
            let motion = model.run(&case, &times(0.5, 2.0));
            let are_sane = |m: &Moment| m.place.x.is_finite() && m.place.y.is_finite();
            assert!(motion.moments.iter().all(are_sane));
        }
    }
    let nobody = model.run(&case(&[]), &[0.5]);
    assert!(nobody.stopped.is_some());
}

#[test]
fn wrong_formulas_are_told_in_words() {
    let wrong = |law, formulas| Model::parse(law, formulas).unwrap_err();
    let w = wrong(Law::Place, ["x0 + ", "0"]);
    assert_eq!((w.formula, w.at.is_some()), (0, true));
    let w = wrong(Law::Place, ["x0", "2*(t"]);
    assert_eq!(w.formula, 1);
    let w = wrong(Law::Place, ["x0", "y - 1"]);
    assert_eq!((w.formula, w.at), (1, Some(0)));
    assert!(w.why.contains("only use the time t, not y"), "{w}");
    let w = wrong(Law::Acceleration, ["0", "2 × ay"]);
    assert_eq!(w.at, Some(4));
    assert!(w.why.contains("ay is what this works out"), "{w}");
    let names: Vec<String> = (0..13).map(|k| format!("k{k}")).collect();
    let w = wrong(Law::Place, [&names.join("+"), "0"]);
    assert!(w.why.contains("at most 12 numbers"), "{w}");
    assert!(Model::parse(Law::Place, [&names[..12].join("+"), "0"]).is_ok());
}

#[test]
fn it_tells_which_parts_of_the_start_matter() {
    let uses = |law, formulas| Model::parse(law, formulas).unwrap().uses();
    let place = uses(Law::Place, ["x0 + vx0*t", "3"]);
    assert_eq!(place, [true, true, false, true, false]);
    assert_eq!(uses(Law::Acceleration, ["0", "0"]), [true; 5]);
}

#[test]
fn every_ready_model_runs_in_any_unit_and_names_its_numbers() {
    for metres in [1.0, 0.01, 0.001] {
        let given = Given {
            metres,
            start: Start {
                time: 0.0,
                place: Point::new(0.3 / metres, 0.0),
                velocity: Point::new(1.0 / metres, 0.0),
            },
            low: Point::new(-0.3 / metres, 0.0),
            high: Point::new(0.3 / metres, 1.0 / metres),
        };
        for ready in &READY {
            let model = Model::parse(ready.law, ready.formulas).unwrap();
            assert_eq!(model.numbers().len(), ready.numbers.len(), "{}", ready.name);
            let first = |name: &String| ready.first(name, &given).expect(name);
            let case = Case {
                start: given.start,
                numbers: model.numbers().iter().map(first).collect(),
                metres,
                precision: 1e-6 / metres,
            };
            let motion = model.run(&case, &times(0.0, 2.0));
            assert_eq!(motion.stopped, None, "{}", ready.name);
            // The pendulum is let go where the object is, and the others begin there.
            let off = motion.moments[0].place.distance(given.start.place);
            let allowed = if ready.name == "Pendulum" { 0.06 } else { 1e-9 };
            assert!(off * metres < allowed, "{}: {off}", ready.name);
            let same = Ready::with(ready.law, ready.formulas).unwrap();
            assert_eq!(same.name, ready.name);
        }
    }
    assert!(Ready::with(Law::Place, ["0", "0"]).is_none());
}

fn pair(off: f64, sigma: f64) -> Pair {
    Pair {
        point: [1.0, 2.0].map(|value| Measured { value, sigma }),
        model: Point::new(1.0 + off, 2.0),
        sigma: Some([sigma, 0.0]),
    }
}

#[test]
fn distances_are_counted_against_the_plus_minus() {
    // ± is 1.96 times 0.1 here.
    let pairs = [pair(0.19, 0.1), pair(-0.3, 0.1), pair(0.0, 0.0)];
    let found = apart(&pairs).unwrap();
    assert_eq!(found.points, 3);
    assert_eq!(found.farthest, 1);
    assert!((found.largest - 0.3).abs() < 1e-12);
    assert!((found.worst - 3.0).abs() < 1e-9);
    let typical = ((0.19_f64.powi(2) + 0.09) / 3.0).sqrt();
    assert!((found.typical - typical).abs() < 1e-12);
    // One that the model starts from is not judged, even if the model is right on it. Nor
    // is one whose error nobody can tell.
    assert_eq!((found.along[0].judged, found.along[0].within), (2, 1));
    assert_eq!(found.along[1].judged, 0);
    let unknown = Pair {
        sigma: None,
        ..pair(9.0, 0.1)
    };
    assert_eq!(apart(&[unknown]).unwrap().along[0].judged, 0);
    assert_eq!(apart(&[]), None);
}

/// `count` points of which the last ones are this many standard uncertainties off.
fn told(count: usize, off: &[f64]) -> Verdict {
    let on = std::iter::repeat_n(0.5, count - off.len());
    let pairs = on.chain(off.iter().copied());
    let pairs: Vec<Pair> = pairs.map(|off| pair(0.01 * off, 0.01)).collect();
    apart(&pairs).unwrap().verdict()
}

#[test]
fn one_point_far_away_is_never_chance() {
    // 5 m where the ± is 2 cm, as when a throw is caught.
    for (count, far) in [(5, 1), (10, 1), (60, 6), (100, 9), (9000, 1)] {
        assert_eq!(told(count, &vec![500.0; far]), Verdict::Beyond, "{count}");
    }
}

#[test]
fn a_few_near_misses_are_chance_and_many_are_unclear() {
    assert_eq!(told(20, &[]), Verdict::Explained);
    assert_eq!(told(20, &[2.1]), Verdict::Explained);
    assert_eq!(told(100, &[2.5; 9]), Verdict::Explained);
    assert_eq!(told(100, &[2.5; 10]), Verdict::Unclear);
    // One bad start puts all of them off together.
    assert_eq!(told(60, &[2.2; 60]), Verdict::Unclear);
}

#[test]
fn a_few_points_say_nothing() {
    assert_eq!(told(4, &[]), Verdict::TooFew);
    assert_eq!(told(4, &[500.0]), Verdict::TooFew);
    assert_eq!(told(5, &[]), Verdict::Explained);
}

#[test]
fn a_number_before_a_name_does_not_hide_it() {
    for (law, text, at) in [
        (Law::Place, "2x", 1),
        (Law::Place, "1 + 2vy", 5),
        (Law::Place, "1.5x", 3),
        (Law::Place, "2e3x", 3),
        (Law::Force, "3ax", 1),
    ] {
        let wrong = Model::parse(law, [text, "0"]).unwrap_err();
        assert_eq!(wrong.at, Some(at), "{text}: {wrong}");
    }
    let fine = Model::parse(Law::Place, ["2t + 1e-3 + 2x0", "3k + 1e5"]).unwrap();
    assert_eq!(fine.numbers(), ["k"]);
}
