//! Opening the window with whatever graphics the computer has.

use super::Shell;
use crate::NAME;
use eframe::{NativeOptions, Renderer};
use rfd::{MessageButtons, MessageDialog, MessageLevel};
use std::cell::Cell;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;

/// What to draw with, the best first. Everything has OpenGL except some computers with
/// Windows.
const RENDERERS: &[Renderer] = &[
    Renderer::Glow,
    #[cfg(windows)]
    Renderer::Wgpu,
];

/// Open the window, and stay until it is closed. Tells the user if it cannot be opened.
/// Returns whether all went well.
///
/// The options are made again for each try, because a copy leaves some of them out.
pub fn start(options: impl Fn() -> NativeOptions, file: Option<PathBuf>) -> bool {
    let mut reasons = Vec::new();
    for renderer in RENDERERS {
        let is_open = Rc::new(Cell::new(false));
        let opened = Rc::clone(&is_open);
        let file = file.clone();
        let options = NativeOptions {
            renderer: *renderer,
            ..options()
        };
        let run = || {
            eframe::run_native(
                NAME,
                options,
                Box::new(move |cc| {
                    opened.set(true);
                    Ok(Box::new(Shell::new(cc, file)))
                }),
            )
        };
        // A broken driver can fail in ways that are not passed on as errors.
        let why = match catch_unwind(AssertUnwindSafe(run)) {
            Ok(Ok(())) => return true,
            Ok(Err(why)) => why.to_string(),
            Err(_) => "The graphics failed.".into(),
        };
        if is_open.get() {
            tell(&format!("{NAME} had to stop.\n\nDetails: {why}"));
            return false;
        }
        reasons.push(why);
    }
    tell(&cannot_open(&reasons));
    false
}

fn cannot_open(reasons: &[String]) -> String {
    format!(
        "{NAME} could not open its window on this computer.\n\n\
         Try updating the graphics driver, or try another computer.\n\n\
         Details: {}",
        reasons.join(" ")
    )
}

fn tell(what: &str) {
    // Linux may have nothing to show a box with.
    let _ = writeln!(std::io::stderr(), "{what}");
    MessageDialog::new()
        .set_level(MessageLevel::Error)
        .set_title(NAME)
        .set_description(what)
        .set_buttons(MessageButtons::Ok)
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_is_given() {
        let text = cannot_open(&["No OpenGL.".into(), "No DirectX.".into()]);
        assert!(text.starts_with(NAME) && text.ends_with("Details: No OpenGL. No DirectX."));
    }
}
