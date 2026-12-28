//! A person who draws the forces on something and adds them up.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Color32, Event, Key, Modifiers, PointerButton, Pos2, Shape, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::model::Aim;
use tracker_core::geom::Point;
use tracker_core::project::Project;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

/// Of the first three forces, and of their sum.
const FIRST: Color32 = Color32::from_rgb(0x5F, 0xD6, 0xA6);
const SECOND: Color32 = Color32::from_rgb(0xBE, 0xA2, 0xFF);
const SUM: Color32 = Color32::WHITE;

const START: Point = Point::new(320.0, 200.0);
const DOWN: Point = Point::new(320.0, 300.0);
const RIGHT: Point = Point::new(400.0, 200.0);

fn take_forces(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("friction");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("forces"));
}

fn begin(size: Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    graph_the_sample(&mut person);
    take_forces(&mut person);
    person
}

/// 5 N down and 4 N along x, from one point.
fn draw_two(person: &mut Person<'_>) {
    person.drag_on_video(START, DOWN);
    // The second starts where the first does, wherever the button goes down.
    person.drag_on_video(Point::new(450.0, 120.0), RIGHT);
}

/// Scroll to a control and click it.
fn click(person: &mut Person<'_>, name: &str) {
    show(person, name);
    person.click(name);
}

fn show(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).scroll_to_me();
    person.look();
    person.look();
}

fn fill(person: &mut Person<'_>, name: &str, text: &str) {
    click(person, name);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text(text);
    person.press(Key::Enter);
}

/// What a box says.
fn says(person: &Person<'_>, name: &str) -> String {
    let node = person.window.get_by_label(name);
    node.accesskit_node().value().unwrap_or_default()
}

/// The tips of the arrows of this colour, which are the first corners of their heads. Those
/// of the panel are not among them.
fn tips(person: &Person<'_>, colour: Color32) -> Vec<Pos2> {
    let clip = &person.session().clip;
    let high = person.on_screen(Point::new(clip.width as f64, 0.0));
    let mut tips = Vec::new();
    let mut look = |shape: &Shape| {
        if let Shape::Path(path) = shape
            && path.fill == colour
            && path.points.len() == 3
            && path.points[0].x < high.x
        {
            tips.push(path.points[0]);
        }
    };
    for clipped in &person.window.output().shapes {
        match &clipped.shape {
            Shape::Vec(all) => all.iter().for_each(&mut look),
            shape => look(shape),
        }
    }
    tips
}

fn is_at(person: &Person<'_>, colour: Color32, place: Point) {
    let (tips, place) = (tips(person, colour), person.on_screen(place));
    assert_eq!(tips.len(), 1, "{tips:?}");
    assert!(tips[0].distance(place) < 1.5, "{tips:?} is not {place:?}");
}

/// The numbers of the panel, with no-break spaces as spaces.
fn reads(person: &Person<'_>, text: &str) -> bool {
    person.sees(&text.replace(' ', "\u{a0}").replace("Sum:\u{a0}", "Sum: "))
}

/// Where the handle of a tip is.
fn handle(person: &Person<'_>, name: &str) -> Pos2 {
    person.window.get_by_label(name).rect().center()
}

#[test]
fn forces_are_drawn_added_undone_and_left() {
    for size in SIZES {
        let mut person = begin(size);
        assert!(person.sees("There are no forces in this frame yet."));
        draw_two(&mut person);
        assert_eq!(person.session().project().tools.len(), 1);
        is_at(&person, FIRST, DOWN);
        is_at(&person, SECOND, RIGHT);
        is_at(&person, SUM, Point::new(400.0, 300.0));
        // The drag is as exact as the pointer.
        show(&mut person, "Name of force 1");
        assert!(
            says(&person, "Size of force 1").starts_with('5'),
            "at {size}"
        );
        assert!(says(&person, "Direction of force 1").starts_with("270"));
        fill(&mut person, "Size of force 1", "3");
        fill(&mut person, "Size of force 2", "4");
        fill(&mut person, "Direction of force 1", "270");
        fill(&mut person, "Direction of force 2", "0");
        assert!(
            reads(&person, "5 N") && reads(&person, "323.1°"),
            "at {size}"
        );
        assert!(reads(&person, "4 N") && reads(&person, "−3 N"));
        // Nobody typed a ±, so none is told of the sum.
        assert!(!person.sees("± of the sum"));

        let before = person.session().project().clone();
        fill(&mut person, "Name of force 2", "Pull");
        let after = person.session().project().clone();
        assert_ne!(after, before);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &before);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(person.session().project(), &after);
        assert_eq!(person.session().aim(), Aim::InHand);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        person.find("What to draw");
    }
}

