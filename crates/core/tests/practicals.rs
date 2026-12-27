//! School practicals on made-up clips whose right answer is known, from the video to the
//! result.

use std::f64::consts::TAU;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::path::PathBuf;
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::follow::{Run, Target};
use tracker_core::geom::{Measured, Point};
use tracker_core::practicals::{Found, Practical, Verdict, compare, find};
use tracker_core::project::{Clip, ClipRange, FitChoice, Project, TrackedObject};
use tracker_core::synth::{Noise, Pose, Scene};
use tracker_core::video::{Codec, Video, encode};

const G: f64 = 9.81;
/// The first of the numbers that the noise of these clips is drawn from.
const SEEDS: u64 = 700;

/// A clip of something that moves, and what a student would do with it.
struct Filmed {
    name: String,
    rate: f64,
    frames: usize,
    /// Pixels to a metre.
    scale: f64,
    /// The first frame of the part that is used.
    from: usize,
    is_blurred: bool,
    seed: u64,
}

impl Filmed {
    /// Make the clip, follow the ball in it, and draw a line of 1 m or as much as there is
    /// room for, half a pixel off at each end. `place` is in metres from the middle of the
    /// picture, with y up.
    fn seen(&self, place: impl Fn(f64) -> Point) -> Project {
        let file = std::env::temp_dir();
        let file = file.join(format!(
            "practical-{}-{}.mp4",
            self.name,
            std::process::id()
        ));
        let at = |t: f64| {
            let place = place(t);
            Point::new(320.0 + self.scale * place.x, 240.0 - self.scale * place.y)
        };
        let scene = Scene {
            noise: 3.0,
            ..Scene::default()
        };
        // A fall is a blur: the shutter is open for a quarter of the time between two pictures.
        let moments = if self.is_blurred { 5 } else { 1 };
        let pictures = (0..self.frames).map(|frame| {
            let times = (0..moments).map(|k| (frame as f64 + f64::from(k) / 16.0) / self.rate);
            let poses = times.map(|t| Pose {
                centre: at(t),
                angle: 0.0,
            });
            let poses: Vec<Pose> = poses.collect();
            scene.render_blurred(&poses, 1000 * self.seed + frame as u64)
        });
        encode(
            &file,
            self.rate,
            Codec::Mpeg4 { quality: 3 },
            None,
            pictures,
        )
        .unwrap();
        let removed = Removed(file);
        let video = Video::open(&removed.0).unwrap();
        let mut project = Project::new(Clip::of(&video));
        project.objects.push(TrackedObject::new("Ball"));
        let target = Target {
            at: at(self.from as f64 / self.rate),
            radius: Some(scene.radius),
        };
        for step in Run::start(&video, self.from, usize::MAX, target, 0).unwrap() {
            project.record(0, &step.unwrap());
        }
        let found = project.objects[0].marks.len();
        assert_eq!(found, self.frames - self.from, "{}", self.name);

        let mut rng = Noise::new(self.seed);
        let mut end =
            |y: f64| Point::new(30.0, y) + Point::new(rng.gaussian(), rng.gaussian()) * 0.5;
        let length = (400.0 / self.scale).min(1.0);
        project.calibration.scale = Some(Scale::Line {
            a: end(440.0),
            b: end(440.0 - length * self.scale),
            length,
        });
        project.calibration.unit = "m".into();
        project
    }
}

struct Removed(PathBuf);

impl Drop for Removed {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn practical(key: &str) -> &'static Practical {
    find(key).unwrap()
}

fn result(project: &Project, key: &str, model: Model, typed: Option<Measured>) -> Found {
    let practical = practical(key);
    let choice = FitChoice {
        axis: practical.axis,
        model,
        between: None,
    };
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let fit = analysis.fit(choice).unwrap();
    let turned = project.calibration.angle;
    let found = practical.work_out(&analysis, choice, &fit, typed, turned);
    found.unwrap()
}

