//! Pictures of a graph for a report: the motion of one object or several, with all that
//! belongs to it, as each kind of file.

use roxmltree::Document;
use std::path::Path;
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::calibration::Scale;
use tracker_core::export::{NamedLine, PICTURES, Part, Picture, PictureFormat, Subject};
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::table::Decimal;

const RATE: f64 = 50.0;

/// Thrown up and caught again, each lower than the one before, in a picture where `length`
/// metres are 400 pixels.
fn thrown(names: &[&str], frames: usize, length: f64) -> Project {
    let mut project = Project::new(Clip {
        name: "throw.mp4".into(),
        width: 1280,
        height: 720,
        frames,
        rate: RATE,
    });
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(10.0, 10.0),
        b: Point::new(10.0, 410.0),
        length,
    });
    project.calibration.unit = "m".into();
    for (place, name) in names.iter().enumerate() {
        let mut object = TrackedObject::new(*name);
        let lower = 1.0 - 0.15 * place as f64;
        for frame in 0..frames {
            let along = frame as f64 / frames as f64;
            let shake = (frame * 7919 % 13) as f64 / 6.0 - 1.0;
            let up = 1800.0 * along * (1.0 - along) * lower + shake;
            let sigma = if frame == 0 { 0.0 } else { 1.0 };
            let mark = Mark {
                cov: Cov2::round(sigma),
                run: Some(0),
                ..Mark::by_hand(
                    frame as f64 / RATE,
                    Point::new(100.0 + 900.0 * along, 600.0 - up),
                    14.0,
                )
            };
            object.marks.insert(frame, mark);
        }
        project.objects.push(object);
    }
    project
}

fn analyses(project: &Project) -> Vec<Analysis> {
    let objects = project.objects.iter();
    objects.map(|o| project.analyse(o).unwrap()).collect()
}

fn picture(project: &Project, quantity: Quantity) -> Picture {
    let analyses = analyses(project);
    let subjects = analyses.iter().zip(&project.objects).enumerate();
    let subjects = subjects.map(|(place, (analysis, object))| {
        let name = match analyses.len() {
            1 => "",
            _ => &object.name,
        };
        let look = place;
        (
            place,
            Subject {
                name,
                look,
                analysis,
            },
        )
    });
    let subjects: Vec<_> = subjects.collect();
    Picture::of_motion(&subjects, quantity, Decimal::Point).unwrap()
}

const PARABOLA: FitChoice = FitChoice {
    axis: Axis::Y,
    model: Model::Parabola,
    between: None,
};

/// With the curve of the object on top.
fn fitted(project: &Project, quantity: Quantity) -> Picture {
    let analysis = analyses(project).pop().unwrap();
    let (fit, notes) = analysis.fit_with_notes(PARABOLA).unwrap();
    let picture = picture(project, quantity);
    let picture = picture.with_curve((&analysis, PARABOLA, quantity), &fit, &notes);
    picture.unwrap()
}

fn svg(picture: &Picture) -> String {
    let format = PictureFormat::of(Path::new("a.svg")).unwrap();
    String::from_utf8((format.write)(picture).unwrap()).unwrap()
}

/// All its words, in their order.
fn words(svg: &str) -> String {
    let drawing = Document::parse(svg).unwrap();
    let texts = drawing.descendants().filter(|n| n.has_tag_name("text"));
    texts.filter_map(|n| n.text()).collect::<Vec<_>>().join(" ")
}

#[test]
fn every_kind_is_made_from_the_same_picture() {
    let picture = fitted(&thrown(&["Ball"], 40, 1.5), Quantity::Y);
    for format in PICTURES {
        let made = (format.write)(&picture).unwrap();
        assert!(!made.is_empty(), "{}", format.name);
        let name = format!("graph.{}", format.ending.to_uppercase());
        assert_eq!(PictureFormat::of(Path::new(&name)), Some(format));
    }
    assert_eq!(PictureFormat::of(Path::new("graph.csv")), None);
    assert_eq!(PictureFormat::of(Path::new("png")), None);
}

