//! A person with a graph of any column against any other.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Color32, Key, Modifiers, Pos2, Rect, Role, Shape, Vec2, vec2};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_app::model::Session;
use tracker_core::project::Project;

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const UP: &str = "Column up the side";
const ALONG: &str = "Column along the bottom";
const LINE: &str = "Line of best fit";

/// Find it by another word than its name.
fn open_graph(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("trajectory");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("any_graph"));
}

/// The graph's name for a screen reader, and where it is.
fn graph(person: &Person<'_>) -> (String, Rect) {
    let is_graph = |node: &AccessKitNode<'_>| {
        node.role() == Role::Canvas && node.label().is_some_and(|name| name.contains(" against "))
    };
    let graph = person.window.get_by(is_graph);
    (graph.accesskit_node().label().unwrap(), graph.rect())
}

/// The shapes inside the graph whose middle this finds, in the order they are drawn.
fn middles(person: &Person<'_>, middle: impl Fn(&Shape) -> Option<Pos2>) -> Vec<Pos2> {
    let (_, graph) = graph(person);
    let shapes = person.window.output().shapes.iter();
    let middles = shapes.filter_map(|clipped| middle(&clipped.shape));
    middles.filter(|at| graph.contains(*at)).collect()
}

/// Points to check, which are empty triangles as on the main graph. In the sample all are but
/// the one that was clicked.
fn triangles(person: &Person<'_>) -> Vec<Pos2> {
    middles(person, |shape| match shape {
        Shape::Path(path)
            if path.closed && path.points.len() == 3 && path.fill == Color32::TRANSPARENT =>
        {
            let points = path.points.iter();
            let sum = points.fold(Vec2::ZERO, |sum, at| sum + at.to_vec2());
            Some((sum / 3.0).to_pos2())
        }
        _ => None,
    })
}

/// The ring round the point of the current frame.
fn ring(person: &Person<'_>) -> Pos2 {
    let rings = middles(person, |shape| match shape {
        Shape::Circle(circle) => (circle.radius == 6.0).then_some(circle.center),
        _ => None,
    });
    assert_eq!(rings.len(), 1);
    rings[0]
}

fn choose(person: &mut Person<'_>, side: &str, column: &str) {
    person.click(side);
    person.click(column);
}

fn saved(session: &Session) -> String {
    let part = session.project().tools.get("any_graph");
    part.map(|part| part.to_string()).unwrap_or_default()
}

#[test]
fn a_click_on_the_path_goes_to_that_frame_and_the_main_graph_stays_as_it_is() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        let (kind, way) = (person.session().kind(), person.session().way());
        let project = person.session().project().clone();
        open_graph(&mut person);
        let (name, rect) = graph(&person);
        let points = person.session().analysis().rows.len();
        assert!(name.starts_with("Position up, y (m) against Position across, x (m)"));
        assert!(name.contains(&format!("{points} points")), "{name}");
        assert!(rect.height() >= 60.0, "{rect:?} at {size}");
        let to_check = person.session().to_check().len();
        assert!(name.ends_with(&format!(", {to_check} to check")), "{name}");
        let dots = triangles(&person);
        assert_eq!((dots.len(), to_check), (points - 1, points - 1));
        let start = ring(&person);
        // The path is a throw to one side, so no two points are at one place.
        let to = dots[points - 4];
        person.click_at(to);
        let frame = person.session().frame();
        assert_eq!(frame, person.session().analysis().rows[points - 3].frame);
        assert!(ring(&person).distance(to) < 1.0);
        assert!(ring(&person).distance(start) > 20.0);
        // Far from any point nothing happens.
        person.click_at(rect.left_top() + vec2(4.0, 4.0));
        assert_eq!(person.session().frame(), frame);

        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        assert_eq!(
            (person.session().kind(), person.session().way()),
            (kind, way)
        );
        assert_eq!(
            person.session().project(),
            &project,
            "only looking saves nothing"
        );
        person.find("What to draw");
    }
}

