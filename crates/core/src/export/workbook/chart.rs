//! A graph that belongs to the spreadsheet, so it can be restyled there and
//! follows any change to the data.

use super::{DATA, WorkbookError, column_number, heading_format, row_number, words_format};
use crate::export::graph::{BestFit, Graph, check, equation, unchecked};
use crate::export::{ESTIMATED, doubts_about, explanations, warnings};
use crate::table::{Table, Value, notes_of, unit_text};
use rust_xlsxwriter::{
    Chart, ChartAxisLabelPosition, ChartErrorBars, ChartErrorBarsType, ChartFont, ChartFormat,
    ChartLegendPosition, ChartLine, ChartMarker, ChartMarkerType, ChartRange, ChartSolidFill,
    ChartType, Format, FormatAlign, Formula, Worksheet, utility::row_col_to_cell,
    worksheet::ColNum, worksheet::RowNum,
};

const GRAPH: &str = "Graph";
/// The numbers behind the graph start to the right of it.
const USED: ColNum = 14;
const LEFT_OUT: ColNum = 15;
const LINE_X: ColNum = 16;
const LINE_Y: ColNum = 17;
/// The values of the fit go under the graph, this far below its top.
const VALUES: RowNum = 28;
/// Fewer characters than fit across the graph in any usual font.
const LINE_LENGTH: usize = 100;
/// In points, for one line of text.
const LINE_HEIGHT: f64 = 15.0;

/// Where a column of the table is on the data sheet.
struct Place {
    value: ColNum,
    half: Option<ColNum>,
}

fn place(table: &Table, index: usize) -> Result<Place, WorkbookError> {
    let has_half = |index: usize| table.columns()[index].uncertainty_heading().is_some();
    let before = index + (0..index).filter(|&i| has_half(i)).count();
    Ok(Place {
        value: column_number(before)?,
        half: has_half(index)
            .then(|| column_number(before + 1))
            .transpose()?,
    })
}

pub(super) fn write(
    sheet: &mut Worksheet,
    table: &Table,
    graph: &Graph,
) -> Result<(), WorkbookError> {
    check(table, graph)?;
    sheet.set_name(GRAPH)?;
    let (x, y) = (place(table, graph.x)?, place(table, graph.y)?);
    write_heights(sheet, table, graph, &x, &y)?;
    let top = write_words(sheet, table, graph)?;

    let mut chart = Chart::new(ChartType::Scatter);
    chart.set_width(860).set_height(520);
    let are_estimates = graph.shows_estimates(table);
    add_points(&mut chart, table, &x, &y, are_estimates)?;
    // The last row that is printed.
    let mut last = top + VALUES;
    if let Some(fit) = &graph.best_fit {
        write_fit(sheet, fit, last)?;
        last += row_number(fit.values.len())?;
        // The values may be read, or copied, without what is above the graph.
        if let Some(warning) = unchecked(table, graph)?.filter(|_| !fit.values.is_empty()) {
            last += 1;
            write_line(sheet, last, &warning)?;
        }
        add_line(&mut chart, fit)?;
    }
    dress(&mut chart, table, graph);
    sheet.insert_chart(top, 0, &chart)?;
    print_on_one_page(sheet, last)
}

/// What a drawing says above the graph about doubts, places to check and the two columns.
/// This page may be printed without the one that says the rest. Returns the row under it.
fn write_words(
    sheet: &mut Worksheet,
    table: &Table,
    graph: &Graph,
) -> Result<RowNum, WorkbookError> {
    let doubts = doubts_about(table, graph);
    let notes = notes_of([graph.x, graph.y].map(|column| &table.columns()[column]));
    let mut words = warnings(&doubts);
    words.extend_from_slice(table.warnings_of_objects());
    words.extend(unchecked(table, graph)?);
    words.extend(notes.into_iter().map(str::to_owned));
    words.extend(explanations(&doubts));
    for (row, words) in words.iter().enumerate() {
        write_line(sheet, row_number(row)?, words)?;
    }
    row_number(words.len())
}

/// Words across the whole width of the graph.
fn write_line(sheet: &mut Worksheet, row: RowNum, words: &str) -> Result<(), WorkbookError> {
    let format = Format::new().set_text_wrap().set_align(FormatAlign::Top);
    // Nothing makes a row grow by itself where cells are joined.
    let lines = words.chars().count().div_ceil(LINE_LENGTH);
    sheet.set_row_height(row, LINE_HEIGHT * lines as f64)?;
    sheet.merge_range(row, 0, row, USED - 1, words, &format)?;
    Ok(())
}