#[test]
fn the_axes_say_what_is_drawn_and_in_which_unit() {
    let project = thrown(&["Ball"], 40, 1.5);
    for quantity in Quantity::ALL {
        let told = words(&svg(&picture(&project, quantity)));
        assert!(told.contains(quantity.on_axis()), "{told}");
        assert!(told.contains("Time (s)"), "{told}");
    }
    let told = words(&svg(&picture(&project, Quantity::Ay)));
    assert!(told.contains("(m s⁻²)"), "{told}");
}

/// A curve is fitted to positions only. What it means for the others is drawn, and not its
/// values as if they were those of a curve through these points.
#[test]
fn a_curve_is_drawn_as_what_it_means_for_the_quantity() {
    let project = thrown(&["Ball"], 40, 1.5);
    let start = |quantity| {
        let svg = svg(&fitted(&project, quantity));
        let told = words(&svg);
        assert!(told.contains("y₀ + v₀ t + a t² / 2"), "{told}");
        assert!(told.contains("a = (−") && told.contains('±'), "{told}");
        assert!(svg.contains("<polyline"), "{svg}");
        told
    };
    assert!(start(Quantity::Y).contains("Best fit: y ="));
    assert!(start(Quantity::Vy).contains("Slope of the curve fitted to the positions"));
    assert!(start(Quantity::Ay).contains("How fast the slope changes"));
    // It says nothing about the other axis.
    let across = svg(&fitted(&project, Quantity::Vx));
    assert!(!across.contains("<polyline") && !words(&across).contains("curve"));
}

/// The slope goes through the points of the velocity. They were worked out by themselves.
#[test]
fn the_slope_of_a_curve_lies_on_the_velocities() {
    let svg = svg(&fitted(&thrown(&["Ball"], 40, 1.5), Quantity::Vy));
    let drawing = Document::parse(&svg).unwrap();
    let nodes = || drawing.descendants();
    let line = nodes().find(|n| n.has_tag_name("polyline")).unwrap();
    let line: Vec<(f64, f64)> = line
        .attribute("points")
        .unwrap()
        .split(' ')
        .filter_map(|at| at.split_once(','))
        .map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap()))
        .collect();
    // The first is the sample in the key.
    let dots: Vec<_> = nodes().filter(|n| n.has_tag_name("circle")).collect();
    assert_eq!(dots.len(), 41);
    for dot in &dots[6..36] {
        let read = |name| dot.attribute(name).unwrap().parse::<f64>().unwrap();
        let away = |at: &(f64, f64)| (at.0 - read("cx")).hypot(at.1 - read("cy"));
        let nearest = line.iter().map(away).fold(f64::INFINITY, f64::min);
        assert!(nearest < 8.0, "{nearest}");
    }
}

/// Colours are lost in most copies.
#[test]
fn objects_differ_without_their_colours() {
    let names = ["One", "Two", "Three", "Four", "Five", "Six"];
    let svg = svg(&picture(&thrown(&names, 5, 1.5), Quantity::Y));
    let told = words(&svg);
    for name in names {
        assert!(told.contains(name), "{told}");
    }
    let drawing = Document::parse(&svg).unwrap();
    let circles = drawing.descendants().filter(|n| n.has_tag_name("circle"));
    // One sample and five points, so the other objects have other shapes.
    assert_eq!(circles.count(), 6);
}

/// Names come from files that others made.
#[test]
fn no_name_becomes_a_part_of_the_drawing() {
    let evil = "</text><script>alert(1)</script>&\"'\u{0}\u{7}";
    let mut picture = fitted(&thrown(&["Ball", evil], 40, 1.5), Quantity::Y);
    picture.title = evil.into();
    picture.lines.push(NamedLine {
        name: evil.into(),
        points: vec![[0.0, 0.0], [0.5, 1.0]],
    });
    picture.part = Some(Part {
        between: (0.1, 0.3),
        readings: vec![evil.into()],
        warnings: vec![evil.into()],
    });
    let svg = svg(&picture);
    let drawing = Document::parse(&svg).unwrap();
    let known = [
        "svg", "title", "rect", "path", "text", "circle", "polyline", "clipPath",
    ];
    for node in drawing.descendants().filter(roxmltree::Node::is_element) {
        assert!(known.contains(&node.tag_name().name()), "{node:?}");
        let mut attributes = node.attributes();
        assert!(!attributes.any(|a| a.name().starts_with("on") || a.name() == "href"));
    }
    for format in PICTURES {
        assert!((format.write)(&picture).is_ok());
    }
}

