//! Distance along a path, and momentum and energy frame by frame.

use std::f64::consts::TAU;
use tracker_core::bodies::{
    Body, BodyError, PathLength, moments, path_length, path_length_followed,
};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::synth::Noise;

const G: f64 = -9.81;
const WINDOW: usize = 7;
const RATE: f64 = 30.0;

fn film(frames: u32, noise: f64, rng: &mut Noise, place: impl Fn(f64) -> Point) -> Vec<Sample> {
    film_at(RATE, frames, noise, rng, place)
}

fn film_at(
    rate: f64,
    frames: u32,
    noise: f64,
    rng: &mut Noise,
    place: impl Fn(f64) -> Point,
) -> Vec<Sample> {
    let sample = |i| {
        let time = f64::from(i) / rate;
        let error = Point::new(rng.gaussian(), rng.gaussian()) * noise;
        Sample {
            time,
            position: place(time) + error,
            cov: Cov2::round(noise.max(1e-7)),
        }
    };
    (0..frames).map(sample).collect()
}

fn ball(track: Vec<Sample>) -> Body {
    Body::new("ball", Measured::new(0.5, 0.0), track)
}

fn length(track: Vec<Sample>) -> PathLength {
    path_length(&ball(track), WINDOW, 0.0).unwrap()
}

fn end(path: &PathLength) -> Measured {
    path.points.last().unwrap().1
}

fn line(t: f64) -> Point {
    Point::new(0.3 * t, 0.4 * t)
}

fn circle(t: f64) -> Point {
    Point::new(0.25, 0.0).rotated(TAU * t)
}

fn throw(t: f64) -> Point {
    Point::new(1.5 * t, 4.0 * t + G * t * t / 2.0)
}

fn swing(t: f64) -> Point {
    let angle = 0.3 * (TAU * t / 1.4).cos();
    Point::new(0.0, -0.5).rotated(angle)
}

/// Known by adding up very many tiny steps, or by hand.
fn truth(place: Place, time: f64) -> f64 {
    const PARTS: u32 = 200_000;
    let at = |i: u32| place(time * f64::from(i) / f64::from(PARTS));
    (0..PARTS).map(|i| at(i + 1).distance(at(i))).sum()
}

type Place = fn(f64) -> Point;

const PATHS: [(&str, Place); 4] = [
    ("line", line),
    ("circle", circle),
    ("throw", throw),
    ("swing", swing),
];

#[test]
fn clean_paths_have_the_right_length() {
    assert!((truth(line, 2.0) - 1.0).abs() < 1e-9);
    assert!((truth(circle, 2.0) - TAU * 0.5).abs() < 1e-6);
    for (name, place) in PATHS {
        let found = end(&length(film(61, 0.0, &mut Noise::new(1), place))).value;
        let expected = truth(place, 2.0);
        println!(
            "PASSMARK clean length of {name}: {:+.3} %",
            100.0 * (found / expected - 1.0)
        );
        assert!(
            (found / expected - 1.0).abs() < 0.003,
            "{name} {found} {expected}"
        );
    }
}

#[test]
fn noise_does_not_lengthen_a_path() {
    const RUNS: u32 = 500;
    // Noise a tenth to a half of a step, where simple adding up goes wrong.
    for (name, place) in PATHS {
        let mut rng = Noise::new(5);
        let expected = truth(place, 2.0);
        let (mut inside, mut sum, mut simple) = (0, 0.0, 0.0);
        for _ in 0..RUNS {
            let track = film(61, 0.004, &mut rng, place);
            simple += track
                .windows(2)
                .map(|w| w[1].position.distance(w[0].position))
                .sum::<f64>();
            let found = end(&length(track));
            sum += found.value;
            inside += u32::from((found.value - expected).abs() < 1.96 * found.sigma);
        }
        let per_cent = |sum: f64| 100.0 * (sum / f64::from(RUNS) / expected - 1.0);
        let coverage = f64::from(inside) / f64::from(RUNS);
        println!(
            "PASSMARK length of noisy {name}: {:+.2} % (simply adding up {:+.2} %), coverage {:.1} %",
            per_cent(sum),
            per_cent(simple),
            100.0 * coverage
        );
        assert!(per_cent(sum).abs() < 0.5, "{name} {}", per_cent(sum));
        assert!((0.90..=0.99).contains(&coverage), "{name} {coverage}");
    }
}

