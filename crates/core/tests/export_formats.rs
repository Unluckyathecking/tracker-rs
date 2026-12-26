//! What every format in the list has to do. A new one is tested here by itself.

mod common;

use std::collections::BTreeSet;
use std::io::{Cursor, Read};
use std::path::Path;
use tracker_core::export::{FORMATS, Format, Origin};
use tracker_core::fit::Doubt;
use tracker_core::table::{CHECK, Column, Coverage, Table, Value};

fn origin() -> Origin {
    Origin {
        notes: vec!["=1+1".into()],
        ..Origin::default()
    }
}

fn made(format: &Format, table: &Table) -> Vec<u8> {
    let made = (format.write)(table, &origin());
    made.unwrap_or_else(|why| panic!("{}: {why}", format.ending))
}

/// The XML files inside, if it is a zip archive.
fn inside(file: &[u8]) -> Option<Vec<String>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).ok()?;
    let parts = (0..archive.len()).map(|k| {
        let mut text = String::new();
        let mut part = archive.by_index(k).unwrap();
        part.read_to_string(&mut text).unwrap();
        text
    });
    Some(parts.collect())
}

/// All the words and numbers in a file.
fn words(file: &[u8]) -> String {
    let Some(parts) = inside(file) else {
        return String::from_utf8(file.to_vec()).unwrap();
    };
    let mut words = String::new();
    for part in parts {
        let part = roxmltree::Document::parse(&part).unwrap();
        for text in part.descendants().filter_map(|node| node.text()) {
            words += text;
            words.push('\n');
        }
    }
    words
}

/// With rows left out and to check, a value whose ± is not known, a warning, an
/// explanation, the note of a column and words on what ± covers.
fn doubtful() -> Table {
    let table = common::throw();
    let mut columns = table.columns().to_vec();
    columns[1].note = "What to know before using these heights.".into();
    let unknown = (0..table.rows()).map(|row| Value::new(row as f64, None).map(Value::not_known));
    columns.push(Column::numbers("Tape", "d", "m", unknown));
    let table = Table::new(columns).unwrap();
    let table = table.with_left_out(3, true).unwrap();
    table
        .with_to_check(6, true)
        .unwrap()
        .with_doubts(vec![Doubt::HardlyMoved, Doubt::Linked])
        .with_coverage(Coverage {
            full: "It leaves out the lens.".into(),
            ..Coverage::default()
        })
}

#[test]
fn every_format_says_all_there_is_to_say() {
    let table = doubtful();
    for format in FORMATS {
        let words = words(&made(format, &table));
        let has = |wanted: &str| assert!(words.contains(wanted), "{}: {wanted}", format.ending);
        for heading in ["t / s", "y / m", "± y / m", "± v / m s⁻¹", "± d / m"] {
            has(heading);
        }
        for column in table.columns() {
            for value in (0..table.rows()).filter_map(|row| column.value(row)) {
                has(&value.value().to_string());
                value.half().iter().for_each(|half| has(&half.to_string()));
            }
        }
        has("not known");
        has("left out");
        has(CHECK);
        has("yes");
        has(&format!("Warning: {}", Doubt::HardlyMoved));
        has(&Doubt::Linked.to_string());
        has("What to know before using these heights.");
        has("± allows for small errors in placing the object and your marks.");
        has("It leaves out the lens.");
        has("near where the object was lost");
    }
}

#[test]
fn every_format_warns_of_each_object_by_its_name() {
    let one = doubtful();
    let table = common::throw().with_warnings_of([("Ball", &one), ("Wall", &one)]);
    for format in FORMATS {
        let words = words(&made(format, &table));
        for name in ["Ball", "Wall"] {
            let warning = format!("Warning: {name}: {}", Doubt::HardlyMoved);
            assert!(words.contains(&warning), "{}: {warning}", format.ending);
            let lost = format!("{name}: Some places near where the object was lost");
            assert!(words.contains(&lost), "{}: {lost}", format.ending);
        }
    }
}

/// Names and units can come from a project that somebody else made.
#[test]
fn no_format_lets_text_run_as_a_formula() {
    let bad = [
        "=1+1",
        "\t=1+1",
        "@SUM(A1)",
        "+cmd|' /C calc'!A0",
        "-A1",
        "a,=1+1",
        "a;=1+1",
        "a\n=1+1",
        "\"=1+1",
        "=HYPERLINK(\"http://example.com\",\"x\")",
        "</t></si>=1+1",
    ];
    for text in bad {
        let column = Column::numbers(text, text, text, [Value::new(1.5, Some(0.5))]);
        let table = Table::new(vec![column.with_note(text), Column::text(text, [text])]).unwrap();
        let table = table.with_warnings_of([(text, &doubtful())]);
        for format in FORMATS {
            let file = made(format, &table);
            if let Some(parts) = inside(&file) {
                for part in parts {
                    let part = roxmltree::Document::parse(&part).unwrap();
                    let mut nodes = part.descendants();
                    // Formulas, and links that a click would follow.
                    let runs = nodes.find(|n| ["f", "hyperlink"].contains(&n.tag_name().name()));
                    assert_eq!(runs, None, "{}: {text:?}", format.ending);
                }
                continue;
            }
            let file = String::from_utf8(file).unwrap();
            let file = file.trim_start_matches('\u{feff}');
            for piece in file.split(['\n', '\r', '\t', ',', ';']) {
                let start = piece.trim_start_matches(|c: char| c == '"' || c.is_whitespace());
                let runs = start.starts_with(['=', '+', '-', '@']);
                assert!(!runs, "{}: {text:?} gives {piece:?}", format.ending);
            }
        }
    }
}

/// These two may not be in XML, and a file with one of them would not open at all.
#[test]
fn a_character_that_no_file_may_have_does_not_spoil_it() {
    let text = "Ball \u{fffe}\u{ffff}";
    let column = Column::numbers(text, text, "m", [Value::new(1.5, Some(0.5))]);
    let table = Table::new(vec![column.with_note(text), Column::text(text, [text])]).unwrap();
    let origin = Origin {
        video: text.into(),
        notes: vec![text.into()],
        ..Origin::default()
    };
    for format in FORMATS {
        let file = (format.write)(&table, &origin).unwrap();
        let spoilt = |part: &String| part.contains(['\u{fffe}', '\u{ffff}']);
        assert!(!inside(&file).unwrap_or_default().iter().any(spoilt));
        assert!(words(&file).contains("Ball"));
    }
}

#[test]
fn an_ending_stands_for_one_format() {
    let endings: BTreeSet<_> = FORMATS.iter().map(|format| format.ending).collect();
    assert_eq!(endings.len(), FORMATS.len());
    // Saving a table as before must not need another choice.
    assert_eq!(FORMATS[0].ending, "csv");
    for format in FORMATS {
        assert!(format.ending.chars().all(|c| c.is_ascii_lowercase()));
        for ending in [format.ending.to_owned(), format.ending.to_uppercase()] {
            let name = format!("a throw.1.{ending}");
            assert_eq!(Format::of(Path::new(&name)), Some(format));
        }
    }
    for name in ["throw", "csv", ".csv", "throw.motion", "throw.csv.bak"] {
        assert_eq!(Format::of(Path::new(name)), None, "{name}");
    }
}