#[test]
fn a_long_name_is_cut_and_stays_inside() {
    let long = "a very long name that nobody types but a file can hold ".repeat(9);
    let told = words(&svg(&picture(
        &thrown(&["Ball", &long], 9, 1.5),
        Quantity::Y,
    )));
    assert!(
        told.contains("a very long name") && told.contains('…'),
        "{told}"
    );
    assert!(!told.contains("but a file can hold"), "{told}");
}

#[test]
fn a_part_is_shaded_and_its_numbers_are_told() {
    let project = thrown(&["Ball"], 40, 1.5);
    let mut picture = picture(&project, Quantity::Vy);
    let plain = svg(&picture);
    picture.part = Some(Part {
        between: (0.2, 0.5),
        readings: vec!["Part from 0.2 s".into(), "Area = (0.53 ± 0.02) m".into()],
        warnings: vec!["The part is odd.".into()],
    });
    let read = svg(&picture);
    let told = words(&read);
    for expected in [
        "Part from 0.2 s",
        "Area = (0.53 ± 0.02) m",
        "The part is odd.",
    ] {
        assert!(told.contains(expected), "{told}");
    }
    // The sample in the key and the part.
    let rects = |svg: &str| svg.matches("<rect").count();
    assert_eq!(rects(&read), rects(&plain) + 2);
}

/// For models, which a tool draws beside the points.
#[test]
fn lines_of_tools_are_dashed_each_in_its_own_way() {
    let mut picture = picture(&thrown(&["Ball"], 40, 1.5), Quantity::Y);
    for name in ["Fall", "Fall with drag"] {
        picture.lines.push(NamedLine {
            name: name.into(),
            // One that leaves the graph, and has no value for a while.
            points: vec![
                [0.0, 0.0],
                [0.2, 1.0],
                [0.3, f64::NAN],
                [0.4, 1.0],
                [0.8, 1e12],
            ],
        });
    }
    let svg = svg(&picture);
    let told = words(&svg);
    assert!(told.contains("Fall with drag"), "{told}");
    let drawing = Document::parse(&svg).unwrap();
    let lines = drawing.descendants().filter(|n| n.has_tag_name("polyline"));
    let dashes: Vec<_> = lines
        .map(|n| {
            let points = n.attribute("points").unwrap().split([',', ' ']);
            // Cut off at the edges of the graph.
            assert!(
                points
                    .map(|n| n.parse::<f64>().unwrap())
                    .all(|n| (0.0..=800.0).contains(&n))
            );
            n.attribute("stroke-dasharray").unwrap()
        })
        .collect();
    // Two pieces of each.
    assert_eq!(dashes.len(), 4);
    assert!(dashes[0] == dashes[1] && dashes[1] != dashes[2]);
    // The points still fill much of the height.
    let heights = drawing.descendants().filter(|n| n.has_tag_name("circle"));
    let heights = heights
        .skip(1)
        .map(|n| n.attribute("cy").unwrap().parse::<f64>().unwrap());
    let (low, high) = heights.fold((f64::INFINITY, 0.0_f64), |(a, b), y| (a.min(y), b.max(y)));
    assert!(high - low > 100.0, "{}", high - low);
}

#[test]
fn what_makes_the_points_doubtful_is_told_under_the_graph() {
    let mut project = thrown(&["Ball"], 40, 1.5);
    let ball = &mut project.objects[0];
    ball.to_check = (30..40).collect();
    ball.was_lost = true;
    ball.left_out = [10].into();
    let told = words(&svg(&picture(&project, Quantity::Y)));
    let at = |text: &str| told.find(text).unwrap_or_else(|| panic!("{text}: {told}"));
    assert!(at("To check (10)") < at("Time (s)"));
    assert!(at("Time (s)") < at("Warning: 10 places"));
    assert!(at("Warning: 10 places") < at("Error bars allow for"));
    at("You left out 1 point.");
    at("The uncertainty does not cover a scale");
    assert!(!told.contains("Neighbouring points are worked out"));
    let speed = words(&svg(&picture(&project, Quantity::Vy)));
    assert!(
        speed.contains("Neighbouring points are worked out"),
        "{speed}"
    );
}

