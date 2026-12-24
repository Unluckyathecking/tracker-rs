use super::*;
use crate::model::testing::{opened, tracked};
use crate::model::{Kind, Way};
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::TrackedObject;
use tracker_core::table::{CHECK, Value};

/// A throw with these frames tracked, those left out, and a column from a tool.
fn session(frames: impl IntoIterator<Item = usize>, left_out: &[usize]) -> Session {
    throw(frames, |object| object.left_out.extend(left_out))
}

fn throw(
    frames: impl IntoIterator<Item = usize>,
    change: impl FnOnce(&mut TrackedObject),
) -> Session {
    let mut opened = opened();
    let (a, b) = (Point::new(50.0, 100.0), Point::new(50.0, 200.0));
    opened.project.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
    opened.project.calibration.unit = "m".into();
    let mut object = TrackedObject::new("Ball");
    let marks = frames
        .into_iter()
        .map(|frame| (frame, tracked(frame, 0, 0)));
    object.marks.extend(marks);
    change(&mut object);
    opened.project.objects.push(object);
    let mut session = Session::new(opened);
    let used = session.analysis().rows.iter();
    let twice = used.map(|row| Value::new(2.0 * row.frame as f64, None));
    let twice = Column::numbers("Twice", "", "", twice.collect::<Vec<_>>());
    session.set_tool_columns(vec![twice]);
    session
}

fn names(view: &View) -> Vec<&str> {
    let columns = view.table.columns().iter();
    columns.map(|column| column.name.as_str()).collect()
}

fn frames(view: &View) -> Vec<usize> {
    let lines = 0..view.lines.len();
    lines.map(|line| view.frame(line).unwrap()).collect()
}

fn column(view: &View, name: &str) -> usize {
    names(view).iter().position(|n| *n == name).unwrap()
}

/// As a spreadsheet reads what is pasted, where quotes hold a cell together.
fn cells(text: &str) -> Vec<Vec<String>> {
    cells_between(text, b'\t')
}

fn cells_between(text: &str, delimiter: u8) -> Vec<Vec<String>> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .from_reader(text.as_bytes());
    let rows = reader.records().map(|row| row.unwrap());
    rows.map(|row| row.iter().map(Into::into).collect())
        .collect()
}

#[test]
fn it_starts_with_time_the_place_and_what_is_on_the_graph() {
    let mut session = session(0..10, &[]);
    let mut sheet = Sheet::default();
    let place = ["Time", "Position along x", "Position along y"];
    assert_eq!(
        names(&sheet.view(&session)),
        [&place[..], &["Twice"]].concat()
    );
    session.draw(Kind::Velocity, Way::Up);
    let with_graph = [&place[..], &["Velocity along y", "Twice"]].concat();
    assert_eq!(names(&sheet.view(&session)), with_graph);

    sheet.show_column("Frame", true);
    sheet.show_column("Position along x", false);
    let chosen = [
        "Time",
        "Frame",
        "Position along y",
        "Velocity along y",
        "Twice",
    ];
    assert_eq!(names(&sheet.view(&session)), chosen);
    let view = sheet.view(&session);
    assert!(view.choices.iter().all(|choice| choice.name != "Time"));
    let shown = view.choices.iter().filter(|choice| choice.is_shown);
    assert_eq!(shown.count(), 4);
}

#[test]
fn a_heading_sorts_up_then_down_then_by_time_and_the_project_stays() {
    let session = session(0..10, &[]);
    let before = session.project().clone();
    let mut sheet = Sheet::default();
    let name = "Position along x";
    let across = |view: &View| {
        let k = column(view, name);
        let values = (0..10).map(|row| view.table.columns()[k].value(row).unwrap().value());
        values.collect::<Vec<f64>>()
    };
    sheet.turn(name);
    assert_eq!(sheet.direction(name), Some(Direction::Up));
    assert!(across(&sheet.view(&session)).is_sorted());
    sheet.turn(name);
    let down = sheet.view(&session);
    assert!(across(&down).is_sorted_by(|a, b| a >= b));
    // What a tool gave stays beside its frame.
    let twice = &down.table.columns()[column(&down, "Twice")];
    for (line, frame) in frames(&down).into_iter().enumerate() {
        assert_eq!(twice.value(line).unwrap().value(), 2.0 * frame as f64);
    }
    sheet.turn(name);
    assert_eq!(sheet.direction("Time"), Some(Direction::Up));
    assert_eq!(frames(&sheet.view(&session)), (0..10).collect::<Vec<_>>());
    // Time only goes back and forth.
    sheet.turn("Time");
    assert_eq!(sheet.direction("Time"), Some(Direction::Down));
    sheet.turn("Time");
    assert_eq!(sheet.direction("Time"), Some(Direction::Up));
    assert_eq!(session.project(), &before);
}