/// Smoothing flattens these by much more than noise moves them, but that isn't noise, and
/// must not be taken off the length.
#[test]
fn quick_circles_keep_their_length() {
    const RUNS: u32 = 300;
    let paths: [(&str, Place); 2] = [
        ("0.8 s", |t| Point::new(0.25, 0.0).rotated(TAU * t / 0.8)),
        ("0.4 s", |t| Point::new(0.25, 0.0).rotated(TAU * t / 0.4)),
    ];
    for (name, place) in paths {
        let mut rng = Noise::new(7);
        let expected = truth(place, 2.0);
        let (mut inside, mut sum, mut noted) = (0, 0.0, 0);
        for _ in 0..RUNS {
            let path = length(film(61, 0.004, &mut rng, place));
            let found = end(&path);
            sum += found.value;
            inside += u32::from((found.value - expected).abs() < 1.96 * found.sigma);
            noted += u32::from(!path.notes.is_empty());
        }
        let change = 100.0 * (sum / f64::from(RUNS) / expected - 1.0);
        let held = 100.0 * f64::from(inside) / f64::from(RUNS);
        println!("PASSMARK circle of {name}: {change:+.2} %, {held:.1} % held, {noted} noted");
        assert!(change.abs() < 0.5 && noted == 0, "{name} {change} {noted}");
        assert!(held >= 90.0, "{name} {held}");
    }
}

#[test]
fn a_still_object_goes_nowhere() {
    let still = |_| Point::new(0.2, 0.7);
    let mut rng = Noise::new(9);
    let mut inside = 0;
    for _ in 0..500 {
        let path = length(film(300, 0.002, &mut rng, still));
        inside += u32::from(end(&path).value <= 1.96 * end(&path).sigma);
        // Simply adding up would give about a metre.
        assert!(end(&path).value < 0.02, "{:?}", end(&path));
    }
    println!("PASSMARK still object: {inside} of 500 within their uncertainty of nothing");
    assert!(inside >= 450, "{inside}");
}

#[test]
fn waiting_before_and_after_a_move_adds_nothing() {
    const RUNS: u32 = 500;
    // Half a metre in one second, after three seconds at rest and before two.
    let place = |t: f64| Point::new(0.5 * (t - 3.0).clamp(0.0, 1.0), 0.1);
    let mut rng = Noise::new(13);
    let (mut inside, mut sum) = (0, 0.0);
    for _ in 0..RUNS {
        let found = end(&length(film(181, 0.002, &mut rng, place)));
        inside += u32::from((found.value - 0.5).abs() < 1.96 * found.sigma);
        sum += found.value;
    }
    let mean = sum / f64::from(RUNS);
    println!("PASSMARK a move between rests: mean {mean:.4} m, {inside} of {RUNS} held");
    assert!(
        (mean - 0.5).abs() < 0.005 && inside >= 450,
        "{mean} {inside}"
    );
}

/// Swings through 5 cm, four times there and back.
fn small_swing(t: f64) -> Point {
    let angle = 0.05 * (TAU * t / 1.4).cos();
    Point::new(0.0, -0.5).rotated(angle)
}

/// Once round at 1 cm/s.
fn slow_circle(t: f64) -> Point {
    Point::new(0.1, 0.0).rotated(0.1 * t)
}