#[test]
fn a_warning_about_one_of_two_says_which() {
    let mut project = thrown(&["Ball", "Cart"], 40, 1.5);
    project.objects[1].to_check = (30..40).collect();
    project.objects[1].was_lost = true;
    let told = words(&svg(&picture(&project, Quantity::Y)));
    assert!(told.contains("Warning: Cart: 10 places"), "{told}");
    // What holds for both is told once.
    assert_eq!(told.matches("The uncertainty does not cover").count(), 1);
    assert_eq!(told.matches("Error bars allow for").count(), 1);
}

#[test]
fn any_number_and_size_of_points_can_be_drawn() {
    for (frames, length) in [(1, 1.5), (2, 1.5), (40, 1e-9), (40, 1e9), (5000, 1.5)] {
        let project = thrown(&["Ball"], frames, length);
        let picture = picture(&project, Quantity::Y);
        for format in PICTURES {
            let made = (format.write)(&picture).unwrap();
            assert!(made.len() < 3_000_000, "{}: {}", format.ending, made.len());
        }
        let told = words(&svg(&picture));
        assert!(!told.contains("NaN") && !told.contains("inf"), "{told}");
    }
}

#[test]
fn nothing_to_draw_is_said() {
    let mut project = thrown(&["Ball"], 5, 1.5);
    project.objects[0].marks.clear();
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let subject = Subject {
        name: "",
        look: 0,
        analysis: &analysis,
    };
    let none = Picture::of_motion(&[(0, subject)], Quantity::Y, Decimal::Point);
    assert!(none.is_err());
}

/// As the window draws it, with this object chosen.
fn with_chosen(project: &Project, chosen: usize, quantity: Quantity) -> Picture {
    let analyses = analyses(project);
    let mut subjects: Vec<_> = analyses.iter().zip(&project.objects).enumerate().collect();
    subjects.sort_by_key(|(place, _)| *place == chosen);
    let subjects = subjects.into_iter().map(|(place, (analysis, object))| {
        let name = object.name.as_str();
        let look = place;
        (
            place,
            Subject {
                name,
                look,
                analysis,
            },
        )
    });
    let subjects: Vec<_> = subjects.collect();
    Picture::of_motion(&subjects, quantity, Decimal::Point).unwrap()
}

fn png(picture: &Picture) -> Vec<u8> {
    let format = PictureFormat::of(Path::new("a.png")).unwrap();
    (format.write)(picture).unwrap_or_else(|why| panic!("{why}"))
}

/// Followed at a size that makes it easy to follow the wrong thing.
fn shrink(object: &mut TrackedObject) {
    object.marks.values_mut().for_each(|mark| mark.radius = 5.0);
}

const DISTRUST: &str = "Check every place before you trust its ±";

#[test]
fn an_object_without_points_is_not_taken_for_another() {
    let mut project = thrown(&["Ball", "Cart"], 40, 1.5);
    // Followed for two frames from each of two clicks: enough for a line, not for a speed.
    let marks = &mut project.objects[1].marks;
    marks.retain(|frame, _| [0, 1, 20, 21].contains(frame));
    for (frame, mark) in marks {
        mark.run = Some(u32::from(*frame >= 20));
    }
    shrink(&mut project.objects[1]);
    let analysis = analyses(&project).pop().unwrap();
    let line = FitChoice {
        model: Model::Line,
        ..PARABOLA
    };
    let (fit, notes) = analysis.fit_with_notes(line).unwrap();
    let picture = with_chosen(&project, 1, Quantity::Vy);
    let of = (&analysis, line, Quantity::Vy);
    let mut picture = picture.with_curve(of, &fit, &notes).unwrap();
    picture.part = Some(Part {
        between: (0.0, 0.1),
        readings: vec!["Area = 1 m".into()],
        warnings: Vec::new(),
    });
    let told = words(&svg(&picture));
    for text in [
        "fitted to the positions of Cart",
        "Cart: Area = 1 m",
        "Cart has no points on this graph.",
        "Cart: This object is small",
    ] {
        assert!(told.contains(text), "{text}: {told}");
    }
}

