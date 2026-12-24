//! Collisions with known answers.

use tracker_core::bodies::{Body, BodyError, Collision, Span, Verdict, collide};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::synth::Noise;

const RATE: f64 = 30.0;
/// Between two frames, and late in a video.
const CONTACT: f64 = 20.0 + 0.4 / RATE;

/// Two discs that meet along `normal`, worked out by hand from the momentum and
/// restitution equations.
#[derive(Clone, Copy)]
struct Truth {
    mass: [f64; 2],
    before: [Point; 2],
    after: [Point; 2],
}

fn meet(mass: [f64; 2], before: [Point; 2], normal: Point, bounce: f64) -> Truth {
    let relative = before[0] - before[1];
    let closing = relative.x * normal.x + relative.y * normal.y;
    let push = (1.0 + bounce) * closing * mass[0] * mass[1] / (mass[0] + mass[1]);
    let after = [
        before[0] - normal * (push / mass[0]),
        before[1] + normal * (push / mass[1]),
    ];
    Truth {
        mass,
        before,
        after,
    }
}

impl Truth {
    fn momentum(&self, v: [Point; 2]) -> Point {
        v[0] * self.mass[0] + v[1] * self.mass[1]
    }

    fn energy(&self, v: [Point; 2]) -> f64 {
        let one = |b: usize| self.mass[b] * v[b].length().powi(2) / 2.0;
        one(0) + one(1)
    }

    /// Tracks of `n` frames either side, with every length read `stretch` times
    /// too large.
    fn tracks(&self, n: i32, noise: f64, stretch: f64, rng: &mut Noise) -> [Vec<Sample>; 2] {
        [0, 1].map(|b| {
            let frame = |i: i32| {
                let time = 20.0 + f64::from(i) / RATE;
                let v = if time < CONTACT {
                    self.before
                } else {
                    self.after
                };
                let start = Point::new(0.5 + 0.1 * b as f64, 0.3);
                let error = Point::new(rng.gaussian(), rng.gaussian()) * noise;
                Sample {
                    time,
                    position: (start + v[b] * (time - CONTACT)) * stretch + error,
                    // Wrong by a factor of two on purpose.
                    cov: Cov2::round(noise.max(1e-6) / 2.0),
                }
            };
            (1 - n..=n).map(frame).collect()
        })
    }
}

fn exact(m: f64) -> Measured {
    Measured::new(m, 0.0)
}

fn spans() -> (Span, Span) {
    let before = Span {
        from: 0.0,
        to: CONTACT,
    };
    let after = Span {
        from: CONTACT + 1e-9,
        to: 100.0,
    };
    (before, after)
}

fn analyse(tracks: [Vec<Sample>; 2], mass: [Measured; 2], scale: f64) -> Collision {
    let [a, b] = tracks;
    let bodies = [Body::new("A", mass[0], a), Body::new("B", mass[1], b)];
    let (before, after) = spans();
    collide(&bodies, "m", before, after, scale).unwrap()
}

/// Head on and glancing, bouncing, dull and sticking, with one object at rest.
fn cases() -> Vec<(Truth, f64)> {
    let at = Point::new;
    let glance = at(1.0, 0.0).rotated(0.6);
    vec![
        (
            meet([0.5, 0.5], [at(0.8, 0.0), at(0.0, 0.0)], at(1.0, 0.0), 1.0),
            1.0,
        ),
        (
            meet([0.4, 0.9], [at(0.9, 0.0), at(-0.3, 0.0)], at(1.0, 0.0), 0.6),
            0.6,
        ),
        (
            meet([0.5, 0.75], [at(0.7, 0.0), at(0.0, 0.0)], at(1.0, 0.0), 0.0),
            0.0,
        ),
        (
            meet([0.2, 0.3], [at(1.0, 0.2), at(0.0, 0.0)], glance, 0.9),
            0.9,
        ),
        (
            meet([0.2, 0.2], [at(0.6, 0.5), at(-0.7, 0.4)], glance, 1.0),
            1.0,
        ),
    ]
}

