//! Filling gaps, on made-up motions with pieces taken out.

use std::f64::consts::TAU;
use tracker_core::gaps::{Filling, Gap, GapError, Outcome, fill};
use tracker_core::geom::{Cov2, Point};
use tracker_core::kinematics::Sample;
use tracker_core::synth::Noise;

const RUNS: u32 = 1000;
const FRAME: f64 = 1.0 / 30.0;
const G: f64 = 9.81;

fn sample(time: f64, position: Point, sigma: f64) -> Sample {
    Sample {
        time,
        position,
        cov: Cov2::round(sigma),
    }
}

/// `sigma` is the real noise. The stated one is half of it on purpose.
fn seen(motion: impl Fn(f64) -> Point, time: f64, sigma: f64, rng: &mut Noise) -> Sample {
    let error = Point::new(rng.gaussian(), rng.gaussian()) * sigma;
    sample(time, motion(time) + error, sigma / 2.0)
}

/// Whole numbers from `low` to `high`.
fn pick(low: usize, high: usize, rng: &mut Noise) -> usize {
    low + (rng.uniform() * (high - low + 1) as f64) as usize
}

/// Frame times that wander, from `start` on.
fn times(start: f64, count: usize, rng: &mut Noise) -> Vec<f64> {
    (0..count)
        .map(|i| start + (i as f64 + 0.3 * rng.uniform()) * FRAME)
        .collect()
}

/// Follow a motion with frames `from..to` missing, and fill them.
fn follow(
    motion: impl Fn(f64) -> Point,
    times: &[f64],
    (from, to): (usize, usize),
    sigma: f64,
    rng: &mut Noise,
) -> Gap {
    let samples: Vec<Sample> = [&times[..from], &times[to..]]
        .concat()
        .iter()
        .map(|t| seen(&motion, *t, sigma, rng))
        .collect();
    let mut gaps = fill(&samples, &times[from..to]);
    assert_eq!(gaps.len(), 1);
    gaps.remove(0)
}

/// The estimates, whether or not they came with a warning.
fn estimates(gap: Gap) -> Option<Filling> {
    match gap.outcome {
        Outcome::Filled(filling) | Outcome::Doubtful(filling) => Some(filling),
        Outcome::Refused(_) => None,
    }
}

fn throw(t: f64) -> Point {
    Point::new(1.5 * t, 0.2 + 5.0 * t - G * t * t / 2.0)
}

fn pendulum(t: f64) -> Point {
    let angle = 0.35 * (TAU * t / 1.9).sin();
    Point::new(angle.sin(), -angle.cos()) * 0.9
}

fn spring(t: f64) -> Point {
    Point::new(0.0, 0.12 * (-t / 3.0).exp() * (TAU * t / 1.1).sin())
}

fn wheel(t: f64) -> Point {
    Point::new(0.2, 0.0).rotated(TAU * t / 1.5)
}

struct Coverage {
    /// Shares of true positions inside the stated intervals, over all estimates
    /// and at the middle of each gap.
    all: f64,
    middle: f64,
    /// How many gaps that is judged by, and what share of those tried.
    count: u32,
    filled: f64,
    /// Share of the filled gaps that came with a warning.
    warned: f64,
}

