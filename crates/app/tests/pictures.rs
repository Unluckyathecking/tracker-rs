//! A person saving and copying the graph for a report.

mod balls;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Event, Key, Modifiers, OutputCommand, PointerButton, Pos2, Role, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::Path;
use tempfile::tempdir;
use tracker_app::model::{Kind, Request, Way};
use tracker_core::export::PICTURES;
use tracker_core::geom::Point;

const SIGN: &str = "Save or copy the graph";
const MENU: &str = "Save graph as picture";
const FRAMES: usize = 40;

fn draw(person: &mut Person<'_>, kind: Kind, way: Way) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().draw(kind, way);
    person.look();
}

/// Save as an SVG drawing, and read it once all of it is there.
fn saved(person: &mut Person<'_>, folder: &Path, name: &str) -> String {
    person.click(SIGN);
    person.click("SVG drawing…");
    let question = person.question();
    let file = folder.join(name);
    person.answer(question, &file);
    person.wait("the picture", |_| file.is_file());
    std::fs::read_to_string(file).unwrap()
}

/// All the words in it, in their order.
fn words(svg: &str) -> String {
    let lines = svg.lines().filter(|line| line.contains("</text>"));
    let inside = lines.filter_map(|line| line.split_once('>')?.1.strip_suffix("</text>"));
    inside.collect::<Vec<_>>().join("\n")
}

#[test]
fn every_kind_of_picture_is_near_the_graph_and_in_the_menu() {
    let folder = tempdir().unwrap();
    for size in [LAPTOP_AT_200, LAPTOP, SMALLEST] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        for (place, from) in [("sign", &[SIGN][..]), ("menu", &["Menu", MENU])] {
            for format in PICTURES {
                for name in from {
                    person.click(name);
                }
                person.click(&format!("{}…", format.name));
                let question = person.question();
                let asked = match question.request {
                    Request::AskWhereToPutPicture(asked, _) => Some(asked),
                    _ => None,
                };
                assert_eq!(asked, Some(format));
                let file = format!("{place}-{}.{}", size.x, format.ending);
                person.answer(question, &folder.path().join(&file));
                let notice = format!("Saved {file}");
                person.wait("the picture", |person| {
                    person.window.state().desk.notice.as_ref() == Some(&notice)
                });
                let made = std::fs::read(folder.path().join(file)).unwrap();
                let starts = ["<svg", "\u{89}PNG"].iter().any(|start| match *start {
                    "<svg" => made.starts_with(b"<svg"),
                    _ => made.starts_with(b"\x89PNG"),
                });
                assert!(starts, "{} at {size}", format.name);
            }
        }
    }
}

#[test]
fn there_is_no_picture_without_a_graph() {
    let mut person = Person::at(LAPTOP);
    person::sample::open_sample(&mut person);
    person.click("Menu");
    let line = person.window.get_by_label_contains(MENU);
    assert!(line.accesskit_node().is_disabled());
}

/// A click in the steps in which the window hears of it.
fn press(at: Pos2) -> [Event; 3] {
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    [Event::PointerMoved(at), button(true), button(false)]
}

#[test]
fn a_copied_graph_is_a_picture_on_white() {
    for size in [LAPTOP, SMALLEST] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click(SIGN);
        let copy = person.find("Copy graph");
        let mut copied = None;
        for event in press(copy) {
            person.window.input_mut().events.push(event);
            person.window.step();
            let commands = &person.window.output().platform_output.commands;
            copied = copied.or_else(|| {
                commands.iter().find_map(|command| match command {
                    OutputCommand::CopyImage(image) => Some(image.clone()),
                    _ => None,
                })
            });
        }
        let image = copied.expect("it is copied");
        assert!(image.width() >= 1000 && image.height() >= 1000);
        assert_eq!(image.pixels()[0].to_array(), [255; 4]);
        assert!(image.pixels().iter().any(|pixel| pixel.r() < 50));
        assert_eq!(
            person.window.state().desk.notice.as_deref(),
            Some("Copied the graph")
        );
    }
}

