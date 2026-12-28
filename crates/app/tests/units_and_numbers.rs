//! A person who wants other units, or a comma in their numbers.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Rect, Role, Shape, ThemePreference, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::graph_the_sample;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::Path;
use tracker_core::geom::Point;
use tracker_core::notation::{self, Decimal, Figures, Notation, Style, Time};

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const MENUS: [&str; 7] = [
    "Lengths in",
    "Masses in",
    "Times in",
    "Angles in",
    "Decimals with",
    "Figures",
    "Powers of ten",
];

/// The style belongs to the whole program, so to the next test on this thread too.
struct AsUsual;

impl Drop for AsUsual {
    fn drop(&mut self) {
        notation::set(Notation::default());
    }
}

fn tool(person: &mut Person<'_>, name: &str) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text(name);
    person.press(Key::Enter);
}

fn open(person: &mut Person<'_>) {
    tool(person, "Units and numbers");
    assert_eq!(person.session().in_hand(), Some("units_and_numbers"));
}

/// The menu called this, scrolled into sight as a person would.
fn menu(person: &mut Person<'_>, name: &str) -> Rect {
    let is_it = |person: &Person<'_>| {
        let all = person.window.query_all_by_label(name);
        let mut menus = all.filter(|node| node.accesskit_node().role() == Role::ComboBox);
        let menu = menus.next().unwrap_or_else(|| panic!("no menu {name}"));
        menu.scroll_to_me();
        menu.rect()
    };
    is_it(person);
    person.look();
    is_it(person)
}

fn choose(person: &mut Person<'_>, name: &str, choice: &str) {
    let at = menu(person, name).center();
    person.click_at(at);
    person.click(choice);
}

/// Every text on show, in the order in which it is painted. That a file was saved is told for
/// some seconds, and has nothing to do with it.
fn texts(person: &Person<'_>) -> Vec<String> {
    fn walk(shape: &Shape, all: &mut Vec<String>) {
        match shape {
            Shape::Text(text) => all.push(text.galley.job.text.clone()),
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, all)),
            _ => {}
        }
    }
    let mut all = Vec::new();
    for shape in &person.window.output().shapes {
        walk(&shape.shape, &mut all);
    }
    all.retain(|text| !text.starts_with("Saved "));
    all
}

fn table(person: &mut Person<'_>, file: &Path) -> String {
    person.window.state_mut().desk.save_table_to(file.into());
    person.wait("the table", |_| file.is_file());
    std::fs::read_to_string(file).unwrap()
}

#[test]
fn a_time_in_milliseconds_and_a_comma_are_everywhere_at_once() {
    let _usual = AsUsual;
    let folder = tempfile::tempdir().unwrap();
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        // The clock shows the time of the picture, which comes a little after the tracking.
        let is_there = |person: &Person<'_>| person.window.state().is_up_to_date();
        person.wait("the last picture", is_there);
        person.look();
        let before = texts(&person);
        let old = table(
            &mut person,
            &folder.path().join(format!("old{}.csv", size.x)),
        );
        let of_curve = |person: &Person<'_>| person.session().fit().unwrap().1.clone().unwrap();
        let curve = of_curve(&person);

        open(&mut person);
        choose(&mut person, "Times in", "ms");
        choose(&mut person, "Decimals with", "comma: 9,81");
        person.press(Key::Escape);
        let now = texts(&person).join("\n");
        assert!(now.contains("m\u{a0}ms⁻²"), "{now}");
        assert!(!now.contains("m\u{a0}s⁻²"), "{now}");
        assert_eq!(of_curve(&person), curve, "nothing is worked out anew");

        let new = table(
            &mut person,
            &folder.path().join(format!("new{}.csv", size.x)),
        );
        let cells = |text: &str, split: char| -> Vec<Vec<String>> {
            let cells = |line: &str| line.split(split).map(str::to_owned).collect();
            text.lines().map(cells).collect()
        };
        let (old, new) = (cells(&old, ','), cells(&new, ';'));
        assert!(
            new[0].iter().any(|name| name.contains("/ ms")),
            "{:?}",
            new[0]
        );
        assert_eq!(old.len(), new.len());
        assert_eq!(old[0].len(), new[0].len());
        let time = old[0]
            .iter()
            .position(|name| name.trim_matches('"') == "t / s")
            .unwrap();
        let number = |text: &str| text.replace(',', ".").parse::<f64>().unwrap();
        for (old, new) in old.iter().zip(&new).skip(1).take(10) {
            let (seconds, shown) = (number(&old[time]), number(&new[time]));
            assert!(
                (shown - 1000.0 * seconds).abs() < 1e-9,
                "{seconds} and {shown}"
            );
        }

        // Back to what is usual, to the last character.
        open(&mut person);
        choose(&mut person, "Times in", "s");
        choose(&mut person, "Decimals with", "point: 9.81");
        person.press(Key::Escape);
        person.wait("the picture", is_there);
        person.look();
        assert_eq!(texts(&person), before, "at {size}");
        let again = table(
            &mut person,
            &folder.path().join(format!("again{}.csv", size.x)),
        );
        assert_eq!(cells(&again, ','), old);
    }
}

