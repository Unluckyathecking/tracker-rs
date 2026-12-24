//! From marks to a graph and a spreadsheet, for motion that is known.

use calamine::{Reader, Xlsx};
use roxmltree::Document;
use std::io::Cursor;
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::calibration::Scale;
use tracker_core::export::{BestFit, Graph, GraphError, Origin, clipboard, csv, png, svg, xlsx};
use tracker_core::fit::{Doubt, FitError, Model};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::table::{Decimal, Direction, Table};

/// Frames a second in the file. It was filmed at four times that.
const RATE: f64 = 30.0;
const PIXELS_PER_METRE: f64 = 200.0;
/// The frame of the bounce.
const BOUNCE: usize = 20;

/// Height in metres, real seconds after the bounce. It falls 0.1 m, then rises.
fn height(t: f64) -> f64 {
    let speed = if t < 0.0 { -1.4 } else { 1.1 };
    speed * t - 9.81 * t * t / 2.0
}

fn real(frame: usize) -> f64 {
    (frame as f64 - BOUNCE as f64) / (4.0 * RATE)
}

/// A ball that bounces, in slow motion. Time counts from the bounce, and the zero
/// point is on the floor.
fn bounce() -> Project {
    let clip = Clip {
        name: "bounce.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: RATE,
    };
    let mut project = Project::new(clip);
    project.filmed_at = Some(4.0 * RATE);
    project.time_origin = Some(BOUNCE as f64 / RATE);
    project.calibration.origin = Some(Point::new(100.0, 400.0));
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(PIXELS_PER_METRE, 0.0),
        length: 1.0,
    });
    project.calibration.unit = "m".into();
    let mut ball = TrackedObject::new("Ball");
    for frame in 0..45 {
        let up = PIXELS_PER_METRE * height(real(frame));
        let place = Point::new(100.0 + 3.0 * frame as f64, 400.0 - up);
        ball.marks
            .insert(frame, Mark::by_hand(frame as f64 / RATE, place, 5.0));
    }
    project.objects.push(ball);
    project
}

/// The flight after the bounce, by the times of the file.
const RISE: FitChoice = FitChoice {
    axis: Axis::Y,
    model: Model::Parabola,
    between: Some((21.0 / RATE, 40.0 / RATE)),
};

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

fn drawn(project: &Project, choice: FitChoice) -> Graph {
    let graph = Graph::of_fit(&analyse(project), choice, Decimal::Point);
    graph.unwrap().0
}

#[test]
fn a_line_covers_only_the_part_that_was_fitted() {
    let project = bounce();
    let graph = drawn(&project, RISE);
    let best = graph.best_fit.as_ref().unwrap();
    let (first, last) = (best.curve[0], best.curve[best.curve.len() - 1]);
    assert!((first.0 - real(21)).abs() < 1e-9, "{first:?}");
    assert!((last.0 - real(40)).abs() < 1e-9, "{last:?}");
    for (t, y) in &best.curve {
        assert!((y - height(*t)).abs() < 1e-6, "{t}: {y}");
    }
    assert!((best.values[2].value.value() + 9.81).abs() < 1e-6);
    // Through the fall as well it would reach this low and stretch the axis.
    let lowest = best.curve.iter().map(|p| p.1).fold(0.0, f64::min);
    assert!(lowest > -0.01, "{lowest}");
    assert!(svg(&analyse(&project).table(), &graph, Decimal::Point).is_ok());
    // Without a choice of part the line goes through every point.
    let whole = drawn(
        &project,
        FitChoice {
            between: None,
            ..RISE
        },
    );
    let curve = whole.best_fit.unwrap().curve;
    assert!((curve[0].0 - real(0)).abs() < 1e-9);
    assert!((curve[curve.len() - 1].0 - real(44)).abs() < 1e-9);
}

