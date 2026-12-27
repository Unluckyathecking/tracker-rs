use super::*;
use Decimal::{Comma, Point};

fn sheet(text: &str) -> Sheet {
    read(text, None).unwrap_or_else(|why| panic!("{why}: {text:?}"))
}

/// All columns, with nothing for what is no number.
fn numbers(sheet: &Sheet) -> Vec<Vec<Option<f64>>> {
    sheet.columns.iter().map(|c| c.values.clone()).collect()
}

fn full(columns: &[&[f64]]) -> Vec<Vec<Option<f64>>> {
    let column = |values: &&[f64]| values.iter().copied().map(Some).collect();
    columns.iter().map(column).collect()
}

fn told(sheet: &Sheet) -> Vec<String> {
    sheet.problems.iter().map(|p| sheet.told(p)).collect()
}

const LENGTHS: &[f64] = &[0.2, 0.45, 0.8];
const PERIODS: &[f64] = &[0.9, 1.35, 1.8];

#[test]
fn a_table_reads_the_same_whatever_parts_its_cells_and_whichever_decimal_sign_it_has() {
    let same = |separator, decimal, text: &str| {
        let found = sheet(text);
        assert_eq!(
            (found.separator, found.decimal),
            (separator, decimal),
            "{text:?}"
        );
        assert_eq!(numbers(&found), full(&[LENGTHS, PERIODS]), "{text:?}");
        assert_eq!((found.problems, found.notes), (vec![], vec![]), "{text:?}");
    };
    same(Separator::Tab, Point, "0.2\t0.9\n0.45\t1.35\n0.8\t1.8");
    same(
        Separator::Tab,
        Comma,
        "0,2\t0,9\r\n0,45\t1,35\r\n0,8\t1,8\r\n",
    );
    same(Separator::Semicolon, Point, "0.2;0.9\n0.45;1.35\n0.8;1.8\n");
    same(
        Separator::Semicolon,
        Comma,
        "0,2; 0,9\n0,45; 1,35\n0,8; 1,8\n",
    );
    same(Separator::Comma, Point, "0.2,0.9\n0.45,1.35\n0.8,1.8");
    same(Separator::Comma, Point, "0.2, 0.9\n0.45, 1.35\n0.8, 1.8");
    same(
        Separator::Comma,
        Comma,
        "\"0,2\",\"0,9\"\n\"0,45\",\"1,35\"\n\"0,8\",\"1,8\"",
    );
    same(
        Separator::Spaces,
        Point,
        "0.2 0.9\n  0.45   1.35\n0.8\t1.8  \n",
    );
    same(Separator::Spaces, Comma, "0,2 0,9\n0,45 1,35\n0,8 1,8");
    // An old Mac, and Excel with its first line.
    same(Separator::Tab, Point, "0.2\t0.9\r0.45\t1.35\r0.8\t1.8\r");
    same(
        Separator::Semicolon,
        Comma,
        "\u{feff}sep=;\n0,2;0,9\n0,45;1,35\n0,8;1,8\n",
    );
}

#[test]
fn one_decimal_sign_goes_for_the_whole_table() {
    // By itself `1,234` could be a thousand. The other column says what a comma is.
    let found = sheet("1,234;0,5\n2,345;0,7");
    assert_eq!(numbers(&found), full(&[&[1.234, 2.345], &[0.5, 0.7]]));
    let found = sheet("1,234\t0.5\n2,345\t0.7\n1,234,567.5\t0.9");
    let thousands: &[f64] = &[1234.0, 2345.0, 1234567.5];
    assert_eq!(numbers(&found), full(&[thousands, &[0.5, 0.7, 0.9]]));
    assert!(found.notes.is_empty());
    let found = sheet("1.234,5\t0,5\n2.345,5\t0,7");
    assert_eq!(numbers(&found), full(&[&[1234.5, 2345.5], &[0.5, 0.7]]));

    // Nothing says it here, so the reader does.
    let found = sheet("1,234\t5\n2,345\t6");
    assert_eq!(numbers(&found), full(&[&[1.234, 2.345], &[5.0, 6.0]]));
    assert_eq!(found.notes, [Note::Thousands("1,234".into())]);
    let found = read("1,234\t5\n2,345\t6", Some(Point)).unwrap();
    assert_eq!(numbers(&found), full(&[&[1234.0, 2345.0], &[5.0, 6.0]]));
    assert!(found.notes.is_empty());
}

