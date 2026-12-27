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
            assert_eq!(n.attribute("clip-path"), Some("url(#graph)"));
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
