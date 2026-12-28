//! An Excel workbook: the data, a live graph of it, and how it was made.

mod chart;

use super::{Field, Graph, GraphError, Origin, Strip, explanations, strips, warnings};
use crate::fit::Doubt;
use crate::notation;
use crate::table::{CHECK, Table};
use rust_xlsxwriter::{
    Format, FormatAlign, FormatBorder, Workbook, Worksheet, XlsxError, worksheet::ColNum,
    worksheet::RowNum,
};
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WorkbookError {
    #[error(transparent)]
    Graph(#[from] GraphError),
    #[error("This table has more rows than a spreadsheet can hold, which is about a million.")]
    TooLong,
    #[error(
        "This table has more columns than a spreadsheet can hold, which is 16384. Uncertainties take a column of their own."
    )]
    TooWide,
    #[error("A note is longer than a spreadsheet cell can hold, which is 32767 characters.")]
    LongText,
    #[error("The spreadsheet could not be made: {0}")]
    Other(String),
}

impl From<XlsxError> for WorkbookError {
    fn from(error: XlsxError) -> Self {
        match error {
            XlsxError::MaxStringLengthExceeded => Self::LongText,
            other => Self::Other(other.to_string()),
        }
    }
}

/// The contents of an `.xlsx` file. Numbers are kept in full and shown rounded
/// to suit their uncertainty.
pub fn xlsx(
    table: &Table,
    origin: &Origin,
    graph: Option<&Graph>,
) -> Result<Vec<u8>, WorkbookError> {
    let units = notation::now().units;
    let graph = graph.map(|graph| graph.clone().in_units(table, units));
    let (table, graph) = (&table.clone().in_units(units), graph.as_ref());
    let strips = strips(table);
    // The rows of the table go under a row of headings.
    if table.rows() >= MOST_ROWS {
        return Err(WorkbookError::TooLong);
    }
    if strips.len() > MOST_COLUMNS {
        return Err(WorkbookError::TooWide);
    }
    let mut book = Workbook::new();
    write_data(book.add_worksheet(), table, &strips)?;
    if let Some(graph) = graph {
        chart::write(book.add_worksheet(), table, graph)?;
    }
    write_origin(book.add_worksheet(), table, origin, graph)?;
    Ok(book.save_to_buffer()?)
}

/// [`xlsx`] for the list of formats, without a graph.
pub(super) fn file(table: &Table, origin: &Origin) -> Result<Vec<u8>, String> {
    xlsx(table, origin, None).map_err(|why| why.to_string())
}

/// Two characters may not be in an XML file, so with one of them in a name the whole
/// workbook would not open.
fn allowed(text: &str) -> String {
    text.replace(['\u{fffe}', '\u{ffff}'], "\u{fffd}")
}

const MOST_ROWS: usize = 1_048_576;
const MOST_COLUMNS: usize = 16_384;
const DATA: &str = "Data";
const FADED: u32 = 0x80_80_80;

fn row_number(row: usize) -> Result<RowNum, WorkbookError> {
    RowNum::try_from(row).map_err(|_| WorkbookError::TooLong)
}

fn column_number(column: usize) -> Result<ColNum, WorkbookError> {
    ColNum::try_from(column).map_err(|_| WorkbookError::TooWide)
}

fn heading_format() -> Format {
    Format::new()
        .set_bold()
        .set_text_wrap()
        .set_align(FormatAlign::Center)
        .set_border_bottom(FormatBorder::Thin)
}

/// Set in a little, so that words do not touch the number on their left.
fn words_format() -> Format {
    Format::new().set_indent(1)
}

fn write_data(sheet: &mut Worksheet, table: &Table, strips: &[Strip]) -> Result<(), WorkbookError> {
    sheet.set_name(DATA)?;
    sheet.set_freeze_panes(1, 0)?;
    // On paper: all the columns side by side, with the headings on every page.
    sheet.set_repeat_rows(0, 0)?;
    sheet.set_print_fit_to_pages(1, 0);
    for (index, strip) in strips.iter().enumerate() {
        let column = column_number(index)?;
        sheet.write_string_with_format(0, column, allowed(&strip.heading), &heading_format())?;
        let longest = strip.fields.iter().map(|f| match f {
            Field::Text(text) => text.chars().count(),
            _ => 0,
        });
        let widest = longest
            .max()
            .unwrap_or(0)
            .max(strip.heading.chars().count());
        sheet.set_column_width(column, (widest as f64 + 2.0).clamp(11.0, 60.0))?;
        for (row, field) in strip.fields.iter().enumerate() {
            let mut format = match field {
                Field::Text(_) => words_format(),
                _ => Format::new(),
            };
            if table.is_left_out(row) {
                format = format.set_font_color(FADED).set_italic();
            }
            let row = row_number(row + 1)?;
            match field {
                Field::Empty => {}
                Field::Number(number, last) => {
                    let format = format.set_num_format(number_format(*number, *last));
                    sheet.write_number_with_format(row, column, *number, &format)?;
                }
                // Always text to a spreadsheet, whatever it starts with.
                Field::Text(text) => {
                    sheet.write_string_with_format(row, column, allowed(text), &format)?;
                }
            }
        }
    }
    Ok(())
}