#[test]
fn a_cell_with_the_other_sign_is_named_and_never_guessed() {
    let found = sheet("0.5\t1.5\n0.6\t1,7\n0.7\t1.9\n0.8\t1,234");
    assert_eq!(found.decimal, Point);
    assert_eq!(found.columns[1].values, [Some(1.5), None, Some(1.9), None]);
    assert_eq!(found.notes, [Note::BothSigns]);
    assert_eq!(told(&found).len(), 2);
    assert_eq!(
        told(&found)[0],
        "Row 2, Column 2: “1,7” has another decimal sign than the rest of the table."
    );
}

#[test]
fn a_comma_that_could_be_either_is_said_and_can_be_settled() {
    let found = sheet("1,2\n3,4\n5,7");
    assert_eq!(numbers(&found), full(&[&[1.0, 3.0, 5.0], &[2.0, 4.0, 7.0]]));
    assert_eq!(found.notes, [Note::CommaBetween]);
    let found = read("1,2\n3,4\n5,7", Some(Comma)).unwrap();
    assert_eq!(numbers(&found), full(&[&[1.2, 3.4, 5.7]]));
    // Two names over it settle it.
    assert!(sheet("a,b\n1,2\n3,4").notes.is_empty());
    assert!(sheet("1,2,3\n3,4,5").notes.is_empty());
}

#[test]
fn names_and_units_are_taken_from_the_row_above() {
    let heading = |cell: &str| {
        let Heading {
            name,
            unit,
            is_half,
        } = Heading::read(cell);
        (name, unit, is_half)
    };
    for (cell, name, unit, is_half) in [
        ("Length (m)", "Length", "m", false),
        ("Length [cm]", "Length", "cm", false),
        ("t / s", "t", "s", false),
        ("t/s", "t", "s", false),
        ("v / (m/s)", "v", "m/s", false),
        ("v/(m/s)", "v", "m/s", false),
        ("a (m/s^2)", "a", "m/s^2", false),
        ("± y / m", "± y", "m", true),
        ("Uncertainty (s)", "Uncertainty", "s", true),
        ("T error (s)", "T error", "s", true),
        ("Mirror (m)", "Mirror", "m", false),
        ("Standard deviation (s)", "Standard deviation", "s", false),
        ("m/s", "m/s", "", false),
        ("trials/person", "trials/person", "", false),
        ("Period", "Period", "", false),
        ("", "", "", false),
    ] {
        let expected = (name.to_owned(), unit.to_owned(), is_half);
        assert_eq!(heading(cell), expected, "{cell}");
    }
    for text in [
        "Length (m)\tPeriod (s)\n0.2\t0.9",
        "Length (m),Period (s)\n0.2,0.9",
        "Length (m) Period (s)\n0.2 0.9",
        "Length / m Period / s\n0.2 0.9",
        "Length;Period\n(m);(s)\n0.2;0.9",
        "\"Length\n(m)\",Period (s)\n0.2,0.9",
    ] {
        let found = sheet(text);
        let names: Vec<_> = found.columns.iter().map(|c| &c.heading).collect();
        let names: Vec<_> = names.iter().map(|h| (&h.name[..], &h.unit[..])).collect();
        assert_eq!(names, [("Length", "m"), ("Period", "s")], "{text:?}");
        assert!(found.notes.is_empty(), "{text:?}");
        assert_eq!(numbers(&found), full(&[&[0.2], &[0.9]]));
    }
}