#[test]
fn a_point_left_out_is_shown_but_not_used() {
    let mut project = bounce();
    let slipped = project.objects[0].marks.get_mut(&30).unwrap();
    slipped.pixel = slipped.pixel + Point::new(0.0, 60.0);
    project.objects[0].left_out = [30, 50].into();
    let mut without = project.clone();
    without.objects[0].marks.remove(&30);

    let (analysis, expected) = (analyse(&project), analyse(&without));
    assert_eq!(analysis.rows, expected.rows);
    assert_eq!(analysis.fit(RISE), expected.fit(RISE));

    let table = analysis.table();
    assert_eq!((table.rows(), expected.table().rows()), (45, 44));
    let marked: Vec<usize> = (0..45).filter(|&row| table.is_left_out(row)).collect();
    assert_eq!(marked, [30]);
    let value = |q: Quantity| table.columns()[q.column()].value(30);
    let y = value(Quantity::Y).unwrap();
    assert!((y.value() - (height(real(30)) - 60.0 / PIXELS_PER_METRE)).abs() < 1e-9);
    assert_eq!(y.half(), None);
    assert_eq!((value(Quantity::Vy), value(Quantity::Ay)), (None, None));
    let time = table.columns()[Analysis::TIME_COLUMN].value(30).unwrap();
    assert!((time.value() - real(30)).abs() < 1e-9);

    let drawing = svg(&table, &drawn(&project, RISE), Decimal::Point).unwrap();
    assert!(drawing.contains("Left out (1)"));
    let text = csv(&table, Decimal::Point);
    assert!(text.lines().next().unwrap().contains("left out"), "{text}");
}

#[test]
fn a_point_outside_the_part_of_the_video_in_use_is_not_shown() {
    let mut project = bounce();
    project.objects[0].left_out = [2, 30].into();
    project.range = Some(tracker_core::project::ClipRange {
        start: 10,
        end: 44,
        step: std::num::NonZeroUsize::MIN,
    });
    let frames: Vec<usize> = analyse(&project).left_out.iter().map(|p| p.frame).collect();
    assert_eq!(frames, [30]);
}

#[test]
fn a_curve_has_the_same_names_wherever_it_is_shown() {
    let project = bounce();
    for (axis, symbol) in [(Axis::X, "x"), (Axis::Y, "y")] {
        for model in [Model::Line, Model::Parabola] {
            let choice = FitChoice {
                axis,
                model,
                ..RISE
            };
            let best = drawn(&project, choice).best_fit.unwrap();
            assert_eq!(best.equation, format!("{symbol} = {}", choice.equation()));
            assert_eq!(best.values[0].symbol, format!("{symbol}0"));
            let names = choice.parameters().into_iter().map(|(name, ..)| name);
            assert!(names.eq(best.values.iter().map(|v| v.symbol.clone())));
        }
    }
}

#[test]
fn a_name_never_stands_for_two_things() {
    assert_eq!(Model::Parabola.equation_for("y"), "y0 + v0 t + a t^2 / 2");
    // The start of a velocity `v` cannot be `v0`, as that is its slope.
    for symbol in ["v", "", "two words"] {
        assert_eq!(
            Model::Parabola.equation_for(symbol),
            Model::Parabola.equation()
        );
    }
    assert_eq!(Model::Line.parameters_for("p")[0].0, "p0");
    assert_eq!(
        Model::DampedSine.equation_for("y"),
        Model::DampedSine.equation()
    );
}

/// Lines of a workbook's page about how it was made: a name, and words.
fn page(table: &Table, graph: Option<&Graph>) -> Vec<(String, String)> {
    let file = xlsx(table, &Origin::default(), graph).unwrap();
    let mut book: Xlsx<_> = calamine::open_workbook_from_rs(Cursor::new(file)).unwrap();
    let page = book.worksheet_range("About").unwrap();
    let line = |row: &[calamine::Data]| (row[0].to_string(), row[1].to_string());
    page.rows().map(line).collect()
}

/// The words there about uncertainties.
fn about(table: &Table) -> String {
    let page = page(table, None).into_iter();
    let mut found = page.filter(|(name, _)| name == "Uncertainty");
    found.next().unwrap().1
}

/// The words of a drawing in the order they are drawn, one space between them.
fn printed(drawing: &str) -> String {
    let texts = drawing.split("<text").skip(1);
    let words = texts.filter_map(|text| text.split_once('>')?.1.split_once('<'));
    words.map(|(words, _)| words).collect::<Vec<_>>().join(" ")
}

