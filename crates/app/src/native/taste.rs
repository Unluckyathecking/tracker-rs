//! Keeps how a person wants numbers written for the next start.

use std::path::{Path, PathBuf};
use std::{fs, io};
use tracker_core::notation::{self, Style};

pub struct Taste {
    file: Option<PathBuf>,
    /// What the file says.
    kept: Style,
}

impl Taste {
    /// Write numbers as was kept in `file`.
    pub fn new(file: Option<PathBuf>) -> Self {
        let kept = file.as_deref().and_then(read).unwrap_or_default();
        notation::set_style(kept);
        Self { file, kept }
    }

    /// Keep the style of the window, if another has been chosen.
    pub fn follow(&mut self) {
        let style = notation::now().style;
        if style == self.kept {
            return;
        }
        self.kept = style;
        if let Some(file) = &self.file {
            // If this fails, the next window has another style. The user sees that, and can
            // choose again.
            let _ = write(file, style);
        }
    }
}

/// Anything else than what [`write`] makes is as good as no choice, also a file from a newer
/// version.
fn read(file: &Path) -> Option<Style> {
    Style::from_words(&fs::read_to_string(file).ok()?)
}

fn write(file: &Path, style: Style) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, style.words())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::notation::{Decimal, Figures, Notation, Powers, within};

    fn comma() -> Style {
        Style {
            decimal: Decimal::Comma,
            figures: Figures::at_most(3).unwrap(),
            powers: Powers::Never,
        }
    }

    #[test]
    fn the_next_window_writes_numbers_as_was_chosen() {
        let folder = tempfile::tempdir().unwrap();
        // The first start on a computer finds not even the folder.
        let file = folder.path().join("new").join("numbers");
        for chosen in [comma(), Style::default()] {
            within(Notation::default(), || {
                let mut kept = Taste::new(Some(file.clone()));
                notation::set_style(chosen);
                kept.follow();
            });
            within(Notation::default(), || {
                Taste::new(Some(file.clone()));
                assert_eq!(notation::now().style, chosen);
            });
        }
    }

    #[test]
    fn numbers_are_as_usual_if_nothing_readable_was_kept() {
        let folder = tempfile::tempdir().unwrap();
        let broken = folder.path().join("broken");
        fs::write(&broken, [0xff, 0xfe, 0x00]).unwrap();
        let newer = folder.path().join("newer");
        fs::write(&newer, comma().words() + "thousands space\n").unwrap();
        let missing = folder.path().join("missing");
        for file in [Some(broken), Some(newer), Some(missing), None] {
            within(Notation::default(), || {
                Taste::new(file);
                assert_eq!(notation::now().style, Style::default());
            });
        }
    }

    /// There is nothing to write to, and the style still changes. Nor is a file touched that
    /// nobody changed anything in.
    #[test]
    fn a_style_that_cannot_be_kept_is_still_used() {
        let folder = tempfile::tempdir().unwrap();
        let taken = folder.path().join("taken");
        fs::write(&taken, "").unwrap();
        for file in [Some(taken.join("numbers")), None] {
            within(Notation::default(), || {
                let mut kept = Taste::new(file);
                notation::set_style(comma());
                kept.follow();
                assert_eq!(notation::now().style, comma());
            });
        }
        Taste::new(Some(taken.clone())).follow();
        assert_eq!(fs::read_to_string(&taken).unwrap(), "");
    }
}
