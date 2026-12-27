//! A person who types an equation and fits it to the graph.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Pos2, Role, Shape, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use serde::Deserialize;
use std::path::Path;
use std::time::{Duration, Instant};
use tracker_app::model::{Aim, Kind, Unit, Way};
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{Axis, FitChoice, Project};

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const FALL: &str = "h + u*t - g*t^2/2";

#[derive(Deserialize, Debug, Clone, PartialEq, Default)]
struct Saved {
    all: Vec<Curve>,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
struct Curve {
    of: String,
    equation: String,
    constants: Vec<Constant>,
    part: Option<Part>,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
struct Constant {
    name: String,
    value: f64,
    is_held: bool,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
struct Part {
    first: usize,
    last: usize,
}

fn saved(person: &Person<'_>) -> Vec<Curve> {
    person.session().part::<Saved>("own_curve").unwrap().all
}

fn take_tool(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("own curve");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("own_curve"));
}

fn draw(person: &mut Person<'_>, kind: Kind, way: Way) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().draw(kind, way);
    person.look();
}

fn labels(person: &Person<'_>) -> Vec<String> {
    let labels = person.window.query_all_by_role(Role::Label);
    let texts = labels.filter_map(|node| node.value());
    texts.map(|text| text.replace('\u{a0}', " ")).collect()
}

/// Whether a label says this, in sight or not.
fn says(person: &Person<'_>, words: &str) -> bool {
    labels(person).iter().any(|text| text.contains(words))
}

/// Type into the box with this label, with keys alone.
fn write(person: &mut Person<'_>, label: &str, text: &str) {
    person.tab_to(label);
    person.press_with(Modifiers::COMMAND, Key::A);
    match text {
        "" => person.press(Key::Delete),
        text => person.type_text(text),
    }
    person.press(Key::Enter);
}

fn wait_for_fit(person: &mut Person<'_>) {
    person.wait("the fit", |p| !p.session().is_working("own_curve"));
    assert!(!says(person, "Fitting the curve"));
}

fn fit(person: &mut Person<'_>, symbol: &str, equation: &str) {
    write(person, &format!("{symbol} ="), equation);
    wait_for_fit(person);
}

/// The number, its ± and its unit, from `g = 9.81 ± 0.01 m s⁻²`.
fn number(person: &Person<'_>, name: &str) -> (f64, f64, String) {
    let start = format!("{name} = ");
    let all = labels(person);
    let text = all.iter().find(|text| text.starts_with(&start));
    let text = text.unwrap_or_else(|| panic!("no {name} in {all:#?}"));
    let plain = text.replace('−', "-");
    let words: Vec<&str> = plain[start.len()..].splitn(4, ' ').collect();
    assert_eq!(words[1], "±", "{text}");
    let unit = words.get(3).copied().unwrap_or_default();
    (
        words[0].parse().unwrap(),
        words[2].parse().unwrap(),
        unit.into(),
    )
}

fn graph(person: &Person<'_>) -> eframe::egui::Rect {
    let is_graph = |label: String| label.starts_with("Graph of");
    let graph = person
        .window
        .get_by(|node| node.label().is_some_and(is_graph));
    graph.rect()
}

fn along(person: &Person<'_>, part: f32) -> Pos2 {
    let graph = graph(person);
    graph.left_center().lerp(graph.right_center(), part)
}

/// How many dashes there are on the graph.
fn dashes(person: &Person<'_>) -> usize {
    let graph = graph(person);
    let shapes = person.window.output().shapes.iter();
    let lines = shapes.filter_map(|shape| match &shape.shape {
        Shape::LineSegment { points, .. } => Some(points),
        _ => None,
    });
    let is_dash = |points: &&[Pos2; 2]| {
        let long = points[0].distance(points[1]);
        graph.contains(points[0]) && graph.contains(points[1]) && long < 12.0
    };
    lines.filter(is_dash).count()
}

fn open(file: &Path) -> Person<'static> {
    let mut person = Person::at(LAPTOP);
    person.drop_file(file);
    person.wait("the project", |p| p.shows_video());
    draw(&mut person, Kind::Position, Way::Up);
    person
}

#[test]
fn an_equation_is_typed_and_its_line_stays() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Position, Way::Up);
        assert_eq!(dashes(&person), 0);
        take_tool(&mut person);
        fit(&mut person, "y", FALL);
        let (g, half, unit) = number(&person, "g");
        assert!((g - 9.81).abs() < half, "{g} ± {half}");
        assert_eq!(unit, "m s⁻²");
        assert_eq!(number(&person, "u").2, "m s⁻¹");
        assert!(says(&person, "Points are typically "));
        assert!(says(&person, "The uncertainty does not cover "));
        let labels = person.window.query_all_by_role(Role::Label);
        for label in labels {
            let right = label.rect().right();
            assert!(right <= size.x, "{:?} to {right} at {size}", label.value());
        }
        // The ready-made curve says the same of the same points.
        let theirs = person.session().analysis().fit(FitChoice {
            axis: Axis::Y,
            model: Model::Parabola,
            between: None,
        });
        let theirs = theirs.unwrap().parameters[2];
        assert!((g + theirs.value).abs() < 0.01, "{g} {theirs:?}");
        assert!((half / (1.96 * theirs.sigma) - 1.0).abs() < 0.1);

        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert!(dashes(&person) > 5, "at {size}");
        assert!(!says(&person, "g = "));
        // It is for this graph only.
        draw(&mut person, Kind::Velocity, Way::Up);
        assert_eq!(dashes(&person), 0);
        draw(&mut person, Kind::Position, Way::Up);
        assert!(dashes(&person) > 5);
    }
}

