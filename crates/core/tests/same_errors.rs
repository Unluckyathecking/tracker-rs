//! The same value and uncertainty for the same thing in every export.

mod fall;

use calamine::{Data, Reader, Xlsx};
use fall::{FRAMES, QUANTITIES, analyse, check_table, curve, fall, value};
use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::export::{Graph, Origin, clipboard, csv, svg, xlsx};
use tracker_core::table::{Decimal, Table, Value};

/// The results of the fall, and its graph.
fn results() -> (Analysis, Table, Graph, Vec<Value>) {
    let project = fall();
    let (analysis, choice) = (analyse(&project), project.objects[0].fit.unwrap());
    let table = analysis.table_with_fit(choice, &analysis.fit(choice).unwrap());
    let (graph, _) = Graph::of_fit(&analysis, choice, Decimal::Point).unwrap();
    (analysis, table, graph, curve(&project))
}

/// An export that left out what neighbours share would show other numbers here.
#[test]
fn errors_that_places_share_can_be_seen() {
    let analysis = analyse(&fall());
    let differs = |frame: usize, quantity: Quantity| {
        let row = analysis.rows.iter().find(|row| row.frame == frame).unwrap();
        let own = quantity.of(&row.state).and_then(Value::measured).unwrap();
        let whole = value(&analysis, frame, quantity);
        let (own, whole) = (own.rounded(Decimal::Point), whole.rounded(Decimal::Point));
        assert_ne!(own, whole, "{quantity:?} in frame {frame}");
    };
    for frame in FRAMES {
        differs(frame, Quantity::Y);
    }
    // This is the scale, which matters most where the ball is fast.
    differs(50, Quantity::Vy);
    differs(50, Quantity::Speed);
}

#[test]
fn text_has_the_same_errors() {
    let (analysis, table, ..) = results();
    check_table(&csv(&table, Decimal::Point), ',', &analysis);
    check_table(&clipboard(&table, Decimal::Point), '\t', &analysis);
}

#[test]
fn a_drawing_has_the_same_errors() {
    let (analysis, table, mut graph, curve) = results();
    let drawing = svg(&table, &graph, Decimal::Point).unwrap();
    for (value, unit) in curve.iter().zip(["m", "m s⁻¹", "m s⁻²"]) {
        let number = value.rounded(Decimal::Point).replace('-', "−");
        let words = format!(" = ({number}) {unit}<");
        assert!(drawing.contains(&words), "{words} in {drawing}");
    }
    graph.best_fit = None;
    for quantity in QUANTITIES {
        graph.y = quantity.column();
        check_bars(
            &svg(&table, &graph, Decimal::Point).unwrap(),
            &analysis,
            quantity,
        );
    }
}

/// Middle and length of each error bar in a drawing, in the order of the table.
fn bars(drawing: &str) -> Vec<(f64, f64)> {
    let paths = drawing.split("<path d=\"").skip(1);
    let mut paths = paths.filter(|path| path.contains("stroke-width=\"1.2\"/>"));
    let path = paths.next().unwrap().split('"').next().unwrap();
    let ends = path.split('M').filter_map(|part| part.split_once('V'));
    let ends = ends.map(|(from, high)| {
        let low = from.split_once(' ').unwrap().1;
        (low.parse::<f64>().unwrap(), high.parse::<f64>().unwrap())
    });
    ends.map(|(low, high)| ((low + high) / 2.0, low - high))
        .collect()
}

fn check_bars(drawing: &str, analysis: &Analysis, quantity: Quantity) {
    let bars = bars(drawing);
    // The place that is zero has no error, and so no bar.
    let has_bar = |frame: &usize| {
        let row = analysis.rows.iter().find(|row| row.frame == *frame);
        let found = row.and_then(|row| analysis.value(row, quantity));
        found.is_some_and(|found| found.sigma > 0.0)
    };
    let frames: Vec<usize> = analysis.rows.iter().map(|row| row.frame).collect();
    let frames: Vec<usize> = frames.into_iter().filter(has_bar).collect();
    assert_eq!(bars.len(), frames.len());
    let drawn = FRAMES.map(|frame| {
        let at = frames.iter().position(|f| *f == frame).unwrap();
        (bars[at], value(analysis, frame, quantity))
    });
    let (first, last) = (drawn[0], drawn[FRAMES.len() - 1]);
    let scale = (last.0.0 - first.0.0) / (first.1.value() - last.1.value());
    for ((_, length), value) in drawn {
        let expected = 2.0 * value.half().unwrap() * scale;
        // Both ends are drawn to a hundredth.
        assert!(
            (length - expected).abs() < 0.02,
            "{quantity:?}: {length} {expected}"
        );
    }
}

