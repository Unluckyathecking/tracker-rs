//! What one movement of the pointer over a still picture sets off. For measuring only.

#[allow(dead_code)]
mod person;

use eframe::egui::{Event, FullOutput, Key, Modifiers, Pos2, RawInput, Vec2, ViewportId, pos2};
use person::{LAPTOP, LAPTOP_AT_200, Person, tell};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use tracker_app::lab;
use tracker_app::model::{Clip, Engine, Job, News, Opened, Picture};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{self, Mark, Project, TrackedObject};

const SIZE: (usize, usize) = (640, 480);
const RATE: f64 = 60.0;

/// A clip of grey pictures, and a project with so many marks for so many objects.
struct Big(VecDeque<News>);

impl Big {
    fn new(frames: usize, objects: usize, has_scale: bool) -> Self {
        let (name, (width, height)) = (String::from("grey.mp4"), SIZE);
        let mut project = Project::new(project::Clip {
            name: name.clone(),
            width,
            height,
            frames,
            rate: RATE,
        });
        if has_scale {
            let (a, b) = (Point::new(33.0, 410.0), Point::new(33.0, 150.0));
            project.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
            project.calibration.unit = "m".into();
        }
        for k in 0..objects {
            let mut thing = TrackedObject::new(format!("Object {}", char::from(b'A' + k as u8)));
            for frame in 0..frames {
                let part = frame as f64 / frames as f64;
                // A little off the curve, as real places are.
                let off = 0.05 * (frame as f64 * 2.4).sin();
                let place = Point::new(
                    100.0 + 400.0 * part,
                    300.0 + 40.0 * k as f64 - 700.0 * part * (1.0 - part) + off,
                );
                let sigma = if frame == 0 { 0.0 } else { 0.05 };
                let mark = Mark {
                    cov: Cov2::round(sigma),
                    run: Some(0),
                    ..Mark::by_hand(frame as f64 / RATE, place, 12.0)
                };
                thing.marks.insert(frame, mark);
            }
            project.objects.push(thing);
        }
        let opened = Opened {
            clip: Clip {
                name,
                width,
                height,
                times: (0..frames).map(|frame| frame as f64 / RATE).collect(),
                sample: false,
            },
            project,
            file: None,
        };
        Self(VecDeque::from([News::Opened(Box::new(opened))]))
    }
}

impl Engine for Big {
    fn start(&mut self, job: Job) {
        match job {
            Job::Show { request, from, to } => {
                let (width, height) = SIZE;
                for frame in from..=to {
                    let data = vec![128; Yuv::byte_len(width, height)];
                    let image = Yuv::new(width, height, data).unwrap();
                    self.0.push_back(News::Picture(Picture { frame, image }));
                }
                self.0.push_back(News::Shown { request });
            }
            _ => {}
        }
    }

    fn news(&mut self) -> Option<News> {
        self.0.pop_front()
    }
}

/// Draws as the program does, without the tree for screen readers that the harness wants.
struct Direct<'p, 'a> {
    person: &'p mut Person<'a>,
    time: f64,
    size: Vec2,
}

impl Direct<'_, '_> {
    fn frame(&mut self, events: Vec<Event>, dt: f64) -> FullOutput {
        self.time += dt;
        let input = RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            ..RawInput::default()
        };
        let ctx = self.person.window.ctx.clone();
        let window = self.person.window.state_mut();
        ctx.run_ui(input, |ui| {
            window.exchange(ui.ctx());
            window.ui(ui);
        })
    }

    /// Seconds until the program wants to draw again by itself.
    fn wants(output: &FullOutput) -> f64 {
        let delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        delay.as_secs_f64()
    }

    /// Frames until the program is at rest, and how long it waited for them.
    fn until_still(&mut self, mut output: FullOutput) -> (usize, Vec<f64>) {
        let (mut frames, mut waits) = (0, Vec::new());
        while Self::wants(&output) < 60.0 && frames < 100 {
            let wait = Self::wants(&output);
            waits.push((wait * 1000.0).round() / 1000.0);
            frames += 1;
            output = self.frame(Vec::new(), wait.max(1.0 / 60.0));
        }
        (frames, waits)
    }
}

fn median(mut all: Vec<Duration>) -> f64 {
    all.sort();
    1e6 * all[all.len() / 2].as_secs_f64()
}