#[test]
fn what_is_wrong_with_an_equation_is_told_and_where() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    take_tool(&mut person);
    for (equation, why) in [
        ("h + u*(t", "(character 7)"),
        ("h + 3", "does not use t"),
        ("5*t", "Use a letter for each number"),
        ("y = h + u*t", "Type only what comes after the = sign"),
        ("h + u*t²", "Write powers with ^"),
    ] {
        write(&mut person, "y =", "h");
        write(&mut person, "y =", equation);
        assert!(says(&person, why), "{equation}: {:#?}", labels(&person));
        assert!(saved(&person).is_empty(), "{equation}");
    }
    fit(&mut person, "y", FALL);
    // The keyboard is back in the box, at the fault.
    write(&mut person, "y =", "h + u*t² - g*t^2/2");
    assert!(says(
        &person,
        "The last equation that worked is still used."
    ));
    assert_eq!(saved(&person)[0].equation, FALL);
    number(&person, "g");
    person.press(Key::Delete);
    person.press(Key::Enter);
    wait_for_fit(&mut person);
    assert_eq!(saved(&person)[0].equation, "h + u*t - g*t^2/2");
    assert!(!says(&person, "is still used"));

    // Two that do the same.
    fit(&mut person, "y", "h + a*b*t");
    assert!(says(&person, "a and b cannot be told apart"));
    assert_eq!(dashes(&person), 0);
    let ticks = ["Hold h", "Hold a", "Hold b"];
    let ticks = ticks.map(|name| person.window.get_by_label(name).rect());
    assert!(!ticks[0].intersects(ticks[1]) && !ticks[1].intersects(ticks[2]));
    // It is saved all the same, as holding one of them helps.
    write(&mut person, "a:", "2");
    wait_for_fit(&mut person);
    person.click("Hold a");
    wait_for_fit(&mut person);
    assert!(says(&person, "a = 2, held"));
}

