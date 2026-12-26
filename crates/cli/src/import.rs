//! `opt-track import`: a project from another program, saved as one of ours.
//!
//! Whatever its file says about where its video is stays unused, since that could be
//! an address or a place on someone else's computer. The video comes from the file
//! itself or from the user.

use crate::output::{check_new, name, note, print, shown, write_new};
use crate::{open, report};
use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::Args;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use tracker_core::import::{self, Foreign, Imported};
use tracker_core::project::quoted;

#[derive(Args)]
pub struct Options {
    /// The .trk or .trz file
    file: PathBuf,
    /// Where to save the new project. A video from a .trz is put beside it
    #[arg(long, value_name = "FILE")]
    project: PathBuf,
    /// The project's video, if the file does not hold it
    #[arg(long)]
    video: Option<PathBuf>,
}

pub fn run(options: &Options) -> Result<()> {
    check_new(&options.project)?;
    let mut foreign = read(&options.file)?;
    let imported = match &options.video {
        Some(video) => finish(&*foreign, video, options)?,
        None if foreign.packed_video().is_some() => {
            let video = unpack(&mut *foreign, options)?;
            let imported = finish(&*foreign, &video, options);
            if imported.is_err() {
                // Made just now by this program, and of no use alone.
                let _ = fs::remove_file(&video);
            }
            let imported = imported?;
            note(&format!("Wrote {}", name(&video)));
            imported
        }
        None => bail!(no_video(&*foreign)),
    };
    note(&format!("Saved {}", name(&options.project)));
    if imported.project.video_beside(&options.project).is_none() {
        note(
            "Note: Put a copy of the video in the same folder as the project, so that they can \
             be opened together.",
        );
    }
    report::notes(&imported.warnings);
    print(&told(&imported))
}

fn read(path: &Path) -> Result<Box<dyn Foreign>> {
    // Opening something like a pipe could wait for ever.
    ensure!(
        path.is_file(),
        "There is no file at {}. Check its name, and which folder it is in.",
        name(path)
    );
    let file = File::open(path).with_context(|| format!("Could not open {}", name(path)))?;
    import::open(BufReader::new(file))
        .map_err(|why| anyhow!("{}: {}", name(path), shown(&why.to_string())))
}

/// Put the video from the file beside the new project, where nothing is yet.
fn unpack(foreign: &mut dyn Foreign, options: &Options) -> Result<PathBuf> {
    let video = foreign.packed_video().unwrap_or_default();
    let path = options.project.with_file_name(video);
    check_new(&path)?;
    let mut file = File::create_new(&path).with_context(|| {
        format!(
            "Could not write {}. Choose another folder for the project",
            name(&path)
        )
    })?;
    let copied = foreign
        .copy_video(&mut file)
        .and_then(|()| Ok(file.sync_all()?));
    drop(file);
    if let Err(why) = copied {
        let _ = fs::remove_file(&path);
        bail!("{}: {}", name(&options.file), shown(&why.to_string()));
    }
    Ok(path)
}

fn finish(foreign: &dyn Foreign, video: &Path, options: &Options) -> Result<Imported> {
    let imported = foreign
        .project(&open(video)?)
        .map_err(|why| anyhow!("{}: {}", name(&options.file), shown(&why.to_string())))?;
    let bytes = imported.project.to_bytes();
    write_new(
        &options.project,
        &bytes.map_err(|why| anyhow!(shown(&why.to_string())))?,
    )?;
    Ok(imported)
}

/// Endings of single pictures. Tracker can use a row of them as a video.
const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "tif"];

fn no_video(foreign: &dyn Foreign) -> String {
    let picture = foreign.wanted_video().filter(|name| {
        let ending = Path::new(name).extension().and_then(|e| e.to_str());
        ending.is_some_and(|e| PICTURES.iter().any(|p| e.eq_ignore_ascii_case(p)))
    });
    if let Some(picture) = picture {
        return format!(
            "The video of this project is a row of separate pictures, such as {}, which cannot be \
             opened here. Make one video from them with another program, with every picture once, \
             in the same order and at the same size. Then add it to the command with --video.",
            quoted(picture)
        );
    }
    let called = foreign
        .wanted_video()
        .map(|video| format!(" It was called {}.", quoted(video)));
    format!(
        "This file does not have its video in it.{} Find the video, and add it to the command \
         with --video.",
        called.unwrap_or_default()
    )
}

fn told(imported: &Imported) -> String {
    let list = |heading: &str, lines: &[String]| {
        let lines: String = lines.iter().map(|l| format!("  {}\n", shown(l))).collect();
        format!("{heading}:\n{lines}")
    };
    let mut told = list("Brought across", &imported.brought);
    if !imported.left_out.is_empty() {
        told += &list("Not brought across", &imported.left_out);
    }
    told
}
