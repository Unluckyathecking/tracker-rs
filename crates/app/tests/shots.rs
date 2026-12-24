//! Writes down what to do in the real window, for a script to replay there with a real
//! pointer. Places come from the same layout in the test window.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, vec2};
use person::Person;
use std::path::{Path, PathBuf};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, encode};

const FRAMES: usize = 24;

fn folder() -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    folder.canonicalize().unwrap()
}

/// Inside of the real window, which fills the screen by itself.
fn window() -> (f32, f32) {
    let text = std::fs::read_to_string(folder().join("size")).unwrap();
    let (width, height) = text.trim().split_once(' ').unwrap();
    (width.parse().unwrap(), height.parse().unwrap())
}

fn rolled(frame: usize) -> Point {
    Point::new(260.0 + 5.0 * frame as f64, 290.0)
}

fn write(name: &str, grey: impl Fn(usize, Point) -> f64) {
    let (width, height) = (640, 480);
    let picture = |frame: usize| {
        let place = |k: usize| Point::new((k % width) as f64 + 0.5, (k / width) as f64 + 0.5);
        let pixels = (0..width * height).map(|k| grey(frame, place(k)).round() as u8);
        let mut data: Vec<u8> = pixels.collect();
        data.resize(Yuv::byte_len(width, height), 128);
        Yuv::new(width, height, data).unwrap()
    };
    let pictures = (0..FRAMES).map(picture);
    encode(&folder().join(name), 30.0, Codec::Lossless, None, pictures).unwrap();
}

/// A small ball in front of something much larger.
fn disc(frame: usize, p: Point) -> f64 {
    if p.distance(rolled(frame)) < 14.0 {
        250.0
    } else if p.distance(Point::new(300.0, 250.0)) < 110.0 {
        170.0
    } else {
        60.0
    }
}

fn lit(frame: usize, p: Point) -> f64 {
    let away = (p - rolled(frame)) * (1.0 / 24.0);
    let out = away.length().powi(2);
    if out < 1.0 {
        225.0 - 40.0 * out - 6.0 * away.y
    } else {
        135.0
    }
}

/// No circle fits it, so a click finds nothing.
fn block(frame: usize, p: Point) -> f64 {
    let off = p - rolled(frame);
    let is_here = off.x.abs() < 45.0 && off.y.abs() < 9.0;
    if is_here { 250.0 } else { 100.0 }
}

fn plan(clip: &str, scale: f32, name: &str, radius: f64) {
    let (width, height) = window();
    let mut person = Person::at(vec2(width / scale, height / scale));
    person.drop_file(&folder().join(format!("{clip}.mkv")));
    person.wait("clip", |p| p.shows_video());
    person.did.clear();
    let name = format!("{clip}-{name}");
    let shot = |what: &str| format!("shot {name}-{what}");
    let start = format!("window {width} {height} {scale}");
    person.did.extend([start, "wait 3".into()]);
    person.drag_on_video(Point::new(100.0, 40.0), Point::new(500.0, 40.0));
    person.type_text("1");
    person.press(Key::Enter);
    person.did.push(shot("1-before"));
    person.click_on_video(rolled(0));
    person.wait("the question", |p| p.session().is_asking());
    println!("{name}: {:?}", person.session().offered());
    person.did.extend(["wait 2".into(), shot("2-question")]);
    person.did.push(format!("middrag {name}-3-drag"));
    person.drag_on_video(rolled(0), rolled(0) + Point::new(0.0, radius));
    person.wait("following", |p| p.is_tracked());
    person.did.extend(["wait 5".into(), shot("4-graph")]);
    let lines = person.did.join("\n") + "\n";
    std::fs::write(folder().join(format!("{name}.plan")), lines).unwrap();
}

#[test]
fn plans() {
    write("disc.mkv", disc);
    write("lit.mkv", lit);
    write("block.mkv", block);
    for (scale, name) in [(1.0, "full"), (2.0, "double")] {
        plan("disc", scale, name, 14.0);
        plan("lit", scale, name, 24.0);
        plan("block", scale, name, 45.0);
    }
}