#[test]
fn the_picture_shows_the_curve_and_numbers_on_the_screen() {
    let folder = tempdir().unwrap();
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let plain = words(&saved(&mut person, folder.path(), "plain.svg"));
    assert!(plain.contains("Position up, y (m)") && plain.contains("Time (s)"));
    assert!(!plain.contains("Best fit"), "{plain}");
    person.click("Parabola");
    let y = words(&saved(&mut person, folder.path(), "y.svg"));
    assert!(y.contains("Best fit: y = y₀ + v₀ t + a t² / 2"), "{y}");
    assert!(y.contains("a = (−9.8"), "{y}");
    assert!(y.contains("Error bars and ± allow for"), "{y}");
    draw(&mut person, Kind::Velocity, Way::Up);
    let vy = words(&saved(&mut person, folder.path(), "vy.svg"));
    assert!(vy.contains("Velocity up, vy (m s⁻¹)"), "{vy}");
    assert!(vy.contains("Slope of the curve"), "{vy}");
    // A speed has none, as on the screen.
    draw(&mut person, Kind::Velocity, Way::Overall);
    let speed = words(&saved(&mut person, folder.path(), "speed.svg"));
    assert!(!speed.contains("curve fitted to"), "{speed}");
}

/// A place on the graph, by how far along it is.
fn along(person: &Person<'_>, part: f32) -> Pos2 {
    let is_graph = |label: String| label.starts_with("Graph of");
    let graph = person
        .window
        .get_by(|node| node.label().is_some_and(is_graph));
    let graph = graph.rect();
    graph.left_center().lerp(graph.right_center(), part)
}

#[test]
fn a_part_that_is_read_is_shaded_with_its_numbers() {
    let folder = tempdir().unwrap();
    for (tool, search, number) in [
        ("Gradient and area", "gradient", "Area = "),
        ("Statistics", "statistics", "Mean = "),
    ] {
        for size in [LAPTOP_AT_200, LAPTOP] {
            let mut person = Person::at(size);
            graph_the_sample(&mut person);
            person.click("Parabola");
            draw(&mut person, Kind::Velocity, Way::Up);
            person.click("Tools");
            person.type_text(search);
            person.click(tool);
            person.drag(along(&person, 0.3), along(&person, 0.7));
            let svg = saved(
                &mut person,
                folder.path(),
                &format!("{search}-{}.svg", size.x),
            );
            let told = words(&svg);
            assert!(told.contains(number), "{told}");
            // These are not the numbers of the curve, which is put away.
            assert!(!told.contains("curve fitted"), "{told}");
            person.press(Key::Escape);
            let after = saved(
                &mut person,
                folder.path(),
                &format!("{search}-{}b.svg", size.x),
            );
            assert!(!words(&after).contains(number));
            assert!(words(&after).contains("curve fitted"));
        }
    }
}

/// They roll towards each other, one above the other.
fn places(t: f64) -> [Point; 2] {
    [
        Point::new(120.0 + 330.0 * t, 200.0),
        Point::new(500.0 - 210.0 * t, 330.0),
    ]
}

#[test]
fn both_objects_are_in_the_picture_unless_one_is_hidden() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP);
    person.drop_file(&clip);
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(Point::new(100.0, 420.0), Point::new(400.0, 420.0));
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(places(0.0)[0]);
    person.wait("tracking to end", |p| p.is_tracked());
    person.click("Add another object");
    person.click_the_circle_at(places(0.0)[1]);
    person.wait("tracking to end", |p| p.is_tracked());
    let both = words(&saved(&mut person, folder.path(), "both.svg"));
    assert!(both.starts_with("Object A\nObject B"), "{both}");
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().hide_object(0, true);
    person.look();
    let one = words(&saved(&mut person, folder.path(), "one.svg"));
    assert!(one.starts_with("Object B"), "{one}");
}

/// Whoever sees a graph and saves it wants that one.
#[test]
fn a_change_before_the_name_is_chosen_does_not_change_the_picture() {
    let folder = tempdir().unwrap();
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click(SIGN);
    person.click("SVG drawing…");
    let question = person.question();
    draw(&mut person, Kind::Velocity, Way::Up);
    person.press_with(Modifiers::COMMAND, Key::Z);
    let file = folder.path().join("a.svg");
    person.answer(question, &file);
    person.wait("the picture", |_| file.is_file());
    let svg = std::fs::read_to_string(file).unwrap();
    assert!(svg.contains("Position up, y (m)"));
}