#[test]
fn names_that_do_not_fit_are_left_out_with_a_word() {
    let found = sheet("My long pendulum table\n0.2 0.9\n0.45 1.35");
    let names: Vec<_> = found
        .columns
        .iter()
        .map(|c| c.heading.name.as_str())
        .collect();
    assert_eq!(names, ["Column 1", "Column 2"]);
    assert_eq!(found.notes, [Note::Names { row: 1, columns: 2 }]);
    let found = sheet("Pendulum\t\n\t\nLength (m)\tPeriod (s)\n0.2\t0.9");
    assert_eq!(found.columns[0].heading.name, "Length");
    assert_eq!(found.notes, [Note::Above(1)]);
    assert_eq!(found.rows, [4]);
}

#[test]
fn empty_cells_and_words_are_named_by_their_row() {
    let text =
        "Length (m)\tPeriod (s)\n0.2\t0.9\n\n0.45\t\n0.8\tabout 2\n1.1\n1.4\t2.4 s\n1.5\t2.5";
    let found = sheet(text);
    assert_eq!(found.rows, [2, 4, 5, 6, 7, 8]);
    assert_eq!(
        told(&found),
        [
            "Row 4, Period: the cell is empty.",
            "Row 5, Period: “about 2” is not a number.",
            "Row 6, Period: the cell is empty.",
            "Row 7, Period: “2.4 s” is not a number.",
        ]
    );
    let periods = [Some(0.9), None, None, None, None, Some(2.5)];
    assert_eq!(found.columns[1].values, periods);
    // The same number of problems as there are gaps, whatever is in the cells.
    let gaps = numbers(&found)
        .concat()
        .iter()
        .filter(|v| v.is_none())
        .count();
    assert_eq!(gaps, found.problems.len());
}

#[test]
fn a_column_of_words_and_empty_columns_do_no_harm() {
    let found = sheet("Who,Length,Period,,\nAnn,0.2,0.9,,\nBen,0.4,1.3,,\n,,,,\n");
    let names: Vec<_> = found
        .columns
        .iter()
        .map(|c| c.heading.name.as_str())
        .collect();
    assert_eq!(names, ["Who", "Length", "Period"]);
    assert_eq!(found.notes, [Note::NoNumbers("Who".into())]);
    assert_eq!(found.rows, [2, 3]);
}

#[test]
fn numbers_are_read_as_people_and_programs_write_them() {
    for (cell, value) in [
        ("−5", -5.0),
        ("+5", 5.0),
        (".5", 0.5),
        ("5.", 5.0),
        ("1.2e-3", 0.0012),
        ("1.2E+03", 1200.0),
        ("1e−3", 0.001),
        ("6.02e23", 6.02e23),
        ("12\u{202f}345.5", 12345.5),
        ("-0", 0.0),
    ] {
        assert_eq!(number(cell, Point), Some(value), "{cell}");
    }
    for cell in [
        "",
        ".",
        "-",
        "e5",
        "1e",
        "1.2.3",
        "1,23",
        "12,34,567",
        "1 2",
        "NaN",
        "inf",
        "0x10",
        "5%",
        "3/4",
        "10:15",
        "2024-01-05",
        "--5",
        "1e5.5",
    ] {
        assert_eq!(number(cell, Point), None, "{cell}");
    }
    let found = sheet("1\t2\n1e300\t2\n1e-300\t2\n0\t2");
    assert_eq!(found.columns[0].values, [Some(1.0), None, None, Some(0.0)]);
    assert!(matches!(found.problems[0].fault, Fault::Size(_)));
}

#[test]
fn a_file_is_read_however_it_was_written() {
    let text = "Length (m)\t± (m)\n0.2\t0.1\n";
    let wide = |of: fn(u16) -> [u8; 2]| {
        "\u{feff}"
            .encode_utf16()
            .chain(text.encode_utf16())
            .flat_map(of)
            .collect()
    };
    let little: Vec<u8> = wide(u16::to_le_bytes);
    let big: Vec<u8> = wide(u16::to_be_bytes);
    let old: Vec<u8> = text.chars().map(|c| c as u8).collect();
    for bytes in [text.as_bytes(), &little, &big, &old] {
        assert_eq!(decode(bytes).unwrap(), text);
    }
    assert_eq!(decode(b"PK\x03\x04rest"), Err(SheetError::Workbook));
    assert_eq!(decode(&[0, 1, 2, 3]), Err(SheetError::NotText));
}