fn coverage(
    motion: fn(f64) -> Point,
    count: usize,
    (shortest, longest): (usize, usize),
    sigma: f64,
) -> Coverage {
    let mut rng = Noise::new(1041);
    let (mut inside, mut total) = ([0u32; 2], [0u32; 2]);
    let (mut filled, mut warned, mut tries) = (0u32, 0u32, 0u32);
    // Where most gaps are refused, go on until enough are filled to judge by.
    while filled < RUNS && tries < 20 * RUNS {
        tries += 1;
        let start = if count > 60 { 3.0 * rng.uniform() } else { 0.0 };
        let times = times(start, count, &mut rng);
        let gap = pick(shortest, longest, &mut rng);
        let from = pick(6, count - gap - 6, &mut rng);
        let found = follow(motion, &times, (from, from + gap), sigma, &mut rng);
        warned += u32::from(matches!(found.outcome, Outcome::Doubtful(_)));
        let Some(filling) = estimates(found) else {
            continue;
        };
        filled += 1;
        for (i, p) in filling.points.iter().enumerate() {
            let miss = p.position - motion(p.time);
            for (miss, sigma) in [(miss.x, p.cov.sigma_x()), (miss.y, p.cov.sigma_y())] {
                let good = u32::from(miss.abs() < 1.96 * sigma);
                for (k, counts) in [true, i == gap / 2].iter().enumerate() {
                    inside[k] += good * u32::from(*counts);
                    total[k] += u32::from(*counts);
                }
            }
        }
    }
    let share = |k: usize| f64::from(inside[k]) / f64::from(total[k]);
    Coverage {
        all: share(0),
        middle: share(1),
        count: filled,
        filled: f64::from(filled) / f64::from(tries),
        warned: f64::from(warned) / f64::from(filled.max(1)),
    }
}

#[test]
fn stated_intervals_hold_the_truth_for_smooth_motions() {
    // The last column is the most that may come with a warning, because one given
    // every time would soon be ignored. The spring turns so often that only a curve
    // of many powers follows it, which leaves room for a hidden push all through its
    // swing.
    for (name, motion, count, longest, sigma, most) in [
        ("a throw", throw as fn(f64) -> Point, 36, 12, 0.002, 0.05),
        ("a pendulum", pendulum, 90, 10, 0.0005, 0.1),
        ("a dying spring", spring, 90, 6, 0.0005, 0.3),
        ("a wheel", wheel, 90, 7, 0.0005, 0.05),
    ] {
        let Coverage {
            all,
            middle,
            filled,
            warned,
            ..
        } = coverage(motion, count, (1, longest), sigma);
        println!(
            "PASSMARK gaps in {name}: coverage {:.1} %, at the middle {:.1} %, filled {:.1} %, \
             warned {:.1} %",
            100.0 * all,
            100.0 * middle,
            100.0 * filled,
            100.0 * warned
        );
        assert!((0.90..=0.98).contains(&all), "{name} {all}");
        assert!((0.90..=0.98).contains(&middle), "{name} middle {middle}");
        assert!(filled > 0.9, "{name} filled {filled}");
        assert!(warned < most, "{name} warned {warned}");
    }
}

#[test]
fn long_gaps_are_either_refused_or_honest() {
    std::thread::scope(|scope| {
        for (name, motion, count, lengths, sigma) in [
            ("a throw", throw as fn(f64) -> Point, 36, (13, 24), 0.002),
            ("a pendulum", pendulum, 90, (11, 18), 0.0005),
            ("a pendulum", pendulum, 90, (19, 30), 0.0005),
            ("a dying spring", spring, 90, (7, 12), 0.0005),
            ("a dying spring", spring, 90, (13, 18), 0.0005),
            ("a wheel", wheel, 90, (8, 14), 0.0005),
            ("a wheel", wheel, 90, (15, 21), 0.0005),
            ("a rough wheel", wheel, 90, (8, 21), 0.005),
        ] {
            scope.spawn(move || {
                let Coverage {
                    all,
                    middle,
                    count: found,
                    filled,
                    ..
                } = coverage(motion, count, lengths, sigma);
                println!(
                    "PASSMARK gaps of {lengths:?} frames in {name}: coverage {:.1} %, \
                     at the middle {:.1} %, filled {:.1} %",
                    100.0 * all,
                    100.0 * middle,
                    100.0 * filled
                );
                if found < 100 {
                    println!("PASSMARK only {found} of those gaps were filled, too few to judge");
                    return;
                }
                assert!((0.90..=0.98).contains(&all), "{name} {all}");
                assert!((0.90..=0.98).contains(&middle), "{name} middle {middle}");
            });
        }
    });
}

