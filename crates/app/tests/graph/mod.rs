//! What the graph and the numbers around it say.

use super::*;
use eframe::egui::{Color32, Pos2, Rect, Shape};
use egui_kittest::kittest::NodeT;

/// The clock beside the tape, in seconds.
fn read_clock(text: &str) -> Option<f64> {
    text.strip_suffix(" s")?.replace('−', "-").parse().ok()
}

fn clock(person: &Person<'_>) -> f64 {
    let node = person.window.get_by(|node| {
        let text = node.value().unwrap_or_default();
        node.role() == Role::Label && read_clock(&text).is_some()
    });
    read_clock(&node.accesskit_node().value().unwrap()).unwrap()
}

/// The text that starts like this.
fn text(person: &Person<'_>, start: &str) -> String {
    let node = person.window.get_by(|node| {
        let text = node.value().unwrap_or_default();
        node.role() == Role::Label && text.starts_with(start)
    });
    node.accesskit_node().value().unwrap()
}

/// Track from this frame on.
fn track_from(person: &mut Person<'_>, frame: usize) {
    person.click("Skip");
    for _ in 0..frame {
        person.press(Key::ArrowRight);
    }
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    let time = person.session().clip.time(frame);
    person.click_on_video(demo::pixel(time));
    person.wait("tracking to end", |p| p.is_tracked());
}

fn draw(person: &mut Person<'_>, kind: Kind, way: Way) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().draw(kind, way);
    person.look();
}

#[test]
fn every_time_on_show_is_the_one_on_the_graph() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    track_from(&mut person, 10);
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().set_filmed_at(Some(120.0));
    person.press(Key::Home);
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    // Filmed at 120 frames a second, everything took about half as long as in the
    // file, which plays a little over 60.
    let last = demo::FRAMES - 1;
    let plays_at = last as f64 / (demo::time(last) - demo::time(0));
    let time = |frame| (demo::time(frame) - demo::time(10)) * plays_at / 120.0;
    let told = clock(&person);
    assert!(told < 0.0 && (told - time(0)).abs() < 1e-3, "{told}");
    for _ in 0..40 {
        person.press(Key::ArrowRight);
    }
    person.wait("its picture", |p| p.window.state().is_up_to_date());
    let row = person.session().analysis().rows[30].state.time;
    assert!((row - time(40)).abs() < 1e-5, "{row}");
    assert!((clock(&person) - time(40)).abs() < 1e-3);
    let readout = text(&person, "t = ");
    let shown = &person.session().clock(40);
    assert!(readout.starts_with(&format!("t = {shown}, ")), "{readout}");
}

#[test]
fn the_message_about_stopping_gives_the_time_on_the_graph() {
    let folder = new_folder("late");
    let mut person = Person::at(LAPTOP);
    person.drop_file(&clips::hidden(&folder));
    person.wait("the clip to open", |p| p.shows_video());
    track_from(&mut person, 5);
    let trouble = person.session().trouble().expect("the post hides it");
    let real = (trouble.frame - 5) as f64 / 60.0;
    let told = text(&person, "Tracking stopped at ");
    let time = told["Tracking stopped at ".len()..].split(". ").next();
    let time = read_clock(time.unwrap()).expect("a time");
    assert!((time - real).abs() < 1e-3, "{told} and not {real}");
    assert!((clock(&person) - real).abs() < 1e-3);
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}

/// The tables and the warnings count this way too.
#[test]
fn frames_are_counted_from_0() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let clock = person.window.get_by(|node| {
        let text = node.value().unwrap_or_default();
        node.role() == Role::Label && read_clock(&text).is_some()
    });
    let at = clock.rect().center();
    person.window.hover_at(at);
    person.window.run_steps(120);
    assert!(person.sees("Frame 0"));
}

#[test]
fn the_ends_of_the_fitted_part_go_along_with_a_slow_drag() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Parabola");
    let ends = |p: &Person<'_>| p.session().fitted_stretch().unwrap();
    let (first, last) = ends(&person);
    let (from, to) = (
        person.find("Start of the fitted part"),
        person.find("End of the fitted part"),
    );
    // The points are not evenly spaced.
    let gap = 1.5 * (last - first) / (demo::FRAMES - 1) as f64;
    let time = |part: f64| first + part * (last - first);
    person.drag_slowly(from, from.lerp(to, 0.4));
    let (start, end) = ends(&person);
    assert!((start - time(0.4)).abs() < gap && end == last, "{start}");
    person.drag_slowly(to, from.lerp(to, 0.7));
    let (start_now, end) = ends(&person);
    assert!((end - time(0.7)).abs() < gap && start_now == start, "{end}");

    person.tab_to("Start of the fitted part");
    person.press(Key::ArrowRight);
    let rows = &person.session().analysis().rows;
    let next = rows.iter().find(|row| row.state.time > start);
    assert_eq!(ends(&person).0, next.expect("a point after it").state.time);
    person.press(Key::ArrowLeft);
    assert_eq!(ends(&person), (start, end));
}

