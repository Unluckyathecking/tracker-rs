//! Whether the known length was as far from the camera as the motion.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::Key;
use egui_kittest::kittest::Queryable;
use person::sample::open_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::Step;
use tracker_app::native::RULE;
use tracker_core::analysis::Distance;
use tracker_core::demo;

const QUESTION: &str = "Same distance away?";
const DOUBT: &str = "Every length is too large: divide it by about 1.25.";
const AS_FAR: &str = "as far from the camera as the object, as you said";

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
    person.click_the_circle_at(demo::pixel(0.0));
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
        for (name, far) in [("line", "250 cm"), ("motion", "2,0")] {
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
        assert!(!again.sees(DOUBT) && again.sees(AS_FAR), "at {size}");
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
        // The general doubt would look as if nobody had listened.
        assert!(person.sees(AS_FAR) && !person.sees("nearer to the camera"));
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

/// Nor may the number before it stay, which nobody would notice.
#[test]
fn a_distance_that_cannot_be_read_is_not_passed_over() {
    let why = "2,500 could mean 2500 or 2.500";
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        draw(&mut person);
        person.click(QUESTION);
        person.click("No");
        let mut fill = |text: &str| {
            person.click("Camera to the line, in metres");
            person.type_text(text);
            person.press(Key::Enter);
            let Distance::Other { line, .. } = person.session().distance() else {
                panic!("it was a no");
            };
            (line, person.sees(why))
        };
        assert_eq!(fill("2.5"), (2.5, false), "at {size}");
        assert_eq!(fill("2,500"), (0.0, true), "at {size}");
        assert_eq!(fill("2505 mm"), (2.505, false), "at {size}");
    }
}