fn measure(person: &mut Person<'_>, name: &str, places: &[(&str, Pos2)]) {
    let ctx = person.window.ctx.clone();
    let size = ctx.content_rect().size();
    let time = ctx.input(|i| i.time) + 1.0;
    ctx.disable_accesskit();
    let mut direct = Direct { person, time, size };
    for (place, at) in places {
        let output = direct.frame(vec![Event::PointerMoved(*at)], 1.0);
        direct.until_still(output);
        // One movement at a time, with a rest after each.
        let mut after = Vec::new();
        for k in 1..=3 {
            let to = *at + Vec2::new(k as f32, 0.0);
            let output = direct.frame(vec![Event::PointerMoved(to)], 1.0);
            after.push(direct.until_still(output));
        }
        tell(&format!("FRAMES {name}, {place}: 1 and then {after:?}"));

        const TIMES: usize = 400;
        lab::take();
        let (mut ui, mut shapes, mut vertices, mut uploads) = (Vec::new(), Vec::new(), 0, 0);
        let mut passes = 0;
        for k in 0..TIMES {
            let to = *at + Vec2::new((k % 20) as f32, (k % 7) as f32);
            let start = Instant::now();
            let output = direct.frame(vec![Event::PointerMoved(to)], 1.0 / 60.0);
            ui.push(start.elapsed());
            passes += output.platform_output.num_completed_passes;
            uploads += output.textures_delta.set.len();
            let start = Instant::now();
            let drawn = ctx.tessellate(output.shapes, output.pixels_per_point);
            shapes.push(start.elapsed());
            vertices = drawn
                .iter()
                .map(|part| match &part.primitive {
                    eframe::egui::epaint::Primitive::Mesh(mesh) => mesh.vertices.len(),
                    _ => 0,
                })
                .sum();
        }
        tell(&format!(
            "TIME {name}, {place}: window {:.0} us, triangles {:.0} us, {vertices} vertices, \
             {uploads} uploads and {passes} passes in {TIMES} frames",
            median(ui),
            median(shapes)
        ));
        let per = |took: Duration| 1e6 * took.as_secs_f64() / TIMES as f64;
        let mut table: Vec<_> = lab::take().into_iter().collect();
        table.sort_by_key(|(_, (_, took))| std::cmp::Reverse(*took));
        for (part, (count, took)) in table {
            let count = count as f64 / TIMES as f64;
            tell(&format!("  {:8.1} us {count:6.2} times  {part}", per(took)));
        }
    }
    ctx.enable_accesskit();
    // The harness goes on from its own time.
    let time = direct.time;
    let window = &mut direct.person.window;
    window.input_mut().time = Some(time + 1.0);
    window.step();
    window.input_mut().time = None;
}

fn open<'a>(size: Vec2, big: Big) -> Person<'a> {
    let mut person = Person::with(size, Box::new(big));
    person.wait("the clip to open", |p| p.shows_video());
    person
}

fn middle(person: &Person<'_>) -> Pos2 {
    person.on_screen(Point::new(320.0, 100.0))
}

/// On the plot, and on the numbers beside it.
fn graph(person: &Person<'_>) -> [Pos2; 2] {
    let rect = person.graph_rect().unwrap();
    [rect.center(), pos2(rect.left() - 40.0, rect.center().y)]
}

#[test]
fn pointer_costs() {
    for size in [LAPTOP, LAPTOP_AT_200] {
        let at = format!("{}", size.x);
        let mut person = open(size, Big::new(60, 0, false));
        let video = middle(&person);
        measure(
            &mut person,
            &format!("{at} length step"),
            &[("video", video)],
        );
        person.click("Skip");
        let video = middle(&person);
        measure(
            &mut person,
            &format!("{at} before a click"),
            &[("video", video)],
        );

        for (frames, objects) in [(60, 1), (900, 1)] {
            let mut person = open(size, Big::new(frames, objects, true));
            let name = format!("{at} graph of {objects} x {frames}");
            let [plot, axis] = graph(&person);
            let all = [("video", middle(&person)), ("plot", plot), ("axis", axis)];
            measure(&mut person, &name, &all);
            person.click("Parabola");
            let [plot, _] = graph(&person);
            measure(
                &mut person,
                &format!("{name} with a curve"),
                &[("plot", plot)],
            );
            if size == LAPTOP {
                let is_open = person.sees("± gives a 95 % interval");
                person.click("More detail");
                let [plot, _] = graph(&person);
                let word = if is_open { "closed" } else { "open" };
                let name = format!("{name} with a curve and details {word}");
                measure(&mut person, &name, &[("plot", plot)]);
            }
        }
    }
}