#[test]
fn a_number_is_held_or_started_from() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Position, Way::Up);
        take_tool(&mut person);
        fit(&mut person, "y", FALL);
        let (.., free) = number(&person, "u");
        assert_eq!(free, "m s⁻¹");
        let (_, half, _) = number(&person, "u");
        write(&mut person, "g:", "9,81");
        wait_for_fit(&mut person);
        assert_eq!(saved(&person)[0].constants[0].value, 9.81);
        assert!(!saved(&person)[0].constants[0].is_held);
        number(&person, "g");

        person.tab_to("Hold g");
        person.press(Key::Space);
        wait_for_fit(&mut person);
        assert!(
            says(&person, "g = 9.81 m s⁻², held"),
            "{:?}",
            labels(&person)
        );
        let (_, now, _) = number(&person, "u");
        assert!(now < half, "{now} {half}");
        assert!(says(&person, "A number that you hold stays as it is"));

        // What is no number leaves the old one, with a word on it.
        write(&mut person, "g:", "ten");
        assert!(says(&person, "That is not a number."));
        assert_eq!(saved(&person)[0].constants[0].value, 9.81);
        write(&mut person, "g:", "");
        wait_for_fit(&mut person);
        assert!(saved(&person)[0].constants.is_empty());
        number(&person, "g");

        // Without a number in the box it is held where it came out.
        person.tab_to("Hold h");
        person.press(Key::Space);
        wait_for_fit(&mut person);
        let held = &saved(&person)[0].constants[0];
        assert!(held.is_held && held.name == "h");
    }
}

/// Quicker than the fit, and in a window that does not show all of the panel.
#[test]
fn the_keyboard_keeps_its_place_while_a_curve_is_fitted() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Position, Way::Up);
        take_tool(&mut person);
        fit(&mut person, "y", FALL);
        person.tab_to("h:");
        let is_in_sight = |person: &Person<'_>, label: &str| {
            let place = person.window.get_by_label(label).rect();
            assert!(
                place.top() > 0.0 && place.bottom() < size.y,
                "{label} {place} {size}"
            );
        };
        is_in_sight(&person, "Hold h");
        person.type_text("0");
        person.press(Key::Tab);
        person.press(Key::Space);
        wait_for_fit(&mut person);
        let held = &saved(&person)[0].constants[0];
        assert!(held.is_held && held.value == 0.0, "{size}");
        assert!(says(&person, "h = 0 m, held"));
        person.tab_to("Hold g");
        is_in_sight(&person, "Hold g");
    }
}

#[test]
fn only_a_part_is_fitted_in_one_step_to_undo() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Position, Way::Up);
        take_tool(&mut person);
        fit(&mut person, "y", FALL);
        let whole = number(&person, "g");
        person.drag(along(&person, 0.2), along(&person, 0.7));
        wait_for_fit(&mut person);
        let part = saved(&person)[0].part.unwrap();
        assert!(part.first > 0 && part.last > part.first);
        assert!(says(&person, "Fitted to the points from "));
        let less = number(&person, "g");
        // Most of the ± is from the length, which is the same for both.
        assert!(less != whole && less.1 >= whole.1, "{less:?} {whole:?}");

        // With the keys, one point at a time.
        person.tab_to("Start of your curve");
        person.press(Key::ArrowRight);
        assert_eq!(saved(&person)[0].part.unwrap().first, part.first + 1);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(saved(&person)[0].part, Some(part));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(saved(&person)[0].part, None);
        wait_for_fit(&mut person);
        assert_eq!(number(&person, "g"), whole);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(saved(&person).is_empty());
        assert!(!says(&person, "g = "));
    }
}

#[test]
fn a_part_chosen_first_is_kept_for_the_equation() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    take_tool(&mut person);
    person.drag(along(&person, 0.2), along(&person, 0.7));
    assert!(saved(&person).is_empty());
    fit(&mut person, "y", FALL);
    assert!(saved(&person)[0].part.is_some());
    person.window.get_by_label("Use all points").scroll_to_me();
    person.look();
    person.click("Use all points");
    assert_eq!(saved(&person)[0].part, None);
}