#[test]
fn numbers_of_a_curve_that_is_not_drawn_are_not_shown() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.click("Parabola");
    for (way, drawn) in [(Way::Up, true), (Way::Overall, false), (Way::Up, true)] {
        draw(&mut person, Kind::Velocity, way);
        assert_eq!(!person.session().graph().curve.is_empty(), drawn);
        assert_eq!(person.sees("a = −9."), drawn, "{way:?}");
        let handle = person.window.query_by_label("Start of the fitted part");
        assert_eq!(handle.is_some(), drawn, "{way:?}");
    }
}

/// A curve can miss some of its points by more than poor clicks explain.
#[test]
fn what_is_wrong_with_a_curve_stays_in_sight_beside_its_numbers() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        let middle = graph_rect(&person).center();
        person.click_at(middle);
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        assert!(!person.sees("off the curve"), "at {size}");

        let frame = person.session().frame();
        person.click("Move point");
        let right = person.session().object().marks[&frame].pixel;
        person.click_on_video(right + Point::new(0.0, -15.0));
        person.click("Done");
        let note = format!("The point in frame {frame} lies ");
        assert!(text(&person, &note).contains(" m off the curve"));
        assert!(person.sees("a = −"), "at {size}");
        // As a pixel on the screen of the laptop.
        let scale = LAPTOP.x / size.x;
        let height = scale * person.graph_height();
        assert!(height >= 250.0, "{height} at {size}");

        // It says nothing of a graph without that curve.
        draw(&mut person, Kind::Velocity, Way::Overall);
        assert!(!person.sees("off the curve"), "at {size}");
        draw(&mut person, Kind::Position, Way::Up);
        assert!(person.sees("off the curve"), "at {size}");
        person.click("Parabola");
        assert!(!person.sees("off the curve"), "at {size}");
    }
}

/// A line through a fall says nothing true about it, however small its uncertainty.
#[test]
fn a_curve_that_misses_its_points_says_so_and_has_no_plus_or_minus() {
    const WHY: &str = "The curve misses the points by far";
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        assert!(!person.sees(WHY), "at {size}");
        let name = |long: &'static str, short| if size == LAPTOP { long } else { short };
        assert!(text(&person, name("Acceleration a = ", "a = ")).contains('±'));

        person.click("Straight line");
        assert!(person.sees(WHY), "at {size}");
        // Lines cannot end at some of the spaces, but they read the same.
        let spaced = |text: String| text.replace('\u{a0}', " ");
        let number = spaced(text(&person, name("Velocity v = ", "v = ")));
        assert!(!number.contains('±'), "{number}");
        assert!(number.ends_with(", uncertainty not known"), "{number}");
        let scale = LAPTOP.x / size.x;
        let height = scale * person.graph_height();
        assert!(height >= 250.0, "{height} at {size}");

        // The strip above is needed for something else now, but the warning stays.
        person.click("Move point");
        assert!(person.sees(WHY), "at {size}");
        person.click("Done");

        if size == LAPTOP_AT_200 {
            person.click("More detail");
        }
        assert!(person.sees("the uncertainties of these values are not known."));
        assert!(person.sees("Any error in the times, the length given for the scale"));
        assert!(person.sees("Try another curve, or fit only part of the motion."));
        assert!(!person.sees("± gives a 95 % interval"));
        let other = spaced(text(&person, "Position at t = 0: y0 = "));
        assert!(other.ends_with(", uncertainty not known"), "{other}");
    }
}

/// Or "1.3 m s⁻¹" could be read as "1.3 m".
#[test]
fn a_number_and_its_unit_stay_on_one_line() {
    let mut breaks = false;
    for size in [LAPTOP_AT_200, Vec2::new(480.0, 320.0)] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Straight line");
        let told = shapes(&person).into_iter().find_map(|shape| match shape {
            Shape::Text(text) if text.galley.text().starts_with("v = ") => Some(text.galley),
            _ => None,
        });
        let rows = told.unwrap().rows.clone();
        let lines = rows.iter().map(|row| row.text().replace('\u{a0}', " "));
        let lines: Vec<String> = lines.collect();
        assert!(lines[0].contains(" m s⁻¹,"), "{lines:?}");
        assert!(lines.join(" ").ends_with("uncertainty not known"));
        if lines.len() > 1 {
            breaks = true;
            assert!(lines[0].trim_end().ends_with("s⁻¹,"), "{lines:?}");
            assert_eq!(lines[1..], ["uncertainty not known"]);
        }
    }
    assert!(breaks, "it always fits on one line, so this shows nothing");
}

