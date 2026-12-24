//! Writes down what to do in the real window, for a script to replay there.

#[allow(dead_code)]
mod person;

use eframe::egui::{Key, Modifiers, vec2};
use person::Person;
use std::path::Path;
use tracker_app::native::RULE;
use tracker_core::demo;

fn plan(name: &str, look: &str, scale: f32) {
    let mut person = Person::at(vec2(1366.0 / scale, 740.0 / scale));
    let note = |person: &mut Person<'_>, line: String| person.did.push(line);
    let shot = |person: &mut Person<'_>, what: &str| person.did.push(format!("shot {name}-{what}"));
    person.click("Menu");
    person.click(look);
    person.press(Key::Escape);
    person.click("Try the sample clip");
    person.wait("clip", |p| p.shows_video());
    note(&mut person, "wait 6".into());
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click_on_video(demo::pixel(0.0));
    person.wait("following", |p| p.is_tracked());
    note(&mut person, "wait 6".into());
    let small = scale > 1.0;
    let see = if small { "See 1 gap" } else { "See 3 gaps" };
    let lost: &[usize] = if small {
        &[28, 29, 30]
    } else {
        &[3, 28, 29, 30, 45]
    };
    for &frame in lost {
        person.press(Key::Home);
        for _ in 0..frame {
            person.press(Key::ArrowRight);
        }
        person.press(Key::Delete);
    }
    note(&mut person, "wait 1".into());
    shot(&mut person, "1-gaps");
    person.click("Parabola");
    person.click(see);
    note(&mut person, "wait 1".into());
    shot(&mut person, "2-list");
    if !small {
        person.click("Estimate frame 3");
    }
    note(&mut person, "wait 1".into());
    shot(&mut person, "3-refused");
    person.press(Key::Escape);
    person.click(see);
    person.click("Go to frame 28");
    person.click("Estimate frames 28 to 30");
    note(&mut person, "wait 1".into());
    shot(&mut person, "4-filled");
    person.press(Key::Escape);
    note(&mut person, "wait 1".into());
    shot(&mut person, "5-graph");
    person.press(Key::Home);
    for _ in 0..40 {
        person.press(Key::ArrowRight);
    }
    person.press_with(Modifiers::COMMAND, Key::T);
    person.did.pop();
    note(&mut person, "key ctrl+t".into());
    person.type_text("collision");
    person.press(Key::Enter);
    person.click("It bounced at frame 40");
    note(&mut person, "wait 1".into());
    shot(&mut person, "6-bounce");
    person.press(Key::Escape);
    note(&mut person, "wait 1".into());
    shot(&mut person, "7-bounce-graph");
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    std::fs::write(
        folder.join(format!("{name}.plan")),
        format!("window 1366 740 {scale}\n{}\n", person.did.join("\n")),
    )
    .unwrap();
}

#[test]
fn plans() {
    plan("light", "Light", 1.0);
    plan("dark", "Dark", 1.0);
    plan("double", "Light", 2.0);
    plan("double-dark", "Dark", 2.0);
}