#[test]
fn doubts_are_said_once_wherever_the_curve_is() {
    let project = bounce();
    let analysis = analyse(&project);
    let mut fit = analysis.fit(RISE).unwrap();
    fit.doubts = vec![Doubt::TooShort, Doubt::Misses];
    let table = analysis.table_with_fit(RISE, &fit);
    let mut graph = drawn(&project, RISE);
    let between = analysis.fitted_between(RISE);
    let best_fit = BestFit::new(&fit, &table, graph.x, graph.y, between, Decimal::Point);
    graph.best_fit = Some(best_fit.unwrap());
    let left_over = Graph::of_left_over(&table).unwrap();
    let draw = |graph| printed(&svg(&table, graph, Decimal::Point).unwrap());
    let page = page(&table, Some(&graph));
    let page: Vec<String> = page.into_iter().map(|(_, words)| words).collect();
    let warning = format!("Warning: {}", Doubt::Misses);
    for (text, uncertainty) in [
        (csv(&table, Decimal::Point), "± is half the width"),
        (clipboard(&table, Decimal::Point), "± is half the width"),
        (page.join("\n"), "± is half the width"),
        (draw(&graph), "Error bars show"),
        (draw(&left_over), "Error bars show"),
    ] {
        // The warning, what ± means, and then what helps to read it.
        let order = [warning.as_str(), uncertainty, &Doubt::TooShort.to_string()];
        let places = order.map(|words| text.find(words));
        assert!(places.iter().all(Option::is_some), "{order:?} in {text}");
        assert!(places.is_sorted(), "{places:?} in {text}");
        assert_eq!(text.matches(&Doubt::Misses.to_string()).count(), 1);
        assert_eq!(text.matches(order[2]).count(), 1);
    }
    // A sound fit raises none, and results without a curve have none to raise.
    for table in [
        analysis.table(),
        analysis.table_with_fit(RISE, &{
            let mut sound = fit.clone();
            sound.doubts.clear();
            sound
        }),
    ] {
        assert!(!csv(&table, Decimal::Point).contains("Warning"));
    }
}

#[test]
fn what_is_left_over_is_drawn_about_a_level_line() {
    let analysis = analyse(&bounce());
    let line = FitChoice {
        model: Model::Line,
        ..RISE
    };
    let table = analysis.table_with_fit(line, &analysis.fit(line).unwrap());
    let graph = Graph::of_left_over(&table).unwrap();
    let curve = &graph.best_fit.as_ref().unwrap().curve;
    let [(first, 0.0), (last, 0.0)] = curve[..] else {
        panic!("{curve:?}");
    };
    assert!((first - real(21)).abs() < 1e-9 && (last - real(40)).abs() < 1e-9);
    let words = printed(&svg(&table, &graph, Decimal::Point).unwrap());
    let title = "Is there a pattern in these, or are they scattered?";
    assert!(words.starts_with(title), "{words}");
    assert!(
        words.contains("The curve") && !words.contains("Best fit"),
        "{words}"
    );
    assert!(words.contains("Distance from the curve / m"), "{words}");
    assert!(xlsx(&table, &Origin::default(), Some(&graph)).is_ok());
    // Without a curve there is nothing left over.
    let error = Graph::of_left_over(&analysis.table()).unwrap_err();
    assert_eq!(error, GraphError::NoPoints);
}

