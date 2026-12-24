//! Makes clips with a known answer, and times each stage of the work on them.

mod clips;
mod ffmpeg;
mod opening;
mod scrub;
mod stages;

use anyhow::{Context, Result, bail, ensure};
use clips::SIZES;
use std::env;
use std::path::Path;
use std::process::{Command, Stdio};

fn main() -> Result<()> {
    let words: Vec<String> = env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match words[..] {
        ["make", folder, frames] => clips::make(Path::new(folder), frames.parse()?),
        ["time", folder, repeats] => time(Path::new(folder), repeats.parse()?, "all"),
        ["time", folder, repeats, part] => time(Path::new(folder), repeats.parse()?, part),
        ["once", clip, part] => {
            for (name, value) in stages::once(Path::new(clip), part)? {
                println!("{name}\t{value}");
            }
            Ok(())
        }
        _ => bail!(
            "use: make <folder> <frames>, or time <folder> <repeats> [opening, decoding, following or jumping]"
        ),
    }
}

/// One line of the table: a stage, and what each repeat gave for each clip.
struct Row {
    name: String,
    clips: Vec<Vec<f64>>,
}

/// The clips take turns, so that a slow spell on the machine touches them all.
fn time(folder: &Path, repeats: usize, part: &str) -> Result<()> {
    let mut rows: Vec<Row> = Vec::new();
    // Round 0 fills the file cache and does not count.
    for round in 0..=repeats {
        for (column, size) in SIZES.iter().enumerate() {
            let clip = folder.join(size.name).with_extension("mp4");
            let values = apart(&clip, part)?;
            if round == 0 {
                continue;
            }
            for (name, value) in values {
                let place = rows.iter().position(|r| r.name == name);
                let place = place.unwrap_or_else(|| {
                    let clips = vec![Vec::new(); SIZES.len()];
                    rows.push(Row { name, clips });
                    rows.len() - 1
                });
                rows[place].clips[column].push(value);
            }
        }
    }
    print(&rows);
    Ok(())
}

/// One repeat in a process of its own, so that nothing is left over from the last.
fn apart(clip: &Path, part: &str) -> Result<Vec<(String, f64)>> {
    let output = Command::new(env::current_exe()?)
        .arg("once")
        .arg(clip)
        .arg(part)
        .stderr(Stdio::inherit())
        .output()?;
    ensure!(output.status.success(), "timing {} failed", clip.display());
    String::from_utf8(output.stdout)?
        .lines()
        .map(|line| -> Result<(String, f64)> {
            let (name, value) = line.split_once('\t').context("odd line")?;
            Ok((name.to_owned(), value.parse()?))
        })
        .collect()
}

fn print(rows: &[Row]) {
    let names = SIZES.map(|s| s.name).join(" | ");
    println!("Middle value, then lowest to highest.\n");
    println!("| | {names} |\n|---|---|---|---|");
    for Row { name, clips } in rows {
        let cells: Vec<String> = clips.iter().map(|values| cell(values)).collect();
        println!("| {name} | {} |", cells.join(" | "));
    }
}

fn cell(values: &[f64]) -> String {
    let mut values = values.to_vec();
    let middle = scrub::middle(&mut values);
    let (low, high) = (values[0], values[values.len() - 1]);
    let digits = if middle < 1.0 { 3 } else { 1 };
    if low == high {
        return format!("{middle:.digits$}");
    }
    format!("{middle:.digits$} ({low:.digits$} to {high:.digits$})")
}