#[test]
fn a_tip_is_dragged_and_all_of_it_moved() {
    for size in SIZES {
        let mut person = begin(size);
        draw_two(&mut person);
        let before = person.session().project().clone();
        let from = handle(&person, "Tip of force 2");
        let by = person.on_screen(Point::new(440.0, 150.0)) - person.on_screen(RIGHT);
        person.drag(from, from + by);
        is_at(&person, SECOND, Point::new(440.0, 150.0));
        is_at(&person, FIRST, DOWN);
        // The whole drag is one step.
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &before, "at {size}");

        let from = handle(&person, "Start of the forces");
        let by = person.on_screen(Point::new(220.0, 150.0)) - person.on_screen(START);
        person.drag(from, from + by);
        is_at(&person, FIRST, Point::new(220.0, 250.0));
        is_at(&person, SECOND, Point::new(300.0, 150.0));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &before);
    }
}

#[test]
fn tip_to_tail_and_the_length_of_the_arrows() {
    for size in SIZES {
        let mut person = begin(size);
        draw_two(&mut person);
        click(&mut person, "Tip to tail");
        is_at(&person, FIRST, DOWN);
        is_at(&person, SECOND, Point::new(400.0, 300.0));
        is_at(&person, SUM, Point::new(400.0, 300.0));
        click(&mut person, "Draw the sum");
        assert!(tips(&person, SUM).is_empty());

        assert!(
            person.sees("1\u{a0}N is drawn 20\u{a0}px long, about"),
            "at {size}"
        );
        click(&mut person, "Shorter arrows");
        assert!(person.sees("is drawn 10\u{a0}px long"));
        is_at(&person, FIRST, Point::new(320.0, 250.0));
        for _ in 0..4 {
            click(&mut person, "Longer arrows");
        }
        assert!(person.sees("Its arrow goes out of the picture"));
        click(&mut person, "Fit the picture");
        assert!(!person.sees("Its arrow goes out of the picture"));
        assert!(person.sees("is drawn 50\u{a0}px long"));
    }
}

/// The student types the ± before the size, or the size before the ±.
#[test]
fn the_sum_has_an_uncertainty_once_there_is_one() {
    for size in SIZES {
        let mut person = begin(size);
        draw_two(&mut person);
        // One after the other with Tab, and without Enter.
        click(&mut person, "Size of force 1");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("12");
        person.press(Key::Tab);
        person.type_text("6");
        person.press(Key::Tab);
        fill(&mut person, "Name of force 2", "Pull");
        assert!(!person.sees("Type how far out"), "at {size}");
        assert_eq!(says(&person, "Size of force 1"), "12");
        assert_eq!(says(&person, "± on the size of force 1"), "6");
        assert!(person.sees("The ± of the sum comes from every ± that you typed."));
        assert!(person.sees("the size of Pull too"));
        // Down to a size under its ±.
        fill(&mut person, "Size of force 1", "2");
        fill(&mut person, "± on the size of force 1", "0.1");
        assert_eq!(says(&person, "± on the size of force 1"), "0.1");
        click(&mut person, "± on the size of force 1");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.press(Key::Delete);
        person.press(Key::Enter);
        assert!(!person.sees("± of the sum"));
        // Units that differ are not added.
        fill(&mut person, "Unit of force 2", "kN");
        assert!(person.sees("Give all of them the same unit"));
        assert!(!person.sees("Sum:"));
        fill(&mut person, "Size of force 2", "two");
        assert!(person.sees("Type a size above zero"));
        assert_eq!(says(&person, "Size of force 2"), "two");
    }
}

