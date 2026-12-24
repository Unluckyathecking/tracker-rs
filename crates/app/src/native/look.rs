//! Keeps the choice of a light or a dark window for the next start.

use eframe::egui::{Context, ThemePreference};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// What the file says for each choice.
const WORDS: [(ThemePreference, &str); 3] = [
    (ThemePreference::System, "auto"),
    (ThemePreference::Light, "light"),
    (ThemePreference::Dark, "dark"),
];

pub struct Look {
    file: Option<PathBuf>,
    /// What the file says.
    kept: ThemePreference,
}

impl Look {
    /// Give the window the look that was kept in `file`.
    pub fn new(ctx: &Context, file: Option<PathBuf>) -> Self {
        let kept = file.as_deref().and_then(read).unwrap_or_default();
        ctx.set_theme(kept);
        Self { file, kept }
    }

    /// Keep the look of the window, if another has been chosen.
    pub fn follow(&mut self, ctx: &Context) {
        let look = ctx.options(|options| options.theme_preference);
        if look == self.kept {
            return;
        }
        self.kept = look;
        if let Some(file) = &self.file {
            // If this fails, the next window has the look of the system. The user sees
            // that, and can choose again.
            let _ = write(file, look);
        }
    }
}

/// Anything else than one of the words is as good as no choice.
fn read(file: &Path) -> Option<ThemePreference> {
    let said = fs::read_to_string(file).ok()?;
    let (look, _) = WORDS.iter().find(|(_, word)| *word == said.trim())?;
    Some(*look)
}

fn write(file: &Path, look: ThemePreference) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let word = WORDS.iter().find(|(one, _)| *one == look);
    fs::write(file, word.map_or("", |(_, word)| word))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(ctx: &Context) -> ThemePreference {
        ctx.options(|options| options.theme_preference)
    }

    #[test]
    fn the_next_window_has_the_look_that_was_chosen() {
        let folder = tempfile::tempdir().unwrap();
        // The first start on a computer finds not even the folder.
        let file = folder.path().join("new").join("look");
        for chosen in [
            ThemePreference::Light,
            ThemePreference::Dark,
            ThemePreference::System,
        ] {
            let ctx = Context::default();
            let mut kept = Look::new(&ctx, Some(file.clone()));
            ctx.set_theme(chosen);
            kept.follow(&ctx);
            let next = Context::default();
            Look::new(&next, Some(file.clone()));
            assert_eq!(look(&next), chosen);
        }
    }

    #[test]
    fn a_window_follows_the_system_if_nothing_readable_was_kept() {
        let folder = tempfile::tempdir().unwrap();
        let broken = folder.path().join("look");
        fs::write(&broken, [0xff, 0xfe, 0x00]).unwrap();
        let other = folder.path().join("other");
        fs::write(&other, "purple").unwrap();
        let missing = folder.path().join("missing");
        for file in [Some(broken), Some(other), Some(missing), None] {
            let ctx = Context::default();
            Look::new(&ctx, file);
            assert_eq!(look(&ctx), ThemePreference::System);
        }
    }

    /// There is nothing to write to, and the look still changes.
    #[test]
    fn a_look_that_cannot_be_kept_is_still_used() {
        let folder = tempfile::tempdir().unwrap();
        let taken = folder.path().join("taken");
        fs::write(&taken, "").unwrap();
        for file in [Some(taken.join("look")), None] {
            let ctx = Context::default();
            let mut kept = Look::new(&ctx, file);
            ctx.set_theme(ThemePreference::Light);
            kept.follow(&ctx);
            assert_eq!(look(&ctx), ThemePreference::Light);
        }
    }
}
