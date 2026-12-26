//! A change of momentum that is not real must never be stated without saying what else
//! can cause it.

use tracker_core::bodies::{Body, Collision, Span, Verdict, collide};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::synth::Noise;

const RUNS: u32 = 1000;
/// Frames a second, and pixels a metre.
const RATE: f64 = 30.0;
const SCALE: f64 = 400.0;

/// Two equal trolleys, one at rest, that push on each other for `touch` seconds and then
/// move together. Friction slows whatever moves, all the while.
struct Push {
    touch: f64,
    friction: f64,
    /// Share of the momentum that something else takes.
    lost: f64,
}

impl Push {
    fn place(&self, trolley: usize, t: f64) -> f64 {
        let (start, before) = [(0.0, 0.8), (0.1, 0.0)][trolley];
        let after = 0.4 * (1.0 - self.lost);
        let pushed = t.clamp(0.0, self.touch);
        let by_push = (after - before) * (pushed * pushed / (2.0 * self.touch) + (t - pushed));
        let moves = trolley == 0 || t > 0.0;
        let slowed = if moves {
            self.friction * t * t / 2.0
        } else {
            0.0
        };
        start + before * t + if t > 0.0 { by_push } else { 0.0 } - slowed
    }

    /// `marks` over about a second on each side, clicked to half a pixel. `inside` frames
    /// of the contact are taken for frames before it, and as many for frames after it.
    fn mark(&self, marks: i32, inside: i32, rng: &mut Noise) -> Collision {
        let click = 0.5 / SCALE;
        let step = f64::from(30 / marks) / RATE;
        let shift = rng.uniform() / RATE;
        let inside = f64::from(inside) / RATE;
        let before = |i: i32| inside - shift - f64::from(i) * step;
        let after = |i: i32| self.touch - inside + shift + f64::from(i) * step;
        let mut times: Vec<f64> = (0..marks).rev().map(before).collect();
        times.extend((0..marks).map(after));
        let bodies = [0, 1].map(|trolley| {
            let sample = |t: &f64| Sample {
                time: *t,
                position: Point::new(self.place(trolley, *t), 0.0)
                    + Point::new(rng.gaussian(), rng.gaussian()) * click,
                cov: Cov2::round(click),
            };
            let track = times.iter().map(sample).collect();
            Body::new(["A", "B"][trolley], Measured::new(0.5, 0.0), track)
        });
        let span = |from, to| Span { from, to };
        let (first, second) = times.split_at(marks as usize);
        let spans = [first, second].map(|t| span(t[0] - 1e-6, t[t.len() - 1] + 1e-6));
        collide(&bodies, "m", spans[0], spans[1], 0.0).unwrap()
    }
}

fn is_told(c: &Collision) -> bool {
    c.notes
        .iter()
        .any(|n| n.starts_with("Momentum can seem to change"))
}

/// How often momentum is said to change, in per cent. Each time a note must be there, and
/// at no other.
fn said_to_change(push: &Push, marks: i32, inside: i32) -> f64 {
    let mut rng = Noise::new(61);
    let mut said = 0;
    for _ in 0..RUNS {
        let c = push.mark(marks, inside, &mut rng);
        let differs = c.momentum == Verdict::Differ;
        assert_eq!(is_told(&c), differs, "{:?}", c.notes);
        said += u32::from(differs);
    }
    100.0 * f64::from(said) / f64::from(RUNS)
}

#[test]
fn a_false_change_of_momentum_always_comes_with_its_likely_causes() {
    for friction in [0.0, 0.05, 0.1] {
        for marks in [6, 10, 15] {
            let push = Push {
                touch: 0.2,
                friction,
                lost: 0.0,
            };
            let push = &push;
            let said = std::thread::scope(|scope| {
                [0, 1, 2]
                    .map(|inside| scope.spawn(move || said_to_change(push, marks, inside)))
                    .map(|share| share.join().unwrap())
            });
            println!(
                "PASSMARK false change, friction {friction}, {marks} marks a side, 0 to 2 frames of the contact in each: {said:?} %"
            );
            assert!(said[0] < 10.0, "{friction} {marks}: {said:?}");
        }
    }
}

#[test]
fn a_real_change_is_still_said() {
    let push = Push {
        touch: 0.1,
        friction: 0.02,
        lost: 0.2,
    };
    let said = said_to_change(&push, 15, 0);
    println!("PASSMARK a fifth of the momentum lost is noticed {said:.1} % of the time");
    assert!(said > 90.0, "{said}");
}