#[test]
fn axes_and_the_line_are_kept_with_the_project_and_undone() {
    let folder = std::env::temp_dir().join(format!("tracker-any-graph-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open_graph(&mut person);
    choose(&mut person, UP, "Velocity along y");
    choose(&mut person, ALONG, "Time");
    assert!(
        graph(&person)
            .0
            .starts_with("Velocity up, vy (m s⁻¹) against Time (s)")
    );
    assert!(!person.sees("Gradient"));
    person.click(LINE);
    assert!(
        person.sees("Gradient:\u{a0}−9."),
        "it falls as everything does"
    );

    let project = person.session().project().clone();
    let desk = &mut person.window.state_mut().desk;
    desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    assert_eq!(Project::open(&file).unwrap(), project);
    if let Ok(copy) = std::env::var("KEEP_A_COPY") {
        std::fs::copy(&file, copy).unwrap();
    }

    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(!person.sees("Gradient"));
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(graph(&person).0.contains("against Position across"));
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(saved(person.session()), "");
    assert!(graph(&person).0.starts_with("Position up"));
    for _ in 0..3 {
        person.press_with(Modifiers::COMMAND, Key::Y);
    }
    assert_eq!(person.session().project(), &project);
    drop(person);

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    open_graph(&mut person);
    assert!(graph(&person).0.starts_with("Velocity up"));
    assert!(person.sees("Gradient:\u{a0}−9."));
    drop(person);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// No mouse at all.
#[test]
fn it_can_be_used_with_the_keyboard() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("any graph");
        person.press(Key::Enter);
        // The keys of the clip work here too.
        person.press(Key::Home);
        person.press(Key::ArrowRight);
        assert_eq!(person.session().frame(), 1);
        person.tab_to(UP);
        person.press(Key::Enter);
        person.tab_to("Speed");
        person.press(Key::Enter);
        assert!(graph(&person).0.starts_with("Speed (m s⁻¹)"), "at {size}");
        person.tab_to(LINE);
        person.press(Key::Space);
        assert!(saved(person.session()).contains("\"line\":true"));
        person.tab_to("Speed (m");
        person.press(Key::ArrowRight);
        assert_eq!(person.session().frame(), 2);
        person.press(Key::ArrowLeft);
        assert_eq!(person.session().frame(), 1);
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
    }
}

#[test]
fn everything_is_inside_the_window_at_every_size() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        open_graph(&mut person);
        person.click(LINE);
        for name in [UP, ALONG, LINE] {
            person.find(name);
        }
        let (_, graph) = graph(&person);
        let play = person.window.get_by_label("Play").rect();
        assert!(graph.bottom() <= play.top(), "{graph:?} at {size}");
        assert!(
            graph.right() <= size.x && graph.width() >= 80.0,
            "{graph:?}"
        );
        let gradient = person.window.get_by_label_contains("Gradient:").rect();
        assert!(gradient.bottom() <= play.top(), "{gradient:?} at {size}");
        assert!(person.window.ctx.content_rect().contains_rect(gradient));
    }
}

/// Anything that goes with time squared is a straight line against it.
#[test]
fn a_calculated_column_can_be_along_an_axis() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("formula");
    person.press(Key::Enter);
    for text in ["Fallen", "m", "y-vy*t"] {
        person.type_text(text);
        person.press(if text == "y-vy*t" {
            Key::Enter
        } else {
            Key::Tab
        });
    }
    person.press(Key::Escape);
    open_graph(&mut person);
    person.click(UP);
    // It is the last of the list, which moves along with the keyboard.
    person.tab_to("Fallen");
    person.press(Key::Enter);
    choose(&mut person, ALONG, "Velocity along y");
    let (name, _) = graph(&person);
    assert!(name.starts_with("Fallen (m) against Velocity up"), "{name}");
    person.click(LINE);
    // The errors of a calculated column may be all in common, and that is not left out.
    assert!(person.sees("Gradient:"));

    person.press_with(Modifiers::COMMAND, Key::Z);
    person.press_with(Modifiers::COMMAND, Key::Z);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(graph(&person).0.starts_with("Position up"));
}

/// Anybody may have changed the file.
#[test]
fn a_damaged_choice_is_told_and_the_rest_still_works() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open_graph(&mut person);
    choose(&mut person, UP, "Speed");
    person.click(LINE);
    person.session().project().save(&file).unwrap();
    let sound = std::fs::read_to_string(&file).unwrap();
    let open = |text: &str| {
        std::fs::write(&file, text).unwrap();
        let mut later = Person::at(LAPTOP_AT_200);
        later.drop_file(&file);
        later.wait("the project", |p| p.shows_video());
        later
    };

    let place = sound.find("\"any_graph\"").unwrap();
    let changed = |from: &str, to: &str| {
        assert!(sound[place..].contains(from), "{from}");
        format!(
            "{}{}",
            &sound[..place],
            sound[place..].replacen(from, to, 1)
        )
    };
    for damaged in [
        changed("true", "1e17"),
        changed("true", "-1"),
        changed("true", "\"yes\""),
        changed("\"line\"", "\"lines\""),
        changed("\"Speed\"", "[1.5]"),
    ] {
        let mut later = open(&damaged);
        let before = later.session().project().clone();
        later.click("Tools");
        later.type_text("trajectory");
        let button = later.window.get_by_label("Any graph");
        assert!(button.accesskit_node().is_disabled());
        later.press(Key::Enter);
        assert_eq!(later.session().in_hand(), None);
        assert_eq!(later.session().project(), &before, "nothing is thrown away");
    }

    let long = format!("\"{}\"", "Nothing ".repeat(20));
    for name in ["\"No such column\"", "\"\"", long.as_str()] {
        let mut later = open(&changed("\"Speed\"", name));
        open_graph(&mut later);
        assert!(later.sees("There is no column called"));
        choose(&mut later, UP, "Speed");
        assert!(graph(&later).0.starts_with("Speed"));
        assert!(later.sees("Gradient:"));
    }
}