#[test]
fn a_hidden_column_does_not_keep_the_rows_in_its_order() {
    let mut session = session(0..10, &[]);
    let mut sheet = Sheet::default();
    sheet.sort(Some(("Position along x", Direction::Down)));
    sheet.show_column("Position along x", false);
    assert_eq!(frames(&sheet.view(&session)), (0..10).collect::<Vec<_>>());
    assert_eq!(sheet.direction("Time"), Some(Direction::Up));
    // Nor when the graph took the column away.
    session.draw(Kind::Velocity, Way::Up);
    sheet.view(&session);
    sheet.turn("Velocity along y");
    session.draw(Kind::Position, Way::Up);
    assert_eq!(frames(&sheet.view(&session)), (0..10).collect::<Vec<_>>());
    assert_eq!(sheet.direction("Time"), Some(Direction::Up));
}

#[test]
fn the_notes_are_about_the_columns_on_show() {
    let session = throw(0..10, |object| object.to_check.extend([6]));
    let mut sheet = Sheet::default();
    let shared = "Neighbouring speeds are worked out from some of the same marks";
    let notes = |sheet: &mut Sheet| sheet.view(&session).notes.join(" ");
    let first = notes(&mut sheet);
    assert!(!first.contains(shared) && first.contains("95 %"), "{first}");
    sheet.show_column("Velocity along y", true);
    let with_speed = notes(&mut sheet);
    assert!(with_speed.contains(shared), "{with_speed}");
    // This is in sight without asking for more.
    let view = sheet.view(&session);
    assert!(!view.not_covered.is_empty() && !with_speed.contains(&view.not_covered));
    // The window has no column with that name.
    assert!(!first.contains(CHECK), "{first}");
    assert!(first.contains("Here they say \"to check\" beside their time."));
}

#[test]
fn gaps_and_points_left_out_have_lines_of_their_own() {
    let session = session([0, 1, 2, 3, 7, 8, 9], &[2]);
    let mut sheet = Sheet::default();
    let view = sheet.view(&session);
    assert_eq!(frames(&view), [0, 1, 2, 3, 4, 7, 8, 9]);
    assert_eq!(view.words(4), "3 frames have no point");
    assert!(view.words(2).ends_with(", left out"), "{}", view.words(2));
    assert_eq!((view.line_of(5), view.line_of(7)), (Some(4), Some(5)));
    assert_eq!(view.line_of(20), None);
    let twice = column(&view, "Twice");
    assert_eq!(view.text(2, twice, Decimal::Point), "");
    assert_eq!(view.text(3, twice, Decimal::Point), "6");
    assert!(view.why_empty(2, twice).unwrap().contains("left out"));

    // They are not between anything once the rows are in another order.
    sheet.turn("Twice");
    let sorted = sheet.view(&session);
    assert_eq!(sorted.lines.len(), 7);
    assert_eq!((sorted.next_gap(0), sorted.next_gap(4)), (Some(4), Some(4)));
}

#[test]
fn a_place_to_check_is_marked_and_copied_with_its_mark() {
    let session = throw(0..10, |object| object.to_check.extend([6]));
    let mut sheet = Sheet::default();
    let view = sheet.view(&session);
    let marks: Vec<_> = (0..10).filter_map(|row| view.mark(row)).collect();
    assert_eq!((view.mark(6), marks.len()), (Some("to check"), 1));
    assert!(view.words(6).ends_with(", to check"));
    // The mark moves with its row, and goes along either way.
    sheet.turn("Time");
    let view = sheet.view(&session);
    assert_eq!(view.mark(3), Some("to check"));
    for style in [Style::Full, Style::AsShown] {
        let text = sheet.copy(&view, style).unwrap();
        let rows = cells(&text);
        let at = rows[0].iter().position(|name| name == CHECK).unwrap();
        let marked: Vec<_> = (1..11).filter(|&row| rows[row][at] == "yes").collect();
        assert_eq!(marked, [4], "{style:?}");
        assert_eq!(text.matches("may be wrong").count(), 1, "{style:?}");
    }
}

