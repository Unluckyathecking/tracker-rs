//! A person who looks for the centre of mass of two balls.

mod balls;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Rect, Role, Shape, TouchPhase, Vec2,
    vec2,
};
use egui_kittest::kittest::{NodeT, Queryable};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::{Path, PathBuf};
use tempfile::tempdir;
use tracker_app::model::{Aim, Tool};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::Project;

const FRAMES: usize = 40;
const KEY: &str = "centre_of_mass";

/// With 200 g and 300 g, the centre goes to the right at 0.2 m/s.
fn places(t: f64) -> [Point; 2] {
    [
        Point::new(200.0 + 300.0 * 0.8 * t, 160.0),
        Point::new(400.0 - 300.0 * 0.2 * t, 260.0),
    ]
}

fn follow_both(person: &mut Person<'_>, clip: &Path) {
    person.drop_file(clip);
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(Point::new(100.0, 420.0), Point::new(400.0, 420.0));
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(places(0.0)[0]);
    person.wait("tracking to end", |p| p.is_tracked());
    person.click("Add another object");
    person.click_the_circle_at(places(0.0)[1]);
    person.wait("tracking to end", |p| p.is_tracked());
}

fn take_up(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("centre of");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some(KEY));
}

/// The first box is ready for typing, and Tab goes on to the next.
fn weigh_both(person: &mut Person<'_>) {
    assert!(person.sees("Type the mass of each object"));
    person.type_text("200 g");
    person.press(Key::Tab);
    person.type_text("300 g");
    person.press(Key::Enter);
}

fn save(person: &mut Person<'_>, file: &Path) {
    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    person.answer(question, file);
    person.wait("saving", |p| !p.session().is_unsaved());
}

fn open(size: Vec2, file: &Path) -> Person<'static> {
    let mut person = Person::at(size);
    person.drop_file(file);
    person.wait("the project to open", |p| p.shows_video());
    person
}

/// The balls, followed and weighed, and then changed by `change` as a file can be.
fn project(folder: &Path, change: impl FnOnce(&mut Project)) -> PathBuf {
    let clip = balls::two_balls(folder, FRAMES, places);
    let mut person = Person::at(LAPTOP);
    follow_both(&mut person, &clip);
    take_up(&mut person);
    weigh_both(&mut person);
    let file = folder.join("balls.motion");
    save(&mut person, &file);
    let mut project = Project::open(&file).unwrap();
    change(&mut project);
    project.save(&file).unwrap();
    file
}

/// The same places as if somebody had put them all there.
fn by_hand(project: &mut Project) {
    let marks = project.objects.iter_mut().map(|object| &mut object.marks);
    for mark in marks.flat_map(|marks| marks.values_mut()) {
        mark.run = None;
        mark.cov = Cov2::round(0.5);
    }
}

/// What stands beside these words, in the panel.
fn told(person: &Person<'_>, words: &str) -> String {
    let label = person.window.get_by(|node| {
        node.role() == Role::Label && node.value().is_some_and(|text| text.starts_with(words))
    });
    label.accesskit_node().value().unwrap()[words.len()..].replace('\u{a0}', " ")
}

fn number(text: &str) -> f64 {
    let text = text.trim_start_matches('(').replace('−', "-");
    let end = text.find(' ').unwrap_or(text.len());
    text[..end].parse().unwrap()
}

/// Turn the wheel over the panel until all of this can be seen.
fn reach(person: &mut Person<'_>, name: &str) {
    let panel = person.window.ctx.content_rect();
    for _ in 0..80 {
        let rect = person.window.get_by_label(name).rect();
        let lowest = panel.bottom() - 90.0;
        if rect.top() > 60.0 && rect.bottom() < lowest {
            return;
        }
        let down = if rect.bottom() >= lowest { -40.0 } else { 40.0 };
        turn_wheel(person, down);
    }
    panic!("{name} cannot be reached");
}

/// With the pointer over the panel.
fn turn_wheel(person: &mut Person<'_>, down: f32) {
    let over = person.window.ctx.content_rect().right_center() - vec2(40.0, 0.0);
    person.window.event(Event::PointerMoved(over));
    person.window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, down),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    });
    person.look();
}

fn columns(person: &Person<'_>) -> usize {
    let columns = person.session().tool_columns().iter();
    columns
        .filter(|column| column.name.starts_with("Centre of mass"))
        .count()
}

