//! How many marks by hand are enough, through everything that a student uses.

use std::collections::BTreeMap;
use tracker_core::fit::Model;
use tracker_core::geom::{Measured, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const TRIES: u32 = 3000;
/// Pixels for each metre.
const SCALE: f64 = 400.0;
const FALL: f64 = 9.81 * SCALE;
const COUNTS: [usize; 5] = [6, 8, 10, 15, 25];

#[derive(Default)]
struct Tally {
    held: u32,
    total: u32,
    wide: Vec<f64>,
    off: f64,
    said: BTreeMap<String, u32>,
}

impl Tally {
    fn add(&mut self, m: Measured, truth: f64) {
        self.held += u32::from((m.value - truth).abs() < 1.96 * m.sigma);
        self.total += 1;
        self.wide.push(1.96 * m.sigma);
        self.off += m.value - truth;
    }

    fn print(&mut self, name: &str, size: f64) {
        self.wide.sort_by(f64::total_cmp);
        let n = self.wide.len();
        let at = |q: f64| 100.0 * self.wide[(q * (n - 1) as f64) as usize] / size;
        let all = f64::from(self.total);
        let said: Vec<String> = self
            .said
            .iter()
            .map(|(s, k)| format!("{:.1}% {s}", 100.0 * f64::from(*k) / all))
            .collect();
        println!(
            "ROW {name} | held {:.1} | ± % median {:.2} (5 to 95 %: {:.2} to {:.2}) | mean error % {:.2} | {}",
            100.0 * f64::from(self.held) / all,
            at(0.5),
            at(0.05),
            at(0.95),
            100.0 * self.off / all / size,
            said.join("; ")
        );
    }
}

/// Up to `n` frames spread evenly from one to another, none twice.
fn spread(from: usize, to: usize, n: usize) -> Option<Vec<usize>> {
    let there = (to + 1).checked_sub(from)?;
    let place = |i: usize| from + (i * (there - 1) + (n - 1) / 2) / (n - 1);
    (there >= n).then(|| (0..n).map(place).collect())
}

/// Height in the picture at each frame, clicked with an error.
fn film(rate: f64, places: &[(usize, f64)], click: f64, rng: &mut Noise) -> Project {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 1920,
        height: 1080,
        frames: 5000,
        rate,
    };
    let mut project = Project::new(clip);
    project.calibration.origin = Some(Point::new(0.0, 1080.0));
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, y) in places {
        let off = Point::new(rng.gaussian(), rng.gaussian()) * click;
        let pixel = Point::new(300.0, 1080.0 - y) + off;
        project.put(0, *frame, Mark::by_hand(*frame as f64 / rate, pixel, 14.0));
    }
    project
}

/// Fit between two frames, and count the warnings shown.
fn fitted(
    project: &Project,
    model: Model,
    frames: (usize, usize),
    rate: f64,
    tally: &mut Tally,
) -> Option<Vec<Measured>> {
    let at = |frame: usize, by: f64| (frame as f64 + by) / rate;
    let choice = FitChoice {
        axis: Axis::Y,
        model,
        between: Some((at(frames.0, -0.4), at(frames.1, 0.4))),
    };
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let mut say = |text: String| {
        let text: String = text
            .chars()
            .filter(|c| !c.is_ascii_digit())
            .take(60)
            .collect();
        *tally.said.entry(text).or_default() += 1;
    };
    match analysis.fit_with_notes(choice) {
        Ok((fit, notes)) => {
            analysis
                .notes
                .iter()
                .chain(&notes)
                .cloned()
                .for_each(&mut say);
            fit.doubts.iter().for_each(|d| say(format!("{d:?}")));
            Some(fit.parameters)
        }
        Err(why) => {
            say(format!("refused: {why}"));
            None
        }
    }
}

fn falls(rate: f64, click: f64, rng: &mut Noise) {
    let last = (2.0 / 9.81_f64).sqrt();
    for n in COUNTS {
        let mut tally = Tally::default();
        for _ in 0..TRIES {
            // Release falls anywhere between two frames.
            let release = 2.0 + rng.uniform();
            let to = (release + last * rate).floor() as usize;
            let Some(frames) = spread(3, to, n) else {
                continue;
            };
            let height = |f: &usize| {
                let t = (*f as f64 - release) / rate;
                (*f, 900.0 - FALL * t * t / 2.0)
            };
            let places: Vec<_> = frames.iter().map(height).collect();
            let project = film(rate, &places, click, rng);
            if let Some(p) = fitted(&project, Model::Parabola, (3, to), rate, &mut tally) {
                tally.add(p[2], -FALL);
            }
        }
        if tally.total > 0 {
            tally.print(&format!("fall {rate} click {click} n {n}"), FALL);
        }
    }
}

/// Speeds are 0.5 m/s before and 0.15 m/s after.
#[derive(Clone, Copy)]
struct Hit {
    name: &'static str,
    /// Frames, or seconds if below 1, that the objects touch.
    touch: f64,
    /// Marks of the contact left in on each side.
    left_in: usize,
    /// Slowing down, in metres a second each second.
    friction: f64,
}

const BEFORE: f64 = 0.5 * SCALE;
const AFTER: f64 = 0.15 * SCALE;

/// Place at a time from the start of contact, which lasts `touch`; the push rises and
/// falls as half a sine.
fn trolley(t: f64, touch: f64, friction: f64) -> f64 {
    let change = AFTER - BEFORE;
    let pushed = if t <= 0.0 {
        0.0
    } else if t < touch {
        let w = std::f64::consts::PI / touch;
        change * (t - (w * t).sin() / w) / 2.0
    } else {
        change * (t - touch / 2.0)
    };
    500.0 + BEFORE * t + pushed - friction * SCALE * t * t / 2.0
}

