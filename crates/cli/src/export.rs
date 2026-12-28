//! `opt-track export`: the motion again, from a saved project.
//!
//! This never looks for the project's video, which could be a link to another
//! computer. The marks are enough.

use crate::output::{name, note, print, shown};
use crate::picture_file::{PictureOptions, need_two_names};
use crate::table_file::TableOptions;
use crate::{parse, report};
use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::Args;
use std::path::PathBuf;
use tracker_core::export::Origin;
use tracker_core::notation::{self, Units};
use tracker_core::project::{Project, ProjectError, TrackedObject, UNITS, quoted};

#[derive(Args)]
#[command(after_help = "Without a file to write, the table is printed.")]
pub struct Options {
    project: PathBuf,
    /// Which object, if the project has several
    #[arg(long, value_name = "NAME")]
    object: Option<String>,
    /// Which object, by its place in the project, counting from 1
    #[arg(long, value_name = "NUMBER", conflicts_with = "object")]
    object_number: Option<usize>,
    #[command(flatten)]
    table: TableOptions,
    #[command(flatten)]
    picture: PictureOptions,
}

pub fn run(options: &Options) -> Result<()> {
    let file = options.table.file()?;
    let picture = options.picture.file()?;
    if let (Some(table), Some(picture)) = (&file, &picture) {
        need_two_names(table, picture)?;
    }
    let project = open(options)?;
    let object = choose(&project, options)?;
    // The files say what the window would.
    match project.part::<Units>(UNITS) {
        Ok(units) => notation::set_units(units),
        Err(_) => note(
            "Note: The units chosen in this project cannot be read, so times are in s and \
             masses in kg.",
        ),
    }
    let analysis = project.analyse(object)?;
    ensure!(
        !analysis.rows.is_empty(),
        "There are no positions to use for {}. Track it first.",
        quoted(&object.name)
    );
    report::notes(analysis.speed_doubt.as_slice());
    report::notes(&analysis.notes);
    report::notes(&[analysis.about_uncertainties()]);
    let (curve, table) = match object.fit.map(|choice| report::curve(&analysis, choice)) {
        Some(Ok(curve)) => {
            curve.print_notes();
            (curve.text, curve.table)
        }
        Some(Err(why)) => {
            report::warnings_without_curve(&analysis);
            note(&format!("Note: The curve does not fit. {why}"));
            (String::new(), analysis.table())
        }
        None => {
            report::warnings_without_curve(&analysis);
            (String::new(), analysis.table())
        }
    };
    let table = project.with_notes(table);
    if let Some(file) = &file {
        file.write(&table, &origin(&project, object))?;
    }
    if let Some(picture) = &picture {
        let name = match project.objects.len() {
            1 => "",
            _ => &object.name,
        };
        // The numbers are worth having without it.
        let drawn = picture.write(&analysis, name, object.fit);
        print(&curve)?;
        return drawn;
    }
    if file.is_none() {
        // Only the table, so that it can go straight into another program.
        if !curve.is_empty() {
            note(curve.trim_end());
        }
        report::notes(&table.column_notes());
        return print(&report::piped(&table));
    }
    print(&curve)
}

/// How the numbers were made, for somebody who may only ever see the file.
fn origin(project: &Project, object: &TrackedObject) -> Origin {
    let mut origin = Origin::of(project);
    if project.objects.len() > 1 {
        origin.notes.push(format!(
            "The project has several objects. Only {} is in this file.",
            quoted(&object.name)
        ));
    }
    origin
}

fn open(options: &Options) -> Result<Project> {
    let project = Project::open(&options.project).map_err(|why| {
        let next = match why {
            ProjectError::Io(_) => "Check its name, and which folder it is in.",
            ProjectError::Damaged(_) => "Choose a file that was saved as a project.",
            ProjectError::Newer => "Get the newest version, and try again.",
            _ => "",
        };
        let why = match why {
            // The details are of no use to most people, and can quote the file.
            ProjectError::Damaged(_) => "This is not a project file, or it is damaged.".into(),
            why => shown(&why.to_string()),
        };
        anyhow!("{}: {why}\n{next}", name(&options.project))
    })?;
    // It becomes part of the headings, and the project may be someone else's.
    parse::unit(project.calibration.unit())
        .map_err(|why| anyhow!(why))
        .context("The unit of length in this project cannot be used")?;
    Ok(project)
}

fn choose<'a>(project: &'a Project, options: &Options) -> Result<&'a TrackedObject> {
    let objects = &project.objects;
    ensure!(
        !objects.is_empty(),
        "This project has no objects in it. Track one first."
    );
    let wanted = |(n, object): &(usize, &TrackedObject)| {
        options.object_number.is_none_or(|number| number == n + 1)
            && options
                .object
                .as_ref()
                .is_none_or(|name| *name == object.name)
    };
    let found: Vec<_> = objects.iter().enumerate().filter(wanted).collect();
    if let [(_, object)] = found[..] {
        return Ok(object);
    }
    let problem = match found[..] {
        [] => "There is no such object in this project.",
        _ => "This project has several objects to choose from.",
    };
    // Names can come from anyone, and a shell could run what is in them. So they
    // are only listed, never put into a command to copy.
    let list = objects.iter().enumerate();
    let list: Vec<_> = list
        .map(|(n, object)| format!("  {}  {}", n + 1, quoted(&object.name)))
        .collect();
    bail!(
        "{problem} Choose one by its number, such as --object-number 1:\n{}",
        list.join("\n")
    )
}