#[test]
fn a_gap_in_free_fall_is_filled_exactly() {
    let time = |i: usize| i as f64 * FRAME;
    let samples: Vec<Sample> = (0..30)
        .filter(|i| !(11..18).contains(i))
        .map(|i| sample(time(i), throw(time(i)), 0.001))
        .collect();
    let missing: Vec<f64> = (11..18).map(time).collect();
    let gaps = fill(&samples, &missing);
    let Outcome::Filled(Filling { points, .. }) = &gaps[0].outcome else {
        panic!("{:?}", gaps[0].outcome);
    };
    assert_eq!(points.len(), 7);
    for p in points {
        assert!(p.position.distance(throw(p.time)) < 1e-9);
        assert!(p.cov.sigma_y() > 0.0);
    }
}

#[test]
fn turning_the_axes_turns_the_answer_and_nothing_else() {
    let mut rng = Noise::new(3);
    let times = times(0.0, 60, &mut rng);
    let level: Vec<Sample> = times
        .iter()
        .map(|t| seen(pendulum, *t, 0.001, &mut rng))
        .collect();
    let turned: Vec<Sample> = level
        .iter()
        .map(|s| Sample {
            position: s.position.rotated(0.7),
            ..*s
        })
        .collect();
    let fill = |s: &[Sample]| {
        let known = [&s[..20], &s[26..]].concat();
        estimates(fill(&known, &times[20..26]).remove(0))
            .unwrap()
            .points
    };
    for (a, b) in fill(&level).iter().zip(fill(&turned)) {
        assert!(a.position.rotated(0.7).distance(b.position) < 1e-9);
        let size = |c: Cov2| c.xx + c.yy;
        assert!((size(a.cov) / size(b.cov) - 1.0).abs() < 1e-6);
    }
}

#[test]
fn doubt_grows_towards_the_middle_and_with_the_length_of_the_gap() {
    let mut rng = Noise::new(5);
    let slow = |t: f64| Point::new(0.4 * t, 0.1 * t * t);
    let mut longest = 0.0;
    // The same dozen points on each side every time. With more, a longer gap can
    // be the better known one.
    for gap in [5, 11, 21] {
        // The noise level is judged afresh each time, so take the usual one.
        let (mut sigmas, mut filled) = (vec![0.0; gap], 0);
        while filled < 50 {
            let times = times(0.0, 24 + gap, &mut rng);
            let found = follow(slow, &times, (12, 12 + gap), 0.001, &mut rng);
            // Now and then noise alone looks like a change.
            let Some(filling) = estimates(found) else {
                continue;
            };
            filled += 1;
            for (total, p) in sigmas.iter_mut().zip(filling.points) {
                *total += p.cov.sigma_max() / 50.0;
            }
        }
        let middle = gap / 2;
        for i in 0..middle {
            assert!(sigmas[i] < sigmas[i + 1], "{gap}: {sigmas:?}");
            assert!(
                sigmas[gap - 1 - i] < sigmas[gap - 2 - i],
                "{gap}: {sigmas:?}"
            );
        }
        assert!(sigmas[middle] > longest, "{gap}: {sigmas:?}");
        longest = sigmas[middle];
    }
}

/// Shares of gaps refused, and of gaps filled with no warning, when
/// `motion(time - moment)` changes at a random moment inside the gap.
fn hidden(motion: fn(f64) -> Point, side: usize, longest: usize, sigma: f64) -> [f64; 2] {
    let mut rng = Noise::new(77);
    let (mut refused, mut silent) = (0, 0);
    for _ in 0..RUNS {
        let gap = pick(2, longest, &mut rng);
        let times = times(0.0, 2 * side + gap, &mut rng);
        let (last, first) = (times[side - 1], times[side + gap]);
        let moment = last + (first - last) * rng.uniform();
        let shifted = |t: f64| motion(t - moment);
        let found = follow(shifted, &times, (side, side + gap), sigma, &mut rng);
        refused += u32::from(matches!(found.outcome, Outcome::Refused(_)));
        silent += u32::from(matches!(found.outcome, Outcome::Filled(_)));
    }
    [refused, silent].map(|n| f64::from(n) / f64::from(RUNS))
}