#[test]
fn what_the_scale_leaves_uncertain_is_said_wherever_uncertainties_are() {
    let scaled = bounce();
    let mut unscaled = scaled.clone();
    unscaled.calibration.scale = None;
    let sentence = analyse(&scaled).not_covered;
    for (project, has_scale) in [(&scaled, true), (&unscaled, false)] {
        let analysis = analyse(project);
        let table = analysis.table();
        let drawing = svg(&table, &drawn(project, RISE), Decimal::Point).unwrap();
        assert_eq!(printed(&drawing).contains(&sentence), has_scale);
        // In lines, not in smaller print.
        let first = drawing
            .lines()
            .find(|line| line.contains("The uncertainty does"));
        assert_eq!(first.is_some(), has_scale);
        assert!(first.is_none_or(|line| line.contains("font-size=\"15.00\"")));
        let shown = analysis.about_uncertainties();
        let covers = shown.strip_prefix("± gives a 95 % interval. ").unwrap();
        assert_eq!(covers.contains(&sentence), has_scale);
        let said = about(&table);
        let start = "Each number in a column headed ± is half the width of a 95 % interval.";
        assert_eq!(said, format!("{start} {covers}"));
        // Choosing and sorting columns must not lose it.
        let y = Quantity::Y.column();
        let part = table.choose(&[Analysis::TIME_COLUMN, y]).unwrap();
        assert_eq!(about(&part.sorted_by(1, Direction::Down).unwrap()), said);
        // A graph without any uncertainty has nothing to explain.
        let bare = Graph {
            y: 0,
            x: Analysis::TIME_COLUMN,
            ..Graph::default()
        };
        let drawing = svg(&table, &bare, Decimal::Point).unwrap();
        assert!(!drawing.contains("covered"));
    }
}

#[test]
fn too_few_points_is_said_in_words() {
    let choice = FitChoice {
        between: Some((21.0 / RATE, 22.0 / RATE)),
        ..RISE
    };
    let error = Graph::of_fit(&analyse(&bounce()), choice, Decimal::Point).unwrap_err();
    assert_eq!(error, GraphError::Fit(FitError::TooFewPoints(4)));
}

/// A spreadsheet's own line through them would have far too small an uncertainty.
const NEIGHBOURS: &str = "Neighbouring speeds are worked out from some of the same marks, and so \
    are neighbouring accelerations. A line fitted to them in a spreadsheet looks more certain \
    than it is. For a gradient with a more reliable ±, fit a curve to the positions in Open \
    Physics Tracker.";

#[test]
fn speeds_and_accelerations_come_with_a_warning_about_fitting_them() {
    let table = analyse(&bounce()).table();
    let only = |quantities: &[Quantity]| {
        let columns: Vec<usize> = quantities.iter().map(|q| q.column()).collect();
        table.choose(&columns).unwrap()
    };
    let mut two_marks = bounce();
    two_marks.objects[0].marks.retain(|frame, _| *frame < 2);
    for (table, times) in [
        (table.clone(), 1),
        (table.sorted_by(0, Direction::Down).unwrap(), 1),
        (only(&[Quantity::Y, Quantity::Vy]), 1),
        (only(&[Quantity::Ay]), 1),
        (only(&[Quantity::X, Quantity::Y]), 0),
        // Too few for any speed.
        (analyse(&two_marks).table(), 0),
    ] {
        let page: Vec<String> = page(&table, None).into_iter().map(|line| line.1).collect();
        for text in [
            csv(&table, Decimal::Point),
            clipboard(&table, Decimal::Point),
            page.join("\n"),
        ] {
            assert_eq!(text.matches(NEIGHBOURS).count(), times, "{text}");
        }
    }
}

#[test]
fn a_graph_of_speeds_or_accelerations_has_that_warning_above_it() {
    let table = analyse(&bounce()).table();
    let time = Analysis::TIME_COLUMN;
    let [x, y, vy, speed, ay] = [
        Quantity::X,
        Quantity::Y,
        Quantity::Vy,
        Quantity::Speed,
        Quantity::Ay,
    ]
    .map(Quantity::column);
    let mut wordy = table.columns().to_vec();
    for column in &mut wordy {
        column.symbol = String::new();
        column.name = format!("{} of the ball in the sports hall ", column.name).repeat(4);
    }
    let wordy = Table::new(wordy).unwrap();
    for (x, y, times) in [
        (time, vy, 1),
        (time, speed, 1),
        (time, ay, 1),
        (vy, y, 1),
        (speed, ay, 1),
        (time, y, 0),
        (x, y, 0),
    ] {
        for (table, title) in [(&table, ""), (&wordy, "A ball that bounces twice ")] {
            let graph = Graph {
                title: title.repeat(8),
                x,
                y,
                best_fit: None,
            };
            let drawing = svg(table, &graph, Decimal::Point).unwrap();
            let words = printed(&drawing);
            assert_eq!(words.matches(NEIGHBOURS).count(), times, "{words}");
            words_are_above_the_axes(&drawing);
            for width in [200, 800] {
                let file = png(table, &graph, Decimal::Point, width).unwrap();
                nothing_reaches_the_edge(&file);
            }
        }
    }
}

