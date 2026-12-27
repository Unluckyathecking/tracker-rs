//! Short notes that the user writes about single frames, such as "leaves the hand".

use super::Project;
use super::check::check_text;
use serde::{Deserialize, Serialize};

/// What the user wrote about one frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Seconds from the first frame of the video, as the file tells it. The frame need not
    /// have a mark that says so.
    pub time: f64,
    pub text: String,
}

impl Note {
    /// The heading of their column. The one that exports add for what the program has to say
    /// is called "Notes".
    pub const HEADING: &'static str = "My note";
}

impl Project {
    /// Write a note about a frame in the place of any that is there, or take that away if
    /// there is nothing in the text. Says what is wrong with a text that cannot be kept.
    pub fn write_note(&mut self, frame: usize, time: f64, text: &str) -> Result<(), String> {
        let text = text.trim();
        check_text(text, "The note")?;
        if text.is_empty() {
            self.notes.remove(&frame);
        } else {
            let text = text.to_owned();
            self.notes.insert(frame, Note { time, text });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    use crate::project::{Clip, LONGEST, Mark, ProjectError, TrackedObject};

    fn project() -> Project {
        let mut project = Project::new(Clip {
            name: "clip.mp4".into(),
            width: 640,
            height: 480,
            frames: 30,
            rate: 10.0,
        });
        let mut object = TrackedObject::new("Ball");
        for frame in [2, 3, 5] {
            let at = Point::new(10.0 * frame as f64, 100.0);
            let mark = Mark::by_hand(frame as f64 / 10.0, at, 5.0);
            object.marks.insert(frame, mark);
        }
        project.objects.push(object);
        project
    }

    #[test]
    fn notes_are_kept_with_the_project_and_older_files_still_open() {
        let mut project = project();
        let plain = String::from_utf8(project.to_bytes().unwrap()).unwrap();
        assert!(!plain.contains("\"notes\""), "{plain}");
        assert_eq!(Project::from_bytes(plain.as_bytes()).unwrap(), project);
        project.write_note(4, 0.4, "it's “off” 🎈, €5").unwrap();
        let bytes = project.to_bytes().unwrap();
        assert_eq!(Project::from_bytes(&bytes).unwrap(), project);
    }

    #[test]
    fn notes_that_cannot_be_right_are_refused() {
        let mut good = project();
        for text in ["two\nlines", "\u{202e}back", "\u{1b}[2J"] {
            assert!(good.write_note(3, 0.3, text).is_err(), "{text:?}");
        }
        assert!(good.write_note(3, 0.3, &"n".repeat(LONGEST + 1)).is_err());
        assert!(good.notes.is_empty());
        good.write_note(3, 0.3, &"é".repeat(LONGEST)).unwrap();
        good.to_bytes().unwrap();
        let bad = [
            (30, 0.3, "late".to_owned()),
            (3, 1e300, "never".into()),
            (3, f64::NAN, "never".into()),
            (3, 0.3, "two\nlines".into()),
            (3, 0.3, "n".repeat(LONGEST + 1)),
        ];
        for (frame, time, text) in bad {
            let mut project = good.clone();
            project.notes.insert(frame, Note { time, text });
            let why = project.to_bytes().unwrap_err();
            assert!(matches!(why, ProjectError::Unsound(_)), "{why}");
        }
        // Whatever a damaged file has there, it is refused and nothing stops.
        let bytes = String::from_utf8(good.to_bytes().unwrap()).unwrap();
        let start = bytes.find("\"notes\"").unwrap();
        for wrong in ["3", "[1]", "{\"x\":{}}", "{\"3\":\"a\"}", "{\"-1\":null}"] {
            let text = format!("{}\"notes\":{wrong},{}", &bytes[..start], &bytes[start..]);
            assert!(Project::from_bytes(text.as_bytes()).is_err(), "{wrong}");
        }
    }
}
