//! A person who wants to see velocity and force on the video.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Color32, Key, Modifiers, Pos2, Shape, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::model::Aim;
use tracker_core::demo;
use tracker_core::geom::Point;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

const VELOCITY: Color32 = Color32::from_rgb(0x7C, 0xCB, 0xFF);
const ACCELERATION: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x4D);
const MOMENTUM: Color32 = Color32::from_rgb(0xF5, 0xE6, 0x5C);
const FORCE: Color32 = Color32::from_rgb(0xF2, 0x9A, 0xD0);

/// Pixels of the clip to the metre.
const PER_METRE: f64 = 260.0;

fn take_arrows(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("vector");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("arrows"));
}

/// With the sample graphed, in this frame.
fn begin(size: Vec2, frame: usize) -> Person<'static> {
    let mut person = Person::at(size);
    graph_the_sample(&mut person);
    take_arrows(&mut person);
    go_to_frame(&mut person, frame);
    person
}

fn go_to_frame(person: &mut Person<'_>, frame: usize) {
    person.press_with(Modifiers::NONE, Key::Home);
    person.wait("the first frame", |p| p.session().frame() == 0);
    for _ in 0..frame {
        person.press(Key::ArrowRight);
    }
    assert_eq!(person.session().frame(), frame);
    person.wait("the picture", |p| p.shows_video());
}

/// Scroll to a control and click it.
fn click(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).scroll_to_me();
    person.look();
    person.look();
    person.click(name);
}

/// Type into the box with this name, in place of what it says.
fn fill(person: &mut Person<'_>, name: &str, text: &str) {
    click(person, name);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text(text);
    person.press(Key::Enter);
}

/// The tips of the arrows of this colour, which are the first corners of their heads. Those
/// of the panel are not among them.
fn tips(person: &Person<'_>, colour: Color32) -> Vec<Pos2> {
    let low = person.on_screen(Point::new(0.0, 0.0));
    let clip = &person.session().clip;
    let high = person.on_screen(Point::new(clip.width as f64, clip.height as f64));
    let mut tips = Vec::new();
    let mut look = |shape: &Shape| {
        if let Shape::Path(path) = shape
            && path.fill == colour
            && path.points.len() == 3
            && path.points[0].x < high.x
            && path.points[0].x > low.x
        {
            tips.push(path.points[0]);
        }
    };
    for clipped in &person.window.output().shapes {
        if let Shape::Vec(all) = &clipped.shape {
            all.iter().for_each(&mut look);
        }
        look(&clipped.shape);
    }
    tips
}

/// How fast the ball of the sample really is, with y up.
fn speed(frame: usize) -> Point {
    let step = 1e-4;
    let t = demo::time(frame);
    (demo::place(t + step) - demo::place(t - step)) * (0.5 / step)
}

/// Where the arrow has to end if a unit is drawn this long, in metres.
fn end(frame: usize, vector: Point, length: f64) -> Point {
    let by = vector * (length * PER_METRE);
    demo::pixel(demo::time(frame)) + Point::new(by.x, -by.y)
}

fn is_near(person: &Person<'_>, tips: &[Pos2], end: Point, off: f32) {
    let end = person.on_screen(end);
    assert_eq!(tips.len(), 1, "{tips:?}");
    assert!(tips[0].distance(end) < off, "{tips:?} is not {end:?}");
}

/// Scroll to the words of this kind of arrow, as no others can be read.
fn show(person: &mut Person<'_>, kind: &str) {
    let name = format!("Longer {kind} arrow");
    person.window.get_by_label(&name).scroll_to_me();
    person.look();
    person.look();
}

