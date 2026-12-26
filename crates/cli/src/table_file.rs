//! Where the table goes, for every command that can write one.

use crate::output::{check_new, name, note, shown, write_new};
use anyhow::{Result, anyhow, bail};
use clap::Args;
use std::path::{Path, PathBuf};
use tracker_core::export::{FORMATS, Format, Origin};
use tracker_core::table::Table;

#[derive(Args)]
pub struct TableOptions {
    /// Where to write the table as CSV, whatever the name ends with
    #[arg(long, value_name = "FILE")]
    csv: Option<PathBuf>,
    #[arg(long, value_name = "FILE", conflicts_with = "csv", help = help())]
    table: Option<PathBuf>,
}

/// A file for the table that was not there when it was asked for.
pub struct TableFile<'a> {
    pub path: &'a Path,
    format: &'static Format,
    /// The option that asks for this format, with a name to copy.
    pub example: String,
}

fn help() -> String {
    let kinds = FORMATS.iter();
    let kinds: Vec<_> = kinds
        .map(|format| format!(".{} ({})", format.ending, format.name))
        .collect();
    format!(
        "Where to write the table. The end of the name says as what: {}",
        kinds.join(", ")
    )
}

impl TableOptions {
    /// The file asked for, if any. Finds mistakes in its name before any work is done.
    pub fn file(&self) -> Result<Option<TableFile<'_>>> {
        let (path, format, option) = match (&self.csv, &self.table) {
            (Some(path), _) => (path, &FORMATS[0], "csv"),
            (None, Some(path)) => (path, format_of(path)?, "table"),
            (None, None) => return Ok(None),
        };
        check_new(path)?;
        Ok(Some(TableFile {
            path,
            format,
            example: format!("--{option} table.{}", format.ending),
        }))
    }
}

fn format_of(path: &Path) -> Result<&'static Format> {
    if let Some(format) = Format::of(path) {
        return Ok(format);
    }
    let endings: Vec<_> = FORMATS.iter().map(|format| format.ending).collect();
    bail!(
        "The name of the table has to end in .{}, such as table.{}.",
        endings.join(" or ."),
        endings[0]
    )
}

impl TableFile<'_> {
    pub fn write(&self, table: &Table, origin: &Origin) -> Result<()> {
        let bytes = (self.format.write)(table, origin).map_err(|why| anyhow!(shown(&why)))?;
        write_new(self.path, &bytes)?;
        note(&format!("Wrote {}", name(self.path)));
        Ok(())
    }
}