/// And as large as the numbers on the axes, not squeezed to fit.
fn words_are_above_the_axes(drawing: &str) {
    let drawing = Document::parse(drawing).unwrap();
    let nodes = || drawing.descendants();
    // The only dark path goes down the left axis and then along the bottom.
    let dark = |n: &roxmltree::Node| n.attribute("stroke") == Some("#111111");
    let axes = nodes().find(dark).unwrap().attribute("d").unwrap();
    let top = axes.split([' ', 'V']).nth(1).unwrap();
    let top: f64 = top.parse().unwrap();
    let texts = nodes().filter(|n| n.has_tag_name("text"));
    let words: Vec<_> = texts
        .filter(|n| n.attribute("text-anchor").is_none())
        .collect();
    assert!(!words.is_empty());
    for text in words {
        let read = |name| text.attribute(name).unwrap().parse::<f64>().unwrap();
        let size = read("font-size");
        assert_eq!(size, 15.0, "{:?}", text.text());
        // Tails of letters go about a quarter of their size below the line.
        assert!(read("y") + 0.25 * size < top, "{:?}", text.text());
    }
}

/// What is cut off, or nearly, leaves a mark in the outermost pixels.
fn nothing_reaches_the_edge(file: &[u8]) {
    let mut reader = png::Decoder::new(Cursor::new(file)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let (width, height) = (info.width as usize, info.height as usize);
    let edge = width / 100;
    for (n, pixel) in pixels[..info.buffer_size()].chunks(4).enumerate() {
        let (x, y) = (n % width, n / width);
        let is_edge = x.min(width - 1 - x) < edge || y.min(height - 1 - y) < edge;
        assert!(!is_edge || pixel == [255; 4], "{x}, {y} of {width}");
    }
}

/// The bounce with the ball followed after it, and four places there to be checked. The
/// first of them is left out.
fn doubtful() -> Project {
    let mut project = bounce();
    let ball = &mut project.objects[0];
    for (frame, mark) in ball.marks.range_mut(BOUNCE + 1..) {
        mark.run = Some(0);
        mark.cov = Cov2::round(if *frame == BOUNCE + 1 { 0.0 } else { 0.1 });
    }
    ball.to_check = [30, 31, 32, 33].into();
    ball.left_out = [30].into();
    project
}

#[test]
fn places_to_check_are_marked_wherever_results_are_shown() {
    let project = doubtful();
    assert_eq!(project.to_check(0), [31, 32, 33]);
    let analysis = analyse(&project);
    let (fit, _) = analysis.fit_with_notes(RISE).unwrap();
    let table = analysis.table_with_fit(RISE, &fit);
    let graph = drawn(&project, RISE);
    let warning = format!("Warning: {}", analysis.unchecked(RISE).unwrap());
    assert!(warning.contains(" 3 places "), "{warning}");
    let near = "Speeds and accelerations near them use them too.";
    let page: Vec<String> = page(&table, Some(&graph))
        .into_iter()
        .map(|l| l.1)
        .collect();
    for text in [
        csv(&table, Decimal::Point),
        clipboard(&table, Decimal::Point),
        page.join("\n"),
    ] {
        assert_eq!(text.matches(&warning).count(), 1, "{text}");
        assert_eq!(text.matches(near).count(), 1, "{text}");
    }
    let left_over = Graph::of_left_over(&table).unwrap();
    for graph in [&graph, &left_over] {
        let words = printed(&svg(&table, graph, Decimal::Point).unwrap());
        assert_eq!(words.matches(&warning).count(), 1, "{words}");
        assert!(words.contains("To check (3)"), "{words}");
    }
    // Without a curve there is nothing to warn about, but the places stay marked, also when
    // columns are chosen and rows sorted.
    let sorted = analysis.table().sorted_by(0, Direction::Down).unwrap();
    let chosen = sorted.choose(&[0, Quantity::Vy.column()]).unwrap();
    let text = clipboard(&chosen, Decimal::Point);
    assert!(!text.contains("Warning") && text.contains(near), "{text}");
    let mut lines = text
        .lines()
        .map(|line| line.split('\t').collect::<Vec<_>>());
    let head = lines.next().unwrap();
    let column = head.iter().position(|h| *h == "Check this place").unwrap();
    let mut marked = Vec::new();
    for cells in lines {
        // Never "no", which would vouch for the others.
        assert!(["yes", ""].contains(&cells[column]), "{cells:?}");
        if cells[column] == "yes" {
            marked.push(cells[0].to_owned());
        }
    }
    assert_eq!(marked, ["33", "32", "31"]);
    // Nothing of this once they have been confirmed.
    let mut project = project;
    project.confirm(0, &[31, 32, 33]);
    let analysis = analyse(&project);
    let table = analysis.table_with_fit(RISE, &fit);
    let drawing = svg(&table, &drawn(&project, RISE), Decimal::Point).unwrap();
    for text in [csv(&table, Decimal::Point), printed(&drawing)] {
        let lower = text.to_lowercase();
        assert!(
            !lower.contains("check") && !text.contains("Warning"),
            "{text}"
        );
    }
}

/// The marks in the part of a drawing with the axes, as elements without colour or place.
fn shapes(drawing: &str) -> Vec<String> {
    let drawing = Document::parse(drawing).unwrap();
    let marks = drawing.descendants().filter(|n| {
        n.has_tag_name("circle")
            || n.attribute("stroke-width") == Some("2")
            || n.attribute("d").is_some_and(|d| d.ends_with('Z'))
    });
    let shape = |n: roxmltree::Node| {
        let path = n.attribute("d").unwrap_or("circle");
        let steps = path.split_once('l').map_or(path, |(_, steps)| steps);
        format!(
            "{steps} {}",
            n.attribute("fill").map_or("", |fill| {
                if fill == "#ffffff" {
                    "hollow"
                } else {
                    "filled"
                }
            })
        )
    };
    marks.map(shape).collect()
}

#[test]
fn places_to_check_differ_without_colour() {
    let project = doubtful();
    let table = analyse(&project).table();
    let graph = Graph {
        x: Analysis::TIME_COLUMN,
        y: Quantity::Y.column(),
        ..Graph::default()
    };
    let shapes = shapes(&svg(&table, &graph, Decimal::Point).unwrap());
    let count = |shape: &str| shapes.iter().filter(|s| s.contains(shape)).count();
    // One of each more, as a sample beside its name.
    assert_eq!(count("circle filled"), 45 - 4 + 1);
    assert_eq!(count("Z hollow"), 3 + 1);
    let crosses = shapes.iter().filter(|s| s.contains('M')).count();
    assert_eq!(crosses, 1 + 1);
    // In a small grey picture, dots are dark in the middle and triangles are not.
    let file = png(&table, &graph, Decimal::Point, 400).unwrap();
    let mut reader = png::Decoder::new(Cursor::new(file)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    let grey = |x: f64, y: f64| {
        let at = 4 * (y as usize * info.width as usize + x as usize);
        pixels[at..at + 3]
            .iter()
            .map(|&c| u32::from(c))
            .sum::<u32>()
            / 3
    };
    let drawing = svg(&table, &graph, Decimal::Point).unwrap();
    let drawing = Document::parse(&drawing).unwrap();
    let number = |text: Option<&str>| text.unwrap().parse::<f64>().unwrap() / 2.0;
    for node in drawing.descendants() {
        if node.has_tag_name("circle") {
            let at = grey(number(node.attribute("cx")), number(node.attribute("cy")));
            assert!(at < 100, "{at}");
        } else if let Some(path) = node.attribute("d").filter(|d| d.ends_with('Z')) {
            let start = path[1..].split('l').next().unwrap();
            let (x, top) = start.split_once(' ').unwrap();
            let at = grey(number(Some(x)), number(Some(top)) + 3.0);
            assert!(at > 180, "{at}");
        }
    }
}