#[test]
fn an_empty_cell_can_say_why() {
    let session = session(0..2, &[]);
    let mut sheet = Sheet::default();
    sheet.show_column("Velocity along y", true);
    let view = sheet.view(&session);
    let velocity = column(&view, "Velocity along y");
    let why = view.why_empty(0, velocity).unwrap();
    assert!(why.contains("three points"), "{why}");
    assert_eq!(view.why_empty(0, 0), None);
}

#[test]
fn numbers_are_rounded_to_suit_their_uncertainty() {
    let session = session(0..10, &[]);
    let view = Sheet::default().view(&session);
    let (up, row) = (column(&view, "Position along y"), 3);
    let value = view.table.columns()[up].value(row).unwrap();
    let rounded = value.rounded(Decimal::Point).replace('-', "−");
    assert!(rounded.contains(" ± "), "{rounded}");
    assert_eq!(view.text(row, up, Decimal::Point), rounded);
    assert_eq!(
        view.text(row, up, Decimal::Comma),
        rounded.replace('.', ",")
    );
    let clock = format!("{} s", view.text(row, 0, Decimal::Point));
    assert_eq!(clock, session.clock(3));
}

#[test]
fn the_whole_table_is_copied_with_every_digit_and_each_uncertainty() {
    let session = session([0, 1, 2, 3, 7, 8, 9], &[2]);
    let mut sheet = Sheet::default();
    let view = sheet.view(&session);
    // One cell is only where the keyboard is.
    sheet.select(Cell { line: 1, column: 1 });
    let text = sheet.copy(&view, Style::Full).unwrap();
    let rows = cells(&text);
    let at = |name: &str| {
        let place = rows[0].iter().position(|heading| heading == name);
        place.unwrap_or_else(|| panic!("{name} in {:?}", rows[0]))
    };
    assert_eq!(rows.len(), 8);
    assert!(rows.iter().all(|row| row.len() == rows[0].len()));
    let up = view.table.columns()[column(&view, "Position along y")]
        .value(3)
        .unwrap();
    let cell = |name: &str| rows[4][at(name)].parse::<f64>().unwrap();
    assert_eq!(cell("y / m"), up.value());
    assert_eq!(cell("± y / m (95 %)"), up.half().unwrap());
    assert_eq!(rows[3][at("left out")], "yes");
    assert_eq!(
        rows[5][at("Gap before this time")],
        "3 frames without a point"
    );
    assert!(rows[1][at("Notes")].contains("95 %"));

    // Largest time first, so that row is the third.
    sheet.turn("Time");
    let view = sheet.view(&session);
    let rows = cells(&sheet.copy(&view, Style::Full).unwrap());
    let gap: Vec<_> = rows
        .iter()
        .map(|row| &row[at("Gap before this time")])
        .collect();
    assert_eq!(gap[3], "3 frames without a point");
    assert_eq!(gap.iter().filter(|words| words.is_empty()).count(), 6);
}

#[test]
fn a_gap_by_itself_is_nothing_to_copy() {
    let session = session([0, 1, 2, 3, 7, 8, 9], &[]);
    let mut sheet = Sheet::default();
    let view = sheet.view(&session);
    assert!(sheet.can_copy(&view));
    sheet.select(Cell { line: 4, column: 0 });
    sheet.extend(Cell { line: 4, column: 2 });
    assert!(!sheet.can_copy(&view) && sheet.copy(&view, Style::Full).is_none());
    sheet.extend(Cell { line: 5, column: 2 });
    assert!(sheet.can_copy(&view));
}

