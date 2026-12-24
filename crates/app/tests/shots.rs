//! What to do in the real window, for a script to replay with a real pointer.
#[allow(dead_code)]
mod person;
use eframe::egui::{Key, Modifiers, vec2};
use person::Person;
use person::sample::graph_the_sample;
use std::path::{Path, PathBuf};
use tracker_core::demo;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

struct Plan<'a> { name: &'static str, person: Person<'a>, lines: Vec<String>, seen: usize }

impl Plan<'_> {
    fn line(&mut self, line: String) {
        self.lines.extend_from_slice(&self.person.did[self.seen..]);
        self.seen = self.person.did.len();
        self.lines.push(line);
    }
    fn shot(&mut self, name: &str) {
        self.line("wait 1".into());
        self.line(format!("shot {}-{name}", self.name));
    }
    fn take_tool(&mut self) {
        self.person.press_with(Modifiers::COMMAND, Key::T);
        *self.person.did.last_mut().unwrap() = "key ctrl+t".into();
        self.person.type_text("average");
        self.person.press(Key::Enter);
        self.line("wait 1".into());
    }
    fn next(&mut self, clip: &Path, shot: &str) {
        self.line(format!("answer {}", clip.display()));
        self.person.click("Another run like this");
        let question = self.person.question();
        self.person.answer(question, clip);
        self.line("wait 3".into());
        self.shot(&format!("{shot}-asked"));
        self.person.click("Open without saving");
        let name = clip.file_name().unwrap().to_string_lossy().into_owned();
        self.person.wait("the next clip", |p| p.shows_video() && p.session().clip.name == name);
        self.line("wait 6".into());
        self.shot(&format!("{shot}-line"));
        self.person.click("Set length");
        self.person.click_the_circle_at(demo::pixel(0.0));
        self.person.wait("tracking to end", |p| p.is_tracked());
        self.line("wait 6".into());
        self.take_tool();
        self.shot(&format!("{shot}-list"));
    }
}

fn shots() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots").canonicalize().unwrap()
}

fn throw(name: &str, faster: f64) -> PathBuf {
    let path = shots().join(name);
    let scene = Scene { noise: 2.0, ..Scene::default() };
    let pictures = (0..demo::FRAMES).map(|frame| {
        let t = faster * frame as f64 / 60.0;
        let (centre, angle) = (demo::pixel(t), 5.0 * t);
        let mut picture = scene.render(Pose { centre, angle }, frame as u64);
        let rows = picture.data.chunks_mut(scene.width);
        for row in rows.take(430).skip(170) {
            row[18..44].fill(230);
        }
        picture
    });
    encode(&path, 60.0, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    path
}

fn plan(name: &'static str, look: &str, scale: f32) {
    let size = std::fs::read_to_string(shots().join("size")).unwrap();
    let size: Vec<f32> = size.split_whitespace().map(|n| n.parse().unwrap()).collect();
    let mut plan = Plan {
        name,
        person: Person::at(vec2(size[0], size[1]) / scale),
        lines: vec![format!("window {} {} {scale}", size[0], size[1])],
        seen: 0,
    };
    plan.person.click("Menu");
    plan.person.click(look);
    plan.person.press(Key::Escape);
    graph_the_sample(&mut plan.person);
    let open = plan.person.did.iter().position(|did| did.starts_with("drag")).unwrap();
    plan.person.did.insert(open, "wait 6".into());
    plan.line("wait 6".into());
    plan.take_tool();
    plan.shot("0-no-curve");
    plan.person.press(Key::Escape);
    plan.person.click("Parabola");
    plan.take_tool();
    plan.shot("1-first");
    plan.next(&throw("second-throw.mp4", 1.02), "2");
    let middle = plan.person.find("Run 1");
    plan.line(format!("wheel {} {} 15", middle.x, middle.y));
    plan.shot("2-rest");
    // The list went down in the real window only, so the tool is taken afresh.
    plan.person.press(Key::Escape);
    if scale == 1.0 {
        plan.next_after(&throw("third-throw.mp4", 0.985));
    }
    std::fs::write(shots().join(format!("{name}.plan")), plan.lines.join("\n") + "\n").unwrap();
}

impl Plan<'_> {
    fn next_after(&mut self, clip: &Path) {
        self.take_tool();
        self.next(clip, "3");
        self.person.click("Run 2");
        self.shot("4-left-out");
        self.person.click("Number to average");
        self.shot("5-choice");
        self.person.click("Position at t = 0, y0");
        self.shot("6-start");
    }
}

