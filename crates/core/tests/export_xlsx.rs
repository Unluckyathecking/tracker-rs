//! Workbooks, read back with a separate reader and as the XML inside.

mod common;

use calamine::{Data, Range, Reader, Xlsx};
use std::io::{Cursor, Read};
use tracker_core::export::{BestFit, FitValue, Graph, GraphError, Origin, WorkbookError, xlsx};
use tracker_core::fit::Doubt;
use tracker_core::table::{Column, Table, Value};

fn origin() -> Origin {
    Origin {
        video: "throw.mp4".into(),
        scale: "1.00 m is 512.3 pixels".into(),
        frame_rate: "60 frames a second".into(),
        smoothing: String::new(),
        notes: vec!["=1+1 is only a note".into()],
    }
}

fn graph() -> Graph {
    Graph {
        title: "Go!A1".into(),
        x: 0,
        y: 1,
        best_fit: Some(BestFit {
            equation: "y = y0 + v t".into(),
            values: vec![FitValue {
                symbol: "y0".into(),
                unit: "m".into(),
                value: Value::new(1.234567, Some(0.012)).unwrap(),
            }],
            curve: vec![(0.0, 1.25), (0.5, 2.5), (1.0, 1.0 / 3.0)],
            doubts: Vec::new(),
        }),
    }
}

fn sheet(file: &[u8], name: &str) -> Range<Data> {
    let mut book: Xlsx<_> = calamine::open_workbook_from_rs(Cursor::new(file.to_vec())).unwrap();
    book.worksheet_range(name).unwrap()
}