#[test]
fn each_graph_has_its_own_equation() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    take_tool(&mut person);
    fit(&mut person, "y", FALL);
    draw(&mut person, Kind::Velocity, Way::Up);
    assert!(says(&person, "Or begin with one of these"));
    fit(&mut person, "vy", "u - g*t");
    let (g, half, unit) = number(&person, "g");
    assert!((g - 9.81).abs() < half, "{g} ± {half}");
    assert_eq!(unit, "m s⁻²");
    assert!(says(&person, "Each ± is rough here"));
    assert!(!says(&person, "uncertainty may be too small"));
    let of: Vec<String> = saved(&person).into_iter().map(|one| one.of).collect();
    assert_eq!(of, ["y", "vy"]);
    draw(&mut person, Kind::Position, Way::Up);
    number(&person, "h");
    person.window.get_by_label("Remove equation").scroll_to_me();
    person.look();
    person.click("Remove equation");
    assert_eq!(saved(&person).len(), 1);
    assert!(says(&person, "Or begin with one of these"));
}

#[test]
fn one_of_the_examples_is_enough() {
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Position, Way::Up);
        take_tool(&mut person);
        person.tab_to("a*t^2 + b*t + c");
        person.press(Key::Enter);
        wait_for_fit(&mut person);
        let (a, half, _) = number(&person, "a");
        assert!((a + 9.81 / 2.0).abs() < half, "{a} ± {half}");
    }
}

/// A line through a throw.
#[test]
fn a_wrong_shape_has_no_uncertainties() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    take_tool(&mut person);
    fit(&mut person, "y", "a + b*t");
    assert!(says(&person, "The curve misses the points by far more"));
    assert!(says(&person, "Other starting values may help too."));
    let all = labels(&person);
    let b = all.iter().find(|text| text.starts_with("b = ")).unwrap();
    assert!(b.ends_with(", uncertainty not known"), "{b}");
}

/// Escape leaves the tool, and what was typed is not lost.
#[test]
fn escape_keeps_what_was_typed() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    take_tool(&mut person);
    person.tab_to("y =");
    person.type_text(FALL);
    for _ in 0..2 {
        person.press(Key::Escape);
    }
    assert_eq!(person.session().aim(), Aim::Nothing);
    assert_eq!(saved(&person)[0].equation, FALL);
    person.wait("the line", |p| dashes(p) > 5);
    // Nothing half done comes back.
    take_tool(&mut person);
    number(&person, "g");
}

/// One bracket missing is not a reason to type all of it again.
#[test]
fn escape_keeps_what_was_refused() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    take_tool(&mut person);
    person.tab_to("y =");
    person.type_text("h + u*(t");
    for _ in 0..2 {
        person.press(Key::Escape);
    }
    assert_eq!(person.session().aim(), Aim::Nothing);
    assert!(saved(&person).is_empty());
    take_tool(&mut person);
    assert!(says(&person, "This bracket is never closed."));
    person.tab_to("y =");
    person.press(Key::End);
    person.type_text(" - t^2)");
    person.press(Key::Enter);
    wait_for_fit(&mut person);
    assert_eq!(saved(&person)[0].equation, "h + u*(t - t^2)");
}

#[test]
fn it_is_saved_and_opened_again() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    assert!(person.session().project().tools.is_empty());
    take_tool(&mut person);
    fit(&mut person, "y", FALL);
    write(&mut person, "g:", "9.7");
    person.click("Hold g");
    person.drag(along(&person, 0.2), along(&person, 0.7));
    wait_for_fit(&mut person);
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let opened = Project::open(&file).unwrap();
    assert_eq!(opened, project);
    assert_eq!(opened.tools.len(), 1);

    // It is all there for somebody who opens it.
    let before = labels(&person);
    let mut person = open(&file);
    take_tool(&mut person);
    wait_for_fit(&mut person);
    let is_number = |text: &&String| text.starts_with("u = ") || text.starts_with("g = ");
    let now = labels(&person);
    let numbers: Vec<_> = now.iter().filter(is_number).collect();
    assert_eq!(numbers.len(), 2);
    assert_eq!(numbers, before.iter().filter(is_number).collect::<Vec<_>>());
}