/// Hits the floor at 4 m/s and leaves at 3 m/s.
fn bounce(t: f64) -> Point {
    let speed = if t < 0.0 { -4.0 } else { 3.0 };
    Point::new(0.5 * t, speed * t - G * t * t / 2.0)
}

/// A cart that runs into another and rolls back.
fn collision(t: f64) -> Point {
    Point::new(if t < 0.0 { 0.5 * t } else { -0.2 * t }, 0.0)
}

/// A cart held still for a tenth of a second, then let go at the same speed.
fn pause(t: f64) -> Point {
    Point::new(0.6 * if t < 0.0 { t } else { (t - 0.1).max(0.0) }, 0.0)
}

#[test]
fn a_change_hidden_in_a_gap_is_not_smoothed_over() {
    // The last is near the limit of what so few points can show.
    for (name, motion, side, longest, sigma, least) in [
        ("a bounce", bounce as fn(f64) -> Point, 15, 10, 0.001, 0.99),
        ("a collision", collision, 15, 8, 0.0005, 0.99),
        ("a pause", pause, 15, 8, 0.0005, 0.99),
        ("a bounce, 7 points a side", bounce, 7, 10, 0.001, 0.99),
        ("a collision, 7 points a side", collision, 7, 8, 0.0005, 0.9),
    ] {
        let [share, _] = hidden(motion, side, longest, sigma);
        println!("PASSMARK gaps refused over {name}: {:.1} %", 100.0 * share);
        assert!(share > least, "{name} {share}");
    }
}

/// Falls slowly and barely leaves the floor.
fn low_bounce(t: f64) -> Point {
    let speed = if t < 0.0 { -1.5 } else { 1.0 };
    Point::new(0.5 * t, speed * t - G * t * t / 2.0)
}

/// A trolley that hits an equal one at rest and sticks to it.
fn sticking(t: f64) -> Point {
    Point::new(if t < 0.0 { 0.5 * t } else { 0.25 * t }, 0.0)
}

/// A slow trolley hit from behind.
fn shunt(t: f64) -> Point {
    Point::new(if t < 0.0 { 0.25 * t } else { 0.5 * t }, 0.0)
}

fn cart(t: f64) -> Point {
    Point::new(0.5 * t, 0.0)
}

#[test]
fn a_change_hidden_by_rough_points_is_never_passed_over_in_silence() {
    for (name, motion) in [
        ("a bounce", bounce as fn(f64) -> Point),
        ("a low bounce", low_bounce),
        ("a collision", collision),
        ("a pause", pause),
        ("sticking trolleys", sticking),
        ("a shunt", shunt),
    ] {
        for sigma in [0.0005, 0.001, 0.002, 0.005] {
            for side in [7, 12, 15] {
                let [refused, silent] = hidden(motion, side, 8, sigma);
                println!(
                    "PASSMARK {name}, {} mm of noise, {side} points a side: refused {:.1} %, \
                     filled with a warning {:.1} %, without one {:.1} %",
                    1000.0 * sigma,
                    100.0 * refused,
                    100.0 * (1.0 - refused - silent),
                    100.0 * silent
                );
                assert!(silent < 0.05, "{name} {sigma} {side} {silent}");
            }
        }
    }
}

#[test]
fn a_steady_cart_on_rough_points_is_still_filled() {
    for side in [7, 15] {
        let [refused, silent] = hidden(cart, side, 8, 0.002);
        println!(
            "PASSMARK a steady cart, 2 mm of noise, {side} points a side: refused {:.1} %, \
             filled without a warning {:.1} %",
            100.0 * refused,
            100.0 * silent
        );
        assert!(refused < 0.1, "{side} {refused}");
    }
}