fn add_points(
    chart: &mut Chart,
    table: &Table,
    x: &Place,
    y: &Place,
    are_estimates: bool,
) -> Result<(), WorkbookError> {
    let last = row_number(table.rows())?;
    // Hollow, so that nobody takes an estimate for a point that was measured.
    let (name, inside) = match are_estimates {
        true => (ESTIMATED, "#FFFFFF"),
        false => ("Measured", "#00324D"),
    };
    let circle = ChartMarkerType::Circle;
    let mut series = vec![(name, USED, circle, "#00324D", inside)];
    if table.any_left_out() {
        series.push((
            "Left out",
            LEFT_OUT,
            ChartMarkerType::X,
            "#8A8A8A",
            "#8A8A8A",
        ));
    }
    // Smaller marks where there are many, or they would hide the line.
    let size = if table.rows() > 60 { 3 } else { 6 };
    for (name, column, marker, color, inside) in series {
        let series = chart.add_series();
        series
            .set_name(name)
            .set_categories((DATA, 1, x.value, last, x.value))
            .set_values((GRAPH, 1, column, last, column))
            .set_marker(
                ChartMarker::new()
                    .set_type(marker)
                    .set_size(size)
                    .set_format(
                        ChartFormat::new()
                            .set_solid_fill(ChartSolidFill::new().set_color(inside))
                            .set_border(ChartLine::new().set_color(color)),
                    ),
            );
        let bars = |column: ColNum| {
            let halves = ChartRange::new_from_range(DATA, 1, column, last, column);
            let mut bars = ChartErrorBars::new();
            bars.set_type(ChartErrorBarsType::Custom(halves.clone(), halves))
                .set_format(ChartLine::new().set_color("#5B7A8C").set_width(1));
            bars
        };
        if let Some(column) = x.half {
            series.set_x_error_bars(&bars(column));
        }
        if let Some(column) = y.half {
            series.set_y_error_bars(&bars(column));
        }
    }
    Ok(())
}

/// The graph and the values of the fit, down to the last row of them, without the columns of
/// numbers beside them, which would cut the graph into pieces on paper.
fn print_on_one_page(sheet: &mut Worksheet, last: RowNum) -> Result<(), WorkbookError> {
    sheet.set_print_area(0, 0, last, USED - 1)?;
    sheet.set_landscape().set_print_fit_to_pages(1, 1);
    Ok(())
}

/// Heights to draw, taken from the data sheet by formula. Marking a row there as
/// left out, or bringing one back, moves its point from one set to the other.
fn write_heights(
    sheet: &mut Worksheet,
    table: &Table,
    graph: &Graph,
    x: &Place,
    y: &Place,
) -> Result<(), WorkbookError> {
    // The marks come straight after the columns of the table on the data sheet.
    let marks = table
        .columns()
        .iter()
        .map(|c| 1 + usize::from(c.uncertainty_heading().is_some()));
    let marks = column_number(marks.sum())?;
    let name = table.columns()[graph.y].heading();
    sheet.write_string_with_format(0, USED, format!("{name} used"), &heading_format())?;
    if table.any_left_out() {
        sheet.write_string_with_format(
            0,
            LEFT_OUT,
            format!("{name} left out"),
            &heading_format(),
        )?;
    }
    let (across, up) = (&table.columns()[graph.x], &table.columns()[graph.y]);
    for index in 0..table.rows() {
        let row = row_number(index + 1)?;
        let cell = |column| format!("{DATA}!{}", row_col_to_cell(row, column));
        let (x, y, mark) = (cell(x.value), cell(y.value), cell(marks));
        let value = across.value(index).and(up.value(index));
        // A spreadsheet leaves #N/A off a graph, but draws an empty cell as zero.
        let mut put = |column, unless: String, shown: bool| {
            let result = value.filter(|_| shown).map(|v| v.value().to_string());
            let formula = Formula::new(format!("=IF(OR({x}=\"\",{y}=\"\"{unless}),NA(),{y})"))
                .set_result(result.unwrap_or_else(|| "#N/A".into()));
            sheet.write_formula(row, column, formula).map(|_| ())
        };
        if table.any_left_out() {
            let left_out = table.is_left_out(index);
            put(USED, format!(",{mark}=\"yes\""), !left_out)?;
            put(LEFT_OUT, format!(",{mark}<>\"yes\""), left_out)?;
        } else {
            put(USED, String::new(), true)?;
        }
    }
    Ok(())
}