/// The length that stands for 1, as the panel says it.
fn drawn_as(person: &mut Person<'_>, kind: &str) -> f64 {
    show(person, kind);
    let unit = match kind {
        "velocity" => "m s⁻¹",
        "acceleration" => "m s⁻²",
        "momentum" => "kg m s⁻¹",
        _ => "N",
    };
    let lengths = [
        ("5 cm", 0.05),
        ("0.02 m", 0.02),
        ("0.05 m", 0.05),
        ("0.1 m", 0.1),
        ("0.2 m", 0.2),
        ("0.5 m", 0.5),
        ("1 m", 1.0),
        ("2 m", 2.0),
    ];
    let says = |text: &str| format!("Drawn {text} long for 1 {unit}.").replace(' ', "\u{a0}");
    let tied = |text: &str| {
        says(text)
            .replace("Drawn\u{a0}", "Drawn ")
            .replace("\u{a0}long\u{a0}for\u{a0}", " long for ")
    };
    let found = lengths.iter().find(|(text, _)| person.sees(&tied(text)));
    found.unwrap_or_else(|| panic!("no length for {unit}")).1
}

#[test]
fn the_arrows_are_right_and_are_undone_and_left() {
    for size in SIZES {
        let mut person = begin(size, 20);
        // It shows something before anything is chosen.
        assert!(person.sees("v\u{a0}="), "at {size}");
        let length = drawn_as(&mut person, "velocity");
        let there = tips(&person, VELOCITY);
        is_near(&person, &there, end(20, speed(20), length), 4.0);
        assert!(tips(&person, ACCELERATION).is_empty());

        let before = person.session().project().clone();
        click(&mut person, "Acceleration arrow");
        let length = drawn_as(&mut person, "acceleration");
        let there = tips(&person, ACCELERATION);
        let fall = Point::new(0.0, -demo::G);
        is_near(&person, &there, end(20, fall, length), 6.0);
        assert!(person.sees("direction 2"), "at {size}");

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project(), &before);
        assert!(tips(&person, ACCELERATION).is_empty());
        assert_eq!(person.session().aim(), Aim::InHand);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(tips(&person, ACCELERATION).len(), 1);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert!(
            tips(&person, VELOCITY).is_empty(),
            "nobody asked to keep them"
        );
    }
}

#[test]
fn a_mass_gives_momentum_and_net_force() {
    for size in SIZES {
        let mut person = begin(size, 20);
        let box_of = |p: &Person<'_>, name: &str| {
            let node = p.window.get_by_label(name);
            node.accesskit_node().is_disabled()
        };
        assert!(box_of(&person, "Momentum arrow") && box_of(&person, "Net force arrow"));
        fill(&mut person, "Mass", "58 lb");
        assert!(person.sees("Type a mass above zero"), "at {size}");
        assert!(box_of(&person, "Momentum arrow"));
        fill(&mut person, "Mass", "200 g");
        assert!(!person.sees("Type a mass above zero"));
        fill(&mut person, "± on this mass", "10 g");
        click(&mut person, "Momentum arrow");
        click(&mut person, "Net force arrow");
        let length = drawn_as(&mut person, "momentum");
        let there = tips(&person, MOMENTUM);
        // It lies beside that of the velocity, and not on it.
        is_near(&person, &there, end(20, speed(20) * 0.2, length), 15.0);
        let length = drawn_as(&mut person, "net force");
        let weight = Point::new(0.0, -demo::G * 0.2);
        is_near(&person, &tips(&person, FORCE), end(20, weight, length), 6.0);
        // Without a mass there is none again.
        person.press(Key::Escape);
        take_arrows(&mut person);
        click(&mut person, "Mass");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.press(Key::Delete);
        person.press(Key::Enter);
        assert!(tips(&person, FORCE).is_empty());
    }
}

#[test]
fn the_student_sets_how_long_they_are() {
    for size in SIZES {
        let mut person = begin(size, 20);
        let usual = drawn_as(&mut person, "velocity");
        click(&mut person, "Shorter velocity arrow");
        let shorter = drawn_as(&mut person, "velocity");
        assert!(shorter < usual);
        let there = tips(&person, VELOCITY);
        is_near(&person, &there, end(20, speed(20), shorter), 4.0);
        click(&mut person, "Longer velocity arrow");
        assert_eq!(drawn_as(&mut person, "velocity"), usual);
        for _ in 0..6 {
            click(&mut person, "Longer velocity arrow");
        }
        assert!(person.sees("goes out of the picture"));
        click(&mut person, "Reset how long arrows are");
        assert_eq!(drawn_as(&mut person, "velocity"), usual);
        assert!(
            person
                .window
                .query_by_label("Reset how long arrows are")
                .is_none()
        );
    }
}