/// Kicks of all sizes and in all directions, inside gaps in a motion. The share
/// neither refused nor within the size owned up to.
fn denied(motion: fn(f64) -> Point) -> f64 {
    let mut rng = Noise::new(55);
    let mut denied = 0u32;
    for _ in 0..RUNS {
        // Rough tracks as well as fine ones, and short sides as well as long.
        let sigma = [0.0005, 0.002, 0.005][pick(0, 2, &mut rng)];
        let side = pick(7, 15, &mut rng);
        let gap = pick(1, 8, &mut rng);
        let times = times(3.0 * rng.uniform(), 2 * side + gap, &mut rng);
        let (last, first) = (times[side - 1], times[side + gap]);
        let moment = last + (first - last) * rng.uniform();
        let size = 1.5 * rng.uniform().powi(2);
        let kick = Point::new(size, 0.0).rotated(TAU * rng.uniform());
        let kicked = |t: f64| motion(t) + kick * (t - moment).max(0.0);
        let found = follow(kicked, &times, (side, side + gap), sigma, &mut rng);
        denied += u32::from(estimates(found).is_some_and(|f| f.unnoticed < size));
    }
    f64::from(denied) / f64::from(RUNS)
}

#[test]
fn a_kick_is_refused_or_owned_up_to() {
    for (name, motion) in [
        ("a steady cart", cart as fn(f64) -> Point),
        ("a throw", throw),
        ("a pendulum", pendulum),
        ("a dying spring", spring),
        ("a wheel", wheel),
    ] {
        let share = denied(motion);
        println!("PASSMARK kicks larger than a filled gap owned up to, {name}: {share:.3}");
        assert!(share < 0.05, "{name} {share}");
    }
}

/// Shares of gaps filled with no warning, and of those also far wrong at the
/// middle, when the object is stopped dead inside them or thrown back at part of
/// its speed.
fn struck(motion: fn(f64) -> Point, back: f64, sigma: f64) -> [f64; 2] {
    let mut rng = Noise::new(91);
    let (mut silent, mut wrong) = (0u32, 0u32);
    for _ in 0..RUNS {
        let side = pick(7, 15, &mut rng);
        let gap = pick(1, 8, &mut rng);
        let times = times(3.0 * rng.uniform(), 2 * side + gap, &mut rng);
        let (last, first) = (times[side - 1], times[side + gap]);
        let moment = last + (first - last) * rng.uniform();
        let velocity = (motion(moment + 1e-4) - motion(moment - 1e-4)) * (0.5 / 1e-4);
        let kicked = |t: f64| motion(t) - velocity * ((1.0 + back) * (t - moment).max(0.0));
        let found = follow(kicked, &times, (side, side + gap), sigma, &mut rng);
        let Outcome::Filled(filling) = found.outcome else {
            continue;
        };
        silent += 1;
        let p = filling.points[gap / 2];
        let miss = p.position - kicked(p.time);
        let far = (miss.x / p.cov.sigma_x())
            .abs()
            .max((miss.y / p.cov.sigma_y()).abs());
        wrong += u32::from(far > 3.0);
    }
    [silent, wrong].map(|n| f64::from(n) / f64::from(RUNS))
}

#[test]
fn an_object_stopped_in_a_gap_is_never_passed_over_in_silence() {
    for (name, motion) in [
        ("a steady cart", cart as fn(f64) -> Point),
        ("a throw", throw),
        ("a pendulum", pendulum),
        ("a dying spring", spring),
        ("a wheel", wheel),
    ] {
        for sigma in [0.0005, 0.002] {
            for back in [0.0, 0.5] {
                let [silent, wrong] = struck(motion, back, sigma);
                println!(
                    "PASSMARK {name} thrown back at {back} of its speed, {} mm of noise: \
                     filled without a warning {:.1} %, and far wrong {:.1} %",
                    1000.0 * sigma,
                    100.0 * silent,
                    100.0 * wrong
                );
                assert!(wrong < 0.05, "{name} {back} {sigma} {wrong}");
            }
        }
    }
}

