//! Typed curves against certified answers, the built-in fits and known truth.

use std::time::Instant;
use tracker_core::custom::{Curve, CustomError, CustomFit, Warning, fit};
use tracker_core::expr::MAX_LENGTH;
use tracker_core::fit::{self as standard, Datum, Model};
use tracker_core::geom::{Measured, small_sample_widening};
use tracker_core::synth::Noise;

fn points(n: usize, sigma: f64, rng: &mut Noise, f: impl Fn(f64) -> f64) -> Vec<Datum> {
    (0..n)
        .map(|i| {
            // The first is at 0 exactly, where the built-in curves start.
            let time = (i as f64 + if i == 0 { 0.0 } else { 0.3 * rng.uniform() }) / 30.0;
            Datum {
                time,
                value: f(time) + sigma * rng.gaussian(),
                sigma,
            }
        })
        .collect()
}

fn run(text: &str, data: &[Datum], start: &[f64]) -> Result<CustomFit, CustomError> {
    fit(&Curve::parse(text, "t").unwrap(), data, start)
}

/// One of the problems in `nist.txt`.
struct Problem {
    name: String,
    curve: Curve,
    starts: [Vec<f64>; 2],
    /// Certified value and standard deviation.
    answers: Vec<Measured>,
    squares: f64,
    data: Vec<Datum>,
}

fn problems() -> Vec<Problem> {
    let number = |s: &str| -> f64 { s.parse().unwrap() };
    let text = include_str!("data/nist.txt");
    let read = |block: &str| {
        let lines = |key: &str| -> Vec<String> {
            let of_kind = block.lines().filter_map(|l| l.strip_prefix(key));
            of_kind.map(|l| l.trim().to_owned()).collect()
        };
        let curve = Curve::parse(&lines("curve")[0], "x").unwrap();
        let rows = lines("parameter");
        // In the order in which the curve mentions them.
        let table: Vec<[f64; 4]> = curve
            .parameters
            .iter()
            .map(|name| {
                let row = rows.iter().find(|r| r.starts_with(name.as_str())).unwrap();
                let numbers: Vec<f64> = row.split(' ').skip(1).map(number).collect();
                numbers.try_into().unwrap()
            })
            .collect();
        let values: Vec<f64> = lines("data")
            .iter()
            .flat_map(|l| l.split(' ').map(number).collect::<Vec<_>>())
            .collect();
        Problem {
            name: block.lines().next().unwrap().to_owned(),
            curve,
            starts: [0, 1].map(|k| table.iter().map(|row| row[k]).collect()),
            answers: table.iter().map(|r| Measured::new(r[2], r[3])).collect(),
            squares: number(&lines("squares")[0]),
            data: values
                .chunks(2)
                .map(|p| Datum {
                    time: p[0],
                    value: p[1],
                    sigma: 1.0,
                })
                .collect(),
        }
    };
    // Not at blank lines, which git writes differently on Windows.
    text.split("problem ").skip(1).map(read).collect()
}

/// Fewest digits in agreement over all parameters and their uncertainties.
fn digits(found: &CustomFit, problem: &Problem) -> f64 {
    let count = problem.answers.len();
    let widening = small_sample_widening(problem.data.len() - count);
    let agree = |a: f64, b: f64| -((a - b).abs() / b.abs()).max(1e-11).log10();
    found
        .parameters
        .iter()
        .zip(&problem.answers)
        .map(|(f, c)| agree(f.value, c.value).min(agree(f.sigma / widening, c.sigma)))
        .fold(f64::INFINITY, f64::min)
}

/// Starting values so far off that the search gives up. It has to say so.
const TOO_FAR: &str = "MGH10 from start 1";