/// A file from inside the workbook, which is a zip archive of XML.
fn part(file: &[u8], name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut text = String::new();
    archive
        .by_name(name)
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn at(range: &Range<Data>, row: usize, column: usize) -> Data {
    let cell = range.get_value((row as u32, column as u32));
    cell.cloned().unwrap_or_default()
}

fn number(value: Option<f64>) -> Data {
    value.map_or(Data::Empty, Data::Float)
}

#[test]
fn the_data_sheet_holds_full_numbers_and_plain_text() {
    let table = common::throw();
    let file = xlsx(&table, &origin(), None).unwrap();
    let data = sheet(&file, "Data");
    let headings: Vec<String> = (0..7).map(|c| at(&data, 0, c).to_string()).collect();
    let expected = [
        "t / s",
        "y / m",
        "± y / m",
        "v / m s⁻¹",
        "± v / m s⁻¹",
        "Note",
        "left out",
    ];
    assert_eq!(headings, expected);
    for row in 0..table.rows() {
        let value = |c: usize| table.columns()[c].value(row);
        let expected = [
            value(0).map(Value::value),
            value(1).map(Value::value),
            value(1).and_then(Value::half),
            value(2).map(Value::value),
            value(2).and_then(Value::half),
        ];
        for (column, expected) in expected.into_iter().enumerate() {
            assert_eq!(
                at(&data, row + 1, column),
                number(expected),
                "{row} {column}"
            );
        }
    }
    assert_eq!(at(&data, 2, 5), Data::String("=1+1".into()));
    assert_eq!(at(&data, 5, 5), Data::String("@SUM(A1:A3)".into()));
    assert_eq!(at(&data, 4, 6), Data::String("yes".into()));
    let xml = part(&file, "xl/worksheets/sheet1.xml");
    assert!(!xml.contains("<f>"), "a formula among the data");
    assert!(xml.contains("state=\"frozen\"") && xml.contains("ySplit=\"1\""));
}

/// A cell marked as shared text is never worked out, whatever it starts with, so
/// it needs no apostrophe.
#[test]
fn text_is_stored_as_text_cells() {
    let notes = [
        "=1+1",
        "a;\"=1+1;b",
        "a,\"=1+1,b",
        "a;+1,5*cmd|' /C calc'!A0;b",
        "-5",
        "@A1",
    ];
    let table = Table::new(vec![Column::text("=A1", notes)]).unwrap();
    let file = xlsx(&table, &Origin::default(), None).unwrap();
    let data = sheet(&file, "Data");
    for (row, text) in ["=A1"].iter().chain(&notes).enumerate() {
        assert_eq!(at(&data, row, 0), Data::String((*text).into()));
    }
    let xml = part(&file, "xl/worksheets/sheet1.xml");
    let xml = roxmltree::Document::parse(&xml).unwrap();
    let named = |name| {
        xml.descendants()
            .filter(move |n| n.tag_name().name() == name)
    };
    assert_eq!(named("c").count(), notes.len() + 1);
    assert!(named("c").all(|cell| cell.attribute("t") == Some("s")));
    assert_eq!(named("f").count(), 0);
}

#[test]
fn the_workbook_says_how_it_was_made() {
    let file = xlsx(&common::throw(), &origin(), None).unwrap();
    let about = sheet(&file, "About");
    let lines: Vec<(String, String)> = about
        .rows()
        .map(|r| (r[0].to_string(), r[1].to_string()))
        .collect();
    let line = |name: &str| &lines.iter().find(|l| l.0 == name).unwrap().1;
    assert!(line("Made with").starts_with("Open Physics Tracker 0."));
    assert_eq!(line("Scale"), "1.00 m is 512.3 pixels");
    assert_eq!(line("Smoothing"), "Not recorded");
    assert_eq!(line("Note"), "=1+1 is only a note");
    assert!(line("Uncertainty").starts_with("± allows for small errors"));
    assert!(line("Left out").contains("not used"));
}

#[test]
fn the_graph_uses_the_rows_that_are_not_left_out() {
    let table = common::throw();
    let file = xlsx(&table, &origin(), Some(&graph())).unwrap();
    let sheet = sheet(&file, "Graph");
    let missing = Data::Error(calamine::CellErrorType::NA);
    for row in 0..table.rows() {
        let height = table.columns()[1]
            .value(row)
            .map(|v| Data::Float(v.value()));
        let height = height.unwrap_or(missing.clone());
        let (used, left_out) = if table.is_left_out(row) {
            (missing.clone(), height)
        } else {
            (height, missing.clone())
        };
        assert_eq!(at(&sheet, row + 1, 14), used, "{row}");
        assert_eq!(at(&sheet, row + 1, 15), left_out, "{row}");
    }
    let xml = part(&file, "xl/worksheets/sheet2.xml");
    assert!(xml.contains("IF(OR(Data!A2=\"\",Data!B2=\"\",Data!G2=\"yes\"),NA(),Data!B2)"));
    // The curve, and a value of the fit under the graph.
    assert_eq!(at(&sheet, 3, 17), Data::Float(1.0 / 3.0));
    let found: Vec<String> = (0..4).map(|c| at(&sheet, 29, c).to_string()).collect();
    assert_eq!(found, ["y₀", "1.234567", "0.012", "m"]);

    // Only the graph and those values are printed, on one page.
    assert!(part(&file, "xl/workbook.xml").contains("Graph!$A$1:$N$30"));
    assert!(xml.contains("fitToPage=\"1\""));

    let chart = part(&file, "xl/charts/chart1.xml");
    for expected in [
        "Data!$A$2:$A$13",
        "Graph!$O$2:$O$13",
        "Graph!$P$2:$P$13",
        "Data!$C$2:$C$13",
        "Graph!$R$2:$R$4",
        "Best fit: y = y₀ + v t",
        "> Go!A1 <",
        ">t / s<",
        ">y / m<",
    ] {
        assert!(chart.contains(expected), "{expected}");
    }
}

#[test]
fn what_to_know_first_is_on_the_page_with_the_graph() {
    let mut columns = common::throw().columns().to_vec();
    columns[1].note = "What to know before using these heights. ".repeat(7);
    columns[2].note = "About a column that is not drawn.".into();
    let table = Table::new(columns).unwrap();
    let note = table.columns()[1].note.clone();
    let warning = format!("Warning: {}", Doubt::Misses);
    for (doubts, words) in [
        (
            vec![Doubt::Linked],
            [note.clone(), Doubt::Linked.to_string()],
        ),
        (vec![Doubt::Linked, Doubt::Misses], [warning, note]),
    ] {
        let mut graph = graph();
        graph.best_fit.as_mut().unwrap().doubts = doubts;
        let file = xlsx(&table, &origin(), Some(&graph)).unwrap();
        let sheet = sheet(&file, "Graph");
        let page = part(&file, "xl/worksheets/sheet2.xml");
        let page = roxmltree::Document::parse(&page).unwrap();
        for (row, words) in words.iter().enumerate() {
            assert_eq!(at(&sheet, row, 0).to_string(), *words);
            // As wide as the graph, with a line for each 100 characters.
            let number = (row + 1).to_string();
            let across = format!("A{number}:N{number}");
            let mut nodes = page.descendants();
            assert!(nodes.any(|n| n.attribute("ref") == Some(&across)));
            let is_row = |n: &roxmltree::Node| {
                n.tag_name().name() == "row" && n.attribute("r") == Some(&number)
            };
            let height = page.descendants().find(is_row).unwrap().attribute("ht");
            let height: f64 = height.unwrap().parse().unwrap();
            assert!(height / 15.0 * 100.0 >= words.chars().count() as f64);
        }
        // The graph and the values of the fit move down, and are still on the paper.
        let place = part(&file, "xl/drawings/drawing1.xml");
        let from = place.split("</xdr:from>").next().unwrap();
        assert!(from.contains("<xdr:row>2</xdr:row>"), "{from}");
        assert_eq!(at(&sheet, 31, 0).to_string(), "y₀");
        assert!(part(&file, "xl/workbook.xml").contains("Graph!$A$1:$N$32"));
        // The numbers that are drawn stay where the graph looks for them.
        assert_eq!(at(&sheet, 1, 14), at(&self::sheet(&file, "Data"), 1, 1));
    }
}

/// The page may be all that is printed, so the line under the values has to be on it.
#[test]
fn a_warning_about_places_to_check_is_on_the_paper_above_and_below() {
    let table = common::throw().with_to_check(0, true).unwrap();
    let file = xlsx(&table, &origin(), Some(&graph())).unwrap();
    let sheet = sheet(&file, "Graph");
    let above = at(&sheet, 0, 0);
    assert!(above.to_string().starts_with("Warning: A place"), "{above}");
    // It moves the graph and the values one row down.
    assert_eq!(at(&sheet, 30, 0).to_string(), "y₀");
    assert_eq!(at(&sheet, 31, 0), above);
    assert!(part(&file, "xl/workbook.xml").contains("Graph!$A$1:$N$32"));
}

#[test]
fn a_table_without_left_out_rows_needs_no_marks() {
    let numbers = |unit| {
        Column::numbers(
            "x",
            "x",
            unit,
            (0..3).map(|i| Value::new(f64::from(i), None)),
        )
    };
    let table = Table::new(vec![numbers("m"), numbers("s")]).unwrap();
    let graph = Graph {
        y: 1,
        ..Graph::default()
    };
    let file = xlsx(&table, &Origin::default(), Some(&graph)).unwrap();
    assert_eq!(sheet(&file, "Data").width(), 2);
    let xml = part(&file, "xl/worksheets/sheet2.xml");
    assert!(xml.contains("IF(OR(Data!A2=\"\",Data!B2=\"\"),NA(),Data!B2)"));
    assert_eq!(at(&sheet(&file, "Graph"), 3, 14), Data::Float(2.0));
}

#[test]
fn a_crowded_graph_of_tiny_numbers_stays_readable() {
    let lengths = (0..300).map(|i| Value::new(1e-9 * f64::from(i), None));
    let times = (0..300).map(|i| Value::new(f64::from(i), None));
    let table = Table::new(vec![
        Column::numbers("Time", "t", "s", times),
        Column::numbers("Length", "d", "m", lengths),
    ]);
    let graph = Graph {
        y: 1,
        ..Graph::default()
    };
    let file = xlsx(&table.unwrap(), &Origin::default(), Some(&graph)).unwrap();
    let chart = part(&file, "xl/charts/chart1.xml");
    assert!(chart.contains("<c:size val=\"3\"/>"));
    assert!(chart.contains("formatCode=\"General\"") && chart.contains("formatCode=\"0.0##E+00\""));
}

#[test]
fn problems_are_explained() {
    let table = common::throw();
    let words = Graph {
        y: 3,
        ..Graph::default()
    };
    let error = xlsx(&table, &origin(), Some(&words)).unwrap_err();
    let expected = GraphError::NotNumbers("Note".into());
    assert_eq!(error, WorkbookError::Graph(expected));
    let long = Table::new(vec![Column::text("Note", ["a".repeat(40_000)])]).unwrap();
    let error = xlsx(&long, &origin(), None).unwrap_err();
    assert_eq!(error, WorkbookError::LongText);
}

/// A number as a spreadsheet writes it along an axis.
fn shown(number: f64, format: &str) -> String {
    let places = |digits: &str| digits.split_once('.').map_or(0, |(_, after)| after.len());
    match format.strip_suffix("E+00") {
        Some(digits) => format!("{number:.*e}", places(digits)),
        // Eleven characters, one of them the decimal point.
        None if format == "General" => {
            let whole = format!("{}", number.abs().trunc()).len();
            format!("{number:.*}", 10 - whole)
        }
        None => format!("{number:.*}", places(format)),
    }
}

/// The spreadsheet chooses the steps along its axes, so labels have to differ
/// whichever it takes.
#[test]
fn neighbouring_labels_differ_whatever_the_steps() {
    let ranges = [
        (2e6, 10.0),
        (2e6, 4e6),
        (0.0, 1e-9),
        (0.0, 5.0),
        (-3e9, 1.0),
        (0.5, 1e-7),
        (9.81, 1e-9),
        (999_995.0, 10.0),
        (9.99e6, 2e4),
        (1e-5, 1e-12),
    ];
    for (low, spread) in ranges {
        // The last row has no height, so it is not on the graph.
        let across = [low, low + spread / 2.0, low + spread, 1e12].map(|v| Value::new(v, None));
        let up = [across[0], across[1], across[2], None];
        let table = Table::new(vec![
            Column::numbers("x", "x", "m", across),
            Column::numbers("y", "y", "m", up),
        ]);
        let graph = Graph {
            y: 1,
            ..Graph::default()
        };
        let file = xlsx(&table.unwrap(), &Origin::default(), Some(&graph)).unwrap();
        let chart = part(&file, "xl/charts/chart1.xml");
        let formats: Vec<&str> = chart
            .split("<c:numFmt formatCode=\"")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        assert_eq!(formats.len(), 2);
        let finest = (spread / 20.0).log10().floor() as i32;
        let steps = (finest..finest + 3).flat_map(|p| [1, 2, 5].map(|d| (d, p)));
        for (digit, power) in steps {
            let step: f64 = format!("{digit}e{power}").parse().unwrap();
            if step < spread / 20.0 || step > spread {
                continue;
            }
            let first = (low / step).floor();
            let ticks = (0..24).map(|i| (first + f64::from(i)) * step);
            for format in &formats {
                let labels: Vec<String> = ticks.clone().map(|t| shown(t, format)).collect();
                let same = labels.windows(2).find(|pair| pair[0] == pair[1]);
                assert_eq!(same, None, "{low} {spread} {step} {format}");
            }
        }
    }
}

#[test]
fn a_table_too_big_for_a_spreadsheet_is_explained() {
    let error = |table: Table| xlsx(&table, &origin(), None).unwrap_err().to_string();
    let wide = vec![Column::text("Note", ["a"]); 16_385];
    let wide = error(Table::new(wide).unwrap());
    assert!(wide.contains("more columns than"), "{wide}");
    let long = Column::text("Note", vec![""; 1_048_576]);
    let long = error(Table::new(vec![long]).unwrap());
    assert!(long.contains("more rows than"), "{long}");
}

#[test]
fn the_workbook_says_what_does_not_follow_a_change() {
    let table = common::throw();
    let about = |graph: Option<&Graph>| {
        let file = xlsx(&table, &origin(), graph).unwrap();
        let cells = sheet(&file, "About");
        let words: Vec<String> = cells.rows().map(|r| r[1].to_string()).collect();
        words.join("\n")
    };
    let note = "moves its point on the graph, but the best-fit line and its values stay";
    assert!(about(Some(&graph())).contains(note));
    assert!(!about(None).contains(note));
}

/// So that nobody takes an estimate for a point that was measured.
#[test]
fn a_graph_of_estimates_says_so_and_has_hollow_points() {
    let number = |n: u32| Value::new(f64::from(n), None);
    let heights = || Column::numbers("Height", "", "m", (0..5).map(number));
    let chart = |heights: Column| {
        let times = Column::numbers("Time", "t", "s", (0..5).map(number));
        let table = Table::new(vec![times, heights]).unwrap();
        let graph = Graph {
            x: 0,
            y: 1,
            ..Graph::default()
        };
        let file = xlsx(&table, &origin(), Some(&graph)).unwrap();
        part(&file, "xl/charts/chart1.xml")
    };
    let label = "Estimated, not measured";
    let hollow = "<c:spPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/>";
    let (estimated, measured) = (chart(heights().of_estimates()), chart(heights()));
    assert!(estimated.contains(label) && estimated.contains(hollow));
    assert!(!estimated.contains("Measured"), "{estimated}");
    assert!(measured.contains("Measured"), "{measured}");
    assert!(!measured.contains(label) && !measured.contains(hollow));
}