/// Projects that somebody else made or changed.
struct Files {
    folder: tempfile::TempDir,
    /// Before and after what the tool keeps.
    around: [String; 2],
    object: u32,
}

impl Files {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("sound.motion");
        let mut person = Person::at(LAPTOP);
        graph_the_sample(&mut person);
        draw(&mut person, Kind::Position, Way::Up);
        take_tool(&mut person);
        fit(&mut person, "y", FALL);
        person.session().project().save(&file).unwrap();
        let sound = std::fs::read_to_string(&file).unwrap();
        let name = "\"own_curve\":";
        let start = sound.find(name).unwrap() + name.len();
        let mut deep = 0;
        let end = sound[start..].find(|c| {
            deep += i32::from(c == '{') - i32::from(c == '}');
            deep == 0
        });
        let (before, rest) = sound.split_at(start);
        Self {
            around: [before.into(), rest[end.unwrap() + 1..].into()],
            object: person.session().chosen_object().number,
            folder,
        }
    }

    fn open(&self, kept: &str) -> Person<'static> {
        let file = self.folder.path().join("other.motion");
        let [before, after] = &self.around;
        std::fs::write(&file, format!("{before}{kept}{after}")).unwrap();
        open(&file)
    }

    fn entry(&self, equation: &str, constants: &[String], part: &str) -> String {
        format!(
            r#"{{"object":{},"of":"y","equation":"{equation}","constants":[{}],"lengths_in":"m","part":{part}}}"#,
            self.object,
            constants.join(",")
        )
    }
}