#[test]
fn it_is_found_with_the_keyboard_undone_and_left() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        follow_both(&mut person, &clip);
        take_up(&mut person);
        assert_eq!(columns(&person), 0);
        weigh_both(&mut person);
        assert!(person.sees("neighbouring points of a followed object"));
        assert!(!person.sees("± allows for"));
        let speed = told(&person, "Velocity along x: ");
        assert!(speed.ends_with("(± unknown)"), "{speed} at {size}");
        assert!((number(&speed) - 0.2).abs() < 0.01, "{speed} at {size}");
        let across = told(&person, "Position along x: ");
        // The keyboard goes back to the video, and the numbers go with the frame.
        person.press(Key::Home);
        assert_eq!(person.session().frame(), 0);
        let start = told(&person, "Position along x: ");
        person.press(Key::ArrowRight);
        assert_eq!(person.session().frame(), 1);
        assert_ne!(told(&person, "Position along x: "), start);
        assert_ne!(across, "");
        assert_eq!(columns(&person), 6);

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.sees("Type the mass of each object"));
        assert_eq!(columns(&person), 0);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(columns(&person), 6);
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        person.find("What to draw");
        assert_eq!(columns(&person), 6);
    }
}

#[test]
fn points_by_hand_have_an_uncertainty_after_saving_too() {
    let folder = tempdir().unwrap();
    let file = project(folder.path(), by_hand);
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = open(size, &file);
        assert_eq!(columns(&person), 6);
        take_up(&mut person);
        person.press(Key::Home);
        (0..20).for_each(|_| person.press(Key::ArrowRight));
        let speed = told(&person, "Velocity along x: ");
        assert!((number(&speed) - 0.2).abs() < 0.05, "{speed}");
        assert!(speed.contains('±') && !speed.contains("unknown"), "{speed}");
        assert!(person.sees("± allows for small errors in placing the points"));
        assert!(person.sees("masses of Object A and Object B have no ±"));
        // It is long, and all of it can be read.
        reach(&mut person, "Keep in mind");
        turn_wheel(&mut person, -4000.0);
        let last = "Press Escape to see it as a dashed line on the graph.";
        person.find(last);
    }
}

#[test]
fn a_frame_without_one_of_them_says_so() {
    let folder = tempdir().unwrap();
    let file = project(folder.path(), |project| {
        project.objects[1].marks.remove(&10);
    });
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = open(size, &file);
        take_up(&mut person);
        person.press(Key::Home);
        (0..10).for_each(|_| person.press(Key::ArrowRight));
        assert!(person.sees("because Object B has no point here"));
        assert!(person.sees("No centre of mass in this frame."));
        assert!(!person.sees("Position along x: "));
        person.press(Key::ArrowRight);
        assert!(person.sees("Position along x: "));
        assert!(person.sees("In 1 frame not every object has a point"));
    }
}

/// With the mouse alone, once the masses are there.
#[test]
fn a_third_object_comes_in_when_it_is_ticked() {
    let folder = tempdir().unwrap();
    let file = project(folder.path(), |project| {
        by_hand(project);
        let mut third = project.objects[0].clone();
        third.name = "Third".into();
        for mark in third.marks.values_mut() {
            mark.pixel.y += 200.0;
        }
        project.objects.push(third);
    });
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = open(size, &file);
        take_up(&mut person);
        let before = told(&person, "Position along y: ");
        person.click("Include Third");
        assert!(person.sees("Type the mass of each object"));
        assert_eq!(columns(&person), 0);
        reach(&mut person, "Mass of Third");
        let label = person.window.query_all_by_label("Mass of Third");
        let field = label.max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
        let at = field.unwrap().rect().center();
        person.click_at(at);
        person.type_text("0.5 kg");
        assert_ne!(told(&person, "Position along y: "), before);
        person.press(Key::Tab);
        reach(&mut person, "Include Third");
        person.click("Include Third");
        assert_eq!(told(&person, "Position along y: "), before);
    }
}

#[test]
fn a_mass_that_is_not_clear_is_asked_for_again() {
    let folder = tempdir().unwrap();
    let file = project(folder.path(), |_| {});
    let mut person = open(LAPTOP, &file);
    take_up(&mut person);
    person.click("Mass of Object A");
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text("250");
    // No numbers for a mass that is no longer in the box.
    assert!(person.sees("such as 200 g or 0.2 kg"));
    assert!(!person.sees("Position along x: "));
    person.type_text(" g ± 2 g");
    assert!(!person.sees("such as 200 g or 0.2 kg"));
    assert!(person.sees("Position along x: "));
}

