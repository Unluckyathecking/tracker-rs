//! What to do about a blur, where following stopped on something fast.

use super::*;
use tracker_core::follow::IF_BLURRED;

const GONE: u64 = 18;

/// What is said about a ball that rolls to the right and is gone from frame [`GONE`] on, or
/// never. `x` is where it is in a frame.
fn said(name: &str, frames: u64, x: fn(f64) -> f64) -> String {
    let folder = Folder::new(name);
    let pictures = (0..frames).map(|k| {
        let x = if k < GONE { x(k as f64) } else { -500.0 };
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

#[test]
fn what_helps_against_a_blur_is_said_once_after_a_fast_stop() {
    let notes = said("fast", 40, faster);
    let told: Vec<&str> = notes
        .lines()
        .skip_while(|line| !line.starts_with("Stopped"))
        .collect();
    assert!(told[1].starts_with("Check the last 5 places"), "{notes}");
    assert_eq!(told[2], IF_BLURRED, "{notes}");
    assert_eq!(notes.matches(IF_BLURRED).count(), 1, "{notes}");
}

#[test]
fn nothing_is_said_of_a_blur_after_a_slow_stop() {
    let notes = said("slow", 40, |frame| 60.0 + 5.0 * frame);
    assert!(notes.contains("Stopped at frame"), "{notes}");
    assert!(!notes.contains(IF_BLURRED), "{notes}");
}

#[test]
fn nothing_is_said_of_a_blur_in_a_clip_followed_to_the_end() {
    let notes = said("whole", GONE, faster);
    assert!(!notes.contains("Stopped at frame"), "{notes}");
    assert!(!notes.contains(IF_BLURRED), "{notes}");
}