fn used(start: usize, end: usize) -> Option<ClipRange> {
    let step = NonZeroUsize::MIN;
    Some(ClipRange { start, end, step })
}

/// Typed as "± half".
fn typed(value: f64, half: f64) -> Option<Measured> {
    Some(Measured::new(value, half / 1.96))
}

/// Let go after a tenth of a second at rest.
fn fall(g: f64, seed: u64) -> Project {
    let filmed = Filmed {
        name: format!("fall-{seed}"),
        rate: 120.0,
        frames: 62,
        scale: 300.0,
        from: 12,
        is_blurred: true,
        seed,
    };
    let mut project = filmed.seen(|t| {
        let t = (t - 0.1).max(0.0);
        Point::new(0.1, 0.7 - g * t * t / 2.0)
    });
    project.range = used(12, 61);
    project
}

/// The angle of a pendulum let go at `degrees`, worked out in small steps with the whole sine.
/// It dies away to a third in `fade` seconds.
fn pendulum(length: f64, degrees: f64, fade: f64) -> impl Fn(f64) -> f64 {
    const STEP: f64 = 1.0 / 7680.0;
    let mut angles = Vec::new();
    let (mut angle, mut speed) = (degrees.to_radians(), 0.0);
    for _ in 0..(12.0 / STEP) as usize {
        angles.push(angle);
        speed -= (G / length * f64::sin(angle) + 2.0 / fade * speed) * STEP;
        angle += speed * STEP;
    }
    move |t| angles[(t / STEP).round() as usize]
}

fn swing(length: f64, degrees: f64, fade: f64, seed: u64) -> Project {
    let filmed = Filmed {
        name: format!("swing-{seed}"),
        rate: 30.0,
        frames: 240,
        scale: 380.0,
        from: 0,
        is_blurred: false,
        seed,
    };
    let angle = pendulum(length, degrees, fade);
    filmed.seen(|t| {
        let angle = angle(t);
        Point::new(length * angle.sin(), 0.35 - length * angle.cos())
    })
}

fn bounce(k: f64, mass: f64, fade: f64, seed: u64) -> Project {
    let filmed = Filmed {
        name: format!("bounce-{seed}"),
        rate: 60.0,
        frames: 240,
        scale: 900.0,
        from: 0,
        is_blurred: false,
        seed,
    };
    // The whole formula, with what the fading does to the period.
    let turn = (k / mass - 1.0 / fade.powi(2)).sqrt();
    filmed.seen(|t| Point::new(0.0, -0.06 * (turn * t).cos() * (-t / fade).exp()))
}

/// Do this for every seed at once, as making a clip takes a while.
fn clips(seeds: Range<u64>, make: impl Fn(u64) -> Found + Sync) -> Vec<Found> {
    let make = &make;
    std::thread::scope(|scope| {
        let all = seeds.map(|seed| scope.spawn(move || make(SEEDS + seed)));
        let all: Vec<_> = all.collect();
        all.into_iter().map(|one| one.join().unwrap()).collect()
    })
}

/// Check each of these against the right answer, and print them for the report.
fn check(what: &str, truth: f64, within: f64, clips: Vec<Found>) {
    let count = clips.len();
    let mut inside = 0;
    for found in clips {
        let told = found.measured();
        let half = 1.96 * told.sigma;
        println!(
            "PASSMARK {what}: {:.4} ± {half:.4}, true {truth}",
            told.value
        );
        assert!(!found.misses, "{what}");
        assert!(
            (told.value / truth - 1.0).abs() < within,
            "{what}: {told:?}"
        );
        // A ± that is far too wide would always hold.
        assert!(half < 2.0 * within * truth, "{what}: {told:?}");
        inside += usize::from(compare(told, found.limit(), truth) == Verdict::Agrees);
    }
    assert!(
        inside + 1 >= count,
        "{what}: only {inside} of {count} hold the truth"
    );
}

