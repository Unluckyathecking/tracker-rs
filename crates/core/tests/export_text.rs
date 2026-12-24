//! Exported text, read back with a separate CSV reader.

mod common;

use tracker_core::export::{clipboard, csv};
use tracker_core::table::{Column, Decimal, Table, Value};

fn read(text: &str, separator: u8) -> Vec<Vec<String>> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(separator)
        .has_headers(false)
        .from_reader(text.as_bytes());
    // The reader refuses rows of unequal length.
    let rows: Result<Vec<_>, _> = reader.records().collect();
    let rows = rows.unwrap();
    rows.iter()
        .map(|row| row.iter().map(Into::into).collect())
        .collect()
}

/// Every value, in the order of the exported columns, against the text read.
fn assert_matches(table: &Table, rows: &[Vec<String>], comma: bool) {
    assert_eq!(rows.len(), table.rows() + 1);
    let number = |text: &str| {
        assert!(!(comma && text.contains('.')), "{text}");
        text.replace(',', ".").parse::<f64>().ok()
    };
    let (time, height, speed) = (
        &table.columns()[0],
        &table.columns()[1],
        &table.columns()[2],
    );
    for (r, row) in rows[1..].iter().enumerate() {
        let expected = [
            time.value(r).map(Value::value),
            height.value(r).map(Value::value),
            height.value(r).and_then(Value::half),
            speed.value(r).map(Value::value),
            speed.value(r).and_then(Value::half),
        ];
        let found: Vec<Option<f64>> = row[..5].iter().map(|f| number(f)).collect();
        assert_eq!(found, expected, "row {r}");
        assert_eq!(row[6], if table.is_left_out(r) { "yes" } else { "" });
    }
}

const HEADINGS: [&str; 7] = [
    "t / s",
    "y / m",
    "± y / m (95 %)",
    "v / m s⁻¹",
    "± v / m s⁻¹ (95 %)",
    "Note",
    "left out",
];

#[test]
fn csv_holds_every_value_exactly() {
    let table = common::throw();
    for (decimal, separator) in [(Decimal::Point, b','), (Decimal::Comma, b';')] {
        let text = csv(&table, decimal);
        let body = text.strip_prefix('\u{feff}').expect("a mark for UTF-8");
        let rows = read(body, separator);
        assert_eq!(rows[0], HEADINGS);
        assert_matches(&table, &rows, decimal == Decimal::Comma);
        assert_eq!(rows[4][5], "Hand in the way; Δy ± 2 cm², \"redo\"");
        assert_eq!(rows[8][5], "two lines and a tab");
    }
}

#[test]
fn clipboard_text_is_tab_separated() {
    let table = common::throw();
    for decimal in [Decimal::Point, Decimal::Comma] {
        let text = clipboard(&table, decimal);
        assert!(!text.starts_with('\u{feff}'));
        let rows = read(&text, b'\t');
        assert_eq!(rows[0], HEADINGS);
        assert_matches(&table, &rows, decimal == Decimal::Comma);
    }
}

/// Everything a program might take for a cell if it splits lines at `separators`,
/// even between quotes, and drops the quotes and spaces in front.
fn pieces<'a>(text: &'a str, separators: &'a [char]) -> impl Iterator<Item = &'a str> {
    let lines = text.trim_start_matches('\u{feff}').lines();
    lines
        .flat_map(move |line| line.split(separators))
        .map(|piece| piece.trim_start_matches(|c: char| c == '"' || c.is_whitespace()))
}

const FORMULA_STARTS: [char; 8] = ['=', '+', '-', '@', '＝', '＋', '－', '＠'];

#[test]
fn text_never_starts_a_formula_wherever_it_is_split() {
    let notes = [
        "=1+1",
        "  =1+1",
        "\t=1+1",
        "\r\n=1+1",
        "@SUM(A1)",
        "+cmd|' /C calc'!A0",
        "-2+3+cmd|' /C calc'!A0",
        "a,=1+1",
        "a;=1+1;b",
        "a, +cmd|' /C calc'!A0",
        "a\n=1+1",
        "\"=1+1\"",
        "＝1+1",
        "-1-2",
        "-A1",
        "=HYPERLINK(\"http://example.com\",\"x\")",
        "a;\"=1+1;b",
        "a,\"=1+1,b",
        "a; \" \"=1+1",
        "a;+1,5*cmd|' /C calc'!A0;b",
        "a,-1;5*A1,b",
        "a;-1-2",
        "a,＋1,b",
        "a;－1;b",
    ];
    let bad = Column::text("=bad()", notes);
    let name = Column::text("Name", notes.map(|_| "x"));
    let number = Column::numbers("t", "t", "s", notes.map(|_| Value::new(1.5, None)));
    let readers: [&[char]; 5] = [&[','], &[';'], &['\t'], &[',', ';'], &[',', ';', '\t']];
    for columns in [
        vec![bad.clone(), name.clone()],
        vec![number, name.clone(), bad, name],
    ] {
        let table = Table::new(columns).unwrap();
        for decimal in [Decimal::Point, Decimal::Comma] {
            for text in [csv(&table, decimal), clipboard(&table, decimal)] {
                for separators in readers {
                    let bad: Vec<&str> = pieces(&text, separators)
                        .filter(|piece| piece.starts_with(FORMULA_STARTS))
                        .collect();
                    assert!(bad.is_empty(), "{bad:?} at {separators:?}");
                }
            }
        }
    }
}

