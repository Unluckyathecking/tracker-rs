//! Lab: a block that slides, followed by itself and by a round sticker on it.

mod scene;

use scene::{SIZES, STEPS, Scene, scene};
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use tracker_core::fit::Model;
use tracker_core::follow::{Circle, Follower, Step};
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;
use tracker_core::track::{Guess, Object};

const COUNTED: std::ops::Range<u64> = 30_000..34_000;
const REHEARSED: std::ops::Range<u64> = 29_900..29_910;
/// How far off a click is for each pixel of the picture's width.
const CLICK: f64 = 1.25 / 1000.0;

/// Which group a seed belongs to: size, step, whether the colour is strong, whether pushed.
fn group(n: u64) -> (usize, usize, bool, bool) {
    let (group, k) = ((n % 20) as usize, n / 20);
    (group / 4, group % 4, k % 4 != 3, (k + k / 4) % 2 == 0)
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// The first circle that the program offers.
    Yes,
    /// Drawn round the thing followed.
    Drawn,
}

struct Followed<'a> {
    scene: &'a Scene,
    has_sticker: bool,
    way: Way,
    /// What the program made of the click: sure, far, unclear or nothing.
    answer: &'static str,
    project: Project,
    follower: Option<Follower>,
    misses: usize,
    gave_up: bool,
    last: usize,
}

fn project(scene: &Scene) -> Project {
    let mut project = Project::new(Clip {
        name: "slide.mp4".into(),
        width: scene.width,
        height: scene.height,
        frames: scene.count,
        rate: scene.rate,
    });
    project.calibration.angle = scene.angle;
    project.objects.push(TrackedObject::new("Block"));
    project
}

/// A step without its picture, which a project doesn't keep.
fn step(scene: &Scene, frame: usize, found: Result<Mark, tracker_core::track::Miss>) -> Step {
    Step {
        frame,
        found,
        end: scene.count - 1,
        picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
    }
}

impl<'a> Followed<'a> {
    fn new(scene: &'a Scene, has_sticker: bool, way: Way, picture: &Yuv, seed: u64) -> Self {
        // The same hand in both clips.
        let mut random = Noise::new(seed ^ 0xC11C);
        let mut off = || {
            let sigma = CLICK * scene.width as f64;
            Point::new(sigma * random.gaussian(), sigma * random.gaussian())
        };
        let middle = scene.at(0.0);
        let click = middle + off();
        let (answer, circle) = match way {
            Way::Yes => match Object::guess(picture, click) {
                Guess::Clear(object) => ("sure", Some(Circle::Found(object))),
                Guess::Far(object) => ("far", Some(Circle::Found(object))),
                Guess::Unclear(all) => ("unclear", all.first().map(|o| Circle::Found(*o))),
                Guess::Nothing => ("nothing", None),
            },
            Way::Drawn => {
                let size = if has_sticker {
                    0.5 * scene.sticker
                } else {
                    0.5 * scene.length.hypot(scene.tall)
                };
                let edge = middle + Point::new(size, 0.0) + off();
                let radius = edge.distance(click);
                let centre = click;
                ("drawn", Some(Circle::Drawn { centre, radius }))
            }
        };
        let mut project = project(scene);
        let begun = circle.and_then(|circle| {
            let run = project.objects[0].next_run();
            Follower::start_on(picture, 0.0, circle, run).ok()
        });
        let follower = begun.map(|(follower, mark)| {
            project.record(0, &step(scene, 0, Ok(mark)));
            follower
        });
        Self {
            scene,
            has_sticker,
            way,
            answer,
            project,
            follower,
            misses: 0,
            gave_up: false,
            last: 0,
        }
    }

    fn step(&mut self, picture: &Yuv, k: usize) {
        let Some(follower) = self.follower.as_mut().filter(|_| !self.gave_up) else {
            return;
        };
        let found = follower.step(picture.clone(), k as f64 / self.scene.rate);
        self.gave_up = follower.gave_up();
        match &found {
            Ok(_) => self.last = k,
            Err(_) => self.misses += 1,
        }
        self.project.record(0, &step(self.scene, k, found));
    }