#[test]
fn it_can_be_used_with_the_keyboard_alone() {
    let _usual = AsUsual;
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        open(&mut person);
        for (name, down) in [("Times in", 1), ("Decimals with", 1), ("Figures", 2)] {
            person.tab_to(name);
            person.press(Key::Space);
            let choice = match name {
                "Times in" => "ms",
                "Decimals with" => "comma",
                _ => "2 at most",
            };
            assert!(down > 0);
            person.tab_to(choice);
            person.press(Key::Space);
        }
        let units = person.session().project().units();
        assert_eq!(units.time, Time::Milliseconds, "at {size}");
        let style = notation::now().style;
        assert_eq!(style.decimal, Decimal::Comma);
        assert_eq!(style.figures, Figures::at_most(2).unwrap());
        // The units are part of the project, and the taste of a person is not.
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project().units().time, Time::Seconds);
        assert_eq!(notation::now().style, style);
        notation::set(Notation::default());
    }
}

#[test]
fn every_menu_can_be_reached_and_is_inside_the_window() {
    let _usual = AsUsual;
    for theme in [ThemePreference::Light, ThemePreference::Dark] {
        for size in SIZES {
            let mut person = Person::at(size);
            person.window.ctx.set_theme(theme);
            graph_the_sample(&mut person);
            open(&mut person);
            let mut last = f32::NEG_INFINITY;
            for name in MENUS {
                let rect = menu(&mut person, name);
                let all = person.window.ctx.content_rect();
                assert!(
                    all.contains_rect(rect),
                    "{name} {rect:?} at {size}, {theme:?}"
                );
                assert!(rect.height() >= 18.0, "{name} is too low to hit");
                last = last.max(rect.right());
            }
            assert!(last <= size.x);
        }
    }
}

/// A mass goes in and comes out in the unit that was chosen, and is the same mass.
#[test]
fn a_mass_is_typed_in_grams_with_a_comma() {
    let _usual = AsUsual;
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        open(&mut person);
        choose(&mut person, "Masses in", "g");
        choose(&mut person, "Decimals with", "comma: 9,81");
        tool(&mut person, "Energy");
        person.tab_to("Mass");
        person.type_text("57,5");
        person.press(Key::Enter);
        let project = person.session().project();
        let saved = serde_json::to_string(&project.part::<serde_json::Value>("energy").unwrap());
        assert!(saved.unwrap().contains("\"kilograms\":0.0575"), "at {size}");
        open(&mut person);
        choose(&mut person, "Masses in", "kg");
        tool(&mut person, "Energy");
        let mass = person.window.get_by_role_and_label(Role::TextInput, "Mass");
        let shown = mass.accesskit_node().value();
        assert_eq!(shown.as_deref(), Some("0,0575"), "at {size}");
    }
}

/// One comma and three figures could be a thousand or a thousandth. Nobody guesses.
#[test]
fn a_number_that_could_mean_two_things_is_asked_about() {
    let _usual = AsUsual;
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    notation::set_style(Style::with(Decimal::Comma));
    tool(&mut person, "Energy");
    person.tab_to("Mass");
    person.type_text("1.234");
    person.press(Key::Enter);
    assert!(person.sees("1.234"), "{:#?}", texts(&person));
    assert!(
        person
            .session()
            .project()
            .part::<serde_json::Value>("energy")
            .unwrap()
            .is_null()
    );
}

/// What an equation means does not change, and the panel says so.
#[test]
fn an_equation_keeps_its_units_and_says_so() {
    let _usual = AsUsual;
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    tool(&mut person, "formula");
    for (text, key) in [("Way", Key::Tab), ("m", Key::Tab), ("2.5*t", Key::Enter)] {
        person.type_text(text);
        person.press(key);
    }
    let said = "times are always in s";
    assert!(!person.sees(said));
    let columns = person.session().tool_columns().to_vec();
    open(&mut person);
    choose(&mut person, "Times in", "min");
    assert_eq!(person.session().tool_columns(), &columns[..]);
    tool(&mut person, "formula");
    assert!(person.sees(said));
}

