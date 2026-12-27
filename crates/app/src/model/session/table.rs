//! The table to save for a spreadsheet, with every object in it.

use super::Session;
use super::tools::placed;
use crate::model::TableToSave;
use std::collections::BTreeMap;
use tracker_core::export::{Format, Origin};
use tracker_core::table::{CHECK, Cells, Column, Coverage, Table, Value};

const FRAME: usize = 0;
const VIDEO_TIME: usize = 1;

/// How many columns at the start of a table are the same for all objects: the frame and
/// its two times.
const SHARED: usize = 3;

/// A time in the video, and its frame. Marks from a file can disagree about that, and
/// then they are not at one moment.
type Moment = (u64, u64);

impl Session {
    /// The table with every object, and how its numbers were made.
    pub fn table_for_file(&self, format: &'static Format) -> TableToSave {
        let mut origin = Origin::of(self.project());
        origin.notes.extend(self.beyond_shown());
        TableToSave {
            format,
            table: self.table_to_save(),
            origin,
        }
    }

    /// With one object it is [`Session::table`]. With several, each has columns of its
    /// own under its name, even if no other has points now, and those of the tools stand
    /// after the ones of the object chosen.
    /// What the user wrote about single frames comes last.
    pub fn table_to_save(&self) -> Table {
        self.project().with_notes(self.table_of_all())
    }

    fn table_of_all(&self) -> Table {
        let others = self.worked.others.iter();
        let others = others.map(|other| (other.place, other.analysis.table()));
        let mut all: Vec<(usize, Table)> = others.chain([(self.object, self.table())]).collect();
        all.retain(|(_, table)| table.rows() > 0);
        if !self.has_several() || all.is_empty() {
            return self.table();
        }
        all.sort_by_key(|(place, _)| *place);
        let parts = all.into_iter().map(|(place, table)| Part {
            name: &self.objects()[place].name,
            table,
        });
        let doubt = self.project().distance_doubt().unwrap_or_default();
        join(&parts.collect::<Vec<_>>(), &doubt)
    }
}

/// What one object brings to the table.
struct Part<'a> {
    name: &'a str,
    table: Table,
}

/// A row for each moment at which any of the objects was seen. The others are blank
/// there. The `doubt` is about all of them.
fn join(parts: &[Part<'_>], doubt: &str) -> Table {
    let mut rows: BTreeMap<Moment, Vec<Option<usize>>> = BTreeMap::new();
    for (k, part) in parts.iter().enumerate() {
        for row in 0..part.table.rows() {
            let from = rows.entry(moment(&part.table, row));
            from.or_insert_with(|| vec![None; parts.len()])[k] = Some(row);
        }
    }
    let rows: Vec<Vec<Option<usize>>> = rows.into_values().collect();
    let mut columns: Vec<Column> = (0..SHARED).map(|k| shared(parts, &rows, k)).collect();
    for (k, part) in parts.iter().enumerate() {
        let from: Vec<Option<usize>> = rows.iter().map(|from| from[k]).collect();
        columns.extend(of_one(part, &from));
    }
    let table = Table::new(columns).expect("every column has an entry for each moment");
    let to_check = |from: &[Option<usize>]| {
        let mut each = from.iter().zip(parts);
        each.any(|(row, part)| row.is_some_and(|row| part.table.is_to_check(row)))
    };
    let marked = rows.iter().enumerate().filter(|(_, from)| to_check(from));
    let table = marked.fold(table, |table, (row, _)| {
        table.with_to_check(row, true).expect("the row is there")
    });
    let each = parts.iter().map(|part| (part.name, &part.table));
    let coverage = coverage(parts, doubt);
    table.with_warnings_of(each).with_coverage(coverage)
}

fn moment(table: &Table, row: usize) -> Moment {
    let bits = |column: usize| {
        let value = table.columns()[column].value(row);
        in_order(value.map_or(0.0, Value::value))
    };
    (bits(VIDEO_TIME), bits(FRAME))
}

/// Bits that sort as the numbers do.
fn in_order(number: f64) -> u64 {
    let bits = number.to_bits();
    if number.is_sign_negative() {
        !bits
    } else {
        bits | 1 << 63
    }
}

/// A column that is the same for every object that has an entry.
fn shared(parts: &[Part<'_>], rows: &[Vec<Option<usize>>], column: usize) -> Column {
    let values = rows.iter().map(|from| {
        let mut seen = from.iter().zip(parts);
        seen.find_map(|(row, part)| part.table.columns()[column].value((*row)?))
    });
    Column {
        cells: Cells::Numbers(values.collect()),
        ..parts[0].table.columns()[column].clone()
    }
}

/// The columns of one object, with entries from these rows of its table. Whether a point
/// is left out or has to be checked is said for each object, as it need not be so for
/// the others at that moment.
fn of_one(part: &Part<'_>, from: &[Option<usize>]) -> Vec<Column> {
    let table = &part.table;
    let own = table.columns()[SHARED..].iter();
    let mut columns: Vec<Column> = own.map(|c| named(placed(c, from), part.name)).collect();
    let marked = [
        marked("Left out", table, from, Table::is_left_out),
        marked(CHECK, table, from, Table::is_to_check),
    ];
    let marked = marked.into_iter().flatten();
    columns.extend(marked.map(|column| named(column, part.name)));
    columns
}

/// A column that says yes at the points for which this is so, if there are any.
fn marked(
    name: &str,
    table: &Table,
    from: &[Option<usize>],
    is: fn(&Table, usize) -> bool,
) -> Option<Column> {
    let so = from.iter().map(|row| row.is_some_and(|row| is(table, row)));
    let so: Vec<bool> = so.collect();
    let words = so.iter().map(|so| if *so { "yes" } else { "" });
    so.contains(&true).then(|| Column::text(name, words))
}

fn named(column: Column, object: &str) -> Column {
    let symbol = match column.symbol.trim() {
        "" => String::new(),
        symbol => format!("{symbol} ({object})"),
    };
    Column {
        name: format!("{} ({object})", column.name),
        symbol,
        ..column
    }
}

/// Said once if it is the same for all, as the `doubt` that each begins with always is.
fn coverage(parts: &[Part<'_>], doubt: &str) -> Coverage {
    let first = parts[0].table.coverage();
    if parts.iter().all(|part| part.table.coverage() == first) {
        return first.clone();
    }
    let each = |of: fn(&Coverage) -> &str| {
        let each = parts.iter().map(|part| {
            let said = of(part.table.coverage());
            let own = said.strip_prefix(doubt).unwrap_or(said).trim_start();
            format!("{}: {own}", part.name)
        });
        let each = each.collect::<Vec<_>>().join(" ");
        format!("{doubt} {each}").trim_start().to_owned()
    };
    Coverage {
        full: each(|coverage| &coverage.full),
        brief: each(|coverage| &coverage.brief),
        ..*first
    }
}

#[cfg(test)]
mod tests {
    use super::in_order;

    #[test]
    fn times_sort_as_numbers_do() {
        let times = [f64::MIN, -2.0, -0.5, 0.0, 1e-300, 0.5, 2.0, f64::MAX];
        assert!(times.windows(2).all(|t| in_order(t[0]) < in_order(t[1])));
    }
}
