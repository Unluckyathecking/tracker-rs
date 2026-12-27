//! Where the picture of a graph goes, for every command that can draw one.

use crate::output::{check_new, name, note, write_new};
use crate::parse;
use crate::table_file::TableFile;
use anyhow::{Result, anyhow, bail, ensure};
use clap::Args;
use std::path::{Path, PathBuf, absolute};
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::export::{PICTURES, Picture, PictureFormat, Subject};
use tracker_core::project::FitChoice;
use tracker_core::table::Decimal;

#[derive(Args)]
pub struct PictureOptions {
    #[arg(long, value_name = "FILE", help = help())]
    picture: Option<PathBuf>,
    #[arg(
        long,
        value_name = "QUANTITY",
        value_parser = parse::quantity,
        requires = "picture",
        help = format!(
            "What the picture shows against time: {}. Without it, the position that the curve \
             is fitted to, or that changes most",
            parse::quantities()
        )
    )]
    quantity: Option<Quantity>,
}

/// A file for the picture that was not there when it was asked for.
pub struct PictureFile<'a> {
    pub path: &'a Path,
    format: &'static PictureFormat,
    quantity: Option<Quantity>,
    /// The option that asks for this format, with a name to copy.
    pub example: String,
}

fn help() -> String {
    let kinds = PICTURES.iter();
    let kinds: Vec<_> = kinds
        .map(|format| format!(".{} ({})", format.ending, format.name))
        .collect();
    format!(
        "Where to draw a graph. It shows every point, also of a project whose graph is zoomed \
         in the window. The end of the name says as what: {}",
        kinds.join(", ")
    )
}

impl PictureOptions {
    /// The file asked for, if any. Finds mistakes in its name before any work is done.
    pub fn file(&self) -> Result<Option<PictureFile<'_>>> {
        let Some(path) = &self.picture else {
            return Ok(None);
        };
        let format = format_of(path)?;
        check_new(path)?;
        let asked = self.quantity.map_or(String::new(), |quantity| {
            format!(" --quantity {}", parse::name_of(quantity))
        });
        Ok(Some(PictureFile {
            path,
            format,
            quantity: self.quantity,
            example: format!("--picture graph.{}{asked}", format.ending),
        }))
    }
}

fn format_of(path: &Path) -> Result<&'static PictureFormat> {
    if let Some(format) = PictureFormat::of(path) {
        return Ok(format);
    }
    let endings: Vec<_> = PICTURES.iter().map(|format| format.ending).collect();
    bail!(
        "The name of the picture has to end in .{}, such as graph.{}.",
        endings.join(" or ."),
        endings[0]
    )
}

impl PictureFile<'_> {
    /// Draw the motion, with the curve if it fits. `object` is what the key calls it, if
    /// there are others that it could be taken for.
    pub fn write(&self, analysis: &Analysis, object: &str, curve: Option<FitChoice>) -> Result<()> {
        let bytes = self.drawn(analysis, object, curve);
        write_new(self.path, &bytes?)?;
        note(&format!("Wrote {}", name(self.path)));
        Ok(())
    }

    fn drawn(&self, analysis: &Analysis, name: &str, curve: Option<FitChoice>) -> Result<Vec<u8>> {
        let clearest = || match curve {
            Some(choice) => choice.quantity(),
            None => Quantity::clearest([&analysis.rows[..]].into_iter()),
        };
        let quantity = self.quantity.unwrap_or_else(clearest);
        let subject = Subject {
            name,
            look: 0,
            analysis,
        };
        let mut picture = Picture::of_motion(&[(0, subject)], quantity, Decimal::Point)?;
        // Why a curve does not fit is told with the results.
        let fitted = curve.and_then(|choice| Some((choice, analysis.fit_with_notes(choice).ok()?)));
        if let Some((choice, (fit, notes))) = fitted {
            picture = picture.with_curve((analysis, choice, quantity), &fit, &notes)?;
        }
        (self.format.write)(&picture).map_err(|why| anyhow!(why))
    }
}

/// `--csv` takes any name, so also that of the picture.
pub fn need_two_names(table: &TableFile, picture: &PictureFile) -> Result<()> {
    ensure!(
        absolute(table.path)? != absolute(picture.path)?,
        "The table and the picture need different names."
    );
    Ok(())
}