fn held(name: &str, value: &str) -> String {
    format!(r#"{{"name":"{name}","value":{value},"is_held":true}}"#)
}

fn all(entries: &[String]) -> String {
    format!(r#"{{"all":[{}]}}"#, entries.join(","))
}

#[test]
fn damaged_numbers_are_refused_and_the_rest_still_works() {
    let files = Files::new();
    let one = files.entry(FALL, &[], "null");
    let long = "h+t+".repeat(60) + "h";
    let many: Vec<String> = (0..13).map(|k| held(&format!("c{k}"), "1")).collect();
    let number = format!(r#""object":{}"#, files.object);
    let crowd = (1000..1400).map(|k| one.replace(&number, &format!(r#""object":{k}"#)));
    let with = |constants: &[String]| all(&[files.entry(FALL, constants, "null")]);
    let on = |part: &str| all(&[files.entry(FALL, &[], part)]);
    const SENSE: &str = "make no sense";
    for (kept, why) in [
        (with(&[held("g", "2e15")]), SENSE),
        (with(&[held("g", "1"), held("g", "2")]), SENSE),
        (with(&many), SENSE),
        (on(r#"{"first":9,"last":2}"#), SENSE),
        (all(&[files.entry(&long, &[], "null")]), SENSE),
        (all(&[one.clone(), one.clone()]), SENSE),
        (all(&crowd.collect::<Vec<_>>()), SENSE),
        (with(&[held("g", "null")]), "newer version"),
        (on(r#"{"first":-1,"last":2}"#), "newer version"),
        (
            all(&[one.replace(r#""of":"y""#, r#""of":"z""#)]),
            "newer version",
        ),
        (on(r#"null,"more":1"#), "newer version"),
    ] {
        let mut person = files.open(&kept);
        let before = person.session().project().clone();
        assert_eq!(dashes(&person), 0);
        person.click("Tools");
        person.type_text("own curve");
        assert!(says(&person, why), "{kept}: {:?}", labels(&person));
        let button = person.window.get_by_label("Your own curve");
        assert!(button.accesskit_node().is_disabled());
        person.press(Key::Enter);
        assert_eq!(person.session().in_hand(), None);
        assert_eq!(person.session().project(), &before);
    }
}

/// These are formulas, or could be. The window goes on whatever they do.
#[test]
fn hostile_formulas_do_not_stop_the_window() {
    let files = Files::new();
    let deep = "(".repeat(90) + "t" + &")".repeat(90);
    let mut waves = String::from("a*t");
    for i in 0..11 {
        waves += &format!("+sin(p{i}*t+p{})", (i + 1) % 11);
    }
    for (equation, constants, part) in [
        (deep.as_str(), vec![], "null"),
        ("", vec![], "null"),
        ("h/0 + u*t", vec![], "null"),
        ("exp(exp(exp(h*t)))", vec![held("h", "1e15")], "null"),
        ("a*t^t^t^t^t^t + b", vec![], "null"),
        ("ln(-a^2*t)", vec![], "null"),
        ("t", vec![], "null"),
        (
            FALL,
            vec![held("nobody", "3")],
            r#"{"first":900,"last":99999999}"#,
        ),
        (&waves, vec![], "null"),
    ] {
        let mut person = files.open(&all(&[files.entry(equation, &constants, part)]));
        take_tool(&mut person);
        let clock = Instant::now();
        let mut slowest = 0.0f64;
        while person.session().is_working("own_curve") {
            let step = Instant::now();
            person.window.step();
            slowest = slowest.max(step.elapsed().as_secs_f64());
            std::thread::sleep(Duration::from_millis(5));
            assert!(clock.elapsed().as_secs() < 60, "{equation}");
        }
        person.look();
        assert!(
            slowest < 1.0,
            "{equation} held up the window for {slowest} s"
        );
        let all = labels(&person);
        let is_none = |text: &String| text.contains("NaN") || text.contains("inf ");
        assert!(!all.iter().any(is_none), "{all:?}");
        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
    }
}

/// The points can change while the search goes on, and the other tools can be used.
#[test]
fn an_answer_that_comes_late_is_not_for_other_points() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    take_tool(&mut person);
    fit(&mut person, "y", FALL);
    let before = number(&person, "h");
    person.press(Key::Escape);
    assert!(dashes(&person) > 5);
    // Another zero moves the points. The old line must not stay behind.
    let zero = person.session().project().zero().place;
    let desk = &mut person.window.state_mut().desk;
    let session = desk.session_mut().unwrap();
    session.move_zero(Point::new(zero.x, zero.y + 50.0));
    session.settle();
    person.look();
    assert_eq!(dashes(&person), 0);
    take_tool(&mut person);
    wait_for_fit(&mut person);
    assert!((number(&person, "h").0 - before.0).abs() > 0.05);
}

#[test]
fn numbers_in_another_unit_are_asked_about() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    draw(&mut person, Kind::Position, Way::Up);
    take_tool(&mut person);
    fit(&mut person, "y", FALL);
    // An equation alone means the same in any unit.
    let turn = |person: &mut Person<'_>, unit: Unit| {
        let desk = &mut person.window.state_mut().desk;
        desk.session_mut().unwrap().change_unit(unit);
        person.look();
    };
    turn(&mut person, Unit::Centimetres);
    wait_for_fit(&mut person);
    assert_eq!(number(&person, "u").2, "cm s⁻¹");
    turn(&mut person, Unit::Metres);
    write(&mut person, "g:", "9.81");
    wait_for_fit(&mut person);
    turn(&mut person, Unit::Centimetres);
    assert!(says(&person, "The unit of length has changed"));
    assert!(!says(&person, "u = "));
    assert_eq!(dashes(&person), 0);
    person.click("The numbers are right");
    wait_for_fit(&mut person);
    number(&person, "u");
}