#[test]
fn a_workbook_has_the_same_errors() {
    let (analysis, table, graph, curve) = results();
    let file = xlsx(&table, &Origin::default(), Some(&graph)).unwrap();
    let mut book: Xlsx<_> = calamine::open_workbook_from_rs(Cursor::new(&file[..])).unwrap();
    let data = book.worksheet_range("Data").unwrap();
    let line = |row: &[Data]| {
        let cells: Vec<String> = row.iter().map(Data::to_string).collect();
        cells.join("\t")
    };
    let lines: Vec<String> = data.rows().map(line).collect();
    check_table(&lines.join("\n"), '\t', &analysis);

    let sheet = book.worksheet_range("Graph").unwrap();
    let below = sheet.rows().skip_while(|row| row[2] != "± (95 %)");
    let number = |cell: &Data| cell.to_string().parse::<f64>().unwrap();
    let written = below.skip(1).take(curve.len());
    let written = written.map(|row| Value::new(number(&row[1]), Some(number(&row[2]))).unwrap());
    let rounded = |value: Value| value.rounded(Decimal::Point);
    let written: Vec<String> = written.map(rounded).collect();
    let expected: Vec<String> = curve.into_iter().map(rounded).collect();
    assert_eq!(written, expected);

    // The bars of the chart are the cells that were just read.
    let headings = data.rows().next().unwrap();
    let is_error = |cell: &Data| cell.to_string().starts_with("± y / m");
    let column = headings.iter().position(is_error).unwrap();
    let letter = char::from(b'A' + u8::try_from(column).unwrap());
    let cells = format!("Data!${letter}$2:${letter}${}", table.rows() + 1);
    let mut archive = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    let mut chart = String::new();
    let mut part = archive.by_name("xl/charts/chart1.xml").unwrap();
    part.read_to_string(&mut chart).unwrap();
    let bars = chart.split_once("<c:errBars>").unwrap().1;
    let bars = bars.split_once("</c:errBars>").unwrap().0;
    assert_eq!(bars.matches(&cells).count(), 2, "{cells} in {bars}");
}

/// In made-up falls the true value is outside ± too often for that.
#[test]
fn nothing_says_that_the_uncertainty_is_a_95_percent_interval() {
    let (analysis, table, graph, _) = results();
    let choice = fall().objects[0].fit.unwrap();
    let copied = clipboard(&table, Decimal::Point);
    let headings: Vec<&str> = copied.lines().next().unwrap().split('\t').collect();
    let different: BTreeSet<&str> = headings.iter().copied().collect();
    assert_eq!(different.len(), headings.len(), "{headings:?}");

    let mut texts = vec![
        analysis.about_uncertainties(),
        analysis.about_fit(choice, &analysis.fit(choice).unwrap()),
        csv(&table, Decimal::Point),
        copied,
    ];
    texts.extend(analysis.notes.iter().cloned());
    let bars_only = Graph {
        best_fit: None,
        ..graph.clone()
    };
    // Frames have no error bars.
    let curve_only = Graph {
        y: 0,
        ..graph.clone()
    };
    for graph in [&graph, &bars_only, &curve_only] {
        let drawing = svg(&table, graph, Decimal::Point).unwrap();
        let words = drawing.split("<text").skip(1);
        let words = words.filter_map(|text| text.split_once('>')?.1.split_once('<'));
        let words: Vec<&str> = words.map(|(words, _)| words).collect();
        texts.push(words.join(" "));
    }
    let file = xlsx(&table, &Origin::default(), Some(&graph)).unwrap();
    let mut archive = zip::ZipArchive::new(Cursor::new(&file[..])).unwrap();
    for k in 0..archive.len() {
        let mut part = Vec::new();
        archive.by_index(k).unwrap().read_to_end(&mut part).unwrap();
        texts.push(String::from_utf8_lossy(&part).into_owned());
    }
    let wrong: Vec<&String> = texts.iter().filter(|text| text.contains("95 %")).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