#[test]
fn slow_or_finely_timed_paths_are_not_cut_short() {
    const RUNS: u32 = 100;
    let paths: [(&str, Place, f64, f64); 3] = [
        ("swing at 240 a second", small_swing, 240.0, 5.6),
        ("swing at 120 a second", small_swing, 120.0, 5.6),
        ("circle at 1 cm/s", slow_circle, 30.0, 62.8),
    ];
    for (name, place, rate, time) in paths {
        let mut rng = Noise::new(31);
        let expected = truth(place, time);
        let (mut inside, mut sum, mut noted) = (0, 0.0, 0);
        for _ in 0..RUNS {
            let frames = (time * rate) as u32 + 1;
            let path = length(film_at(rate, frames, 0.001, &mut rng, place));
            let found = end(&path);
            inside += u32::from((found.value - expected).abs() < 1.96 * found.sigma);
            sum += found.value;
            noted += u32::from(!path.notes.is_empty());
        }
        let mean = sum / f64::from(RUNS);
        println!(
            "PASSMARK {name}: mean {mean:.3} m for {expected:.3}, {inside} of {RUNS} held, {noted} noted"
        );
        assert!((mean / expected - 1.0).abs() < 0.04, "{name} {mean}");
        assert!(inside >= 88 && noted == RUNS, "{name} {inside} {noted}");
    }
}

#[test]
fn a_path_cut_short_is_pointed_out() {
    // A swing that dies away into the noise.
    let place: Place = |t| Point::new(0.05 * (-t / 6.0).exp() * (TAU * t / 1.4).cos(), 0.0);
    let expected = truth(place, 20.0);
    let mut rng = Noise::new(33);
    let (mut silent, mut warned) = (0, 0);
    for _ in 0..100 {
        let path = length(film_at(120.0, 2401, 0.001, &mut rng, place));
        let found = end(&path);
        let wrong = (found.value - expected).abs() > 1.96 * found.sigma;
        let short = path.notes.iter().any(|n| n.contains("too short"));
        silent += u32::from(wrong && !short);
        warned += u32::from(short);
    }
    println!("PASSMARK dying swing: {warned} of 100 warned, {silent} wrong without a warning");
    assert!(silent <= 5, "{silent}");
}

#[test]
fn a_still_object_is_not_said_to_wander() {
    let mut rng = Noise::new(35);
    let mut noted = 0;
    for _ in 0..300 {
        let still = |_| Point::new(0.2, 0.7);
        noted += u32::from(!length(film(300, 0.002, &mut rng, still)).notes.is_empty());
    }
    println!("PASSMARK still objects said to wander: {noted} of 300");
    assert!(noted <= 9, "{noted}");
}

/// As [`film`], but each error is mostly that of the picture before, as when following.
fn followed(noise: f64, link: f64, rng: &mut Noise, place: Place) -> Body {
    let mut error = Point::new(rng.gaussian(), rng.gaussian());
    let own = (1.0 - link * link).sqrt();
    let sample = |i| {
        let time = f64::from(i) / RATE;
        error = error * link + Point::new(rng.gaussian(), rng.gaussian()) * own;
        Sample {
            time,
            position: place(time) + error * noise,
            cov: Cov2::round(noise),
        }
    };
    ball((0..61).map(sample).collect())
}

/// How often the 95 % interval holds the true length after two seconds, and how far out the
/// length is on average.
fn held(place: Place, link: f64, find: fn(&Body, usize, f64) -> LengthFound) -> (f64, f64) {
    const TRIALS: u32 = 200;
    let mut rng = Noise::new(3);
    let truth = truth(place, 2.0);
    let (mut held, mut off) = (0, 0.0);
    for _ in 0..TRIALS {
        let length = end(&find(&followed(0.002, link, &mut rng, place), WINDOW, 0.0).unwrap());
        held += u32::from((length.value - truth).abs() <= 1.96 * length.sigma);
        off += (length.value - truth) / f64::from(TRIALS);
    }
    (f64::from(held) / f64::from(TRIALS), off)
}

type LengthFound = Result<PathLength, BodyError>;

#[test]
fn followed_places_do_not_make_a_path_surer_than_it_is() {
    for (name, place) in PATHS {
        for link in [0.0, 0.5, 0.85] {
            let (part, off) = held(place, link, path_length_followed);
            // At the strongest link that is allowed for, a little under 95 % is as close as
            // one factor for all speeds gets.
            assert!(part >= 0.85, "{name} with a link of {link}: {part}");
            assert!(off.abs() < 0.01, "{name} with a link of {link}: {off} m");
        }
    }
    // The other way of working it out does not know of the link.
    let (part, _) = held(circle, 0.85, path_length);
    assert!(part < 0.7, "{part}");
}