/// No mouse at all.
#[test]
fn it_can_be_used_with_the_keyboard() {
    for size in SIZES {
        let mut person = begin(size);
        // Drawn with the cross.
        person.tab_to("Video. ");
        go_to(&mut person, Point::new(320.0, 240.0), START);
        person.press(Key::Enter);
        go_to(&mut person, START, DOWN);
        person.press(Key::Enter);
        is_at(&person, FIRST, DOWN);
        // Added with a button, and typed.
        person.tab_to("Add a force");
        person.press(Key::Space);
        person.tab_to("Name of force 2");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("Push");
        person.tab_to("Size of force 2");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("4 N");
        person.tab_to("Direction of force 2");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("0");
        person.press(Key::Enter);
        is_at(&person, SECOND, RIGHT);
        // Moved with the arrow keys.
        person.tab_to("Tip of force 2");
        for _ in 0..2 {
            person.press_with(Modifiers::SHIFT, Key::ArrowRight);
        }
        is_at(&person, SECOND, Point::new(420.0, 200.0));
        person.tab_to("Start of the forces");
        person.press_with(Modifiers::SHIFT, Key::ArrowLeft);
        is_at(&person, FIRST, Point::new(310.0, 300.0));
        // Escape leaves the tool, and keeps what was typed.
        person.tab_to("± on the size of force 2");
        person.type_text("0.5");
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None, "at {size}");
        let part = person.session().project().tools["forces"].to_string();
        assert!(
            part.contains("\"half\":0.5") && part.contains("Push"),
            "{part}"
        );
    }
}

#[test]
fn forces_that_go_round_leave_the_start_free_to_drag() {
    for size in SIZES {
        let mut person = begin(size);
        draw_two(&mut person);
        click(&mut person, "Tip to tail");
        // Back to the start, which is where the handles of the first and the last meet.
        person.click_on_video(Point::new(322.0, 203.0));
        assert_eq!(
            person.window.query_all_by_label("Tip of force 3").count(),
            1
        );
        let from = handle(&person, "Start of the forces");
        for name in ["Tip of force 1", "Tip of force 2", "Tip of force 3"] {
            let apart = handle(&person, name).distance(from);
            assert!(apart > 20.0, "{apart} at {size}");
        }
        let by = person.on_screen(Point::new(200.0, 200.0)) - person.on_screen(START);
        person.drag(from, from + by);
        is_at(&person, FIRST, Point::new(200.0, 300.0));
    }
}

#[test]
fn a_force_can_be_in_one_frame_only() {
    for size in SIZES {
        let mut person = begin(size);
        person.press(Key::Home);
        person.wait("the first frame", |p| p.window.state().is_up_to_date());
        draw_two(&mut person);
        click(&mut person, "Force 2 only in this frame");
        person.press(Key::Escape);
        assert_eq!(tips(&person, SECOND).len(), 1);
        person.press(Key::ArrowRight);
        person.wait("the next picture", |p| tips(p, SECOND).is_empty());
        assert_eq!(tips(&person, FIRST).len(), 1, "at {size}");
        take_forces(&mut person);
        assert!(person.window.query_by_label("Size of force 2").is_none());
        click(&mut person, "Go to the one at 0.00 s");
        person.wait("the picture", |p| tips(p, SECOND).len() == 1);
        assert_eq!(person.session().frame(), 0);
    }
}

/// What a student puts on the video can be taken off it again, and is never in the way of
/// what has to be clicked.
#[test]
fn it_can_be_put_away_and_hides_nothing_to_click() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take_forces(&mut person);
        draw_two(&mut person);
        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Length);
        assert!(tips(&person, FIRST).is_empty());
        person.click("Skip");
        assert!(matches!(person.session().aim(), Aim::Object(_)));
        assert!(tips(&person, FIRST).is_empty());
        person.click("Mark by hand");
        assert!(tips(&person, FIRST).is_empty(), "at {size}");
        take_forces(&mut person);
        assert_eq!(tips(&person, FIRST).len(), 1);
    }
    let mut person = begin(LAPTOP);
    draw_two(&mut person);
    person.press(Key::Escape);
    assert_eq!(tips(&person, FIRST).len(), 1);
    // The click on the video is the video's again.
    let project = person.session().project().clone();
    person.click_on_video(Point::new(500.0, 100.0));
    assert_eq!(person.session().project(), &project);
    take_forces(&mut person);
    click(&mut person, "Keep the diagram on the video");
    person.press(Key::Escape);
    assert!(tips(&person, FIRST).is_empty() && tips(&person, SUM).is_empty());
    take_forces(&mut person);
    for number in [1, 2] {
        click(&mut person, &format!("Delete force {number}"));
    }
    assert!(tips(&person, FIRST).is_empty());
}