    /// What to count, one word for each thing; see the head of the table.
    fn told(mut self) -> String {
        let scene = self.scene;
        let nowhere = self.follower.as_ref().is_some_and(Follower::led_nowhere);
        if nowhere {
            self.project.take_back_click(0, 0);
        }
        let object = &self.project.objects[0];
        let truth = |k: usize| scene.at(k as f64 / scene.rate);
        let limit = 0.25 * scene.sticker;
        let first = object.marks.get(&0).map(|mark| (mark.pixel, mark.radius));
        let (at, radius) = first.unwrap_or((Point::new(f64::NAN, f64::NAN), f64::NAN));
        let own = at - truth(0);
        let is_exact = self.has_sticker && self.way == Way::Yes;
        let doubted = self.project.to_check(0);
        let (mut most, mut moved, mut over, mut unmarked) = (0.0f64, 0.0f64, 0, 0);
        for (k, mark) in &object.marks {
            let off = mark.pixel - truth(*k);
            most = most.max(off.length());
            moved = moved.max((off - own).length());
            let wrong = if is_exact { off } else { off - own }.length() > limit;
            over += usize::from(wrong);
            unmarked += usize::from(wrong && !doubted.contains(k));
        }
        let half = 0.5 * scene.sticker;
        format!(
            "{}|{}|{}|{:.3}|{:.3}|{}|{}|{}|{}|{}|{:.3}|{:.3}|{over}|{unmarked}|{}|{}",
            if self.has_sticker { "sticker" } else { "block" },
            if self.way == Way::Yes { "yes" } else { "drawn" },
            self.answer,
            own.length() / half,
            radius / half,
            object.marks.len(),
            self.misses,
            u8::from(self.gave_up),
            u8::from(self.last + 1 == scene.count),
            u8::from(nowhere),
            most / half,
            moved / half,
            doubted.len(),
            acceleration(&self.project),
        )
    }
}

/// The value, half the width of its interval, and what is said about them.
fn acceleration(project: &Project) -> String {
    let choice = FitChoice {
        axis: Axis::X,
        model: Model::Parabola,
        between: None,
    };
    let fit = project
        .analyse(&project.objects[0])
        .map_err(|why| format!("{why:?}"))
        .and_then(|analysis| analysis.fit(choice).map_err(|why| format!("{why:?}")));
    match fit {
        Err(why) => format!("-|-|{}", why.replace(['|', '\n'], " ")),
        Ok(fit) => {
            let a = fit.parameters[2];
            let shown = fit.value(a).and_then(|value| value.half());
            let half = shown.map_or("-".into(), |half| format!("{half:.4}"));
            format!("{:.4}|{half}|{:?}", a.value, fit.doubts)
        }
    }
}

/// The sums with the true places put in, a twentieth of a pixel off; then with the last
/// five on something else, which must be counted.
fn check_sums(scene: &Scene, seed: u64) -> String {
    let told = [0.0, 0.3].map(|slip| {
        let mut random = Noise::new(seed ^ 0x7ED);
        let mut project = project(scene);
        let run = Some(project.objects[0].next_run());
        for k in 0..scene.count {
            let time = k as f64 / scene.rate;
            let sigma = if k == 0 { 0.0 } else { 0.05 };
            let off = Point::new(sigma * random.gaussian(), sigma * random.gaussian());
            let is_last = k + 5 >= scene.count;
            let slip = if is_last { slip * scene.sticker } else { 0.0 };
            let mark = Mark {
                time,
                pixel: scene.at(time) + off + Point::new(slip, 0.0),
                cov: Cov2::round(sigma),
                radius: 0.5 * scene.sticker,
                run,
            };
            project.record(0, &step(scene, k, Ok(mark)));
        }
        let put = Followed {
            scene,
            has_sticker: true,
            way: Way::Yes,
            answer: "put",
            project,
            follower: None,
            misses: 0,
            gave_up: false,
            last: scene.count - 1,
        };
        put.told()
    });
    told.join("|#|")
}

fn head(n: u64, seed: u64, scene: &Scene) -> String {
    let (size, step, strong, pushed) = group(n);
    format!(
        "{seed}|{size}|{step}|{}|{}|{}|{}|{}|{:.2}|{:.1}|{:.1}|{:.3}|{:.1}|{:.3}|{:.4}",
        if strong { "strong" } else { "weak" },
        if pushed { "pushed" } else { "slope" },
        scene.width,
        scene.rate,
        scene.count,
        scene.sticker,
        scene.length,
        scene.tall,
        scene.step,
        scene.contrast,
        scene.speed.abs().max(scene.pace_at_end()) * scene.open / scene.sticker,
        scene.acceleration
    )
}

