//! What to do about a blur, where following stopped on something fast.

use super::*;
use tracker_core::follow::{IF_BLURRED, TAKEN_BACK};

/// Frames with the ball in them, if it goes.
const GONE: u64 = 18;

const UNLIKE: &str = "Nothing here looks enough like the object.";

/// What is said about a ball that rolls to the right for so many frames, `x` being where it
/// is in each, and is then gone for the rest of the clip.
fn said(name: &str, seen: u64, frames: u64, x: fn(f64) -> f64) -> String {
    let folder = Folder::new(&format!("blurred {name}"));
    let pictures = (0..frames).map(|k| {
        let x = if k < seen { x(k as f64) } else { -500.0 };
        let centre = Point::new(x, 200.0);
        Scene::default().render(Pose { centre, angle: 0.0 }, k)
    });
    let path = folder.0.join("a.mkv");
    encode(&path, 30.0, Codec::Lossless, None, pictures).unwrap();
    folder
        .works(&["track", "a.mkv", "--at", "60,200", "--radius", "14"])
        .notes
}

/// Two pixels more in each frame than in the one before, up to 33. The radius is 14.
fn faster(frame: f64) -> f64 {
    60.0 + frame * frame
}

/// The clip can end before enough pictures without it have gone by to give up.
#[test]
fn what_helps_against_a_blur_is_said_once_where_a_fast_object_was_lost() {
    for (name, frames, lost) in [
        ("fast", 40, "Stopped at frame 27."),
        ("fast, nine", GONE + 9, "Lost at frame 18."),
        ("fast, one", GONE + 1, "Lost at frame 18."),
    ] {
        let notes = said(name, GONE, frames, faster);
        let mut told = notes.lines().skip_while(|line| !line.starts_with(lost));
        // By the last frame it would be past the edge, but it is the first that counts.
        let reason = told.next().unwrap_or_default();
        assert!(reason.ends_with(UNLIKE), "{name}: {notes}");
        let check = told.next().unwrap_or_default();
        assert!(
            check.starts_with("Check the last 5 places"),
            "{name}: {notes}"
        );
        assert_eq!(told.next(), Some(IF_BLURRED), "{name}: {notes}");
        assert_eq!(notes.matches(IF_BLURRED).count(), 1, "{name}: {notes}");
    }
}

#[test]
fn nothing_is_said_of_a_blur_where_a_fast_object_left_the_picture() {
    for (name, frames) in [("edge", 40), ("edge, late", 20)] {
        let notes = said(name, frames, frames, |frame| 60.0 + 35.0 * frame);
        let edge = "The outline has reached the edge of the picture.";
        assert!(notes.contains(edge), "{name}: {notes}");
        assert!(!notes.contains(IF_BLURRED), "{name}: {notes}");
    }
}

#[test]
fn nothing_is_said_of_a_blur_after_a_slow_stop() {
    for (name, frames, lost) in [
        ("slow", 40, "Stopped at frame"),
        ("slow, late", GONE + 4, "Lost at frame"),
    ] {
        let notes = said(name, GONE, frames, |frame| 60.0 + 5.0 * frame);
        assert!(notes.contains(lost), "{name}: {notes}");
        assert!(!notes.contains(IF_BLURRED), "{name}: {notes}");
    }
}

#[test]
fn nothing_is_said_of_a_blur_in_a_clip_followed_to_the_end() {
    let notes = said("whole", GONE, GONE, faster);
    assert!(!notes.contains("Stopped at frame"), "{notes}");
    assert!(!notes.contains(IF_BLURRED), "{notes}");
}

/// With one place there is no speed to go by.
#[test]
fn what_helps_against_a_blur_is_said_last_after_a_click_that_led_nowhere() {
    for (name, frames) in [("once", 20), ("once, late", 5)] {
        let notes = said(name, 1, frames, faster);
        let mut after = notes
            .lines()
            .skip_while(|line| !line.starts_with(TAKEN_BACK));
        assert_eq!(after.nth(1), Some(IF_BLURRED), "{name}: {notes}");
        assert_eq!(notes.matches(IF_BLURRED).count(), 1, "{name}: {notes}");
    }
}