#[test]
fn a_bounce_in_plain_sight_does_not_spoil_a_later_gap() {
    let mut rng = Noise::new(19);
    let (mut inside, mut total, mut filled) = (0u32, 0u32, 0u32);
    for _ in 0..RUNS {
        // The bounce comes nine or ten frames before the gap.
        let times = times(-0.5, 40, &mut rng);
        let found = follow(bounce, &times, (25, 32), 0.001, &mut rng);
        let Some(filling) = estimates(found) else {
            continue;
        };
        filled += 1;
        for p in filling.points {
            let miss = p.position - bounce(p.time);
            inside += u32::from(miss.y.abs() < 1.96 * p.cov.sigma_y());
            total += 1;
        }
    }
    let share = f64::from(inside) / f64::from(total);
    println!("PASSMARK gaps after a bounce: coverage {share:.3}, filled {filled} of {RUNS}");
    assert!((0.90..=0.98).contains(&share), "{share}");
    assert!(filled > RUNS * 9 / 10, "{filled}");
}

#[test]
fn unsafe_gaps_say_why() {
    let mut rng = Noise::new(23);
    let track: Vec<Sample> = (0..40)
        .map(|i| seen(bounce, f64::from(i) * FRAME - 0.51, 0.001, &mut rng))
        .collect();
    let without = |from: usize, to: usize| {
        let known = [&track[..from], &track[to..]].concat();
        let missing: Vec<f64> = track[from..to].iter().map(|s| s.time).collect();
        match fill(&known, &missing).remove(0).outcome {
            Outcome::Refused(why) => why,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(without(0, 4), GapError::OneSided);
    assert_eq!(without(36, 40), GapError::OneSided);
    assert_eq!(without(5, 9), GapError::TooFewPoints);
    // The bounce falls between frames 15 and 16.
    assert_eq!(without(18, 21), GapError::Uneven);
    assert_eq!(without(14, 18), GapError::Changed);

    // Most of a turn of a wheel cannot be guessed.
    let times = times(0.0, 120, &mut rng);
    let found = follow(wheel, &times, (40, 75), 0.0005, &mut rng);
    assert!(matches!(
        found.outcome,
        Outcome::Refused(GapError::TooLong | GapError::Changed)
    ));
    assert_eq!(
        Outcome::Refused(GapError::TooFewPoints).note().unwrap(),
        "Filling a gap needs at least 6 measured points on each side of it. \
         Place the missing points by hand, or leave the gap."
    );
}

#[test]
fn missing_times_are_sorted_into_gaps() {
    let mut rng = Noise::new(29);
    let track: Vec<Sample> = (0..40)
        .map(|i| seen(throw, f64::from(i) * FRAME, 0.001, &mut rng))
        .collect();
    let known: Vec<Sample> = (0..40)
        .filter(|i| ![10, 11, 25].contains(i))
        .map(|i| track[i])
        .collect();
    let time = |i: usize| track[i].time;
    let missing = [time(9), time(10), time(11), f64::NAN, time(25), time(26)];
    let gaps = fill(&known, &missing);
    assert_eq!(gaps.len(), 2);
    assert_eq!(gaps[0].times, [time(10), time(11)]);
    assert_eq!(gaps[1].times, [time(25)]);
    assert!(gaps.iter().all(|g| g.outcome.note().is_none()));
    assert!(fill(&known, &[]).is_empty());
    assert_eq!(
        fill(&[], &[1.0])[0].outcome,
        Outcome::Refused(GapError::OneSided)
    );
}

/// On a smooth swing it said that the motion had changed suddenly, though only some points
/// beside the gap were a little off.
#[test]
fn a_smooth_motion_is_not_said_to_have_changed() {
    let mut rng = Noise::new(5);
    let swing = |t: f64| Point::new((TAU * t / 1.8).cos(), 0.0);
    let mut track: Vec<Sample> = (0..60)
        .map(|i| seen(swing, f64::from(i) * FRAME, 0.0002, &mut rng))
        .collect();
    track[27].position.x += 0.004;
    let known = [&track[..30], &track[33..]].concat();
    let missing: Vec<f64> = track[30..33].iter().map(|s| s.time).collect();
    let Outcome::Refused(why) = fill(&known, &missing).remove(0).outcome else {
        panic!("it was filled");
    };
    assert_eq!(why, GapError::Uneven);
    let told = why.to_string();
    assert!(!told.contains("motion changes"), "{told}");
    assert!(told.contains("some points may be a little off"), "{told}");
}