/// Another tool has places of its own to click.
#[test]
fn it_is_not_drawn_while_another_tool_is_in_use() {
    let mut person = begin(LAPTOP);
    assert!(!is_on(&person, "Fit the picture"));
    draw_two(&mut person);
    assert!(is_on(&person, "Fit the picture"));
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("protractor");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("protractor"));
    assert!(tips(&person, FIRST).is_empty() && tips(&person, SUM).is_empty());
    person.press(Key::Escape);
    assert_eq!(tips(&person, FIRST).len(), 1);
}

fn is_on(person: &Person<'_>, name: &str) -> bool {
    let button = person.window.get_by_label(name);
    !button.accesskit_node().is_disabled()
}

/// The steps of a slow hand are smaller than the rounding of what is saved.
#[test]
fn a_slow_drag_goes_as_far_as_a_quick_one() {
    let mut person = begin(LAPTOP);
    draw_two(&mut person);
    // So short that a pixel is worth a whole newton and more.
    for _ in 0..4 {
        click(&mut person, "Shorter arrows");
    }
    fill(&mut person, "Size of force 2", "80");
    let from = handle(&person, "Tip of force 2");
    let tip = tips(&person, SECOND)[0];
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let to = |n: usize| from + Vec2::new(0.3 * n as f32, 0.0);
    let moves = (1..=200).map(|n| Event::PointerMoved(to(n)));
    let start = [Event::PointerMoved(from), button(from, true)];
    for event in start
        .into_iter()
        .chain(moves)
        .chain([button(to(200), false)])
    {
        person.window.event(event);
        person.window.step();
    }
    person.look();
    let moved = tips(&person, SECOND)[0] - tip;
    assert!(
        (moved.x - 60.0).abs() < 8.0 && moved.y.abs() < 3.0,
        "{moved:?}"
    );
}

#[test]
fn half_a_force_is_forgotten_with_escape() {
    let mut person = begin(LAPTOP_AT_200);
    let before = person.session().project().clone();
    person.click_on_video(START);
    person.press(Key::Escape);
    assert_eq!(person.session().in_hand(), None);
    take_forces(&mut person);
    person.click_on_video(DOWN);
    assert_eq!(person.session().project(), &before);
    person.click_on_video(START);
    assert_eq!(tips(&person, FIRST).len(), 1);

    // The button starts afresh too, and leaves the handles where they can be dragged.
    person.press_with(Modifiers::COMMAND, Key::Z);
    person.click_on_video(DOWN);
    click(&mut person, "Add a force");
    assert_eq!(
        person.window.query_all_by_label("Tip of force 1").count(),
        1
    );
}

#[test]
fn it_is_saved_and_opened_again() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = begin(LAPTOP);
    draw_two(&mut person);
    fill(&mut person, "Name of force 1", "Weight");
    fill(&mut person, "± on the size of force 1", "0.25");
    click(&mut person, "Tip to tail");
    click(&mut person, "Longer arrows");
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);

    let mut later = Person::at(LAPTOP_AT_200);
    later.drop_file(&file);
    later.wait("the project", |p| p.shows_video());
    assert_eq!(tips(&later, FIRST).len(), 1);
    take_forces(&mut later);
    assert_eq!(later.session().project(), &project);
    assert_eq!(says(&later, "Name of force 1"), "Weight");
    assert_eq!(says(&later, "± on the size of force 1"), "0.25");
}