#[test]
fn what_is_too_much_is_refused_in_words() {
    let refused = |text: &str| read(text, None).unwrap_err();
    assert_eq!(refused(" \n\t\n"), SheetError::Empty);
    assert_eq!(refused("only words\nand more"), SheetError::NoNumbers);
    let rows = "1\t2\n".repeat(MOST_ROWS);
    assert_eq!(read(&rows, None).unwrap().rows.len(), MOST_ROWS);
    assert_eq!(refused(&format!("{rows}3\t4\n")), SheetError::TooManyRows);
    let wide = vec!["1"; MOST_COLUMNS].join("\t");
    assert_eq!(read(&wide, None).unwrap().columns.len(), MOST_COLUMNS);
    let wider = format!("{wide}\n{wide}\t1");
    assert_eq!(refused(&wider), SheetError::TooManyColumns(2));
    assert_eq!(refused(&"1".repeat(MOST_BYTES + 1)), SheetError::TooLong);
    assert_eq!(
        decode(&vec![b'1'; MOST_BYTES + 1]),
        Err(SheetError::TooLong)
    );
    assert!(SheetError::TooManyRows.to_string().contains("10000 rows"));
}

/// Nothing that anybody pastes may stop the program or take long.
#[test]
fn any_text_is_read_or_refused_quickly() {
    let pieces = [
        "\"", "\"\"", ",", ";", "\t", " ", "\n", "\r", "1", "0,5", "0.5", "1,234", "x", "±", "(",
        ")", "/", "e", "-", "é", "\u{a0}", "[", "sep=",
    ];
    let mut noise = crate::synth::Noise::new(4);
    for _ in 0..20_000 {
        let count = (noise.uniform() * 30.0) as usize;
        let pick = |_| pieces[(noise.uniform() * pieces.len() as f64) as usize % pieces.len()];
        let text: String = (0..count).map(pick).collect();
        for decimal in [None, Some(Point), Some(Comma)] {
            if let Ok(found) = read(&text, decimal) {
                let rows = found.rows.len();
                assert!(found.columns.iter().all(|c| c.values.len() == rows));
                let gaps = numbers(&found)
                    .concat()
                    .iter()
                    .filter(|v| v.is_none())
                    .count();
                assert_eq!(gaps, found.problems.len(), "{text:?}");
            }
        }
    }
    // Marks that nobody closed, one after another.
    let start = std::time::Instant::now();
    let _ = read(&"\"1\"x;".repeat(MOST_BYTES / 5), None);
    let _ = read(&"\"1 ".repeat(MOST_BYTES / 3), None);
    assert!(start.elapsed().as_secs() < 20);
}

/// The table that the program saves itself, with its ±.
#[test]
fn a_table_of_our_own_is_read_back() {
    let found = sheet("\u{feff}t / s,x / m,± x / m,Notes\n0,-1.5,0.5,One\n0.04,-1.4,0.5,\n");
    let halves: Vec<bool> = found.columns.iter().map(|c| c.heading.is_half).collect();
    assert_eq!(halves, [false, false, true, false]);
    assert_eq!(found.columns[1].values, [Some(-1.5), Some(-1.4)]);
}

#[test]
fn a_number_typed_by_itself_may_have_either_sign_but_must_be_clear() {
    for (text, value) in [
        ("0,125", 0.125),
        ("0.125", 0.125),
        ("1.234", 1.234),
        ("−2,5", -2.5),
        ("7", 7.0),
    ] {
        assert_eq!(typed_number(text), Some(value), "{text}");
    }
    for text in ["1,234", "", "two", "1e200"] {
        assert_eq!(typed_number(text), None, "{text}");
    }
}