/// Shows a number up to its last useful digit. The cell still holds all of it.
fn number_format(number: f64, last: Option<i32>) -> String {
    let Some(last) = last else {
        return "General".into();
    };
    let first = if number == 0.0 {
        last
    } else {
        number.abs().log10().floor() as i32
    };
    let (places, power) = if last < -6 || first > 8 {
        ((first - last).clamp(0, 15), "E+00")
    } else {
        ((-last).max(0), "")
    };
    match places {
        0 => format!("0{power}"),
        n => format!("0.{}{power}", "0".repeat(n as usize)),
    }
}

fn write_origin(
    sheet: &mut Worksheet,
    table: &Table,
    origin: &Origin,
    graph: Option<&Graph>,
) -> Result<(), WorkbookError> {
    sheet.set_name("About")?;
    let made_with = format!("Open Physics Tracker {}", env!("CARGO_PKG_VERSION"));
    let uncertainty = table.about_uncertainties();
    // The table and the graph may be from the same fit.
    let mut doubts = table.doubts().to_vec();
    if let Some(fit) = graph.and_then(|graph| graph.best_fit.as_ref()) {
        doubts.extend(fit.doubts.iter().filter(|d| !table.doubts().contains(d)));
    }
    let (of_object, of_curve): (Vec<Doubt>, Vec<Doubt>) = doubts
        .into_iter()
        .partition(|doubt| doubt.is_about_object());
    let of_object = warnings(&of_object);
    let (warned, explained) = (warnings(&of_curve), explanations(&of_curve));
    let mut lines = vec![
        ("Made with", made_with.as_str()),
        ("Video", &origin.video),
        ("Scale", &origin.scale),
        ("Frame rate", &origin.frame_rate),
        ("Smoothing", &origin.smoothing),
    ];
    lines.extend(of_object.iter().map(|words| ("Object", words.as_str())));
    lines.extend(warned.iter().map(|words| ("Best fit", words.as_str())));
    let of_objects = table.warnings_of_objects().iter();
    lines.extend(of_objects.map(|words| ("Object", words.as_str())));
    let to_check = table.about_to_check();
    lines.extend(to_check.iter().map(|words| (CHECK, words.as_str())));
    if let Some(meaning) = &uncertainty {
        lines.push(("Uncertainty", meaning));
    }
    lines.extend(table.column_notes().into_iter().map(|note| ("Note", note)));
    lines.extend(explained.iter().map(|words| ("Best fit", words.as_str())));
    if table.any_left_out() {
        let meaning = "Rows marked yes under \"left out\" were not used in any fit.";
        lines.push(("Left out", meaning));
    }
    if graph.is_some_and(|graph| graph.best_fit.is_some()) {
        let meaning = "Changing a row, or its \"left out\" mark, moves its point on the graph, but \
                       the best-fit line and its values stay as they were when this file was made.";
        lines.push(("Best fit", meaning));
    }
    lines.extend(origin.notes.iter().map(|note| ("Note", note.as_str())));
    let plain = Format::new().set_text_wrap().set_align(FormatAlign::Top);
    let bold = plain.clone().set_bold();
    sheet.set_column_width(0, 14)?;
    sheet.set_column_width(1, 80)?;
    sheet.set_print_fit_to_pages(1, 0);
    for (row, (name, words)) in lines.into_iter().enumerate() {
        let row = row_number(row)?;
        let words = if words.trim().is_empty() {
            "Not recorded"
        } else {
            words
        };
        sheet.write_string_with_format(row, 0, name, &bold)?;
        sheet.write_string_with_format(row, 1, allowed(words), &plain)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::number_format;

    #[test]
    fn cells_show_the_digits_that_matter() {
        let cases = [
            (1.234567, Some(-3), "0.000"),
            (56_789.0, Some(2), "0"),
            (5.21e-7, Some(-9), "0.00E+00"),
            (1.234e10, Some(7), "0.000E+00"),
            (0.0, Some(-2), "0.00"),
            (0.0, Some(-9), "0E+00"),
            (0.1, None, "General"),
        ];
        for (number, last, format) in cases {
            assert_eq!(number_format(number, last), format, "{number}");
        }
    }
}
