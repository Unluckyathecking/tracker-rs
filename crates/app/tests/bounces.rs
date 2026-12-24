//! A person marks a bounce, and each side gets its own speeds.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person};

const KEY: Option<&str> = Some("bounces");

fn go_to_frame(person: &mut Person<'_>, frame: usize) {
    person.press(Key::Home);
    for _ in 0..frame {
        person.press(Key::ArrowRight);
    }
    assert_eq!(person.session().frame(), frame);
}

fn pick_up(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("collision");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), KEY);
}

#[test]
fn a_bounce_is_marked_shown_undone_and_removed() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        go_to_frame(&mut person, 30);
        let before = person.session().project().clone();
        let speeds = person.session().analysis().rows.clone();
        pick_up(&mut person);
        assert!(person.sees("does not look for bounces"));
        person.click("It bounced at frame 30");
        let [(last, first)] = person.session().bounces()[..] else {
            panic!("{:?}", person.session().bounces());
        };
        assert!((29..=32).contains(&first), "{first}");
        person.find(&format!("Bounce between frames {last} and {first}"));
        // Places stay, and only speeds near it are worked out from other points.
        let split = person.session().analysis().rows.clone();
        for (old, new) in speeds.iter().zip(&split) {
            assert_eq!(old.state.position.x.value, new.state.position.x.value);
        }
        assert_ne!(speeds[first].state.velocity, split[first].state.velocity);

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &before);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(person.session().graph().bounces.len(), 1);
        person.click(&format!("Remove bounce at {first}"));
        assert_eq!(person.session().project(), &before);
    }
}

#[test]
fn a_bounce_is_marked_with_the_keyboard_and_kept_in_the_file() {
    let folder = std::env::temp_dir().join(format!("tracker-bounces-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP_AT_200);
    graph_the_sample(&mut person);
    go_to_frame(&mut person, 30);
    pick_up(&mut person);
    person.tab_to("It bounced at frame 30");
    person.press(Key::Enter);
    assert_eq!(person.session().bounces().len(), 1);
    person.press(Key::Escape);
    // The curve goes across it.
    person.click("Parabola");
    let warned = |person: &Person<'_>| {
        let remarks = person.session().remarks();
        remarks
            .iter()
            .any(|r| r.is_warning && r.text.contains("across a bounce"))
    };
    assert!(warned(&person));
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let project = person.session().project().clone();
    drop(person);

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project(), &project);
    assert!(warned(&person));
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}