/// Anybody may have changed the file.
#[test]
fn a_damaged_part_is_refused_and_the_rest_still_works() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = begin(LAPTOP);
    draw_two(&mut person);
    fill(&mut person, "± on the size of force 2", "0.25");
    click(&mut person, "Longer arrows");
    person.session().project().save(&file).unwrap();
    let sound = std::fs::read_to_string(&file).unwrap();

    // The last one with this name in the part of the tool.
    let part = sound.find("\"forces\"").unwrap();
    let changed = |name: &str, number: &str| {
        let at = part + sound[part..].find(&format!("\"{name}\":")).expect(name);
        let from = at + sound[at..].find(':').unwrap() + 1;
        let to = from + sound[from..].find([',', '}', '\n']).unwrap();
        format!("{} {number}{}", &sound[..from], &sound[to..])
    };
    const SENSE: &str = "The forces in this project make no sense";
    for (damaged, why) in [
        (changed("size", "-3"), SENSE),
        (changed("size", "0"), SENSE),
        (changed("turn", "1e9"), SENSE),
        (changed("half", "-0.2"), SENSE),
        (changed("number", "7"), SENSE),
        (changed("frame", "100000"), SENSE),
        (changed("length", "0"), SENSE),
        (
            sound.replacen("\"hides_sum\"", "\"hides_all\"", 1),
            "newer version",
        ),
    ] {
        std::fs::write(&file, damaged).unwrap();
        let mut later = Person::at(LAPTOP_AT_200);
        later.drop_file(&file);
        later.wait("the project", |p| p.shows_video());
        let before = later.session().project().clone();
        assert!(!later.session().object().marks.is_empty());
        assert!(tips(&later, FIRST).is_empty());
        later.click("Tools");
        later.type_text("force diagram");
        assert!(later.sees(why), "{why}");
        let button = later.window.get_by_label("Force diagram");
        assert!(button.accesskit_node().is_disabled());
        later.press(Key::Enter);
        assert_eq!(later.session().in_hand(), None);
        assert_eq!(later.session().project(), &before);
    }
}

/// The words of this tool take Enter away from no other.
#[test]
fn searches_for_other_tools_lead_to_them_still() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    for (search, key) in [
        ("weight", "forces"),
        ("force", "forces"),
        ("free body diagram", "forces"),
        ("resultant", "forces"),
        ("arrows", "arrows"),
        ("vector", "arrows"),
        ("newton", "arrows"),
        ("circle", "circle"),
        ("energy", "energy"),
        ("gravity", "guide"),
        ("free fall", "guide"),
        ("spring", "guide"),
        ("air resistance", "predict"),
        ("drag", "predict"),
        ("formula", "column"),
        ("add", "column"),
        ("direction", "protractor"),
        ("size", "tape"),
        ("ruler", "tape"),
        ("video", "film"),
        ("points", "gaps"),
        ("mean", "repeats"),
        ("action camera", "camera"),
    ] {
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text(search);
        person.press(Key::Enter);
        assert_eq!(person.session().in_hand(), Some(key), "{search}");
        person.press(Key::Escape);
    }
}

/// With other units and a comma, chosen for the project and by the person.
#[test]
fn it_follows_the_comma_and_the_unit_of_angles() {
    use tracker_core::notation::{self, Angle, Decimal, Notation, Style, Units};
    use tracker_core::project::UNITS;
    let mut person = begin(LAPTOP);
    draw_two(&mut person);
    notation::set_style(Style::with(Decimal::Comma));
    fill(&mut person, "Size of force 1", "3,5");
    fill(&mut person, "Size of force 2", "12");
    fill(&mut person, "Direction of force 1", "270");
    fill(&mut person, "Direction of force 2", "0");
    assert_eq!(says(&person, "Size of force 1"), "3,5");
    let sums = |person: &Person<'_>| -> Vec<String> {
        let all = person.window.query_all_by(|_| true);
        let all = all.filter_map(|node| node.accesskit_node().value());
        let all = all.filter(|text| text.starts_with("Sum: "));
        // A text can be there twice, as a label and as what is in it.
        let mut all: Vec<_> = all.map(|text| text.replace('\u{a0}', " ")).collect();
        all.dedup();
        all
    };
    assert_eq!(sums(&person), ["Sum: 12,5 N at 343,7°"]);
    let units = Units {
        angle: Some(Angle::Radians),
        ..Units::default()
    };
    let session = &mut person.window.state_mut().desk.session_mut().unwrap();
    session.set_part(UNITS, "units", &units).unwrap();
    person.look();
    assert_eq!(sums(&person), ["Sum: 12,5 N at 5,9987 rad"]);
    notation::set(Notation::default());
}