#[test]
fn every_frame_so_far_has_its_arrows_and_they_can_stay() {
    for size in SIZES {
        let mut person = begin(size, 20);
        click(&mut person, "Arrows of every frame so far");
        let fainter = VELOCITY.gamma_multiply(0.8);
        assert_eq!(tips(&person, VELOCITY).len(), 1);
        assert_eq!(tips(&person, fainter).len(), 20);
        // None of what is still to come.
        go_to_frame(&mut person, 5);
        assert_eq!(tips(&person, fainter).len(), 5);
        click(&mut person, "Keep them on the video");
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        assert_eq!(tips(&person, VELOCITY).len(), 1, "at {size}");
        assert_eq!(tips(&person, fainter).len(), 5);
        // They go along with the video.
        person.press(Key::ArrowRight);
        person.wait("the next picture", |p| tips(p, fainter).len() == 6);
        // Keeping them was the last change.
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(tips(&person, VELOCITY).is_empty());
    }
}

/// No mouse at all.
#[test]
fn it_can_be_used_with_the_keyboard() {
    for size in SIZES {
        let mut person = begin(size, 20);
        person.tab_to("Acceleration arrow");
        person.press(Key::Space);
        assert_eq!(tips(&person, ACCELERATION).len(), 1, "at {size}");
        let usual = drawn_as(&mut person, "acceleration");
        person.tab_to("Shorter acceleration arrow");
        person.press(Key::Space);
        assert!(drawn_as(&mut person, "acceleration") < usual);
        person.tab_to("Mass");
        person.type_text("0.2");
        person.tab_to("Net force arrow");
        person.press(Key::Space);
        assert_eq!(tips(&person, FORCE).len(), 1);
        person.tab_to("Keep them on the video");
        person.press(Key::Space);
        // Escape leaves the tool, and keeps what was typed.
        person.tab_to("± on this mass");
        person.type_text("50 g");
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        assert_eq!(tips(&person, FORCE).len(), 1);
        let part = person.session().project().tools["arrows"].to_string();
        assert!(part.contains("\"half\":0.05"), "{part}");
    }
}

#[test]
fn it_is_saved_and_opened_again() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = begin(LAPTOP, 20);
    click(&mut person, "Acceleration arrow");
    click(&mut person, "Longer acceleration arrow");
    fill(&mut person, "Mass", "200 g");
    click(&mut person, "Net force arrow");
    click(&mut person, "Arrows of every frame so far");
    click(&mut person, "Keep them on the video");
    let project = person.session().project().clone();
    project.save(&file).unwrap();
    let saved = tracker_core::project::Project::open(&file).unwrap();
    assert_eq!(saved, project);

    let mut later = Person::at(LAPTOP_AT_200);
    later.drop_file(&file);
    later.wait("the project", |p| p.shows_video());
    take_arrows(&mut later);
    go_to_frame(&mut later, 20);
    assert_eq!(later.session().project(), &project);
    assert_eq!(tips(&later, FORCE).len(), 1);
    let fainter = ACCELERATION.gamma_multiply(0.8);
    assert_eq!(tips(&later, fainter).len(), 20);
}

