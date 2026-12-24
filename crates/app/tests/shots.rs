//! Writes down what to do in the real window, for a script to replay there.

#[allow(dead_code)]
mod person;

use eframe::egui::{Key, vec2};
use person::Person;
use std::path::Path;
use tracker_app::native::RULE;
use tracker_core::demo;
use tracker_core::geom::Point;

struct Plan<'a> {
    person: Person<'a>,
    name: String,
}

impl Plan<'_> {
    fn shot(&mut self, what: &str) {
        self.person.did.push("wait 1".into());
        let line = format!("shot {}-{what}", self.name);
        self.person.did.push(line);
    }

    fn take(&mut self, search: &str, key: &str) {
        self.person.click("Tools");
        self.person.type_text(search);
        self.person.press(Key::Enter);
        assert_eq!(self.person.session().in_hand(), Some(key));
    }

    /// The first may only leave a box that is being typed in.
    fn put_away(&mut self) {
        for _ in 0..3 {
            if self.person.session().in_hand().is_some() {
                self.person.press(Key::Escape);
            }
        }
        assert_eq!(self.person.session().in_hand(), None);
    }

    fn clicks(&mut self, places: &[(f64, f64)]) {
        for (x, y) in places {
            self.person.click_on_video(Point::new(*x, *y));
        }
    }
}

fn plan(name: &str, look: &str, scale: f32) {
    let person = Person::at(vec2(1366.0 / scale, 740.0 / scale));
    let name = name.to_owned();
    let mut plan = Plan { person, name };
    let p = &mut plan;
    p.person.click("Menu");
    p.person.click(look);
    p.person.press(Key::Escape);
    p.person.click("Try the sample clip");
    p.person.wait("clip", |p| p.shows_video());
    p.person.did.push("wait 6".into());

    p.take("marks along", "ruler");
    p.shot("1-ruler-empty");
    let marks: Vec<(f64, f64)> = (0..6)
        .map(|k| (31.0, 430.0 - 52.0 * f64::from(k)))
        .collect();
    p.clicks(&marks);
    p.person.click("Distance between marks");
    p.person.type_text("20cm");
    p.shot("2-ruler");
    p.put_away();

    p.person.drag_on_video(RULE.0, RULE.1);
    p.person.type_text("1");
    p.person.press(Key::Enter);
    p.person.click_on_video(demo::pixel(0.0));
    p.person.wait("following", |p| p.is_tracked());
    p.person.did.push("wait 6".into());

    p.take("tilted", "tilt");
    p.clicks(&[
        (120.0, 430.0),
        (520.0, 410.0),
        (480.0, 130.0),
        (150.0, 90.0),
    ]);
    p.shot("3-tilt-size");
    p.person.type_text("1.2");
    p.person.press(Key::Enter);
    p.person.type_text("0.9");
    p.shot("4-tilt");
    p.put_away();

    p.take("fisheye", "lens");
    p.clicks(&[
        (60.0, 400.0),
        (200.0, 414.0),
        (320.0, 418.0),
        (440.0, 414.0),
        (580.0, 400.0),
    ]);
    p.shot("5-lens");
    p.put_away();

    p.take("protractor", "protractor");
    p.clicks(&[(31.0, 430.0), (31.0, 170.0), (231.0, 300.0)]);
    p.shot("6-angle");
    p.put_away();
    p.take("tape", "tape");
    p.person
        .drag_on_video(Point::new(100.0, 400.0), Point::new(400.0, 200.0));
    p.shot("7-tape");
    p.put_away();
    p.person.click("What to draw");
    p.person.click("Angle 1");
    p.shot("8-graph");

    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    std::fs::write(
        folder.join(format!("{}.plan", p.name)),
        format!("window 1366 740 {scale}\n{}\n", p.person.did.join("\n")),
    )
    .unwrap();
}

#[test]
fn plans() {
    plan("light", "Light", 1.0);
    plan("dark", "Dark", 1.0);
    plan("double", "Light", 2.0);
}
