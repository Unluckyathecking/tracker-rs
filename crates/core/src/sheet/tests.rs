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
}

#[test]
fn names_and_units_are_taken_from_the_row_above() {
    let heading = |cell: &str| {
        let Heading {
            name,
            unit,
            is_half,
            is_share: _,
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

fn names(sheet: &Sheet) -> Vec<&str> {
    let columns = sheet.columns.iter();
    columns.map(|column| &*column.heading.name).collect()
}

#[test]
fn a_comma_both_between_columns_and_inside_numbers_is_refused() {
    for text in [
        "Length (m),Laps\n0,20,10\n0,45,12\n0,80,15",
        "Length (m),Laps\n0,20,10\n1,12\n0,80,15",
        // Nobody counted the laps, and the program that saved it left the place empty.
        "Length (m),Laps\n0,20,\n0,45,",
    ] {
        assert_eq!(read(text, None), Err(SheetError::CommaBoth), "{text:?}");
    }
    // Without names nothing tells, so it is said how it was read.
    for text in ["0,20,10\n0,45,12", "1,2,3\n3,4,5", "a,b\n1,2\n3,4"] {
        assert_eq!(sheet(text).notes, [Note::CommaBetween], "{text:?}");
    }
    // A point, or a comma inside quotation marks, settles it.
    assert!(sheet("a,b\n1.5,2\n3,4").notes.is_empty());
    assert!(sheet("a,b\n\"1,5\",2\n3,4").notes.is_empty());
}

#[test]
fn a_row_that_does_not_fit_is_left_out_and_named() {
    let found = sheet("Length Period\n1 0.2 0.9\n2 0.4 1.3");
    assert_eq!(names(&found), ["Column 1", "Column 2", "Column 3"]);
    assert_eq!(found.notes, [Note::Names { row: 1, columns: 3 }]);

    let found = sheet("No Length Period\n1 0.2 0.9\n2  1.35\n3 0.8 1.8");
    assert_eq!(names(&found), ["No", "Length", "Period"]);
    assert_eq!(found.columns[1].values, [Some(0.2), None, Some(0.8)]);
    assert_eq!(found.columns[2].values, [Some(0.9), None, Some(1.8)]);
    assert_eq!(
        told(&found)[0],
        "Row 3 has 2 cells where 3 are needed, so it is not used."
    );
    // Even where most rows have such a gap.
    let found = sheet("a b c\n1 2 3\n1 5\n2 6");
    assert_eq!(found.columns[1].values, [Some(2.0), None, None]);

    let found = sheet("Length;Period\n0.2;0.9\n0.4;1.3;7\n0.8;1.8");
    assert_eq!(found.columns[1].values, [Some(0.9), None, Some(1.8)]);
    assert_eq!(found.columns.len(), 2);
}

#[test]
fn a_number_and_its_uncertainty_in_one_cell_are_refused() {
    for text in [
        "0.20 ± 0.01 0.90 ± 0.02\n0.40 ± 0.01 1.30 ± 0.02",
        "L\tT\n0.20 ± 0.01\t0.9\n0.4 ± 0.01\t1.3",
        "0.2 0.9\n0.4 1.3+/-0.1",
    ] {
        let why = read(text, None).unwrap_err();
        assert!(matches!(why, SheetError::Together(_)), "{text:?}: {why}");
    }
}

#[test]
fn lines_above_a_table_do_not_change_how_it_is_read() {
    let above = "Pendulum, group 7\nDate, 27 May\nVersion 1.2 of 3.4\nRoom 5, floor 2\n\
                 Ann, Ben and Cem\nWeather: 21.5 outside\nWe used 3 strings, 1 ball\n";
    for (separator, decimal, table) in [
        (
            Separator::Semicolon,
            Comma,
            "L (m);T (s)\n0,2;0,9\n0,45;1,35\n0,8;1,8",
        ),
        (
            Separator::Tab,
            Comma,
            "L (m)\tT (s)\n0,2\t0,9\n0,45\t1,35\n0,8\t1,8",
        ),
        (
            Separator::Spaces,
            Comma,
            "L (m) T (s)\n0,2 0,9\n0,45 1,35\n0,8 1,8",
        ),
        (
            Separator::Comma,
            Point,
            "L (m),T (s)\n0.2,0.9\n0.45,1.35\n0.8,1.8",
        ),
    ] {
        let found = sheet(&format!("{above}{table}"));
        assert_eq!((found.separator, found.decimal), (separator, decimal));
        assert_eq!(numbers(&found), full(&[LENGTHS, PERIODS]), "{table:?}");
        assert_eq!(names(&found), ["L", "T"]);
        assert_eq!(found.notes, (1..=7).map(Note::Above).collect::<Vec<_>>());
    }
}

#[test]
fn an_old_file_of_windows_keeps_its_signs() {
    let text = decode(b"T (\xb0C)\tx\n\x965.2\t1\n6\t2\x80\n").unwrap();
    assert_eq!(text, "T (°C)\tx\n–5.2\t1\n6\t2€\n");
    assert_eq!(sheet(&text).columns[0].values, [Some(-5.2), Some(6.0)]);
    // A place without a letter is seen, and makes no number.
    let text = decode(b"1\t\x815\xb0\n").unwrap();
    assert_eq!(text, "1\t\u{fffd}5°\n");
    // Half a letter is missing.
    assert_eq!(decode(b"\xff\xfe1\0\t"), Err(SheetError::NotText));
}

#[test]
fn a_point_that_may_stand_between_thousands_is_said() {
    let found = sheet("m\tF\n850\t1\n1.250\t2\n1.400\t3");
    assert_eq!(found.notes, [Note::Thousands("1.250".into())]);
    // One that cannot settles it for all.
    assert!(sheet("m\tF\n850.5\t1\n1.250\t2").notes.is_empty());
}

#[test]
fn an_uncertainty_in_per_cent_is_told_apart() {
    for (cell, is_share) in [
        ("Period error %", true),
        ("% error", true),
        ("Relative uncertainty", true),
        ("Percentage error (%)", true),
        ("Period error (s)", false),
        ("± T", false),
    ] {
        let heading = Heading::read(cell);
        assert!(heading.is_half, "{cell}");
        assert_eq!(heading.is_share, is_share, "{cell}");
    }
}

#[test]
fn a_first_row_with_digits_is_never_taken_for_names() {
    let found = sheet("0,5\t1,2\n0.6\t1.7\n0.7\t1.8");
    assert_eq!(found.rows, [1, 2, 3]);
    assert_eq!(told(&found).len(), 2);
    let found = sheet("L (m)\tT (s)\n0.2 m\t0.9 s\n0.4\t1.3");
    assert_eq!(names(&found), ["L", "T"]);
    assert_eq!(told(&found)[0], "Row 2, L: “0.2 m” is not a number.");
    for text in ["1 -\n2 3\n4 5", "- 1\n2 3\n4 5", "n/a 1\n2 3\n4 5"] {
        let found = sheet(text);
        assert_eq!(found.rows, [1, 2, 3], "{text:?}");
        assert_eq!(told(&found).len(), 1, "{text:?}");
    }
    let found = sheet("L\tT\n-\t-\n1\t2");
    assert_eq!((names(&found), told(&found).len()), (vec!["L", "T"], 2));
}

/// Tables as people and programs write them, from known numbers. What is read is the same,
/// or something was said.
#[test]
fn no_table_is_read_wrongly_without_a_word() {
    let mut noise = crate::synth::Noise::new(23);
    let (mut exact, mut said, mut refused) = (0, 0, 0);
    for _ in 0..40_000 {
        let mut upto = |n: usize| ((noise.uniform() * n as f64) as usize).min(n - 1);
        let (width, height) = (1 + upto(4), 2 + upto(6));
        let separator = ["\t", ";", ",", " ", "  ", ", "][upto(6)];
        let is_comma = upto(2) == 0;
        let is_quoted = upto(2) == 0;
        let has_gaps = upto(3) == 0;
        let has_groups = upto(4) == 0;
        let places: Vec<usize> = (0..width).map(|_| upto(4)).collect();
        let mut truth = vec![Vec::new(); width];
        let mut lines = Vec::new();
        for row in 0..height {
            let mut cells = Vec::new();
            for (column, places) in truth.iter_mut().zip(&places) {
                // Between spaces a gap can only be seen beside a row without one.
                let may_lack = row > 0 || !separator.trim().is_empty() || separator == "\t";
                if has_gaps && may_lack && upto(5) == 0 {
                    column.push(None);
                    cells.push(String::new());
                    continue;
                }
                let most = [10, 1000, 100_000, 10_000_000][upto(4)];
                let whole = upto(most);
                let part = upto(10_usize.pow(*places as u32));
                let is_minus = upto(4) == 0;
                let plain = match places {
                    0 => whole.to_string(),
                    _ => format!("{whole}.{part:0places$}"),
                };
                let value: f64 = plain.parse().unwrap();
                column.push(Some(if is_minus { -value } else { value }));
                let (sign, group) = if is_comma { (",", ".") } else { (".", ",") };
                let digits = whole.to_string();
                let grouped = digits.char_indices().map(|(at, digit)| {
                    let is_next = at > 0 && (digits.len() - at).is_multiple_of(3);
                    let group = if is_next && has_groups { group } else { "" };
                    format!("{group}{digit}")
                });
                let part = plain.split_once('.').map(|(_, part)| part);
                let part = part.map_or(String::new(), |part| format!("{sign}{part}"));
                let minus = if is_minus {
                    ["-", "−", "–"][upto(3)]
                } else {
                    ""
                };
                let cell = format!("{minus}{}{part}", grouped.collect::<String>());
                let has_separator = cell.contains(separator.trim_end());
                cells.push(
                    match is_quoted && separator.trim() == "," && has_separator {
                        true => format!("\"{cell}\""),
                        false => cell,
                    },
                );
            }
            lines.push(cells.join(separator));
        }
        if upto(2) == 0 {
            let all = ["Length (m)", "T (s)", "Mass", "± T (s)"];
            lines.insert(0, all[..width].join(separator));
        }
        for _ in 0..upto(4) {
            let all = [
                "Pendulum, group 7",
                "Room 5",
                "By Ann; Ben",
                "Version 1.2, of May",
            ];
            lines.insert(0, all[upto(4)].into());
        }
        let text = lines.join(["\n", "\r\n"][upto(2)]);
        let bytes = match upto(3) {
            0 => text.clone().into_bytes(),
            1 => {
                let units = "\u{feff}".encode_utf16().chain(text.encode_utf16());
                units.flat_map(u16::to_le_bytes).collect()
            }
            // The minus of mathematics has no place there.
            _ => {
                let byte = |c: char| match c {
                    '–' => 0x96,
                    '−' => b'-',
                    c => c as u32 as u8,
                };
                text.chars().map(byte).collect()
            }
        };
        let decoded = decode(&bytes).unwrap();
        let Ok(found) = read(&decoded, None) else {
            refused += 1;
            continue;
        };
        let has_word = |note: &Note| !matches!(note, Note::Above(_) | Note::NoNumbers(_));
        let is_said = found.notes.iter().any(has_word)
            || found.problems.iter().any(|p| p.fault != Fault::Empty);
        // Columns without anything are left out.
        let filled = |all: Vec<Vec<Option<f64>>>| -> Vec<Vec<Option<f64>>> {
            let has_any = |column: &Vec<Option<f64>>| column.iter().any(Option::is_some);
            all.into_iter().filter(has_any).collect()
        };
        // Rows without anything are left out too.
        let rows = |all: &[Vec<Option<f64>>]| -> Vec<Vec<Option<f64>>> {
            let count = all.first().map_or(0, Vec::len);
            let row = |k: usize| all.iter().map(|column| column[k]).collect::<Vec<_>>();
            let rows = (0..count).map(row);
            rows.filter(|row| row.iter().any(Option::is_some)).collect()
        };
        let is_same = rows(&filled(numbers(&found))) == rows(&filled(truth.clone()));
        assert!(is_same || is_said, "{text:?}\n{truth:?}\n{found:#?}");
        exact += usize::from(is_same);
        said += usize::from(!is_same);
    }
    println!("{exact} exact, {said} with a word, {refused} refused");
    assert!(exact > 20_000, "{exact} {said} {refused}");
}

#[test]
fn names_that_begin_with_a_digit_are_names() {
    for (text, expected) in [
        ("1/T (1/s)\tl (m)\n1.1\t0.2", ["1/T", "l"]),
        ("1/u,1/v\n0.1,0.2", ["1/u", "1/v"]),
        ("2θ (°);n\n20.5;1", ["2θ", "n"]),
        ("1. Trial;2. Trial\n0.5;0.6", ["1. Trial", "2. Trial"]),
        ("1. Trial 2. Trial\n0.5 0.6", ["1. Trial", "2. Trial"]),
        ("Trial 1 Trial 2\n0.5 0.6", ["Trial 1", "Trial 2"]),
    ] {
        let found = sheet(text);
        assert_eq!(names(&found), expected, "{text:?}");
        assert_eq!((found.rows.len(), told(&found).len()), (1, 0), "{text:?}");
    }
    // A number with a unit or a time of day is none, nor is a value that is missing.
    for first in ["0.2 m\t0.9 s", "0.2 mol\t1", "10:15\t1", "n/a\tn/a"] {
        let found = sheet(&format!("L\tT\n{first}\n1\t2"));
        assert_eq!(names(&found), ["L", "T"], "{first}");
        assert_eq!(found.rows, [2, 3], "{first}");
    }
}

#[test]
fn a_chosen_decimal_comma_is_used_beside_a_quoted_name() {
    let text = "\"Length (m)\"\n1,5\n2,5";
    let found = read(text, Some(Comma)).unwrap();
    assert_eq!(numbers(&found), full(&[&[1.5, 2.5]]));
    // The other choice does not say what stands between thousands.
    let found = read("5,286\n6,120", Some(Point)).unwrap();
    assert_eq!(found.notes, [Note::CommaBetween]);
}

#[test]
fn a_column_with_the_other_sign_is_said() {
    let found = sheet("L (m)\tT (s)\n0,45\t1.250\n0,50\t1.310");
    assert_eq!(found.notes, [Note::Grouped("1.250".into())]);
    let found = sheet("L (m)\tT (s)\n0.45\t1,250\n0.50\t1,310");
    assert_eq!(found.notes, [Note::Grouped("1,250".into())]);
    // One cell shows what the point is there for.
    let found = sheet("L (m)\tF (N)\n0,45\t1.250\n0,50\t1.310,5");
    assert_eq!(numbers(&found), full(&[&[0.45, 0.5], &[1250.0, 1310.5]]));
    assert!(found.notes.is_empty());
}

#[test]
fn a_row_of_units_is_told_from_names_that_look_like_units() {
    let headings = |text: &str| -> Vec<(String, String)> {
        let columns = sheet(text).columns.into_iter();
        columns.map(|c| (c.heading.name, c.heading.unit)).collect()
    };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let found = sheet("Ohm's law\nV A\n1.5 0.2");
    assert_eq!(
        (names(&found), &found.notes[..]),
        (vec!["V", "A"], &[Note::Above(1)][..])
    );
    // Without brackets it is said.
    let found = sheet("Length\tPeriod\nm\ts\n0.2\t0.9");
    assert_eq!(names(&found), ["Length", "Period"]);
    assert_eq!(found.notes, [Note::Units(2)]);
    let expected = [pair("R", "Ω"), pair("n", "mol")];
    assert_eq!(headings("R\tn\n(Ω)\t(mol)\n1\t2"), expected);
    assert_eq!(headings("R n\n(Ω) (mol)\n1 2"), expected);
    // Nobody knows which of them has the unit.
    let found = sheet("R n\n(Ω)\n1 2");
    assert_eq!(
        (names(&found), &found.notes[..]),
        (vec!["R", "n"], &[Note::NoUnits(2)][..])
    );
}

#[test]
fn a_unit_between_spaces_is_never_a_name() {
    let found = sheet("Length (m) T1 T2\n0.2 0.9 0.8 0.7");
    assert_eq!(found.columns.len(), 4);
    assert_eq!(found.notes, [Note::Names { row: 1, columns: 4 }]);
    let found = sheet("Falling ball\n1 2");
    assert_eq!(found.notes, [Note::FromTitle(1)]);
}

#[test]
fn names_without_numbers_and_numbers_without_names_are_said() {
    for text in ["Length;Period\n0.2\n0.4", "Length\tPeriod\n0.2\n0.4"] {
        let found = sheet(text);
        assert_eq!(names(&found), ["Length", "Period"], "{text:?}");
        assert!(found.notes.contains(&Note::MoreNames(1)), "{text:?}");
    }
    let found = sheet("Length;\n0.2;0.9");
    assert_eq!(names(&found), ["Length", "Column 2"]);
    assert_eq!(found.notes, [Note::OneName(1)]);
    assert_eq!(sheet("Pendulum\n0.2;0.9").notes, [Note::NotNames(1)]);
}

#[test]
fn any_line_end_will_do() {
    for text in ["By Ann; Ben\nL,T\n9.5,1\n8.5,2", "L;T\n0,2;0,9\n0,4;1,3"] {
        let mut other = sheet(&text.replace('\n', "\r"));
        assert_eq!(other, sheet(text));
        other = sheet(&text.replace('\n', "\r\n"));
        assert_eq!(other, sheet(text));
    }
}