#[test]
fn only_the_selected_cells_are_copied_in_the_order_on_show() {
    let session = session(0..10, &[]);
    let mut sheet = Sheet {
        comma: true,
        ..Sheet::default()
    };
    sheet.turn("Twice");
    sheet.turn("Twice");
    let view = sheet.view(&session);
    // From below to above, as well.
    let (up, twice) = (column(&view, "Position along y"), column(&view, "Twice"));
    sheet.select(Cell {
        line: 2,
        column: twice,
    });
    sheet.extend(Cell {
        line: 0,
        column: up,
    });
    let text = sheet.copy(&view, Style::AsShown).unwrap();
    let rows = cells(&text);
    assert_eq!(rows[0], ["y / m", "Twice", "About the numbers"]);
    assert_eq!(rows[1][0], view.text(0, up, Decimal::Comma));
    assert!(rows[1][0].contains(',') && rows[1][0].contains(" ± "));
    let twice: Vec<&str> = rows[1..].iter().map(|row| row[1].as_str()).collect();
    assert_eq!(twice, ["18", "16", "14"]);
    assert!(rows[1][2].contains("95 %"), "{:?}", rows[1]);
}

#[test]
fn a_change_of_the_project_or_the_order_forgets_the_selection() {
    let mut session = session(0..10, &[]);
    let mut sheet = Sheet::default();
    let view = sheet.view(&session);
    sheet.select_all(&view);
    assert_eq!(sheet.selection().unwrap().lines(), 0..=9);
    assert_eq!(sheet.selection().unwrap().columns(), 0..=3);
    sheet.view(&session);
    assert!(sheet.selection().is_some());
    session.show(4);
    session.remove_point();
    let view = sheet.view(&session);
    assert!(sheet.selection().is_none());
    assert_eq!(view.table.rows(), 9);

    sheet.select_column(&view, 1, false);
    sheet.select_column(&view, 2, true);
    assert_eq!(sheet.selection().unwrap().columns(), 1..=2);
    sheet.turn("Time");
    assert!(sheet.selection().is_none());
}

#[test]
fn a_clip_without_points_has_an_empty_table() {
    let session = Session::new(opened());
    let mut sheet = Sheet::default();
    let view = sheet.view(&session);
    sheet.select_all(&view);
    assert!(view.lines.is_empty() && !sheet.can_copy(&view));
    assert!(sheet.copy(&view, Style::Full).is_none());
    assert_eq!((view.frame(0), view.next_gap(0)), (None, None));
}

#[test]
fn the_distance_from_a_curve_is_beside_the_points_that_it_goes_through() {
    let headings = |view: &View| -> Vec<_> {
        let columns = 0..view.table.columns().len();
        columns.map(|column| view.heading(column)).collect()
    };
    let mut session = session(0..10, &[4]);
    session.draw(Kind::Position, Way::Up);
    let mut sheet = Sheet::default();
    let plain = headings(&sheet.view(&session));
    assert!(!plain.iter().any(|heading| heading.contains("Distance")));

    session.set_curve(Some(Model::Parabola));
    let rows = &session.analysis().rows;
    let ends = (rows[2].state.time, rows[7].state.time);
    session.set_stretch(Some(ends));
    let view = sheet.view(&session);
    let heading = "Distance in y from the parabola / m";
    assert!(headings(&view).contains(&heading.to_owned()));
    assert!(view.choices.iter().any(|choice| choice.label == heading));
    let distance = column(&view, Analysis::LEFT_OVER);
    let says = |row| view.text(row, distance, Decimal::Point);
    // Frame 4 is left out, so the eighth point in use is in frame 8.
    let compared: Vec<_> = (0..10).filter(|&row| !says(row).is_empty()).collect();
    assert_eq!(compared, [2, 3, 5, 6, 7, 8]);
    assert!(says(3).contains('±'), "{}", says(3));
    let why = |row| view.why_empty(row, distance).unwrap();
    assert!(why(4).contains("left out") && why(9).contains("not compared"));
    // What a tool has is still told apart from it.
    let twice = column(&view, "Twice");
    assert_eq!(view.text(5, twice, Decimal::Point), "10");
    assert!(
        view.notes
            .join(" ")
            .contains("For distances from the curve")
    );

    let saved = cells_between(&session.table_text(), b',');
    let at = saved[0].iter().position(|name| name == heading).unwrap();
    let filled: Vec<_> = (0..10)
        .filter(|row| !saved[row + 1][at].is_empty())
        .collect();
    assert_eq!(filled, compared);

    // Another curve is another heading, and no curve is no column.
    session.set_curve(Some(Model::Line));
    let line = "Distance in y from the line / m".to_owned();
    assert!(headings(&sheet.view(&session)).contains(&line));
    session.set_curve(None);
    assert_eq!(headings(&sheet.view(&session)), plain);
}
