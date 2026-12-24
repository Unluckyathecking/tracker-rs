//! Writes down what to do in the real window with real clips, for a script to replay there
//! with a real pointer. Places come from the same layout in the test window.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, vec2};
use person::Person;
use std::path::{Path, PathBuf};
use tracker_core::geom::Point;

/// Where the middle of a ball is in a frame, found by eye.
struct Place {
    clip: PathBuf,
    name: String,
    frame: usize,
    at: Point,
}

fn folder() -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    folder.canonicalize().unwrap()
}

fn places() -> Vec<Place> {
    let clips = PathBuf::from(std::env::var("CLIPS").unwrap());
    let list = include_str!("../../../.github/shots/places.csv");
    let read = |line: &str| {
        let part: Vec<&str> = line.split(',').collect();
        let name = part[0].to_owned();
        let kind = if name.contains("slr") { "mov" } else { "mp4" };
        Place {
            clip: clips.join(format!("{name}.{kind}")),
            name,
            frame: part[1].parse().unwrap(),
            at: Point::new(part[2].parse().unwrap(), part[3].parse().unwrap()),
        }
    };
    list.lines().skip(1).map(read).collect()
}

/// Inside of the real window, which fills the screen by itself.
fn window() -> (f32, f32) {
    let text = std::fs::read_to_string(folder().join("size")).unwrap();
    let (width, height) = text.trim().split_once(' ').unwrap();
    (width.parse().unwrap(), height.parse().unwrap())
}

fn open<'a>(place: &Place, scale: f32) -> Person<'a> {
    let (width, height) = window();
    let mut person = Person::at(vec2(width / scale, height / scale));
    person.drop_file(&place.clip);
    person.wait("clip", |p| p.shows_video());
    person.did.clear();
    // No length is known, so none is made up.
    person.click("Skip");
    person
}

/// Go on to this frame. The keys are written down for the real window.
fn go_to(person: &mut Person<'_>, frame: usize) {
    let mut keys = Vec::new();
    while person.session().frame() != frame {
        let here = person.session().frame();
        let far = frame.abs_diff(here);
        let key = if frame > here {
            Key::ArrowRight
        } else {
            Key::ArrowLeft
        };
        let (held, name) = if far >= 10 {
            (Modifiers::SHIFT, "shift+")
        } else {
            (Modifiers::NONE, "")
        };
        let name = format!("key {name}{}", if frame > here { "Right" } else { "Left" });
        person.press_with(held, key);
        person.did.pop();
        keys.push(name);
        assert_ne!(person.session().frame(), here, "it stays in {here}");
    }
    person.wait("the picture", |p| p.window.state().is_up_to_date());
    person.did.extend(keys);
}

fn ask(person: &mut Person<'_>, place: &Place) {
    go_to(person, place.frame);
    person.click_on_video(place.at);
    person.wait("an answer", |p| p.session().is_asking());
}

/// How many circles hold the click, if it asks about circles.
fn holding(person: &Person<'_>, at: Point) -> usize {
    let session = person.session();
    let all = session
        .offered()
        .into_iter()
        .chain(session.other_outlines());
    all.filter(|o| o.centre.distance(at) <= o.radius).count()
}

fn plan(place: &Place, scale: f32, name: &str, is_overlap: bool) {
    let mut person = open(place, scale);
    ask(&mut person, place);
    let (width, height) = window();
    let shot = |what: &str| format!("shot {name}-{what}");
    let clip = place.clip.file_name().unwrap().to_str().unwrap();
    let mut did = vec![
        format!("window {width} {height} {scale} {clip}"),
        "wait 4".into(),
    ];
    did.append(&mut person.did);
    let click = did.pop().unwrap();
    did.extend(["wait 4".into(), shot("1-before"), click]);
    person.did = did;
    person.did.extend(["wait 3".into(), shot("2-question")]);
    if is_overlap {
        person.click_on_video(place.at);
        assert!(person.session().is_chosen() && !person.session().is_following());
        person.did.extend(["wait 2".into(), shot("3-turned")]);
    }
    println!(
        "{name}: yes to {:?} at {:?}",
        person.session().offered(),
        place.at
    );
    person.click_on_video(place.at);
    person.wait("tracking to end", |p| p.session().is_settled());
    println!(
        "{name}: {:?} with {} points, trouble {:?}",
        person.session().step(),
        person.session().object().marks.len(),
        person.session().trouble()
    );
    person.did.extend(["wait 12".into(), shot("4-after")]);
    let lines = person.did.join("\n") + "\n";
    std::fs::write(folder().join(format!("{name}.plan")), lines).unwrap();
}

#[test]
fn plans() {
    let places = places();
    // One of each clip at a time, so that they do not all come from the first.
    let (mut single, mut overlap) = (Vec::new(), Vec::new());
    for each in places.chunk_by(|a, b| a.name == b.name) {
        let mut person = open(&each[0], 1.0);
        let (mut one, mut two) = (None, None);
        for place in each {
            ask(&mut person, place);
            let shown = person.session().offered();
            let others: Vec<_> = person.session().other_outlines().collect();
            let count = holding(&person, place.at);
            println!(
                "{} {}: {shown:?}, {others:?}, {count}",
                place.name, place.frame
            );
            if count > 1 {
                two = two.or(Some(place));
            } else if shown.is_some() && others.is_empty() {
                one = one.or(Some(place));
            }
            // Take the question back.
            person.press_with(Modifiers::COMMAND, Key::Z);
            assert!(!person.session().is_asking());
        }
        single.extend(one);
        overlap.extend(two);
        if single.len() >= 2 && overlap.len() >= 3 {
            break;
        }
    }
    println!(
        "{} with one circle, {} with several",
        single.len(),
        overlap.len()
    );
    for (kind, places, is_overlap) in [("one", single, false), ("several", overlap, true)] {
        for (n, place) in places.into_iter().take(3).enumerate() {
            for (scale, size) in [(1.0, "full"), (2.0, "double")] {
                let name = format!("{kind}-{}-{size}", n + 1);
                println!("{name}: {} frame {}", place.name, place.frame);
                plan(place, scale, &name, is_overlap);
            }
        }
    }
}