#[test]
fn exact_collisions_give_exact_answers() {
    for (truth, bounce) in cases() {
        let tracks = truth.tracks(10, 0.0, 1.0, &mut Noise::new(1));
        let c = analyse(tracks, truth.mass.map(exact), 0.0);
        for (side, v) in [(&c.before, truth.before), (&c.after, truth.after)] {
            let p = side.total.momentum;
            let expected = truth.momentum(v);
            assert!((p.x.value - expected.x).abs() < 1e-9);
            assert!((p.y.value - expected.y).abs() < 1e-9);
            assert!((side.total.kinetic_energy.value - truth.energy(v)).abs() < 1e-9);
            assert!(side.notes.is_empty(), "{:?}", side.notes);
        }
        let e = c.restitution.unwrap();
        assert!((e.coefficient.value - bounce).abs() < 1e-7, "{e:?}");
        assert_eq!(c.momentum, Verdict::Agree);
        let kept = bounce == 1.0;
        assert_eq!(c.energy == Verdict::Agree, kept);
    }
}

/// Counts how often a stated 95 % interval holds the truth.
struct Tally(Vec<(&'static str, u32)>, u32);

impl Tally {
    fn check(&self, label: &str, range: std::ops::RangeInclusive<f64>) {
        for (name, inside) in &self.0 {
            let coverage = f64::from(*inside) / f64::from(self.1);
            println!(
                "PASSMARK coverage of {name}, {label}: {:.1} %",
                100.0 * coverage
            );
            assert!(range.contains(&coverage), "{name} {label} {coverage}");
        }
    }
}

fn coverage(truth: Truth, bounce: f64, frames: i32, scale: f64, seed: u64) -> Tally {
    const RUNS: u32 = 1500;
    const MASS: f64 = 0.01;
    let mut rng = Noise::new(seed);
    let mut inside = Vec::new();
    for _ in 0..RUNS {
        // One error each for the whole experiment.
        let stretch = 1.0 + scale * rng.gaussian();
        let mass = truth
            .mass
            .map(|m| Measured::new(m * (1.0 + MASS * rng.gaussian()), m * MASS));
        let tracks = truth.tracks(frames, 0.001, stretch, &mut rng);
        let c = analyse(tracks, mass, scale);
        let (start, end) = (truth.momentum(truth.before), truth.momentum(truth.after));
        let (most, left) = (truth.energy(truth.before), truth.energy(truth.after));
        let e = c.restitution.expect("a clear collision");
        let found = [
            ("speed", c.before.objects[0].velocity.x, truth.before[0].x),
            ("momentum before", c.before.total.momentum.x, start.x),
            ("momentum after", c.after.total.momentum.x, end.x),
            ("change of momentum", c.momentum_change.x, 0.0),
            ("change across", c.momentum_change.y, 0.0),
            ("energy before", c.before.total.kinetic_energy, most),
            ("energy after", c.after.total.kinetic_energy, left),
            (
                "energy kept",
                c.kinetic_energy.percent.expect("energy to begin with"),
                100.0 * (left / most - 1.0),
            ),
            ("restitution", e.coefficient, bounce),
        ];
        inside.resize(found.len() + 1, ("", 0));
        for (tally, (name, m, truth)) in inside.iter_mut().zip(found) {
            tally.0 = name;
            tally.1 += u32::from((m.value - truth).abs() < 1.96 * m.sigma);
        }
        let last = inside.last_mut().unwrap();
        last.0 = "agreement of momentum";
        last.1 += u32::from(c.momentum != Verdict::Differ);
    }
    Tally(inside, RUNS)
}

#[test]
fn stated_95_percent_intervals_hold_the_truth() {
    for (k, (truth, bounce)) in cases().into_iter().enumerate() {
        let label = format!("case {k}, 15 frames");
        coverage(truth, bounce, 15, 0.005, 7).check(&label, 0.90..=0.98);
    }
}

#[test]
fn few_frames_still_give_honest_intervals() {
    // The rule for combining small samples errs on the wide side.
    for (k, (truth, bounce)) in cases().into_iter().enumerate() {
        let label = format!("case {k}, 5 frames");
        coverage(truth, bounce, 5, 0.005, 11).check(&label, 0.90..=0.995);
    }
}

#[test]
fn a_poor_scale_widens_totals_but_not_the_comparison() {
    let (truth, _) = cases()[1];
    let mass = truth.mass.map(exact);
    let run = |scale| {
        let tracks = truth.tracks(15, 0.0001, 1.0, &mut Noise::new(2));
        analyse(tracks, mass, scale)
    };
    let (good, poor) = (run(0.0), run(0.1));
    assert_eq!((good.momentum, good.energy), (poor.momentum, poor.energy));
    assert_eq!(good.kinetic_energy.percent, poor.kinetic_energy.percent);
    let e = |c: &Collision| c.restitution.unwrap().coefficient;
    assert_eq!(e(&good), e(&poor));
    let p = poor.before.total;
    let share = |m: Measured| m.sigma / m.value.abs();
    assert!((share(p.momentum.x) - 0.1).abs() < 0.01);
    assert!((share(p.kinetic_energy) - 0.2).abs() < 0.01);
}

#[test]
fn a_real_loss_of_momentum_is_seen() {
    let (mut truth, _) = cases()[1];
    // A tenth of the total goes missing, as if a buffer took it. The two carry
    // most of their momentum in opposite directions, so that is only a fiftieth of
    // what passes between them. Friction of 0.015 m/s^2 over the 15 frames that a
    // steady velocity would need takes as much, so more are needed to tell.
    truth.after[0].x -= 0.1 * truth.momentum(truth.before).x / truth.mass[0];
    let mut rng = Noise::new(17);
    let mut seen = 0;
    for _ in 0..200 {
        let tracks = truth.tracks(30, 0.0005, 1.0, &mut rng);
        let c = analyse(tracks, truth.mass.map(exact), 0.05);
        seen += u32::from(c.momentum == Verdict::Differ);
    }
    assert!(seen > 190, "{seen}");
}

#[test]
fn objects_at_different_distances_need_putting_right() {
    let (truth, bounce) = cases()[1];
    let [a, mut b] = truth.tracks(12, 0.0, 1.0, &mut Noise::new(1));
    // Seen from 2 m, an object 0.1 m nearer than the scale reads 2 / 1.9 large.
    for s in &mut b {
        s.position = s.position * (2.0 / 1.9);
    }
    let [m, n] = truth.mass.map(exact);
    let (before, after) = spans();
    let mut bodies = [Body::new("A", m, a), Body::new("B", n, b)];
    let wrong = collide(&bodies, "m", before, after, 0.0).unwrap();
    assert_eq!(wrong.momentum, Verdict::Differ);
    bodies[1].nearer = Measured::new(0.1 / 2.0, 0.005);
    let right = collide(&bodies, "m", before, after, 0.0).unwrap();
    assert_eq!(right.momentum, Verdict::Agree);
    let e = right.restitution.unwrap().coefficient;
    assert!((e.value - bounce).abs() < 1e-7);
}

#[test]
fn objects_that_never_meet_have_no_restitution() {
    let (mut truth, _) = cases()[1];
    truth.after = truth.before;
    let tracks = truth.tracks(15, 0.001, 1.0, &mut Noise::new(19));
    let c = analyse(tracks, truth.mass.map(exact), 0.0);
    assert_eq!(c.restitution, None);
    assert!(c.notes[0].starts_with("There is no coefficient of restitution"));
}

#[test]
fn huge_uncertainties_do_not_pass_for_good_agreement() {
    let (truth, _) = cases()[1];
    let tracks = truth.tracks(6, 0.02, 1.0, &mut Noise::new(23));
    let c = analyse(tracks, truth.mass.map(exact), 0.0);
    assert_eq!(c.momentum, Verdict::AgreeLoosely);
}

#[test]
fn spans_must_run_in_order() {
    let (truth, _) = cases()[0];
    let [a, b] = truth.tracks(8, 0.0, 1.0, &mut Noise::new(1));
    let mass = exact(0.5);
    let bodies = [Body::new("A", mass, a), Body::new("B", mass, b)];
    let (before, after) = spans();
    let error = collide(&bodies, "m", after, before, 0.0).unwrap_err();
    assert_eq!(error, BodyError::SpansOverlap);
}

#[test]
fn a_distance_shared_by_both_objects_cannot_hide_a_lost_momentum() {
    let (truth, _) = cases()[1];
    let tracks = truth.tracks(15, 0.001, 1.0, &mut Noise::new(29));
    let (before, after) = spans();
    let at = |sigma| {
        let [a, b] = tracks.clone();
        let [m, n] = truth.mass.map(exact);
        let mut bodies = [Body::new("A", m, a), Body::new("B", n, b)];
        for body in &mut bodies {
            body.nearer = Measured::new(0.05, sigma);
        }
        collide(&bodies, "m", before, after, 0.0).unwrap()
    };
    let (sure, unsure) = (at(0.0), at(0.02));
    // It stretches every length alike, before and after.
    let same = |a: Measured, b: Measured| assert!((a.sigma / b.sigma - 1.0).abs() < 1e-6);
    let part = |c: &Collision| c.kinetic_energy.percent.unwrap();
    same(part(&sure), part(&unsure));
    // What noise left of the momentum is stretched too, but that is next to nothing.
    let lost = |c: &Collision| c.momentum_change.x.sigma;
    assert!((lost(&unsure) / lost(&sure) - 1.0).abs() < 0.01);
    assert_eq!(sure.momentum, unsure.momentum);
    let bounce = |c: &Collision| c.restitution.unwrap().coefficient;
    same(bounce(&sure), bounce(&unsure));
    let energy = |c: &Collision| c.before.total.kinetic_energy.sigma;
    assert!(energy(&unsure) > 2.0 * energy(&sure));
}

/// 0.5 kg at 0.8 m/s meets an equal trolley at rest and they stick. Friction
/// slows whatever moves, and `lost` of the momentum goes missing. `frames` are
/// those before and after, at `rate` a second.
fn stick(rate: f64, frames: [i32; 2], friction: f64, lost: f64, rng: &mut Noise) -> Collision {
    let after = 0.4 * (1.0 - lost);
    let tracks = [0.0, 0.1].map(|start| {
        let frame = |i: i32| {
            let time = 20.0 + f64::from(i) / rate;
            let t = time - CONTACT;
            let speed = match (t < 0.0, start == 0.0) {
                (false, _) => after,
                (true, true) => 0.8,
                (true, false) => 0.0,
            };
            let slowed = if speed > 0.0 {
                friction * t * t / 2.0
            } else {
                0.0
            };
            let place = Point::new(start + speed * t - slowed, 0.3);
            let error = Point::new(rng.gaussian(), rng.gaussian()) * 0.001;
            Sample {
                time,
                position: place + error,
                cov: Cov2::round(0.001),
            }
        };
        (1 - frames[0]..=frames[1]).map(frame).collect()
    });
    analyse(tracks, [exact(0.5), exact(0.5)], 0.0)
}

/// How often momentum is said to differ, in per cent.
fn alarms(frames: i32, friction: f64, lost: f64) -> f64 {
    const RUNS: u32 = 1000;
    let mut rng = Noise::new(37);
    let mut run = || stick(RATE, [frames; 2], friction, lost, &mut rng);
    let differ = |_| run().momentum == Verdict::Differ;
    let count = (0..RUNS).map(differ).filter(|d| *d).count();
    100.0 * count as f64 / f64::from(RUNS)
}

#[test]
fn slight_friction_is_not_taken_for_lost_momentum() {
    // Five frames cannot show friction, only allow for it.
    for (frames, most) in [(5, 12.0), (10, 8.0)] {
        let found = [0.0, 0.02, 0.05, 0.1].map(|a| alarms(frames, a, 0.0));
        println!("PASSMARK false alarms, {frames} frames, 0 to 0.1 m/s2: {found:?} %");
        assert!(found.iter().all(|f| *f < most), "{frames} {found:?}");
    }
}

#[test]
fn a_slope_that_cannot_be_seen_is_pointed_out() {
    // A bench tilted by 2 degrees. What matters is how long the frames last and
    // how noisy they are, and not how many there are.
    const RUNS: u32 = 500;
    let mut rng = Noise::new(53);
    for (rate, frames, hidden) in [
        (60.0, [12, 12], true),
        (60.0, [15, 15], true),
        (30.0, [5, 5], true),
        (30.0, [30, 8], true),
        (30.0, [8, 30], true),
        (60.0, [30, 30], false),
        (30.0, [15, 15], false),
    ] {
        let (mut noted, mut fooled) = (0, 0);
        for _ in 0..RUNS {
            let c = stick(rate, frames, 9.81 * 2f64.to_radians().sin(), 0.0, &mut rng);
            let told = c.notes.iter().any(|n| n.contains("slope"));
            noted += u32::from(told);
            fooled += u32::from(!told && c.momentum == Verdict::Differ);
        }
        println!(
            "PASSMARK slope, {frames:?} frames at {rate}: {noted} of {RUNS} noted, {fooled} false alarms without a note"
        );
        assert_eq!(noted > RUNS / 2, hidden, "{rate} {frames:?} {noted}");
        assert!(noted.min(RUNS - noted) < 5, "{rate} {frames:?} {noted}");
        assert!(fooled < 40, "{rate} {frames:?} {fooled}");
    }
}

#[test]
fn positions_that_are_not_in_metres_are_refused() {
    let (truth, _) = cases()[0];
    let [a, b] = truth.tracks(8, 0.0, 1.0, &mut Noise::new(1));
    let mass = exact(0.5);
    let bodies = [Body::new("A", mass, a), Body::new("B", mass, b)];
    let (before, after) = spans();
    for unit in ["px", "cm", "mm", ""] {
        let error = collide(&bodies, unit, before, after, 0.0).unwrap_err();
        assert_eq!(error, BodyError::NotMetres(unit.to_owned()));
    }
}

#[test]
fn momentum_really_lost_is_noticed_despite_friction() {
    let mut missed = Vec::new();
    for (frames, least) in [
        (5, [0.0, 40.0, 90.0]),
        (10, [15.0, 70.0, 98.0]),
        (20, [90.0, 99.0, 99.0]),
    ] {
        for friction in [0.0, 0.05] {
            let found = [0.05, 0.1, 0.2].map(|lost| alarms(frames, friction, lost));
            println!(
                "PASSMARK noticed, {frames} frames, {friction} m/s2, 5 10 20 % lost: {found:?} %"
            );
            if found.iter().zip(least).any(|(f, l)| *f < l) {
                missed.push((frames, friction, found));
            }
        }
    }
    assert!(missed.is_empty(), "{missed:?}");
}

#[test]
fn objects_that_meet_in_free_fall_keep_their_momentum() {
    let (truth, _) = cases()[4];
    let mut rng = Noise::new(43);
    let mut differ = 0;
    for _ in 0..500 {
        let mut tracks = truth.tracks(12, 0.001, 1.0, &mut rng);
        for s in tracks.iter_mut().flatten() {
            s.position.y -= 9.81 * (s.time - CONTACT).powi(2) / 2.0;
        }
        let c = analyse(tracks, truth.mass.map(exact), 0.0);
        differ += u32::from(c.momentum == Verdict::Differ);
    }
    println!("PASSMARK false alarms in free fall: {differ} of 500");
    assert!(differ < 40, "{differ}");
}

#[test]
fn a_test_too_weak_to_notice_is_not_called_agreement() {
    // A heavy ball hits a light one, and half of what the light one should have
    // gained is missing. Beside the heavy ball's momentum that is nothing.
    let at = Point::new;
    let mut truth = meet([1.0, 0.02], [at(0.8, 0.0), at(0.0, 0.0)], at(1.0, 0.0), 1.0);
    truth.after[1].x /= 2.0;
    let mut rng = Noise::new(47);
    let mut fooled = 0;
    for _ in 0..500 {
        let tracks = truth.tracks(8, 0.001, 1.0, &mut rng);
        let c = analyse(tracks, truth.mass.map(exact), 0.0);
        fooled += u32::from(c.momentum == Verdict::Agree);
    }
    println!("PASSMARK a missing half called agreement: {fooled} of 500");
    assert!(fooled < 10, "{fooled}");
}

#[test]
fn the_change_itself_carries_the_error_of_the_scale() {
    let (mut truth, _) = cases()[1];
    truth.after[0].x -= 0.2;
    let run = |scale| {
        let tracks = truth.tracks(15, 0.00001, 1.0, &mut Noise::new(2));
        analyse(tracks, truth.mass.map(exact), scale)
            .momentum_change
            .x
    };
    let (good, poor) = (run(0.0), run(0.1));
    assert!(
        (poor.sigma / poor.value.abs() - 0.1).abs() < 0.001,
        "{poor:?}"
    );
    assert!(good.sigma < 0.01 * good.value.abs(), "{good:?}");
}