#[test]
fn an_object_that_is_removed_is_missed() {
    let folder = tempdir().unwrap();
    let file = project(folder.path(), |project| {
        let third = project.objects[0].clone();
        project.objects.push(third);
        project.objects[2].name = "Third".into();
    });
    for size in [SMALLEST, LAPTOP] {
        let mut person = open(size, &file);
        let session = person.window.state_mut().desk.session_mut().unwrap();
        session.remove_object(0);
        person.look();
        take_up(&mut person);
        assert!(person.sees("One of the objects chosen has been removed"));
        assert_eq!(columns(&person), 0);
        turn_wheel(&mut person, -4000.0);
        person.click("Go on with the others");
        assert!(person.sees("Choose two objects or more"));
        turn_wheel(&mut person, 4000.0);
        person.click("Include Third");
        assert!(person.sees("Type the mass of each object"));
    }
}

/// The part is damaged as text, as in a file that somebody has changed.
#[test]
fn a_file_with_a_damaged_mass_is_refused_in_words() {
    let folder = tempdir().unwrap();
    let file = project(folder.path(), |_| {});
    let text = std::fs::read_to_string(&file).unwrap();
    let at = text.find(KEY).unwrap();
    for (good, bad) in [("0.2", "-0.2"), ("0.2", "1e10"), ("0.3", "\"heavy\"")] {
        let part = text[at..].replacen(good, bad, 1);
        let broken = folder.path().join("broken.motion");
        std::fs::write(&broken, format!("{}{part}", &text[..at])).unwrap();
        let mut person = open(LAPTOP, &broken);
        assert_eq!(columns(&person), 0, "{bad}");
        person.click("Tools");
        person.type_text("centre of");
        let button = person.window.get_by_label("Centre of mass");
        assert!(button.accesskit_node().is_disabled(), "{bad}");
        assert!(person.sees("centre of mass makes no sense") || person.sees("cannot be read"));
        person.click("Close");
        // The rest of the project is as it was.
        person.find("What to draw");
    }
}

#[test]
fn with_one_object_it_says_what_to_do() {
    let mut person = Person::at(LAPTOP_AT_200);
    person::sample::graph_the_sample(&mut person);
    person.click("Tools");
    person.type_text("centre of");
    assert!(person.sees("needs two objects with points"));
}

#[test]
fn it_can_be_taken_away_in_one_step() {
    let folder = tempdir().unwrap();
    let file = project(folder.path(), |_| {});
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = open(size, &file);
        take_up(&mut person);
        // The words above it are long.
        (0..20).for_each(|_| turn_wheel(&mut person, -400.0));
        person.click("Remove centre of mass");
        assert_eq!(columns(&person), 0, "at {size}");
        assert!(person.sees("Type the mass of each object"));
        assert!(!person.sees("Remove centre of mass"));
        person.press(Key::Escape);
        assert_eq!(names_on_video(&person), 0, "at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(columns(&person), 6, "at {size}");
        assert_eq!(names_on_video(&person), 1, "at {size}");
    }
}

/// How often its name stands on the video.
fn names_on_video(person: &Person<'_>) -> usize {
    let video = Rect::from_two_pos(
        person.on_screen(Point::default()),
        person.on_screen(Point::new(640.0, 480.0)),
    );
    let shapes = person.window.output().shapes.iter();
    let is_name = |shape: &Shape| match shape {
        Shape::Text(text) => {
            text.galley.text().starts_with("Centre of mass") && video.contains(text.pos)
        }
        _ => false,
    };
    shapes.filter(|clipped| is_name(&clipped.shape)).count()
}

/// The next click means a place, which may be just there.
#[test]
fn its_mark_makes_way_while_a_place_is_to_be_clicked() {
    let folder = tempdir().unwrap();
    let file = project(folder.path(), |_| {});
    let mut person = open(LAPTOP, &file);
    person.press(Key::Home);
    assert_eq!(person.session().aim(), Aim::Nothing);
    assert_eq!(names_on_video(&person), 1);
    person.click("Step: Length, done");
    assert_eq!(person.session().aim(), Aim::Length);
    assert_eq!(names_on_video(&person), 0);
    person.click("Step: Graph");
    assert_eq!(names_on_video(&person), 1);
    person.click("Add another object");
    assert_eq!(person.session().aim(), Aim::Object(Tool::Follow));
    assert_eq!(names_on_video(&person), 0);
    person.click_on_video(places(0.0)[0]);
    person.wait("the outline", |p| p.session().aim() == Aim::Outline);
    assert_eq!(names_on_video(&person), 0);
}

/// What people type to find the free fall in the guide.
#[test]
fn gravity_does_not_lead_here() {
    let folder = tempdir().unwrap();
    let file = project(folder.path(), |_| {});
    let mut person = open(LAPTOP, &file);
    person.click("Tools");
    person.type_text("gravity");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("guide"));
}