/// Curves are fitted to the positions, whichever graph is on show.
#[test]
fn a_curve_has_the_same_numbers_on_every_graph() {
    for by_hand in [false, true] {
        let mut person = Person::at(LAPTOP);
        if by_hand {
            open_sample(&mut person);
            person.drag_on_video(RULE.0, RULE.1);
            person.type_text("1");
            person.press(Key::Enter);
            person.click("Mark by hand");
            for _ in 0..6 {
                let frame = person.session().frame();
                person.click_on_video(demo::pixel(person.session().clip.time(frame)));
                person.wait("the next picture", |p| p.window.state().is_up_to_date());
            }
            person.click("Done");
            assert_eq!(person.session().object().marks.len(), 6);
        } else {
            graph_the_sample(&mut person);
        }
        person.click("Parabola");
        let told = |person: &Person<'_>| {
            ["Position at t = 0", "Velocity at t = 0", "Acceleration a"].map(|n| text(person, n))
        };
        let numbers = told(&person);
        assert!(numbers.iter().all(|n| n.contains(" ± ")), "{numbers:?}");
        for (kind, line) in [
            (Kind::Velocity, "This is its slope."),
            (Kind::Acceleration, "This is how fast its slope changes."),
        ] {
            draw(&mut person, kind, Way::Up);
            assert_eq!(told(&person), numbers, "{kind:?}");
            assert!(person.sees(line));
        }
        draw(&mut person, Kind::Position, Way::Up);
        assert!(!person.sees("The curve is fitted to the positions."));
    }
}

/// Every shape on show, one by one.
pub fn shapes(person: &Person<'_>) -> Vec<Shape> {
    fn open(shape: &Shape, all: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| open(shape, all)),
            shape => all.push(shape.clone()),
        }
    }
    let mut all = Vec::new();
    for clipped in &person.window.output().shapes {
        open(&clipped.shape, &mut all);
    }
    all
}

pub fn graph_rect(person: &Person<'_>) -> Rect {
    let is_graph = |label: String| label.starts_with("Graph of");
    let graph = person
        .window
        .get_by(|node| node.label().is_some_and(is_graph));
    graph.rect()
}

/// The middle of the ring around the point on show.
fn ring(person: &Person<'_>) -> Pos2 {
    let graph = graph_rect(person);
    let mut rings = shapes(person).into_iter().filter_map(|shape| match shape {
        Shape::Circle(circle) => {
            let is_ring = circle.fill == Color32::TRANSPARENT && (circle.radius - 6.0).abs() < 0.1;
            (is_ring && graph.contains(circle.center)).then_some(circle.center)
        }
        _ => None,
    });
    rings.next().expect("a ring around the point on show")
}

/// The numbers drawn, with the middle of each.
fn numbers(person: &Person<'_>) -> Vec<(Pos2, f64)> {
    let read = |shape: &Shape| match shape {
        Shape::Text(text) => {
            let number = text.galley.text().replace('−', "-").parse().ok()?;
            Some((shape.visual_bounding_rect().center(), number))
        }
        _ => None,
    };
    shapes(person).iter().filter_map(read).collect()
}

/// Two points on the graph tell which value belongs to each place on the screen.
#[test]
fn the_numbers_on_both_axes_stand_where_they_say() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let graph = graph_rect(&person);
        let [a, b] = [0.1, 0.5].map(|part| {
            let x = graph.left() + part * graph.width();
            person.click_at(pos2(x, graph.center().y));
            person.wait("its picture", |p| p.window.state().is_up_to_date());
            let session = person.session();
            let dots = session.graph().dots;
            let dot = dots.iter().find(|dot| dot.frame == session.frame());
            (ring(&person), *dot.expect("a point"))
        });
        let place = |value: f64, from: (f32, f64), to: (f32, f64)| {
            let part = (value - from.1) / (to.1 - from.1);
            f64::from(from.0) + part * f64::from(to.0 - from.0)
        };
        let numbers = numbers(&person);
        let times = numbers.iter().filter(|(at, _)| {
            graph.x_range().contains(at.x) && (0.0..24.0).contains(&(at.y - graph.bottom()))
        });
        let values = numbers.iter().filter(|(at, _)| {
            graph.y_range().contains(at.y) && (0.0..60.0).contains(&(graph.left() - at.x))
        });
        let (mut along, mut up) = (0, 0);
        for (at, time) in times {
            let x = place(*time, (a.0.x, a.1.time), (b.0.x, b.1.time));
            assert!((f64::from(at.x) - x).abs() < 2.5, "{time} at {at}, not {x}");
            along += 1;
        }
        for (at, value) in values {
            let y = place(*value, (a.0.y, a.1.value), (b.0.y, b.1.value));
            assert!(
                (f64::from(at.y) - y).abs() < 2.5,
                "{value} at {at}, not {y}"
            );
            up += 1;
        }
        assert!(along >= 3 && up >= 3, "{along} and {up} numbers at {size}");
    }
}

