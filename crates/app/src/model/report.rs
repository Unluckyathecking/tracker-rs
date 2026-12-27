//! What became of a file of another program.

use std::path::Path;
use tracker_core::import::Imported;

/// What to tell the user about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The name of the file.
    pub file: String,
    /// Whether the video was in it.
    pub has_video: bool,
    objects: usize,
    points: usize,
    /// What came across.
    pub brought: Vec<String>,
    /// What to know before trusting the numbers.
    pub warnings: Vec<String>,
    /// What did not come across.
    pub left_out: Vec<String>,
}

impl Report {
    pub fn new(file: &Path, has_video: bool, imported: &Imported) -> Self {
        let objects = &imported.project.objects;
        Self {
            file: super::name(file),
            has_video,
            objects: objects.len(),
            points: objects.iter().map(|object| object.marks.len()).sum(),
            brought: imported.brought.clone(),
            warnings: imported.warnings.clone(),
            left_out: imported.left_out.clone(),
        }
    }

    /// All that came across, in a line.
    pub fn summary(&self) -> String {
        let counted = |n: usize, thing: &str| match n {
            0 => format!("no {thing}s"),
            1 => format!("1 {thing}"),
            n => format!("{n} {thing}s"),
        };
        let objects = counted(self.objects, "object");
        let points = counted(self.points, "point");
        format!("It has {objects} and {points}.")
    }
}

/// The first sentence, which says what it is about. A name in quotes can have the end of
/// one in it.
pub fn in_short(text: &str) -> &str {
    let (mut is_quoted, mut is_escaped, mut before) = (false, false, ' ');
    for (at, letter) in text.char_indices() {
        if letter == ' ' && before == '.' && !is_quoted {
            return &text[..at];
        }
        if letter == '"' && !is_escaped {
            is_quoted = !is_quoted;
        }
        is_escaped = letter == '\\' && !is_escaped;
        before = letter;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_sentence_does_not_end_in_a_name() {
        for (text, short) in [
            ("Its scale. Set it again.", "Its scale."),
            ("A line of 2.5 m", "A line of 2.5 m"),
            (
                r#"The mass of "Dr. A". It is 1 kg."#,
                r#"The mass of "Dr. A"."#,
            ),
            (
                r#"The mass of "a\" b. c". It is."#,
                r#"The mass of "a\" b. c"."#,
            ),
            (r#"The mass of "a\\". It is."#, r#"The mass of "a\\"."#),
            ("", ""),
        ] {
            assert_eq!(in_short(text), short);
        }
    }
}
