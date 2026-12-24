//! The uncertainty of a speed or an acceleration must cover what smoothing does to it,
//! and errors that go together in neighbouring frames.

use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::{DEFAULT_WINDOW, Sample, differentiate};
use tracker_core::synth::Noise;

/// Real scatter, and two and a half times less than that as stated.
const SCATTER: f64 = 0.05;
const STATED: f64 = 0.02;

/// Place, speed and acceleration at a time.
type Motion = Box<dyn Fn(f64) -> [f64; 3]>;

fn swing(size: f64, period: f64, start: f64) -> Motion {
    let turn = std::f64::consts::TAU / period;
    Box::new(move |t| {
        let (sin, cos) = (turn * t + start).sin_cos();
        [size * sin, size * turn * cos, -size * turn * turn * sin]
    })
}

fn crawl() -> Motion {
    Box::new(|t| [14.0 * t, 14.0, 0.0])
}

fn throw() -> Motion {
    Box::new(|t| [150.0 * (t - 0.8).powi(2), 300.0 * (t - 0.8), 300.0])
}

/// Falls for 0.8 s, then leaves the ground with 0.7 of its speed.
fn bounce() -> Motion {
    const G: f64 = 600.0;
    Box::new(|t| {
        let late = t - 0.8;
        if late < 0.0 {
            return [G * t * t / 2.0, G * t, G];
        }
        let up = 0.7 * G * 0.8;
        [
            G * 0.32 - up * late + G * late * late / 2.0,
            G * late - up,
            G,
        ]
    })
}

/// Slows from 150 to 45 at 0.8 s.
fn collision() -> Motion {
    Box::new(|t| {
        if t < 0.8 {
            [150.0 * t, 150.0, 0.0]
        } else {
            [120.0 + 45.0 * (t - 0.8), 45.0, 0.0]
        }
    })
}

struct Trial {
    count: usize,
    rate: f64,
    scatter: f64,
    /// Correlation between the errors of neighbouring frames.
    link: f64,
    /// Frames before the object is lost for ten seconds, if it is.
    seen: Option<usize>,
}

/// A second and a half of video.
fn video(rate: f64) -> Trial {
    Trial {
        count: (1.6 * rate) as usize,
        rate,
        scatter: SCATTER,
        link: 0.0,
        seen: None,
    }
}

/// How often 95 % intervals hold, and how large they are.
#[derive(Clone, Copy, Default)]
struct Tally {
    held: f64,
    total: f64,
    error: f64,
    stated: f64,
}

impl Tally {
    fn add(&mut self, found: Measured, truth: f64) {
        let error = found.value - truth;
        self.held += f64::from(u8::from(error.abs() < 1.96 * found.sigma));
        self.total += 1.0;
        self.error += error * error;
        self.stated += found.sigma * found.sigma;
    }

    fn share(&self) -> f64 {
        100.0 * self.held / self.total
    }

    /// Stated uncertainty over the real error.
    fn size(&self) -> f64 {
        (self.stated / self.error).sqrt()
    }
}

/// Speed and acceleration, at the points that `kept` asks for by their time.
fn tally(
    what: &str,
    trial: &Trial,
    trials: u64,
    motion: impl Fn(&mut Noise) -> Motion,
    kept: impl Fn(f64) -> bool,
) -> [Tally; 2] {
    let mut found = [Tally::default(); 2];
    for seed in 0..trials {
        let mut rng = Noise::new(70_000 + seed);
        let motion = motion(&mut rng);
        let mut error = rng.gaussian();
        let samples: Vec<Sample> = (0..trial.count)
            .map(|i| {
                // Frame times wander.
                let lost = trial.seen.is_some_and(|seen| i >= seen);
                let time =
                    (i as f64 + 0.3 * rng.uniform()) / trial.rate + if lost { 10.0 } else { 0.0 };
                error = trial.link * error + (1.0 - trial.link.powi(2)).sqrt() * rng.gaussian();
                Sample {
                    time,
                    position: Point::new(0.0, motion(time)[0] + trial.scatter * error),
                    cov: Cov2::round(STATED),
                }
            })
            .collect();
        for state in differentiate(&samples, DEFAULT_WINDOW) {
            if kept(state.time) {
                let truth = motion(state.time);
                found[0].add(state.velocity.unwrap().y, truth[1]);
                found[1].add(state.acceleration.unwrap().y, truth[2]);
            }
        }
    }
    for (name, tally) in ["speed", "acceleration"].iter().zip(&found) {
        let (share, size) = (tally.share(), tally.size());
        println!("PASSMARK {what}, {name}: {share:.1} % held, {size:.2} times the real error");
    }
    found
}

fn start(rng: &mut Noise) -> f64 {
    std::f64::consts::TAU * rng.uniform()
}

#[test]
fn intervals_hold_when_only_the_places_scatter() {
    for rate in [30.0, 60.0, 120.0] {
        for (name, motion) in [("crawl", crawl as fn() -> Motion), ("throw", throw)] {
            let what = format!("{name} at {rate}");
            for found in tally(&what, &video(rate), 400, |_| motion(), |_| true) {
                assert!((92.0..=98.0).contains(&found.share()), "{what}");
            }
        }
    }
}

#[test]
fn intervals_hold_for_errors_that_go_together() {
    for link in [0.25, 0.45] {
        let trial = Trial {
            link,
            ..video(60.0)
        };
        for (name, motion) in [("crawl", crawl as fn() -> Motion), ("throw", throw)] {
            let what = format!("{name} with a link of {link}");
            for found in tally(&what, &trial, 400, |_| motion(), |_| true) {
                assert!((92.0..=98.0).contains(&found.share()), "{what}");
            }
        }
    }
}