/// Follow one scene in the four ways, and give a line for each.
fn count(n: u64, seed: u64, grit: &[f32]) -> Vec<String> {
    let (size, step, strong, pushed) = group(n);
    let Some(scene) = scene(seed, size, step, strong, pushed) else {
        return vec![format!("NONE|{seed}|{size}|{step}|{strong}|{pushed}")];
    };
    let behind = scene.behind();
    let mut followed = Vec::new();
    for k in 0..scene.count {
        let pictures = scene.pictures(&behind, k, grit);
        if k == 0 {
            for (picture, has_sticker) in pictures.iter().zip([true, false]) {
                for way in [Way::Yes, Way::Drawn] {
                    followed.push(Followed::new(&scene, has_sticker, way, picture, seed));
                }
            }
            continue;
        }
        for one in &mut followed {
            one.step(&pictures[usize::from(!one.has_sticker)], k);
        }
    }
    let head = head(n, seed, &scene);
    let lines = followed
        .into_iter()
        .map(|one| format!("R|{head}|{}", one.told()));
    lines.collect()
}

fn grit() -> Vec<f32> {
    let mut random = Noise::new(29_000);
    (0..1 << 20).map(|_| random.gaussian() as f32).collect()
}

/// Every seed of `seeds` that falls to this part, over all cores.
fn over(seeds: std::ops::Range<u64>, work: impl Fn(u64) + Sync) {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    let (part, parts) = (number("PART").unwrap_or(0), number("PARTS").unwrap_or(1));
    let next = AtomicU64::new(seeds.start + part);
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..cores {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(parts, Ordering::Relaxed);
                    if seed >= seeds.end {
                        break;
                    }
                    work(seed);
                }
            });
        }
    });
}

#[test]
fn sticker() {
    let grit = grit();
    match std::env::var("WHAT").as_deref() {
        Ok("rehearsal") => rehearse(&grit),
        Ok("count") => {
            let out = Mutex::new(std::fs::File::create("sticker.txt").unwrap());
            over(COUNTED, |seed| {
                let lines = count(seed - COUNTED.start, seed, &grit).join("\n");
                writeln!(out.lock().unwrap(), "{lines}").unwrap();
            });
        }
        _ => {}
    }
}

/// Pictures, running time and sums. What the program made of the clips is not shown.
fn rehearse(grit: &[f32]) {
    for (size, step) in (0..SIZES.len()).flat_map(|a| (0..STEPS.len()).map(move |b| (a, b))) {
        for (strong, pushed) in [(true, true), (true, false), (false, true), (false, false)] {
            let made = REHEARSED.filter_map(|seed| scene(seed, size, step, strong, pushed));
            let made: Vec<Scene> = made.collect();
            let pictures: usize = made.iter().map(|scene| scene.count).sum();
            println!(
                "MADE|{size}|{step}|{strong}|{pushed}|{} of 10|{pictures} pictures",
                made.len()
            );
            for (k, scene) in made.iter().enumerate() {
                let told = check_sums(scene, REHEARSED.start + k as u64);
                println!("SUMS|{:.4}|{told}", scene.acceleration);
            }
        }
    }
    over(REHEARSED, |seed| {
        // Two groups on from one seed to the next, through strong and weak, pushed and not.
        let n = (seed - REHEARSED.start) * 22 + 3;
        let (size, step, strong, pushed) = group(n);
        let began = Instant::now();
        let lines = count(n, seed, grit).len();
        let took = began.elapsed().as_secs_f64();
        let Some(scene) = scene(seed, size, step, strong, pushed) else {
            return;
        };
        println!("TIME|{took:.2} s|{lines} lines|{}", head(n, seed, &scene));
        let behind = scene.behind();
        for k in [0, scene.count / 2, scene.count - 1] {
            let pictures = scene.pictures(&behind, k, grit);
            for (picture, name) in pictures.iter().zip(["with", "without"]) {
                save(picture, &format!("shot-{seed}-{k:03}-{name}.png"));
            }
        }
    });
}

fn save(picture: &Yuv, name: &str) {
    let ((y, w, h), (u, cw, _), (v, _, _)) = (picture.plane(0), picture.plane(1), picture.plane(2));
    let mut data = Vec::with_capacity(3 * w * h);
    for j in 0..h {
        for i in 0..w {
            let at = (j / 2) * cw + i / 2;
            let light = (f64::from(y[j * w + i]) - 16.0) / 219.0;
            let blue = 1.8556 * (f64::from(u[at]) - 128.0) / 224.0;
            let red = 1.5748 * (f64::from(v[at]) - 128.0) / 224.0;
            let (r, b) = (light + red, light + blue);
            let g = (light - 0.2126 * r - 0.0722 * b) / 0.7152;
            data.extend([r, g, b].map(|c| (255.0 * c).round().clamp(0.0, 255.0) as u8));
        }
    }
    let file = std::fs::File::create(name).unwrap();
    let mut encoder = png::Encoder::new(file, w as u32, h as u32);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&data).unwrap();
}