/// Anybody may have changed the file, or a newer version may have written it.
#[test]
fn damaged_units_are_told_and_not_written_over() {
    let _usual = AsUsual;
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open(&mut person);
    choose(&mut person, "Times in", "ms");
    person.session().project().save(&file).unwrap();
    let sound = std::fs::read_to_string(&file).unwrap();
    let place = sound
        .find("\"units\"")
        .expect("it is kept with the project");
    assert!(sound[place..].contains("\"ms\""));
    for other in ["\"fortnight\"", "7", "null", "{\"a\": [1]}"] {
        let damaged = sound[..place].to_owned() + &sound[place..].replacen("\"ms\"", other, 1);
        std::fs::write(&file, damaged).unwrap();
        for size in SIZES {
            let mut later = Person::at(size);
            later.drop_file(&file);
            later.wait("the project", |p| p.shows_video());
            let before = later.session().project().clone();
            assert_eq!(before.units(), notation::Units::default());
            assert!(!later.session().object().marks.is_empty());
            open(&mut later);
            assert!(later.sees("times are in s"), "{other} at {size}");
            assert!(later.window.query_by_label("Times in").is_none());
            // The rest is not harmed.
            choose(&mut later, "Decimals with", "comma: 9,81");
            assert_eq!(*later.session().project(), before);
            notation::set(Notation::default());
        }
    }
}

/// A column of angles is in degrees in a formula, even while the table shows radians.
#[test]
fn the_names_in_a_formula_are_listed_with_their_own_units() {
    let _usual = AsUsual;
    for size in SIZES {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        tool(&mut person, "Protractor");
        for (x, y) in [(300.0, 300.0), (420.0, 300.0), (400.0, 200.0)] {
            person.click_on_video(Point::new(x, y));
        }
        tool(&mut person, "formula");
        for (text, key) in [
            ("Half", Key::Tab),
            ("", Key::Tab),
            ("sin(Angle_1*pi/180)", Key::Enter),
        ] {
            person.type_text(text);
            person.press(key);
        }
        let columns = person.session().tool_columns().to_vec();
        assert!(!person.sees("Angle_1 in °"));
        open(&mut person);
        choose(&mut person, "Angles in", "radians");
        assert_eq!(person.session().tool_columns(), &columns[..]);
        tool(&mut person, "formula");
        assert!(person.sees("Angle_1 in °"), "{:#?}", texts(&person));
        assert!(person.sees("sin, cos and tan take radians"));
        assert!(!person.sees("angles in radians, whatever"));
    }
}

/// The value of a slider is typed like any other number, and nothing is ignored in silence.
#[test]
fn a_slider_takes_a_comma_and_says_what_it_cannot_read() {
    let _usual = AsUsual;
    for size in SIZES {
        notation::set(Notation::default());
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        tool(&mut person, "contrast");
        person.click("Add a filter");
        person.click("Brightness and contrast");
        let contrast = |person: &Person<'_>| {
            let part: serde_json::Value = person.session().part("filtering").unwrap();
            part["all"][0]["filter"]["Levels"]["contrast"].as_f64()
        };
        let retype = |person: &mut Person<'_>, text: &str| {
            person.tab_to("1. Contrast");
            person.press(Key::Tab);
            person.press_with(Modifiers::COMMAND, Key::A);
            person.type_text(text);
            person.press(Key::Enter);
            person.look();
        };
        retype(&mut person, "2.5");
        assert_eq!(contrast(&person), Some(2.5), "at {size}");
        notation::set_style(Style::with(Decimal::Comma));
        retype(&mut person, "3,25");
        assert_eq!(contrast(&person), Some(3.25), "at {size}");
        retype(&mut person, "1.234");
        assert_eq!(contrast(&person), Some(3.25), "at {size}");
        assert!(person.sees("1.234 could mean 1234 or 1,234"), "at {size}");
        retype(&mut person, "4,5");
        assert_eq!(contrast(&person), Some(4.5), "at {size}");
        assert!(!person.sees("could mean"), "at {size}");
        retype(&mut person, "much");
        assert_eq!(contrast(&person), Some(4.5), "at {size}");
        assert!(person.sees("Type a number"), "at {size}");
    }
}

