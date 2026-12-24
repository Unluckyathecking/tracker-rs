//! Whether the known length was as far from the camera as the motion.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use person::sample::open_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::{Distance, Step};
use tracker_app::native::RULE;
use tracker_core::demo;

const QUESTION: &str = "Same distance away?";
const DOUBT: &str = "Every length is about 25 % too large.";

/// Draw the line, and stay at the box for its length.
fn draw(person: &mut Person<'_>) {
    open_sample(person);
    let before = person.on_screen(RULE.0);
    person.drag_on_video(RULE.0, RULE.1);
    // The question must not push the video away from under the pointer.
    assert_eq!(person.on_screen(RULE.0), before);
}

fn track(person: &mut Person<'_>) {
    assert_eq!(person.session().step(), Step::Object);
    person.click_on_video(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    person.click("Parabola");
}

#[test]
fn a_no_says_by_how_much_every_length_is_wrong() {
    let file = std::env::temp_dir().join(format!("tracker-far-{}.motion", std::process::id()));
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        draw(&mut person);
        person.type_text("1");
        person.click(QUESTION);
        person.click("No");
        assert!(person.sees("The line was not as far"), "at {size}");
        for (name, far) in [("line", "2.5"), ("motion", "2")] {
            person.click(&format!("Camera to the {name}, in metres"));
            person.type_text(far);
            person.press(Key::Enter);
        }
        assert!(person.sees(DOUBT), "at {size}");
        person.click("Set length");
        track(&mut person);
        assert!(person.sees(DOUBT), "at {size}");
        let height = LAPTOP.x / size.x * person.graph_height();
        assert!(height >= 250.0, "{height} at {size}");
        assert!(person.session().table_text().contains(DOUBT));

        person.window.state_mut().desk.save_to(file.clone());
        person.wait("saving", |p| !p.session().is_unsaved());
        let mut again = Person::at(size);
        again.drop_file(&file);
        again.wait("the project to open", |p| p.shows_video());
        assert!(again.sees(DOUBT), "at {size}");
        again.click("Step: Length, done");
        again.click("Other distance away");
        again.click("Yes");
        again.press(Key::Enter);
        assert_eq!(again.session().step(), Step::Graph);
        assert!(!again.sees(DOUBT), "at {size}");
    }
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn a_yes_leads_back_to_the_box() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        draw(&mut person);
        person.click(QUESTION);
        person.click("Yes");
        assert!(person.window.query_by_label("Yes").is_none(), "at {size}");
        person.type_text("1");
        person.press(Key::Enter);
        track(&mut person);
        assert_eq!(person.session().distance(), Distance::Same);
        assert!(person.session().warnings().is_empty());
    }
}

#[test]
fn the_keyboard_can_answer() {
    let mut person = Person::at(LAPTOP);
    draw(&mut person);
    person.tab_to(QUESTION);
    person.press(Key::Space);
    person.tab_to("No");
    person.press(Key::Space);
    let (line, motion) = (0.0, 0.0);
    let no = Distance::Other { line, motion };
    assert_eq!(person.session().distance(), no);
}