impl Plan<'_> {
    fn choose(&mut self, button: &str, clip: &Path) {
        self.line(format!("answer {}", clip.display()));
        self.person.click(button);
        let question = self.person.question();
        self.person.answer(question, clip);
        self.line("wait 3".into());
        self.person.click("Open without saving");
        let name = clip.file_name().unwrap().to_string_lossy().into_owned();
        self.person.wait("the next clip", |p| p.shows_video() && p.session().clip.name == name);
        self.line("wait 6".into());
    }
}

fn upright() -> PathBuf {
    let path = shots().join("upright.mp4");
    let scene = Scene { width: 480, height: 640, ..Scene::default() };
    let pose = |k: usize| Pose { centre: tracker_core::geom::Point::new(240.0, 100.0 + 5.0 * k as f64), angle: 0.0 };
    encode(&path, 60.0, Codec::Mpeg4 { quality: 3 }, None, (0..60).map(|k| scene.render(pose(k), k as u64))).unwrap();
    path
}

fn wrong(name: &'static str, scale: f32) {
    let size = std::fs::read_to_string(shots().join("size")).unwrap();
    let size: Vec<f32> = size.split_whitespace().map(|n| n.parse().unwrap()).collect();
    let mut plan = Plan {
        name,
        person: Person::at(vec2(size[0], size[1]) / scale),
        lines: vec![format!("window {} {} {scale}", size[0], size[1])],
        seen: 0,
    };
    graph_the_sample(&mut plan.person);
    let open = plan.person.did.iter().position(|did| did.starts_with("drag")).unwrap();
    plan.person.did.insert(open, "wait 6".into());
    plan.line("wait 6".into());
    plan.person.click("Slow motion?");
    plan.person.click("240");
    plan.person.press(Key::Escape);
    plan.person.click("Parabola");
    plan.take_tool();
    plan.shot("1-first");
    plan.choose("Another run like this", &upright());
    plan.shot("2-other-size");
    plan.take_tool();
    plan.shot("3-no-use");
    plan.choose("Go on without this clip", &throw("second-throw.mp4", 1.02));
    plan.shot("4-asked");
    std::fs::write(shots().join(format!("{name}.plan")), plan.lines.join("\n") + "\n").unwrap();
}

