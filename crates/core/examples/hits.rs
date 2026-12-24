//! Speeds at the moment of a hit, from marks by hand and slowing trolleys.

use std::collections::BTreeMap;
use tracker_core::bodies::{Body, Span, Verdict, collide};
use tracker_core::fit::{Doubt, Model};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::Sample;
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const TRIES: u32 = 2000;
const SCALE: f64 = 400.0;
/// Metres a second along the track, before and after, of two equal trolleys.
const SPEEDS: [[f64; 2]; 2] = [[0.5, 0.15], [0.0, 0.35]];
const MASS: f64 = 0.5;

#[derive(Clone, Copy)]
struct Case {
    rate: f64,
    click: f64,
    span: f64,
    count: usize,
    friction: f64,
    /// Frames that they touch for.
    touch: f64,
    /// Contact frames marked and used on each side.
    left_in: usize,
    /// Frames that time zero is off by.
    off: i64,
}

#[derive(Default)]
struct Counts {
    held: BTreeMap<&'static str, (u32, u32)>,
    wide: BTreeMap<&'static str, Vec<f64>>,
}

impl Counts {
    fn yes(&mut self, name: &'static str, is_so: bool) {
        let count = self.held.entry(name).or_default();
        *count = (count.0 + u32::from(is_so), count.1 + 1);
    }

    fn add(&mut self, name: &'static str, m: Measured, truth: f64) {
        self.yes(name, (m.value - truth).abs() < 1.96 * m.sigma);
        self.wide.entry(name).or_default().push(1.96 * m.sigma);
    }

    fn text(&mut self) -> String {
        let mut text = String::new();
        for (name, (yes, all)) in &self.held {
            text += &format!(" | {name} {:.1}", 100.0 * f64::from(*yes) / f64::from(*all));
            if let Some(wide) = self.wide.get_mut(name) {
                wide.sort_by(f64::total_cmp);
                text += &format!(" ±{:.4}", wide[wide.len() / 2]);
            }
        }
        text
    }
}

/// Metres along the track, `t` seconds from first touching.
fn place(object: usize, t: f64, case: &Case) -> f64 {
    let [before, after] = SPEEDS[object];
    let touch = case.touch / case.rate;
    let change = after - before;
    let pushed = if t <= 0.0 {
        0.0
    } else if t < touch {
        let w = std::f64::consts::PI / touch;
        change * (t - (w * t).sin() / w) / 2.0
    } else {
        change * (t - touch / 2.0)
    };
    // Nothing slows what is at rest, and friction adds nothing during the push.
    let slowing = |from: f64, moves: bool| {
        if moves {
            from * from / 2.0 * case.friction
        } else {
            0.0
        }
    };
    before * t + pushed
        - slowing(t.min(0.0), before != 0.0)
        - slowing((t - touch).max(0.0), after != 0.0)
}

fn spread(from: usize, to: usize, n: usize) -> Vec<usize> {
    let there = to + 1 - from;
    (0..n)
        .map(|i| from + (i * (there - 1) + (n - 1) / 2) / (n - 1))
        .collect()
}