/// Going to a time and the ends of an axis are typed as they are shown, and kept as they were
/// before anybody chose anything.
#[test]
fn the_clock_and_the_ends_of_an_axis_are_typed_as_they_are_shown() {
    let _usual = AsUsual;
    for size in SIZES {
        notation::set(Notation::default());
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.press(Key::Home);
        let clock = person.session().clock(30);
        assert!(clock.ends_with(" s") && clock.contains('.'), "{clock}");
        open(&mut person);
        choose(&mut person, "Times in", "ms");
        choose(&mut person, "Decimals with", "comma: 9,81");
        person.press(Key::Escape);
        assert!(person.session().clock(30).ends_with(" ms"));

        person.click("Playing, steps and picture size");
        let time = person.session().clock(30).replace(" ms", "");
        fill(&mut person, "Time to go to, in ms", &time);
        assert_eq!(person.session().frame(), 30, "{time} at {size}");

        person.click("Zoom and limits of the axes");
        assert!(person.sees("Time (ms)"), "at {size}");
        fill(&mut person, "Time from", "100,5");
        fill(&mut person, "Time to", "300");
        let x = person.session().limits().x.unwrap();
        let is_near = (x[0] - 0.1005).abs() < 1e-12 && (x[1] - 0.3).abs() < 1e-12;
        assert!(is_near, "{x:?} at {size}");
        assert_eq!(value(&person, "Time from"), "100,5");
        assert_eq!(value(&person, "Time to"), "300");
        fill(&mut person, "Time to", "1.234");
        assert!(person.sees("1.234 could mean 1234 or 1,234"), "at {size}");
        assert_eq!(person.session().limits().x, Some(x));
        fill(&mut person, "Time to", "300");

        // In seconds again, the same part of the graph is on show.
        person.press(Key::Escape);
        open(&mut person);
        choose(&mut person, "Times in", "s");
        person.press(Key::Escape);
        assert_eq!(person.session().limits().x, Some(x));
        person.click("Zoom and limits of the axes");
        assert_eq!(value(&person, "Time from"), "0,1005");
    }
}

/// Each of several graphs has its own unit up the side, and all share the times. Whichever is
/// chosen, its name, its numbers and the boxes for its ends are in the same unit.
#[test]
fn graphs_under_one_another_follow_together() {
    let _usual = AsUsual;
    for size in SIZES {
        notation::set(Notation::default());
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        // The clock shows the time of the picture, which comes a little after the tracking.
        let is_there = |person: &Person<'_>| person.window.state().is_up_to_date();
        person.wait("the last picture", is_there);
        person.click("What to draw");
        person.click("Add a graph below");
        let usual = texts(&person);
        open(&mut person);
        choose(&mut person, "Times in", "ms");
        choose(&mut person, "Decimals with", "comma: 9,81");
        person.press(Key::Escape);
        person.find("Velocity up, vy (10⁻³ m ms⁻¹)");
        let all = texts(&person);
        assert!(all.iter().any(|text| text == "Time (ms)"), "{all:?}");
        for old in ["m s⁻¹", "Time (s)"] {
            assert!(
                !all.iter().any(|text| text.contains(old)),
                "{old} at {size}"
            );
        }

        person.click("Zoom and limits of the axes");
        fill(&mut person, "Time from", "100,5");
        fill(&mut person, "Time to", "300");
        fill(&mut person, "Value from", "-2");
        fill(&mut person, "Value to", "4,5");
        let limits = person.session().limits();
        let is_near = |ends: Option<[f64; 2]>, [low, high]: [f64; 2]| {
            ends.is_some_and(|at| (at[0] - low).abs() < 1e-9 && (at[1] - high).abs() < 1e-9)
        };
        assert!(is_near(limits.x, [0.1005, 0.3]), "{limits:?} at {size}");
        assert!(is_near(limits.y, [-2.0, 4.5]), "{limits:?} at {size}");
        // The other has the same times, and its own ends up the side.
        let other = person.session().limits_of("y");
        assert_eq!((other.x, other.y), (limits.x, None));
        person.press(Key::Escape);
        for _ in 0..4 {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }

        open(&mut person);
        choose(&mut person, "Times in", "s");
        choose(&mut person, "Decimals with", "point: 9.81");
        person.press(Key::Escape);
        assert_eq!(person.session().limits(), Default::default());
        assert_eq!(texts(&person), usual, "at {size}");
    }
}

fn fill(person: &mut Person<'_>, name: &str, text: &str) {
    person.click(name);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text(text);
    person.press(Key::Enter);
}

fn value(person: &Person<'_>, name: &str) -> String {
    let node = person.window.get_by_label(name);
    node.accesskit_node().value().unwrap_or_default()
}