/// The harness also fails on a control without a name and on a letter that no font
/// has.
#[test]
fn every_graph_shows_its_own_quantity_and_curve() {
    for size in [LAPTOP_AT_200, LAPTOP, Vec2::new(480.0, 320.0)] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        for model in Model::ALL {
            for kind in Kind::ALL {
                for way in [Way::Up, Way::Across, Way::Overall] {
                    draw(&mut person, kind, way);
                    let desk = &mut person.window.state_mut().desk;
                    desk.session_mut().unwrap().set_curve(Some(model));
                    person.look();
                    if size.x > 480.0 {
                        check(&person, model, kind);
                    }
                }
            }
        }
    }
}

fn check(person: &Person<'_>, model: Model, kind: Kind) {
    let session = person.session();
    let (graph, way) = (session.graph(), session.way());
    let what = format!("{model:?} {kind:?} {way:?}");
    assert_eq!(session.kind(), kind);
    let named = match (kind, way) {
        (Kind::Position, Way::Across) => "Position across, x (m)",
        (Kind::Position, _) => "Position up, y (m)",
        (Kind::Velocity, Way::Across) => "Velocity across, vx (m s⁻¹)",
        (Kind::Velocity, Way::Up) => "Velocity up, vy (m s⁻¹)",
        (Kind::Velocity, Way::Overall) => "Speed (m s⁻¹)",
        (Kind::Acceleration, Way::Across) => "Acceleration across, ax (m s⁻²)",
        (Kind::Acceleration, Way::Up) => "Acceleration up, ay (m s⁻²)",
        (Kind::Acceleration, Way::Overall) => "Size of the acceleration (m s⁻²)",
    };
    let points = graph.dots.len();
    let name = format!("Graph of {named} against time, {points} points");
    assert!(
        person.window.query_by_label(&name).is_some(),
        "{what}: {name}"
    );
    // These two can always be fitted to a throw.
    if [Model::Line, Model::Parabola].contains(&model) {
        assert_eq!(graph.curve.is_empty(), way == Way::Overall, "{what}");
    }
    let is_curve = |shape: &&Shape| matches!(shape, Shape::Path(path) if path.points.len() > 100);
    let curves = shapes(person).iter().filter(is_curve).count();
    assert_eq!(curves, usize::from(!graph.curve.is_empty()), "{what}");
}

#[test]
fn every_dialog_can_be_drawn() {
    for size in [LAPTOP_AT_200, LAPTOP, Vec2::new(480.0, 320.0)] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        for (dialog, says) in [
            ("Keyboard shortcuts", "Play or pause"),
            (
                "About Open Physics Tracker",
                "Not connected with Open Source Physics or its Tracker program.",
            ),
        ] {
            person.click("Menu");
            person.click(dialog);
            assert!(person.sees(says), "{dialog} at {size}");
            // It must not jump away from somebody about to click.
            let at = person.find("Close");
            for _ in 0..6 {
                person.window.step();
                assert_eq!(person.find("Close"), at, "{dialog} at {size}");
            }
            person.click("Close");
            assert!(!person.sees(says));
        }
    }
}

/// Choose something else to draw, as listed.
fn choose(person: &mut Person<'_>, name: &str) {
    person.click("What to draw");
    person.click(name);
    person.look();
}

#[test]
fn a_column_from_a_tool_can_be_drawn_instead_of_the_motion() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        assert!(person.sees("a = −9."), "at {size}");
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("tape");
        person.press(Key::Enter);
        person.drag_on_video(RULE.0, RULE.1);
        person.press(Key::Escape);

        choose(&mut person, "Tape 1");
        let points = demo::FRAMES;
        person.find(&format!(
            "Graph of Tape 1 (m) against time, {points} points"
        ));
        assert!(person.sees(" ± "), "at {size}");
        assert!(person.sees("Best-fit curves are only for x and y."));
        // The numbers of a curve would be about something else.
        assert!(!person.sees("a = −9."), "at {size}");
        let query = |name: &str| person.window.query_by_label(name).is_some();
        assert!(!query("Direction") && !query("Start of the fitted part"));
        assert!(!query("points smoothed together"));
        let parabola = person.window.get_by_label("Parabola");
        assert!(parabola.accesskit_node().is_disabled());

        choose(&mut person, "Velocity");
        assert!(person.sees("a = −9."), "at {size}");
        choose(&mut person, "Position");
        choose(&mut person, "Tape 1");
        // Undoing the tape takes it off the graph.
        person.press_with(Modifiers::COMMAND, Key::Z);
        person.find(&format!(
            "Graph of Position up, y (m) against time, {points} points"
        ));
        assert!(person.sees("a = −9."), "at {size}");
    }
}
