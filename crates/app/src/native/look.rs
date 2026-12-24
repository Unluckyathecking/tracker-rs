//! Keeps the choice of a light or a dark window for the next start.

use eframe::egui::{Context, ThemePreference};
use std::fs;
use std::path::PathBuf;

pub struct Look;

impl Look {
    pub fn new(_ctx: &Context, _file: Option<PathBuf>) -> Self {
        Self
    }

    pub fn follow(&mut self, _ctx: &Context) {}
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