/// Marks that wander together look like slow movement.
#[test]
fn a_followed_object_at_rest_gains_little() {
    let still: Place = |_| Point::new(0.2, 0.7);
    let (_, plain) = held(still, 0.85, path_length);
    let (part, off) = held(still, 0.85, path_length_followed);
    assert!(off < 0.3 * plain && off < 0.01, "{off} m, and {plain} m");
    assert!(part > 0.6, "{part}");
}

#[test]
fn a_gap_is_bridged_and_pointed_out() {
    let mut track = film(61, 0.0, &mut Noise::new(1), circle);
    track.drain(20..25);
    let path = length(track);
    assert_eq!(path.points.len(), 56);
    assert!(path.notes[0].starts_with("The object was missing 1 time."));
    assert!((end(&path).value / (TAU * 0.5) - 1.0).abs() < 0.01);
}

#[test]
fn distance_grows_with_the_scale_and_shrinks_with_nearness() {
    let mut body = ball(film(31, 0.0, &mut Noise::new(1), line));
    body.nearer = Measured::new(0.2, 0.0);
    let path = path_length(&body, WINDOW, 0.03).unwrap();
    assert!((end(&path).value - 0.4).abs() < 1e-6);
    assert!((end(&path).sigma - 0.012).abs() < 1e-5);
    body.track.truncate(2);
    let short = path_length(&body, WINDOW, 0.0);
    assert_eq!(short, Err(BodyError::TooFewPoints("ball".into())));
}

#[test]
fn a_thrown_ball_trades_energy_with_height() {
    let bodies = [ball(film(25, 0.0, &mut Noise::new(1), throw))];
    for m in moments(&bodies, WINDOW, 0.0).unwrap() {
        let kinetic = m.total.kinetic_energy.value;
        let potential = 0.5 * -G * throw(m.time).y;
        assert!((kinetic + potential - 0.25 * (1.5f64.powi(2) + 16.0)).abs() < 1e-6);
        assert!((m.objects[0].momentum.y.value - 0.5 * (4.0 + G * m.time)).abs() < 1e-7);
        assert_eq!(m.objects[0], m.total);
    }
}

#[test]
fn totals_are_given_only_where_every_object_is_seen() {
    const RUNS: usize = 200;
    let mut rng = Noise::new(15);
    let (mut inside, mut total) = ([0, 0], 0);
    for _ in 0..RUNS {
        let mut a = film(30, 0.001, &mut rng, throw);
        a.drain(12..14);
        let b = film(25, 0.001, &mut rng, |t| Point::new(2.0 - t, 1.0));
        let mass = 0.8 * (1.0 + 0.02 * rng.gaussian());
        let bodies = [ball(a), Body::new("cart", Measured::new(mass, 0.016), b)];
        let found = moments(&bodies, WINDOW, 0.0).unwrap();
        assert_eq!(found.len(), 23);
        for m in found.iter().step_by(6) {
            let vy = 4.0 + G * m.time;
            let energy = 0.25 * (1.5f64.powi(2) + vy * vy) + 0.4;
            let checks = [
                (m.total.momentum.x, 0.75 - 0.8),
                (m.total.kinetic_energy, energy),
            ];
            for (count, (m, truth)) in inside.iter_mut().zip(checks) {
                *count += usize::from((m.value - truth).abs() < 1.96 * m.sigma);
            }
            total += 1;
        }
    }
    for (count, name) in inside.iter().zip(["momentum", "energy"]) {
        let coverage = *count as f64 / f64::from(total);
        println!(
            "PASSMARK coverage of total {name} by frame: {:.1} %",
            100.0 * coverage
        );
        assert!((0.90..=0.98).contains(&coverage), "{name} {coverage}");
    }
}