/// `-1,5*A1` would be one sum to a program that splits only at semicolons and
/// writes decimals with a comma. The quote keeps the two cells apart.
#[test]
fn a_negative_number_does_not_run_into_the_text_after_it() {
    let table = Table::new(vec![
        Column::numbers("x", "x", "m", [Value::new(-1.0, None)]),
        Column::text("Note", ["5*A1"]),
    ])
    .unwrap();
    for (decimal, line) in [
        (Decimal::Point, "-1,\"5*A1\""),
        (Decimal::Comma, "-1;\"5*A1\""),
    ] {
        assert_eq!(csv(&table, decimal).lines().nth(1), Some(line));
    }
}

#[test]
fn ordinary_text_and_negative_numbers_are_untouched() {
    let notes = [
        "-5",
        "-3.25",
        "-3,25",
        "-1.5E-7",
        "+4",
        "-1,234.5",
        "2 - 1 = 1",
        "a, -5",
        "a; -5",
        "a, -5, b",
        "a=b",
    ];
    let numbers = [-5.0, -3.25, -1e-9, -1e20].map(|v| Value::new(v, None));
    let table = Table::new(vec![Column::text("Note", notes)]).unwrap();
    let rows = read(
        csv(&table, Decimal::Point).trim_start_matches('\u{feff}'),
        b',',
    );
    let found: Vec<&str> = rows[1..].iter().map(|r| r[0].as_str()).collect();
    assert_eq!(found, notes);

    let table = Table::new(vec![Column::numbers("x", "x", "m", numbers)]).unwrap();
    assert_eq!(
        clipboard(&table, Decimal::Point),
        "x / m\n-5\n-3.25\n-1E-9\n-1E20\n"
    );
    assert_eq!(
        clipboard(&table, Decimal::Comma),
        "x / m\n-5\n-3,25\n-1E-9\n-1E20\n"
    );
}

#[test]
fn a_missing_value_alone_on_its_row_keeps_its_place() {
    let values = [Some(1.0), None, Some(3.0)].map(|v| Value::new(v?, None));
    let table = Table::new(vec![Column::numbers("x", "x", "m", values)]).unwrap();
    let rows = read(
        csv(&table, Decimal::Point).trim_start_matches('\u{feff}'),
        b',',
    );
    assert_eq!(rows, [["x / m"], ["1"], [""], ["3"]]);
}

/// None of these leave a mark on the screen, so a program may drop them.
const BLANKS: [char; 14] = [
    '\u{feff}',
    '\u{200b}',
    '\u{2060}',
    '\u{ad}',
    '\u{200e}',
    '\u{2066}',
    '\u{180e}',
    '\u{34f}',
    '\u{fe0f}',
    '\u{3164}',
    '\u{e0020}',
    '\u{a0}',
    '\u{2028}',
    '\u{85}',
];

fn one_column(heading: &str, note: &str) -> [String; 3] {
    let table = Table::new(vec![Column::text(heading, [note])]).unwrap();
    [
        csv(&table, Decimal::Point),
        csv(&table, Decimal::Comma),
        clipboard(&table, Decimal::Point),
    ]
}

#[test]
fn characters_that_do_not_show_cannot_hide_a_formula() {
    let notes = [
        "_=1+1",
        "__@A1",
        " _ =1+1",
        "\"_=1+1\"",
        "_\"=1+1",
        "a,_=1+1",
        "a; _-A1",
        "a,\"_+A1",
    ];
    for blank in BLANKS {
        for note in notes.map(|n| n.replace('_', &blank.to_string())) {
            for text in one_column(&note, &note) {
                let shown: String = text.chars().filter(|c| !BLANKS.contains(c)).collect();
                for separators in [[','], [';']] {
                    let mut pieces = pieces(&shown, &separators);
                    let bad = pieces.find(|piece| piece.starts_with(FORMULA_STARTS));
                    assert_eq!(bad, None, "{note:?}");
                }
            }
        }
    }
    let [text, ..] = one_column("Note", "\u{200b}-5\u{200b}");
    assert_eq!(text, "\u{feff}Note\r\n\u{200b}-5\u{200b}\r\n");
}

/// Excel takes `sep=|` at the start of a file as an order to split at `|`.
#[test]
fn a_heading_does_not_choose_the_separator() {
    let headings = [
        "sep=|",
        "SEP=|",
        "  Sep=|",
        "\u{200b}sep=|",
        "\"sep=|\"",
        "sep=;",
        "sep=,",
    ];
    for heading in headings {
        for text in one_column(heading, "a|=1+1") {
            let start = text
                .trim_start_matches(|c: char| c == '"' || c.is_whitespace() || BLANKS.contains(&c));
            assert!(!start.to_lowercase().starts_with("sep="), "{text:?}");
        }
    }
    let table = Table::new(vec![
        Column::text("sep. of slits", ["a"]),
        Column::text("sep=|", ["b"]),
    ]);
    let text = csv(&table.unwrap(), Decimal::Point);
    assert_eq!(text.lines().next(), Some("\u{feff}sep. of slits,\"sep=|\""));
}