#[test]
fn a_file_with_that_name_is_not_replaced_unasked() {
    let folder = tempdir().unwrap();
    std::fs::write(folder.path().join("mine.png"), "mine").unwrap();
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click(SIGN);
    person.click("PNG picture…");
    let question = person.question();
    // Without its ending, as some dialogs hand it over, so nobody has asked.
    person.answer(question, &folder.path().join("mine"));
    assert!(person.sees("already a file called mine.png"));
    drop(person);
    let kept = std::fs::read_to_string(folder.path().join("mine.png")).unwrap();
    assert_eq!(kept, "mine");
}

/// The sign may not push the quantity or the number beside the graph out of the window.
#[test]
fn the_sign_leaves_room_for_the_rest() {
    for size in [SMALLEST, Vec2::new(600.0, 400.0), LAPTOP_AT_200] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        for name in ["What to draw", "Direction", SIGN] {
            person.find(name);
        }
        if size == LAPTOP_AT_200 {
            assert!(person.sees(" ± "));
        }
        let height = person.graph_height();
        assert!(height > 70.0, "{height} at {size}");
    }
}

/// How the lines of a drawing are drawn: their colours, and how they are broken.
fn lines(svg: &str) -> Vec<(String, bool)> {
    let lines = svg.lines().filter(|line| line.starts_with("<polyline"));
    let colour = |line: &str| {
        line.split("stroke=\"")
            .nth(1)?
            .split('"')
            .next()
            .map(String::from)
    };
    let lines = lines.map(|line| (colour(line).unwrap(), line.contains("stroke-dasharray")));
    lines.collect()
}

#[test]
fn a_model_on_the_graph_is_a_dashed_line_in_the_picture() {
    const NAME: &str = "Model (not fitted)";
    let folder = tempdir().unwrap();
    for size in [SMALLEST, LAPTOP] {
        let mut person = Person::at(size);
        let save = |person: &mut Person<'_>, name: &str| {
            saved(person, folder.path(), &format!("{name}-{}.svg", size.x))
        };
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Position, Way::Up);
        person.click("Parabola");
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("predict");
        person.press(Key::Enter);
        assert!(!save(&mut person, "none").contains(NAME));
        person.click("Constant speed");
        // The curve is put away while the tool has the graph.
        let svg = save(&mut person, "tool");
        assert!(words(&svg).contains(NAME) && !words(&svg).contains("Best fit"));
        let [(ink, true)] = &lines(&svg)[..] else {
            panic!("{:?}", lines(&svg));
        };
        // It stays with the curve when the tool is put away, and does not look like it.
        person.press(Key::Escape);
        let svg = save(&mut person, "both");
        assert!(words(&svg).contains(NAME) && words(&svg).contains("Best fit"));
        let [(curve, false), (model, true)] = &lines(&svg)[..] else {
            panic!("{:?}", lines(&svg));
        };
        assert!(model == ink && curve != ink);
        // It is drawn for what is on the graph now, and goes with an undo.
        draw(&mut person, Kind::Velocity, Way::Up);
        assert!(words(&save(&mut person, "speed")).contains(NAME));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(!save(&mut person, "undone").contains(NAME));
    }
}

/// There is no room for it beside the steps, and nobody could tell that anything happened.
#[test]
fn the_smallest_window_says_for_a_moment_that_the_graph_was_copied() {
    let mut person = Person::at(SMALLEST);
    graph_the_sample(&mut person);
    let copied = |person: &Person<'_>| {
        let all = person.window.query_all_by(|node| {
            node.role() == Role::Label && node.value().is_some_and(|v| v == "Copied the graph")
        });
        all.count()
    };
    person.click("Save or copy the graph");
    person.click("Copy graph");
    assert_eq!(copied(&person), 1);
    person.window.run_steps(20);
    assert_eq!(copied(&person), 0);
}