fn run(case: Case, rng: &mut Noise) {
    let Case {
        rate, click, count, ..
    } = case;
    let frames = (case.span * rate).round() as usize;
    if frames < count {
        return;
    }
    let mut kinds: BTreeMap<&str, Counts> = BTreeMap::new();
    for _ in 0..TRIES {
        let begins = 200.0 + rng.uniform();
        let (clear, free) = (
            begins.floor() as usize,
            (begins + case.touch).ceil() as usize,
        );
        let (a, b) = (clear + 1 - frames, free + frames - 1);
        let (to, from) = (clear + case.left_in, free - case.left_in);
        let mut all = [spread(a, clear, count), spread(free, b, count)].concat();
        all.extend((clear + 1..=to).chain(from..free));
        all.sort_unstable();
        all.dedup();
        let clip = Clip {
            name: "a.mp4".into(),
            width: 1920,
            height: 1080,
            frames: 5000,
            rate,
        };
        let mut project = Project::new(clip);
        project.calibration.origin = Some(Point::new(0.0, 1080.0));
        let zero = (clear + free) as i64 / 2 + case.off;
        project.time_origin = Some(zero as f64 / rate);
        let mut tracks: [Vec<Sample>; 2] = [vec![], vec![]];
        for object in 0..2 {
            project.objects.push(TrackedObject::new("Trolley"));
            for &frame in &all {
                let x = 700.0 + SCALE * place(object, (frame as f64 - begins) / rate, &case);
                let pixel =
                    Point::new(x, 500.0) + Point::new(rng.gaussian(), rng.gaussian()) * click;
                let time = frame as f64 / rate;
                project.put(object, frame, Mark::by_hand(time, pixel, 14.0));
                tracks[object].push(Sample {
                    time,
                    position: pixel * (1.0 / SCALE),
                    cov: Cov2::round(0.5 / SCALE),
                });
            }
        }
        let edge = |frame: usize, by: f64| (frame as f64 + by) / rate;
        let sides = [
            (edge(a, -0.4), edge(to, 0.4)),
            (edge(from, -0.4), edge(b, 0.4)),
        ];
        // Speeds at first touching and on parting.
        let total = |side: usize| SPEEDS[0][side] + SPEEDS[1][side];
        for (kind, model) in [("line", Model::Line), ("parabola", Model::Parabola)] {
            let counts = kinds.entry(kind).or_default();
            let mut sums = [Measured::new(0.0, 0.0); 2];
            let mut misses = false;
            for (side, between) in sides.iter().enumerate() {
                for object in 0..2 {
                    let analysis = project.analyse(&project.objects[object]).unwrap();
                    let choice = FitChoice {
                        axis: Axis::X,
                        model,
                        between: Some(*between),
                    };
                    let fit = analysis.fit(choice).unwrap();
                    let m = fit.parameters[1];
                    let speed = Measured::new(m.value / SCALE, m.sigma / SCALE);
                    let name = [["A before", "A after"], ["B before", "B after"]][object][side];
                    counts.add(name, speed, SPEEDS[object][side]);
                    let missed = fit.doubts.contains(&Doubt::Misses);
                    if SPEEDS[object][side] != 0.0 {
                        counts.yes("Misses, each", missed);
                    }
                    misses |= missed;
                    let sum = &mut sums[side];
                    *sum = Measured::new(sum.value + speed.value, sum.sigma.hypot(speed.sigma));
                }
            }
            counts.add("total before", sums[0], total(0));
            counts.add("total after", sums[1], total(1));
            counts.yes("Misses, any", misses);
            let sigma = sums[0].sigma.hypot(sums[1].sigma);
            counts.yes(
                "looks lost or gained",
                (sums[0].value - sums[1].value).abs() > 1.96 * sigma,
            );
        }
        let counts = kinds.entry("collide").or_default();
        let mass = Measured::new(MASS, 0.0);
        let [one, two] = tracks;
        let bodies = [Body::new("A", mass, one), Body::new("B", mass, two)];
        let span = |side: usize| Span {
            from: sides[side].0,
            to: sides[side].1,
        };
        match collide(&bodies, "m", span(0), span(1), 0.0) {
            Ok(found) => {
                counts.yes("refused", false);
                for (side, steady) in [&found.before, &found.after].into_iter().enumerate() {
                    for (object, moving) in steady.objects.iter().enumerate() {
                        let name = [["A before", "A after"], ["B before", "B after"]][object][side];
                        counts.add(name, moving.velocity.x, SPEEDS[object][side]);
                    }
                    let p = steady.total.momentum.x;
                    let p = Measured::new(p.value / MASS, p.sigma / MASS);
                    counts.add(["total before", "total after"][side], p, total(side));
                }
                counts.yes("looks lost or gained", found.momentum == Verdict::Differ);
                counts.yes("notes", !found.notes.is_empty());
            }
            Err(_) => counts.yes("refused", true),
        }
    }
    for (kind, counts) in &mut kinds {
        println!(
            "ROW {kind} rate {rate} click {click} over {} n {count} friction {} touch {} in {} off {}{}",
            case.span,
            case.friction,
            case.touch,
            case.left_in,
            case.off,
            counts.text()
        );
    }
}

fn main() {
    let mut rng = Noise::new(5_150);
    for rate in [30.0, 60.0] {
        for click in [0.5, 1.0] {
            for span in [0.6, 1.0] {
                for count in [6, 10, 15] {
                    for friction in [0.0, 0.05, 0.1] {
                        for (touch, left_in, off) in [
                            (0.0, 0, 0),
                            (0.0, 1, 0),
                            (3.0, 0, 0),
                            (3.0, 1, 0),
                            (0.0, 0, 1),
                            (0.0, 0, -1),
                            (3.0, 0, 1),
                        ] {
                            let touch = if touch == 0.0 { 1e-6 } else { touch };
                            run(
                                Case {
                                    rate,
                                    click,
                                    span,
                                    count,
                                    friction,
                                    touch,
                                    left_in,
                                    off,
                                },
                                &mut rng,
                            );
                        }
                    }
                }
            }
        }
    }
}