#[test]
fn the_most_serious_of_all_the_objects_is_never_cut() {
    let names = ["Ball", "Cart", "Bus", "Car", "Kite"];
    let mut project = thrown(&names, 40, 1.5);
    for (place, object) in project.objects.iter_mut().enumerate() {
        // Each has a mild remark of its own.
        object.left_out = (3..5 + place).collect();
    }
    shrink(&mut project.objects[4]);
    let told = words(&svg(&with_chosen(&project, 0, Quantity::Y)));
    let at = |text: &str| told.find(text).unwrap_or_else(|| panic!("{text}: {told}"));
    assert!(
        at("Kite: This object is small") < at("Ball: You left out 2 points"),
        "{told}"
    );
    assert!(told.contains(DISTRUST));
    assert!(told.contains("more remarks on these points"), "{told}");
    // What a tool tells of the same points is left out only if it is there.
    let mut picture = with_chosen(&project, 4, Quantity::Y);
    let note = |start: &str| {
        let notes = analyses(&project).pop().unwrap().notes;
        notes
            .into_iter()
            .find(|note| note.starts_with(start))
            .unwrap()
    };
    picture.part = Some(Part {
        between: (0.0, 0.1),
        readings: Vec::new(),
        warnings: vec![
            note("This object is small"),
            "Only the tool knows this.".into(),
        ],
    });
    let told = words(&svg(&picture));
    assert_eq!(told.matches(DISTRUST).count(), 1, "{told}");
    assert!(told.contains("Only the tool knows this."));
}

#[test]
fn an_unlikely_filming_speed_is_told() {
    let mut project = thrown(&["Ball", "Cart"], 40, 1.5);
    for (speed, text) in [
        (None, None),
        (Some(240.0), None),
        (
            Some(10.0),
            Some("The filming speed is slower than the clip plays"),
        ),
        (
            Some(24_000.0),
            Some("The filming speed is faster than most cameras"),
        ),
    ] {
        project.filmed_at = speed;
        let told = words(&svg(&picture(&project, Quantity::Y)));
        assert_eq!(
            told.matches("filming speed").count(),
            text.map_or(0, |_| 1),
            "{told}"
        );
        assert!(
            text.is_none_or(|text| told.contains(&format!("Note: {text}"))),
            "{told}"
        );
    }
}

#[test]
fn a_name_in_any_script_does_not_stop_a_picture() {
    let plain = thrown(&["Ball", "Cart"], 40, 1.5);
    let plain = picture(&plain, Quantity::Y);
    let marked = "stands for a character";
    assert!(!words(&svg(&plain)).contains(marked));
    for name in [
        "落体",
        "गेंद",
        "🏀",
        "👩\u{200d}🔬 ❤\u{fe0f}",
        "🇬🇧",
        "كرة",
        "\u{e000}",
    ] {
        let project = thrown(&[name, "Cart"], 40, 1.5);
        let picture = picture(&project, Quantity::Y);
        assert!(png(&picture).len() > 10_000, "{name}");
        let pixels = picture.pixels().unwrap();
        assert!(pixels.width > 1000, "{name}");
        // A drawing leaves it to the program that shows it.
        let told = words(&svg(&picture));
        assert!(told.contains(name) && !told.contains(marked), "{told}");
    }
}