/// Anybody may have changed the file.
#[test]
fn a_damaged_part_is_refused_and_the_rest_still_works() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = begin(LAPTOP, 20);
    fill(&mut person, "Mass", "0.2");
    click(&mut person, "Longer velocity arrow");
    click(&mut person, "Keep them on the video");
    person.session().project().save(&file).unwrap();
    let sound = std::fs::read_to_string(&file).unwrap();

    let changed = |name: &str, number: &str| {
        let at = sound.rfind(&format!("\"{name}\":")).expect(name);
        let from = at + sound[at..].find(':').unwrap() + 1;
        let to = from + sound[from..].find([',', '}', '\n']).unwrap();
        format!("{} {number}{}", &sound[..from], &sound[to..])
    };
    const SENSE: &str = "The arrows in this project make no sense";
    for (damaged, why) in [
        (changed("kilograms", "-0.2"), SENSE),
        (changed("kilograms", "0"), SENSE),
        (changed("half", "7"), SENSE),
        (changed("length", "0"), SENSE),
        (changed("length", "-1e9"), SENSE),
        (
            sound.replacen("\"every_frame\"", "\"every_time\"", 1),
            "newer version",
        ),
    ] {
        std::fs::write(&file, damaged).unwrap();
        let mut later = Person::at(LAPTOP_AT_200);
        later.drop_file(&file);
        later.wait("the project", |p| p.shows_video());
        let before = later.session().project().clone();
        assert!(!later.session().object().marks.is_empty());
        assert!(tips(&later, VELOCITY).is_empty());
        later.click("Tools");
        later.type_text("arrows");
        assert!(later.sees(why), "{why}");
        let button = later.window.get_by_label("Arrows");
        assert!(button.accesskit_node().is_disabled());
        later.press(Key::Enter);
        assert_eq!(later.session().in_hand(), None);
        assert_eq!(later.session().project(), &before);
    }
}

#[test]
fn without_a_known_length_it_works_in_pixels_and_says_what_is_missing() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take_arrows(&mut person);
    assert!(person.sees("There is no point in this frame"));
    assert!(person.sees("Set a known length first"));
    person.press(Key::Escape);
    // On to the ball without a length.
    person.click("Skip");
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    take_arrows(&mut person);
    go_to_frame(&mut person, 20);
    assert!(person.sees("px\u{a0}s⁻¹"));
    assert_eq!(tips(&person, VELOCITY).len(), 1);
    assert!(person.window.query_by_label("Momentum arrow").is_none());
}

/// The ball at rest, marked by hand and not at the same place each time.
#[test]
fn nothing_points_anywhere_if_its_direction_is_not_known() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.click("Skip");
        mark_by_hand(&mut person);
        take_arrows(&mut person);
        // Each click went on by two frames.
        go_to_frame(&mut person, 4);
        assert!(
            person.sees("too large to tell which way it points"),
            "at {size}"
        );
        assert!(person.sees("The dashed line goes round"));
        assert!(!person.sees(", direction"));
        assert!(tips(&person, VELOCITY).is_empty());
    }
}

fn mark_by_hand(person: &mut Person<'_>) {
    person.click("Mark by hand");
    for (x, y) in [
        (0.0, 0.0),
        (3.0, -2.0),
        (-2.0, 3.0),
        (2.0, 2.0),
        (-3.0, -1.0),
        (0.0, 1.0),
    ] {
        person.click_on_video(Point::new(400.0 + x, 200.0 + y));
        person.wait("the next picture", |p| p.window.state().is_up_to_date());
    }
}

/// A lighter mass is below the ± of the old one until the new ± is typed as well.
#[test]
fn a_mass_below_the_old_uncertainty_is_taken_with_the_new_one() {
    for last in [Key::Enter, Key::Tab, Key::Escape] {
        let mut person = begin(LAPTOP, 20);
        fill(&mut person, "Mass", "1");
        fill(&mut person, "± on this mass", "0.1");
        fill(&mut person, "Mass", "0.05");
        assert!(person.sees("which is not smaller than that"));
        click(&mut person, "± on this mass");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("0.001");
        person.press(last);
        let part = person.session().project().tools["arrows"].to_string();
        assert!(part.contains("\"kilograms\":0.05"), "{last:?}: {part}");
        assert!(part.contains("\"half\":0.001"), "{last:?}: {part}");
    }
}

#[test]
fn arrows_that_stay_do_not_cover_what_has_to_be_clicked() {
    for size in SIZES {
        let mut person = begin(size, 20);
        click(&mut person, "Keep them on the video");
        person.press(Key::Escape);
        assert_eq!(tips(&person, VELOCITY).len(), 1, "at {size}");
        person.click("Move point");
        assert!(matches!(person.session().aim(), Aim::Object(_)));
        assert!(tips(&person, VELOCITY).is_empty(), "at {size}");
        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert_eq!(tips(&person, VELOCITY).len(), 1, "at {size}");
    }
}