#[test]
fn certified_fits_are_reproduced() {
    let problems = problems();
    assert_eq!(problems.len(), 14);
    let mut wrong = Vec::new();
    for problem in &problems {
        for (k, start) in problem.starts.iter().enumerate() {
            let outcome = fit(&problem.curve, &problem.data, start);
            let label = format!("{} from start {}", problem.name, k + 1);
            match outcome {
                Ok(found) => {
                    let digits = digits(&found, problem);
                    let squares = found.rms.powi(2) * problem.data.len() as f64;
                    let ratio = squares / problem.squares;
                    println!("PASSMARK {label}: {digits:.1} digits");
                    if digits < 6.0 || (ratio - 1.0).abs() > 1e-6 {
                        wrong.push(format!("{label}: {digits:.1} digits, squares x {ratio}"));
                    }
                }
                Err(CustomError::NotSettled) if label == TOO_FAR => {
                    println!("PASSMARK {label}: refused");
                }
                Err(error) => wrong.push(format!("{label}: {error}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_typed_curve_matches_the_built_in_one() {
    let mut rng = Noise::new(2);
    for (model, text, truth) in [
        (Model::Line, "x0 + v*t", vec![0.2, 1.5]),
        (Model::Parabola, "x0 + v*t + a*t^2/2", vec![0.2, 4.0, -9.81]),
        (Model::Exponential, "c + A*exp(-k*t)", vec![1.0, -0.8, 2.0]),
        (
            Model::Sine,
            "c + A*sin(2*pi*t/T + p)",
            vec![0.1, 0.3, 1.4, 1.0],
        ),
    ] {
        let curve = Curve::parse(text, "t").unwrap();
        let mut data = points(60, 0.002, &mut rng, |t| curve.at(&truth, t));
        // Points that count for different amounts.
        for (i, d) in data.iter_mut().enumerate() {
            d.sigma *= 1.0 + (i % 3) as f64;
        }
        let ours = fit(&curve, &data, &truth).unwrap();
        let theirs = standard::fit(model, &data).unwrap();
        for (name, m) in curve.parameters.iter().zip(&ours.parameters) {
            let same = model
                .parameters()
                .iter()
                .position(|p| p.0 == name || (p.0 == "v0" && name == "v"));
            let other = theirs.parameters[same.unwrap()];
            assert!(
                (m.value - other.value).abs() < 1e-4 * m.sigma,
                "{text} {name}"
            );
            assert!((m.sigma / other.sigma - 1.0).abs() < 1e-4, "{text} {name}");
        }
        assert!((ours.rms / theirs.rms - 1.0).abs() < 1e-6, "{text}");
        assert_eq!(ours.warning, None, "{text}");
    }
}

#[test]
fn stated_95_percent_intervals_hold_the_truth() {
    const RUNS: usize = 1000;
    let mut rng = Noise::new(4);
    for (text, truth, start, n) in [
        // Falling with drag, from rest.
        (
            "h - u^2/g*ln(cosh(g*t/u))",
            vec![2.0, 3.0, 9.81],
            [1.0, 5.0, 8.0],
            40,
        ),
        ("A*exp(-k*t) + c", vec![0.8, 2.0, 0.1], [1.0, 1.0, 0.0], 8),
    ] {
        let curve = Curve::parse(text, "t").unwrap();
        let (mut inside, mut curve_inside) = (vec![0; truth.len()], 0);
        for _ in 0..RUNS {
            let mut data = points(n, 0.0, &mut rng, |t| curve.at(&truth, t));
            for d in &mut data {
                d.value += 0.002 * rng.gaussian();
                // Too small by half on purpose: the scatter must set the level.
                d.sigma = 0.001;
            }
            let found = fit(&curve, &data, &start).unwrap();
            for (k, (m, t)) in found.parameters.iter().zip(&truth).enumerate() {
                inside[k] += usize::from((m.value - t).abs() < 1.96 * m.sigma);
            }
            let middle = found.at(0.1);
            let miss = middle.value - curve.at(&truth, 0.1);
            curve_inside += usize::from(miss.abs() < 1.96 * middle.sigma);
        }
        inside.push(curve_inside);
        for (k, count) in inside.iter().enumerate() {
            let coverage = *count as f64 / RUNS as f64;
            let name = curve.parameters.get(k).map_or("curve", |n| n);
            println!(
                "PASSMARK coverage of {text} {name}: {:.1} %",
                100.0 * coverage
            );
            assert!(
                (0.90..=0.98).contains(&coverage),
                "{text} {name} {coverage}"
            );
        }
    }
}

#[test]
fn parameters_that_cannot_be_told_apart_are_named() {
    let mut rng = Noise::new(6);
    let data = points(30, 0.01, &mut rng, |t| 6.0 * t + 1.0);
    let names = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let failure = |text: &str, start: &[f64]| run(text, &data, start).unwrap_err();
    assert_eq!(
        failure("m*g*t + c", &[1.0, 9.0, 0.0]),
        CustomError::Inseparable(names(&["m", "g"]))
    );
    assert_eq!(
        failure("A*exp(k*(t - b)) + c", &[1.0, 1.0, 0.5, 0.0]),
        CustomError::Inseparable(names(&["A", "b"])),
    );
    assert_eq!(
        failure("m*t + c + if(t > 99, d, 0)", &[1.0, 0.0, 1.0]),
        CustomError::NoEffect(names(&["d"]))
    );
    let shown = failure("m*g*t + c", &[1.0, 9.0, 0.0]).to_string();
    assert!(shown.starts_with("m and g cannot be told apart"), "{shown}");
    // All at one time, a slope and an offset are the same thing.
    let still = vec![data[3]; 5];
    let error = run("m*t + c", &still, &[1.0, 0.0]).unwrap_err();
    assert_eq!(error, CustomError::Inseparable(names(&["m", "c"])));
}

#[test]
fn doubtful_fits_say_so() {
    let mut rng = Noise::new(9);
    let swing = points(90, 0.01, &mut rng, |t| (6.0 * t).sin());
    let good = run("A*sin(w*t)", &swing, &[0.5, 5.5]).unwrap();
    assert_eq!(good.warning, None);
    assert!((good.parameters[1].value - 6.0).abs() < 0.01);
    // Started at the wrong frequency, and the wrong shape altogether.
    let lost = run("A*sin(w*t)", &swing, &[0.5, 20.0]).unwrap();
    assert_eq!(lost.warning, Some(Warning::Strays));
    let shape = run("m*t + c", &swing, &[0.0, 0.0]).unwrap();
    assert_eq!(shape.warning, Some(Warning::Strays));
    // The best k is endlessly large, so there is nowhere to settle.
    let ramp = points(30, 0.01, &mut rng, |t| -t);
    let error = run("exp(k*t)", &ramp, &[1.0]).unwrap_err();
    let told = matches!(error, CustomError::NotSettled | CustomError::NoEffect(_));
    assert!(told, "{error}");
}

#[test]
fn false_alarms_are_rare() {
    let mut rng = Noise::new(10);
    let alarms = (0..2000)
        .filter(|_| {
            let data = points(40, 0.01, &mut rng, |t| 2.0 * t);
            let found = run("m*t + c", &data, &[1.0, 0.0]).unwrap();
            found.warning.is_some()
        })
        .count();
    println!("PASSMARK false alarms: {alarms} in 2000");
    assert!(alarms <= 10, "{alarms}");
}

#[test]
fn unusable_input_is_refused_in_plain_words() {
    let bad = |text: &str| Curve::parse(text, "t").unwrap_err().to_string();
    assert!(bad("A*sin(t").contains("never closed"));
    assert!(bad("v0t").contains("does not use t"));
    assert!(bad("2*t").contains("nothing to find"));
    assert!(bad("t+a+b+c+d+f+g+h+i+j+k+l+m+n").contains("at most 12"));

    let mut rng = Noise::new(12);
    let data = points(5, 0.1, &mut rng, |t| t);
    let line = |data: &[Datum], start: &[f64]| run("m*t + c", data, start).unwrap_err();
    assert_eq!(line(&data[..2], &[1.0, 0.0]), CustomError::TooFewPoints(3));
    assert_eq!(line(&data, &[1.0]), CustomError::BadStart(2));
    assert_eq!(line(&data, &[1.0, f64::NAN]), CustomError::BadStart(2));
    for (value, sigma) in [(1.0, 0.0), (1.0, f64::NAN), (f64::NAN, 1.0)] {
        let mut broken = data.clone();
        broken[2] = Datum {
            value,
            sigma,
            ..broken[2]
        };
        assert_eq!(line(&broken, &[1.0, 0.0]), CustomError::BadPoint(3));
    }
    let error = run("A*ln(t) + c", &data, &[1.0, 0.0]).unwrap_err();
    assert_eq!(error, CustomError::NoValue(0.0));
}

#[test]
fn points_without_scatter_fit_exactly_even_late_in_a_clip() {
    let data: Vec<Datum> = (0..30)
        .map(|i| {
            let time = 600.0 + f64::from(i) / 30.0;
            let value = 3.0 - 2.0 * time + 0.5 * time * time;
            Datum {
                time,
                value,
                sigma: 1e-3,
            }
        })
        .collect();
    let found = run("a + b*t + c*t^2", &data, &[0.0, 0.0, 0.0]).unwrap();
    assert!((found.parameters[2].value - 0.5).abs() < 1e-6, "{found:?}");
    assert_eq!(found.warning, None);
}

#[test]
fn the_slowest_formula_still_ends() {
    let mut text = String::from("a*t");
    for i in (0..12).cycle() {
        let next = format!("+sin(p{}*t)", i % 11);
        if text.len() + next.len() > MAX_LENGTH {
            break;
        }
        text += &next;
    }
    let mut rng = Noise::new(13);
    let data = points(1800, 0.1, &mut rng, |t| (3.0 * t).sin());
    let started = Instant::now();
    let outcome = run(&text, &data, &[1.0; 12]);
    println!(
        "PASSMARK slowest fit: {:?}, {}",
        started.elapsed(),
        outcome.is_ok()
    );

    let started = Instant::now();
    let usual = "c + A*exp(-k*t)*sin(w*t + p)";
    run(usual, &data, &[0.1, 0.9, 0.1, 3.02, 0.1]).unwrap();
    println!("PASSMARK damped sine, 1800 points: {:?}", started.elapsed());
}