fn hits(hit: Hit, rate: f64, click: f64, span: f64, rng: &mut Noise) {
    for n in COUNTS {
        // One mark for each frame if `span` is 0.
        let frames = if span == 0.0 {
            n
        } else {
            (span * rate).round() as usize
        };
        let (mut before, mut after) = (Tally::default(), Tally::default());
        for _ in 0..TRIES {
            let begins = 1000.0 + rng.uniform();
            let lasts = if hit.touch < 1.0 {
                hit.touch * rate
            } else {
                hit.touch
            };
            let touch = lasts / rate;
            // The last frame that is clear of the hit, and the first.
            let clear = begins.floor() as usize;
            let free = (begins + lasts).ceil() as usize;
            let (a, b) = (clear + 1 - frames.min(clear), free + frames - 1);
            let (Some(first), Some(second)) = (spread(a, clear, n), spread(free, b, n)) else {
                continue;
            };
            let (to, from) = (clear + hit.left_in, free - hit.left_in);
            let extra = (clear + 1..=to).chain(from..free);
            let mut all: Vec<usize> = first.into_iter().chain(second).chain(extra).collect();
            all.sort_unstable();
            all.dedup();
            let place = |f: &usize| {
                (
                    *f,
                    trolley((*f as f64 - begins) / rate, touch, hit.friction),
                )
            };
            let places: Vec<_> = all.iter().map(place).collect();
            let project = film(rate, &places, click, rng);
            if let Some(p) = fitted(&project, Model::Line, (a, to), rate, &mut before) {
                before.add(p[1], BEFORE);
            }
            if let Some(p) = fitted(&project, Model::Line, (from, b), rate, &mut after) {
                after.add(p[1], AFTER - hit.friction * SCALE * touch);
            }
        }
        if before.total > 0 {
            let name = format!(
                "hit {} rate {rate} click {click} over {span} n {n}",
                hit.name
            );
            before.print(&format!("{name} before"), BEFORE);
            after.print(&format!("{name} after"), BEFORE);
        }
    }
}

/// A ball falling `slower` more slowly in the second half than in the first.
fn liquids(pixels: f64, seconds: f64, rate: f64, click: f64, slower: f64, rng: &mut Noise) {
    let speed = pixels / seconds;
    let frames = (seconds * rate).round() as usize;
    for n in COUNTS {
        let mut tally = Tally::default();
        let (mut apart, mut pairs) = (0, 0);
        for _ in 0..TRIES {
            let (Some(first), Some(second)) = (
                spread(10, 9 + frames, n),
                spread(10 + frames, 9 + 2 * frames, n),
            ) else {
                continue;
            };
            let middle = 9.5 + frames as f64;
            let place = |f: usize| {
                let t = (f as f64 - middle) / rate;
                (
                    f,
                    600.0 - speed * if t < 0.0 { t } else { t * (1.0 - slower) },
                )
            };
            let places: Vec<_> = first.into_iter().chain(second).map(place).collect();
            let project = film(rate, &places, click, rng);
            let one = fitted(&project, Model::Line, (10, 9 + frames), rate, &mut tally);
            let two = fitted(
                &project,
                Model::Line,
                (10 + frames, 9 + 2 * frames),
                rate,
                &mut Tally::default(),
            );
            if let (Some(one), Some(two)) = (one, two) {
                tally.add(one[1], -speed);
                pairs += 1;
                let sigma = one[1].sigma.hypot(two[1].sigma);
                apart += u32::from((one[1].value - two[1].value).abs() > 1.96 * sigma);
            }
        }
        if pairs > 0 {
            tally.print(&format!("liquid {pixels} px in {seconds} s rate {rate} click {click} slower {slower} n {n} halves differ {:.1}", 100.0 * f64::from(apart) / f64::from(pairs)), speed);
        }
    }
}

fn main() {
    let mut rng = Noise::new(20_261_224);
    let clean = Hit {
        name: "clean",
        touch: 1e-6,
        left_in: 0,
        friction: 0.0,
    };
    let cases = [
        clean,
        Hit {
            name: "one-left-in",
            left_in: 1,
            ..clean
        },
        Hit {
            name: "3-frames-out",
            touch: 3.0,
            ..clean
        },
        Hit {
            name: "3-frames-one-left-in",
            touch: 3.0,
            left_in: 1,
            ..clean
        },
        Hit {
            name: "50ms-one-left-in",
            touch: 0.05,
            left_in: 1,
            ..clean
        },
        Hit {
            name: "friction-0.05",
            friction: 0.05,
            ..clean
        },
        Hit {
            name: "friction-0.1",
            friction: 0.1,
            ..clean
        },
    ];
    for rate in [30.0, 60.0, 240.0] {
        for click in [0.5, 1.0] {
            falls(rate, click, &mut rng);
            for hit in cases {
                for span in [0.0, 0.2, 0.6] {
                    hits(hit, rate, click, span, &mut rng);
                }
            }
        }
    }
    for (pixels, seconds) in [(100.0, 3.0), (200.0, 3.0), (200.0, 0.75)] {
        for rate in [30.0, 60.0] {
            for click in [0.5, 1.0] {
                for slower in [0.0, 0.02, 0.05] {
                    liquids(pixels, seconds, rate, click, slower, &mut rng);
                }
            }
        }
    }
}