#[test]
fn the_key_adds_up_and_keeps_objects_apart() {
    let long = "The red ball that was thrown by the taller student in run";
    let names = [1, 2, 3, 4, 5, 6].map(|n| format!("{long} {n}"));
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut project = thrown(&names, 40, 1.5);
    for object in &mut project.objects {
        object.to_check = (30..33).collect();
        object.was_lost = true;
    }
    let told = words(&svg(&picture(&project, Quantity::Y)));
    assert!(
        told.contains("To check (18)") && !told.contains("(3)"),
        "{told}"
    );
    for n in 1..=6 {
        assert!(told.contains(&format!("…ent in run {n}")), "{n}: {told}");
    }
    // Even two of one name are two.
    let told = words(&svg(&picture(
        &thrown(&["Ball", "Ball"], 40, 1.5),
        Quantity::Y,
    )));
    assert_eq!(told.matches("Ball").count(), 2, "{told}");
}

#[test]
fn a_warning_of_many_objects_is_told_once() {
    let names: Vec<String> = (1..=20).map(|n| format!("Ball {n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut project = thrown(&names, 40, 1.5);
    for object in &mut project.objects {
        object.to_check = (30..33).collect();
        object.was_lost = true;
        shrink(object);
    }
    let all = picture(&project, Quantity::Y);
    assert!(png(&all).len() > 10_000);
    let told = words(&svg(&all));
    assert!(told.contains("Warning: All objects: 60 places"), "{told}");
    assert_eq!(told.matches(DISTRUST).count(), 1, "{told}");
    // With one that it is not true of, it says of which.
    project.objects[7].to_check.clear();
    project.objects[7]
        .marks
        .values_mut()
        .for_each(|mark| mark.radius = 14.0);
    let told = words(&svg(&picture(&project, Quantity::Y)));
    let who = "Ball 1, Ball 2 and 17 others: ";
    assert!(told.contains(&format!("Warning: {who}57 places")), "{told}");
    assert!(
        told.contains(&format!("{who}This object is small")),
        "{told}"
    );
}

#[test]
fn a_line_that_runs_away_is_still_drawn_and_one_out_of_sight_is_not_named() {
    let mut picture = picture(&thrown(&["Ball", "Cart"], 40, 1.5), Quantity::Y);
    let line = |name: &str, points: &[[f64; 2]]| NamedLine {
        name: name.into(),
        points: points.to_vec(),
    };
    picture.lines = vec![
        line("Far off", &[[0.0, 1e9], [0.8, 1e9]]),
        line("Empty", &[]),
        line(
            "Model",
            &[[0.0, 0.0], [0.4, 1.0], [0.5, 1e15], [0.6, -1e15]],
        ),
    ];
    let told = words(&svg(&picture));
    // It is of the chosen object, and nobody may take it for a fitted curve.
    assert!(told.contains("Cart: Model (not fitted)"), "{told}");
    assert!(
        !told.contains("Far off") && !told.contains("Empty"),
        "{told}"
    );
    assert!(told.matches("(not fitted)").count() == 1, "{told}");
    // The dashes of the one that runs away can all be drawn, in both formats.
    let drawing = svg(&picture);
    assert!(drawing.contains("<polyline"));
    let with = png(&picture);
    picture.lines[2].points = vec![[0.0, 0.0], [0.01, 0.01], [0.4, f64::NAN], [0.5, 1e15]];
    assert_ne!(png(&picture), with);
}

#[test]
fn a_picture_with_limits_has_only_what_is_between_them() {
    let project = thrown(&["Ball"], 40, 1.5);
    let whole = fitted(&project, Quantity::Y);
    let analysis = analyses(&project).pop().unwrap();
    let (fit, notes) = analysis.fit_with_notes(PARABOLA).unwrap();
    let mut near = picture(&project, Quantity::Y);
    near.limits = [Some([0.1, 0.3]), Some([0.5, 1.4])];
    let near = near.with_curve((&analysis, PARABOLA, Quantity::Y), &fit, &notes);
    let (whole, near) = (svg(&whole), svg(&near.unwrap()));
    assert!(!words(&whole).contains("in view"));

    let table = analysis.rows.iter();
    let inside = table.filter(|row| {
        let y = row.state.position.y.value;
        (0.1..=0.3).contains(&row.state.time) && (0.5..=1.4).contains(&y)
    });
    let told = format!("{} of 40 points are in view", inside.count());
    assert!(words(&near).contains(&told), "{told}: {}", words(&near));
    let marks = |svg: &str| svg.matches("<circle").count();
    assert!(marks(&near) < marks(&whole));
}

#[test]
fn a_picture_can_be_made_with_any_limits() {
    let project = thrown(&["Ball", "Cork"], 40, 1.5);
    for x in [
        None,
        Some([5.0, 6.0]),
        Some([0.1, 0.100_001]),
        Some([-1e15, 1e15]),
    ] {
        for y in [
            None,
            Some([-9.0, -8.0]),
            Some([1.0, 1.000_001]),
            Some([-1e15, 1e15]),
        ] {
            let mut picture = picture(&project, Quantity::Y);
            picture.limits = [x, y];
            let drawn = svg(&picture);
            assert!(
                !drawn.contains("NaN") && !drawn.contains("inf"),
                "{x:?} {y:?}"
            );
            Document::parse(&drawn).unwrap();
        }
    }
    let mut picture = picture(&project, Quantity::Y);
    picture.limits = [Some([1.0, 0.0]), None];
    let format = PictureFormat::of(Path::new("a.svg")).unwrap();
    assert!((format.write)(&picture).is_err());
}

/// Where each graph is: the path of its axes, down the side and along the bottom.
fn axes(svg: &str) -> Vec<[f64; 4]> {
    let document = Document::parse(svg).unwrap();
    let paths = document.descendants().filter(|n| n.has_tag_name("path"));
    let axes = paths.filter(|n| {
        n.attribute("stroke") == Some("#111111") && n.attribute("stroke-width") == Some("1.5")
    });
    let axes = axes.map(|n| {
        let path = n.attribute("d").unwrap();
        let numbers = path.split(['M', ' ', 'V', 'H']).filter(|t| !t.is_empty());
        let numbers: Vec<f64> = numbers.map(|t| t.parse().unwrap()).collect();
        numbers.try_into().unwrap()
    });
    axes.collect()
}

#[test]
fn graphs_under_one_another_share_their_times() {
    let project = thrown(&[""], 60, 2.0);
    let of = [Quantity::Y, Quantity::Vy, Quantity::Ay];
    let graphs = of.map(|quantity| picture(&project, quantity));
    let alone = svg(&graphs[0]);
    assert_eq!(axes(&alone).len(), 1);
    assert_eq!(
        svg(&Picture::under_one_another([graphs[0].clone()]).unwrap()),
        alone
    );
    assert!(Picture::under_one_another([]).is_none());

    let all = Picture::under_one_another(graphs.clone()).unwrap();
    let svg = svg(&all);
    let axes = axes(&svg);
    assert_eq!(axes.len(), 3);
    for pair in axes.windows(2) {
        let ([left, _, bottom, right], [next_left, top, _, next_right]) = (pair[0], pair[1]);
        assert_eq!((left, right), (next_left, next_right));
        assert!(top > bottom + 20.0, "{axes:?}");
    }
    for words in ["Position up, y (m)", "Velocity up", "Acceleration up"] {
        assert!(svg.contains(words), "{words}");
    }
    // What is the same for all is said once.
    for words in [
        "Time (s)</text>",
        ">Measured</text>",
        "Error bars allow for",
    ] {
        assert_eq!(svg.matches(words).count(), 1, "{words}");
    }
    assert!(svg.contains("Velocity up, vy and Acceleration up, ay: "));
    // Every kind of file can be made of it.
    for format in PICTURES {
        assert!(!(format.write)(&all).unwrap().is_empty());
    }
    assert!(all.pixels().unwrap().height > graphs[0].pixels().unwrap().height);
}

#[test]
fn the_limits_of_the_first_are_the_times_of_all() {
    let project = thrown(&[""], 60, 2.0);
    let mut graphs = [Quantity::Y, Quantity::Vy].map(|quantity| picture(&project, quantity));
    graphs[0].limits[0] = Some([0.2, 0.6]);
    let svg = svg(&Picture::under_one_another(graphs).unwrap());
    // Both leave out the same points, so it is said once and of both.
    assert_eq!(svg.matches("points are in view").count(), 1);
    assert_eq!(
        svg.matches(">0.60</text>").count() + svg.matches(">0.6</text>").count(),
        2
    );
}
