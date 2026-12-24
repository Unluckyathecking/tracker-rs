//! Printing, and writing files that were not there before.

use anyhow::{Context, Result, anyhow, bail, ensure};
use std::fs::{self, File};
use std::io::{Error, ErrorKind, Write, stderr, stdout};
use std::path::Path;

/// Stands where something was taken out.
const REPLACED: &str = "\u{fffd}";

/// Whether a character moves the cursor or changes the order of a line, so that
/// text from someone else could pass for a message from this program.
fn gives_orders(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Text from elsewhere, safe to show as part of a line.
pub fn shown(text: &str) -> String {
    text.replace(gives_orders, REPLACED)
}

/// A path to show. Every path goes through here or [`pasted`].
pub fn name(path: &Path) -> String {
    shown(&path.to_string_lossy())
}

/// A name in quotes, cut short so that it stays on one line.
pub fn quoted(text: &str) -> String {
    const MOST: usize = 30;
    let whole = format!("{text:?}");
    match whole.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…\"", &whole[..end]),
        None => whole,
    }
}

/// Print a result. A reader that has seen enough, such as `head`, is no mistake.
pub fn print(text: &str) -> Result<()> {
    let mut out = stdout().lock();
    let printed = out.write_all(text.as_bytes()).and_then(|()| out.flush());
    match printed {
        Err(why) if why.kind() == ErrorKind::BrokenPipe => Ok(()),
        printed => printed.context("Could not print the results"),
    }
}

/// Tell the user something that is not a result.
pub fn note(text: &str) {
    let text = text.replace(|c: char| c != '\n' && gives_orders(c), REPLACED);
    // `eprintln!` would stop the program if nobody is reading, and lose its work.
    let _ = writeln!(stderr(), "{text}");
}

/// A path to put in a command that people may copy, or a word in its place if a
/// shell could take part of the path as an order.
pub fn pasted(path: &Path, word: &str) -> String {
    let text = path.to_string_lossy();
    let plain = |c: char| {
        c.is_alphanumeric() || " ._-/".contains(c) || (cfg!(windows) && "\\:".contains(c))
    };
    if text.chars().all(plain) {
        format!("\"{text}\"")
    } else {
        word.to_owned()
    }
}

/// Find out before any work is done whether a file can be made here.
pub fn check_new(path: &Path) -> Result<()> {
    // A link counts, even if it leads nowhere.
    ensure!(path.symlink_metadata().is_err(), taken(path));
    let folder = path.parent().filter(|f| !f.as_os_str().is_empty());
    if let Some(folder) = folder.filter(|f| !f.is_dir()) {
        bail!(
            "There is no folder at {}. Make it first, or choose another.",
            name(folder)
        );
    }
    Ok(())
}

fn taken(path: &Path) -> String {
    format!(
        "{} already exists, and will not be overwritten. Choose another name.",
        name(path)
    )
}

/// Write a file that must not exist yet, all of it or nothing.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let failed = |why: Error| {
        anyhow!(
            "Could not write {}. {why}\nMake room on the disk, or choose another name or folder.",
            name(path)
        )
    };
    let mut file = match File::create_new(path) {
        Err(why) if why.kind() == ErrorKind::AlreadyExists => bail!(taken(path)),
        file => file.map_err(failed)?,
    };
    // Some disks only say that they are full when asked to finish.
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if written.is_err() {
        // Half a table looks like a whole one. The first error is the one to tell.
        let _ = fs::remove_file(path);
    }
    written.map_err(failed)
}