#[test]
fn a_fall_gives_g_and_not_always_9_81() {
    // Nobody films at 7.5, but a program that always said 9.81 would be found out.
    for (g, seeds) in [(G, 0..4), (7.5, 4..6)] {
        let found = clips(seeds, |seed| {
            result(&fall(g, seed), "free fall", Model::Parabola, None)
        });
        check("g by free fall", g, 0.02, found);
    }
}

#[test]
fn a_small_swing_gives_g() {
    // Every real swing dies away a little, which a plain sine wave cannot follow.
    for (fade, model, seeds) in [
        (1e4, Model::Sine, 10..12),
        (60.0, Model::DampedSine, 12..15),
    ] {
        let found = clips(seeds, |seed| {
            let project = swing(0.7, 5.0, fade, seed);
            result(&project, "pendulum", model, typed(0.7, 0.002))
        });
        let is_wide = |found: &Found| found.remarks.iter().any(|told| told.contains("too wide"));
        assert!(!found.iter().any(is_wide), "{found:?}");
        check("g by pendulum", G, 0.005, found);
    }
}

#[test]
fn a_mass_on_a_spring_gives_its_constant() {
    for (k, fade, model, seeds) in [
        (25.0, 1e4, Model::Sine, 20..22),
        (12.0, 5.0, Model::DampedSine, 22..25),
    ] {
        let found = clips(seeds, |seed| {
            let project = bounce(k, 0.2, fade, seed);
            result(&project, "spring", model, typed(0.2, 0.001))
        });
        check("spring constant", k, 0.01, found);
    }
}

/// The simple formula is 4 % out here. A result that looks sure must not hide it.
#[test]
fn a_wide_swing_is_said_to_be_too_wide() {
    let project = swing(0.5, 32.0, 1e4, SEEDS + 30);
    let found = result(&project, "pendulum", Model::Sine, typed(0.5, 0.001));
    let told = found.measured();
    println!(
        "PASSMARK g by a swing of 32°: {:.4} ± {:.4}",
        told.value,
        1.96 * told.sigma
    );
    assert!(told.value < 0.975 * G, "{told:?}");
    assert!(found.remarks[0].contains("% too small"), "{found:?}");
    assert!(found.remarks[1].contains("out to 32°"), "{found:?}");
    // Put right, it is g again.
    assert!((told.value * (1.0 + found.short) / G - 1.0).abs() < 0.01);
    assert_ne!(compare(told, found.limit(), G), Verdict::Agrees);
}

/// The ball rests before it is let go. With that in the curve, it misses the points.
#[test]
fn a_fall_with_the_wait_before_it_has_no_known_uncertainty() {
    let mut project = fall(G, SEEDS + 40);
    let last = *project.objects[0].marks.keys().next_back().unwrap();
    // As if it had been followed from the first frame.
    let first = project.objects[0].marks[&12];
    for frame in 0..12 {
        let mut mark = first;
        mark.time = frame as f64 / 120.0;
        project.objects[0].marks.insert(frame, mark);
    }
    project.range = used(0, last);
    let found = result(&project, "free fall", Model::Parabola, None);
    assert!(found.misses, "{found:?}");
    let told = practical("free fall").told(found.measured(), found.misses);
    assert!(told.ends_with("uncertainty not known"), "{told}");
}

/// A period does not come from a length, so the spring needs none, and TAU is all there is.
#[test]
fn a_spring_needs_no_known_length() {
    let mut project = bounce(25.0, 0.2, 1e4, SEEDS + 50);
    let with = result(&project, "spring", Model::Sine, typed(0.2, 0.0));
    project.calibration.scale = None;
    let without = result(&project, "spring", Model::Sine, typed(0.2, 0.0));
    assert!((with.value / without.value - 1.0).abs() < 1e-6);
    let period = TAU * (0.2f64 / without.value).sqrt();
    assert!(
        (period - TAU * (0.2f64 / 25.0).sqrt()).abs() < 0.002,
        "{period}"
    );
}