fn write_fit(sheet: &mut Worksheet, fit: &BestFit, under: RowNum) -> Result<(), WorkbookError> {
    let bold = heading_format();
    sheet.write_string_with_format(0, LINE_X, "best fit, across", &bold)?;
    sheet.write_string_with_format(0, LINE_Y, "best fit, up", &bold)?;
    for (index, (x, y)) in fit.curve.iter().enumerate() {
        let row = row_number(index + 1)?;
        sheet.write_number(row, LINE_X, *x)?;
        sheet.write_number(row, LINE_Y, *y)?;
    }
    sheet.write_string(under - 1, 0, fit.label())?;
    if fit.values.is_empty() {
        return Ok(());
    }
    for (column, heading) in ["", "value", "±", "unit"].into_iter().enumerate() {
        sheet.write_string_with_format(under, column_number(column)?, heading, &bold)?;
    }
    for (index, found) in fit.values.iter().enumerate() {
        let row = under + 1 + row_number(index)?;
        sheet.write_string(row, 0, equation(&found.symbol))?;
        let last = found.value.last_place();
        let mut put = |column, number: f64| {
            let format = super::number_format(number, last);
            let format = Format::new().set_num_format(format);
            sheet
                .write_number_with_format(row, column, number, &format)
                .map(|_| ())
        };
        put(1, found.value.value())?;
        if let Some(half) = found.value.half() {
            put(2, half)?;
        } else if found.value.is_not_known() {
            sheet.write_string(row, 2, super::super::NOT_KNOWN)?;
        }
        sheet.write_string_with_format(row, 3, unit_text(&found.unit), &words_format())?;
    }
    Ok(())
}

/// The line comes from the program's own fit. A spreadsheet's trend line would
/// ignore the uncertainties and give slightly different values.
fn add_line(chart: &mut Chart, fit: &BestFit) -> Result<(), WorkbookError> {
    if fit.curve.is_empty() {
        return Ok(());
    }
    let last = row_number(fit.curve.len())?;
    chart
        .add_series()
        .set_name(&words(&fit.label()))
        .set_categories((GRAPH, 1, LINE_X, last, LINE_X))
        .set_values((GRAPH, 1, LINE_Y, last, LINE_Y))
        .set_marker(ChartMarker::new().set_none())
        .set_format(ChartLine::new().set_color("#D55E00").set_width(2));
    Ok(())
}

/// The spreadsheet crate takes a name such as `=A1` or `Go!A1` for a reference
/// to a cell. Spaces around it, which do not show, keep it as words.
fn words(name: &str) -> String {
    if name.starts_with('=') || name.contains('!') {
        format!(" {name} ")
    } else {
        name.to_owned()
    }
}

/// How the numbers along an axis are written, with powers of ten in place of a
/// row of zeros. The spreadsheet chooses the steps between them, so there is room
/// for steps down to a hundredth of the spread. Places after the first only show
/// if they are needed.
fn axis_format(values: &[f64]) -> String {
    let largest = values.iter().fold(0.0, |most, v| v.abs().max(most));
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    if largest == 0.0 {
        return "General".into();
    }
    // Values that are all the same get an axis about as long as they are large.
    let spread = match high - low {
        spread if spread > 1e-13 * largest => spread,
        _ => largest,
    };
    let (places, power) = if (1e-3..1e6).contains(&largest) {
        let places = -(spread / 100.0).log10().floor();
        let whole = (largest + spread).log10().floor().max(0.0) + 1.0;
        // `General` stops at about ten digits.
        if places + whole <= 9.0 {
            return "General".into();
        }
        (places, "")
    } else {
        ((100.0 * (1.0 + largest / spread)).log10().ceil(), "E+00")
    };
    let more = "#".repeat(places.clamp(1.0, 14.0) as usize - 1);
    format!("0.0{more}{power}")
}

fn dress(chart: &mut Chart, table: &Table, graph: &Graph) {
    match graph.title.trim() {
        "" => chart.title().set_hidden(),
        title => chart.title().set_name(&words(title)),
    };
    chart.legend().set_position(ChartLegendPosition::Bottom);
    let font = |size: u32| ChartFont::new().set_size(size).unset_bold().clone();
    let pale = ChartLine::new().set_color("#DEDEDE").clone();
    let columns = [graph.x, graph.y].map(|column| &table.columns()[column]);
    // A row that lacks one of the two numbers is not on the graph.
    let drawn = |row: &usize| columns.iter().all(|c| c.value(*row).is_some());
    let drawn: Vec<usize> = (0..table.rows()).filter(drawn).collect();
    for (index, column) in columns.into_iter().enumerate() {
        let values = drawn.iter().filter_map(|&row| column.value(row));
        let values: Vec<f64> = values.map(Value::value).collect();
        let axis = if index == 0 {
            chart.x_axis()
        } else {
            chart.y_axis()
        };
        axis.set_name(&words(&column.heading()))
            .set_name_font(&font(12))
            .set_font(&font(11))
            .set_num_format(axis_format(&values))
            .set_major_gridlines(true)
            .set_major_gridlines_line(&pale)
            // Beside the graph even when the axes cross in the middle of it.
            .set_label_position(ChartAxisLabelPosition::Low);
    }
}