/// The ball is out of the picture at the end.
fn lost() -> PathBuf {
    let path = shots().join("ball-gone.mp4");
    let scene = Scene { noise: 2.0, ..Scene::default() };
    let pictures = (0..demo::FRAMES).map(|frame| {
        let t = 1.02 * frame as f64 / 60.0;
        let centre = if frame + 12 > demo::FRAMES { tracker_core::geom::Point::new(-300.0, -300.0) } else { demo::pixel(t) };
        let mut picture = scene.render(Pose { centre, angle: 5.0 * t }, frame as u64);
        let rows = picture.data.chunks_mut(scene.width);
        for row in rows.take(430).skip(170) {
            row[18..44].fill(230);
        }
        picture
    });
    encode(&path, 60.0, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    path
}

fn axes(name: &'static str, scale: f32) {
    let size = std::fs::read_to_string(shots().join("size")).unwrap();
    let size: Vec<f32> = size.split_whitespace().map(|n| n.parse().unwrap()).collect();
    let mut plan = Plan {
        name,
        person: Person::at(vec2(size[0], size[1]) / scale),
        lines: vec![format!("window {} {} {scale}", size[0], size[1])],
        seen: 0,
    };
    graph_the_sample(&mut plan.person);
    let open = plan.person.did.iter().position(|did| did.starts_with("drag")).unwrap();
    plan.person.did.insert(open, "wait 6".into());
    plan.line("wait 6".into());
    plan.person.click("Slow motion?");
    plan.person.click("240");
    plan.person.press(Key::Escape);
    let tip = plan.person.find("Direction of the axes");
    plan.person.drag(tip, tip - vec2(0.0, 12.0));
    plan.person.click("Parabola");
    plan.take_tool();
    let clip = lost();
    plan.line(format!("answer {}", clip.display()));
    plan.person.click("Another run like this");
    let question = plan.person.question();
    plan.person.answer(question, &clip);
    plan.line("wait 3".into());
    plan.shot("1-leaves");
    plan.person.click("Open without saving");
    plan.person.wait("the next clip", |p| p.shows_video() && p.session().clip.name == "ball-gone.mp4");
    plan.line("wait 6".into());
    plan.shot("2-question");
    plan.person.click("Set length");
    plan.person.click_the_circle_at(demo::pixel(0.0));
    plan.person.wait("tracking to end", |p| p.is_tracked());
    plan.line("wait 6".into());
    plan.take_tool();
    plan.shot("3-warned");
    std::fs::write(shots().join(format!("{name}.plan")), plan.lines.join("\n") + "\n").unwrap();
}

/// Straight lines through falls.
fn misses(name: &'static str, scale: f32) {
    let size = std::fs::read_to_string(shots().join("size")).unwrap();
    let size: Vec<f32> = size.split_whitespace().map(|n| n.parse().unwrap()).collect();
    let mut plan = Plan {
        name,
        person: Person::at(vec2(size[0], size[1]) / scale),
        lines: vec![format!("window {} {} {scale}", size[0], size[1])],
        seen: 0,
    };
    graph_the_sample(&mut plan.person);
    let open = plan.person.did.iter().position(|did| did.starts_with("drag")).unwrap();
    plan.person.did.insert(open, "wait 6".into());
    plan.line("wait 6".into());
    plan.person.click("Straight line");
    plan.take_tool();
    plan.next(&throw("second-throw.mp4", 1.02), "1");
    let middle = plan.person.find("Run 1");
    plan.line(format!("wheel {} {} 15", middle.x, middle.y));
    plan.shot("2-rest");
    std::fs::write(shots().join(format!("{name}.plan")), plan.lines.join("\n") + "\n").unwrap();
}

/// A second object in the clip.
fn several(name: &'static str, scale: f32) {
    let size = std::fs::read_to_string(shots().join("size")).unwrap();
    let size: Vec<f32> = size.split_whitespace().map(|n| n.parse().unwrap()).collect();
    let mut plan = Plan {
        name,
        person: Person::at(vec2(size[0], size[1]) / scale),
        lines: vec![format!("window {} {} {scale}", size[0], size[1])],
        seen: 0,
    };
    graph_the_sample(&mut plan.person);
    let open = plan.person.did.iter().position(|did| did.starts_with("drag")).unwrap();
    plan.person.did.insert(open, "wait 6".into());
    plan.line("wait 6".into());
    plan.person.click("Parabola");
    plan.person.click("Add another object");
    plan.person.click_the_circle_at(demo::pixel(0.0));
    plan.person.wait("tracking to end", |p| p.is_tracked());
    plan.line("wait 6".into());
    plan.take_tool();
    plan.shot("1-refused");
    std::fs::write(shots().join(format!("{name}.plan")), plan.lines.join("\n") + "\n").unwrap();
}

#[test]
fn plans() {
    for (name, look, scale) in [
        ("light", "Light", 1.0),
        ("dark", "Dark", 1.0),
        ("light-double", "Light", 2.0),
        ("dark-double", "Dark", 2.0),
    ] {
        plan(name, look, scale);
    }
    several("several", 1.0);
    several("several-double", 2.0);
}