/// Smoothing flattens a swing by a known sort of amount, not a random one, so once it
/// outweighs the scatter nearly all intervals hold. They must still be the right size.
#[test]
fn intervals_cover_the_flattening_of_a_swing() {
    for rate in [30.0, 60.0, 120.0] {
        for period in [1.5, 0.7] {
            let what = format!("swing of {period} s at {rate}");
            let motion = |rng: &mut Noise| swing(72.0, period, start(rng));
            for found in tally(&what, &video(rate), 200, motion, |_| true) {
                assert!(found.share() >= 92.0, "{what}");
                assert!((0.9..=2.0).contains(&found.size()), "{what}");
            }
        }
    }
}

/// Ten marks don't show enough of a swing's bend for the accelerations.
#[test]
fn marks_by_hand_on_a_swing_are_covered() {
    for (count, least) in [(10, 85.0), (12, 92.0), (16, 92.0), (24, 92.0), (40, 92.0)] {
        let trial = Trial {
            count,
            scatter: 0.8,
            ..video(12.0)
        };
        let what = format!("{count} marks on a swing");
        let motion = |rng: &mut Noise| swing(72.0, 1.5, start(rng));
        let [speed, acceleration] = tally(&what, &trial, 400, motion, |_| true);
        assert!(speed.share() >= 92.0, "{what}");
        assert!(acceleration.share() >= least, "{what}");
    }
}

/// Typical uncertainty of speed and acceleration at some rows of a track that comes in
/// parts of so many frames, with a gap between them.
fn sizes_with_gaps(parts: &[usize], gap: f64, rows: &[usize]) -> [f64; 2] {
    const TRIALS: u64 = 200;
    let gaps = parts.iter().enumerate();
    let gaps = gaps.flat_map(|(gaps, count)| std::iter::repeat_n(gaps, *count));
    let times: Vec<f64> = gaps
        .enumerate()
        .map(|(i, gaps)| i as f64 / 30.0 + gaps as f64 * gap)
        .collect();
    let mut squares = [0.0; 2];
    for seed in 0..TRIALS {
        let mut rng = Noise::new(80_000 + seed);
        let sample = |time: &f64| Sample {
            time: *time,
            position: Point::new(0.0, 14.0 * time + SCATTER * rng.gaussian()),
            cov: Cov2::round(STATED),
        };
        let samples: Vec<Sample> = times.iter().map(sample).collect();
        let states = differentiate(&samples, DEFAULT_WINDOW);
        for row in rows {
            squares[0] += states[*row].velocity.unwrap().y.sigma.powi(2);
            squares[1] += states[*row].acceleration.unwrap().y.sigma.powi(2);
        }
    }
    squares.map(|sum| (sum / (TRIALS as usize * rows.len()) as f64).sqrt())
}

/// Beside a gap, points lie to one side only, as at the ends of a track. The ± there must
/// be no worse for the gap, even if most stretches of the track hold one.
#[test]
fn a_long_gap_does_not_widen_its_neighbours() {
    let cases: [(&[usize], f64); 6] = [
        (&[24, 24], 1.3),
        (&[24, 24], 10.0),
        (&[24, 24], 33.0),
        (&[21, 21], 10.0),
        (&[20, 20, 20], 10.0),
        (&[24, 7, 24], 10.0),
    ];
    for (parts, gap) in cases {
        let count: usize = parts.iter().sum();
        let ends = [0, 1, 2, count - 3, count - 2, count - 1];
        let ends = sizes_with_gaps(&[count], 0.0, &ends);
        let (before, after) = (parts[0], count - parts[parts.len() - 1]);
        let beside = [
            before - 3,
            before - 2,
            before - 1,
            after,
            after + 1,
            after + 2,
        ];
        let beside = sizes_with_gaps(parts, gap, &beside);
        for (what, k) in [("speed", 0), ("acceleration", 1)] {
            let times = beside[k] / ends[k];
            println!("PASSMARK {what} of {parts:?} with gaps of {gap} s: {times:.2} times as wide");
            assert!((0.7..=1.5).contains(&times), "{what} {parts:?} {gap}");
        }
    }
}

#[test]
fn a_gap_in_a_short_swing_hides_no_bend() {
    let trial = Trial {
        count: 24,
        seen: Some(12),
        ..video(30.0)
    };
    let motion = |rng: &mut Noise| swing(72.0, 1.5, start(rng));
    for found in tally("12 and 12 frames of a swing", &trial, 400, motion, |_| true) {
        assert!(found.share() >= 92.0);
    }
}

/// One bounce must not blur the speeds of the whole run.
#[test]
fn a_bounce_spoils_only_its_neighbours() {
    for rate in [30.0, 60.0, 120.0] {
        for (name, motion) in [
            ("bounce", bounce as fn() -> Motion),
            ("collision", collision),
        ] {
            let away = |t: f64| ((t - 0.8) * rate).abs();
            let what = format!("{name} at {rate}, clear of it");
            for found in tally(&what, &video(rate), 300, |_| motion(), |t| away(t) > 8.5) {
                assert!((92.0..=98.0).contains(&found.share()), "{what}");
                assert!(found.size() < 1.6, "{what}");
            }
            let what = format!("{name} at {rate}, within three frames");
            // No smooth curve is right there. This only keeps it from getting worse. Without
            // counting the misfit as scatter, about as many speeds hold, but the ± of the
            // accelerations drops from 0.11 of the real error or more to 0.09 or less.
            let near = |t| away(t) < 3.5;
            let [speed, acceleration] = tally(&what, &video(rate), 300, |_| motion(), near);
            assert!(speed.share() >= 30.0, "{what}");
            assert!(acceleration.size() >= 0.1, "{what}");
        }
    }
}
