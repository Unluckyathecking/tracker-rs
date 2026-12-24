//! What is said where the object is lost.

use super::*;
use tracker_core::follow::TAKEN_BACK;

const LOST: &str = "Lost at frame";

/// What is said about a ball that rolls towards the right edge and is out of sight in some
/// pictures.
fn said(name: &str, frames: u64, is_hidden: impl Fn(u64) -> bool, more: &[&str]) -> String {
    let folder = Folder::new(&format!("lost {name}"));
    let pictures = (0..frames).map(|k| {
        let x = if is_hidden(k) {
            -500.0
        } else {
            500.0 + 5.0 * k as f64
        };
        let centre = Point::new(x, 200.0);
        Scene::default().render(Pose { centre, angle: 0.0 }, k)
    });
    let path = folder.0.join("a.mkv");
    encode(&path, 30.0, Codec::Lossless, None, pictures).unwrap();
    let track = ["track", "a.mkv", "--at", "500,200", "--radius", "14"];
    folder.works(&[&track, more].concat()).notes
}

/// The line that says why following stopped.
fn stopped(name: &str, is_hidden: impl Fn(u64) -> bool) -> String {
    let said = said(name, 45, is_hidden, &[]);
    let line = said.lines().find(|line| line.starts_with("Stopped"));
    line.unwrap_or_else(|| panic!("{said}")).to_owned()
}

/// Where it would have been by now is past the edge, but nobody saw it get there.
#[test]
fn a_ball_lost_inside_the_picture_is_not_said_to_have_reached_the_edge() {
    assert_eq!(
        stopped("inside", |k| k >= 20),
        "Stopped at frame 29. Nothing here looks enough like the object."
    );
}

#[test]
fn a_ball_found_again_is_lost_for_the_later_reason() {
    let line = stopped("again", |k| (8..11).contains(&k));
    assert!(
        line.ends_with(" The outline has reached the edge of the picture."),
        "{line}"
    );
}

/// The clip ends before enough pictures without it have gone by to give up.
#[test]
fn a_ball_lost_just_before_the_end_is_said_to_be_lost() {
    for (name, frames, from, more) in [
        ("four", 22, 18, vec![]),
        ("one", 19, 18, vec![]),
        ("nine", 24, 15, vec![]),
        ("part", 24, 15, vec!["--end", "17"]),
    ] {
        let said = said(name, frames, |k| k >= from, &more);
        let mut after = said.lines().skip_while(|line| !line.starts_with(LOST));
        let why = "Nothing here looks enough like the object.";
        let line = format!("{LOST} {from}. {why}");
        assert_eq!(after.next(), Some(line.as_str()), "{name}: {said}");
        let ask = after.next().unwrap_or_default();
        assert!(ask.starts_with("Check the last 5 places"), "{name}: {said}");
        assert!(!said.contains("Stopped at frame"), "{name}: {said}");
        // It agrees with the note further down, and neither is said twice.
        let last = format!("searched, after frame {}.", from - 1);
        assert_eq!(said.matches(&last).count(), 1, "{name}: {said}");
        assert_eq!(said.matches(why).count(), 1, "{name}: {said}");
    }
}

#[test]
fn a_ball_lost_straight_after_the_click_and_just_before_the_end_has_a_reason() {
    let said = said("click", 5, |k| k >= 1, &[]);
    let mut after = said.lines().skip_while(|line| !line.starts_with(LOST));
    assert!(after.next().is_some(), "{said}");
    assert!(
        after
            .next()
            .is_some_and(|line| line.starts_with(TAKEN_BACK)),
        "{said}"
    );
    assert!(!said.contains("Check the last"), "{said}");
}

#[test]
fn a_ball_that_is_found_again_before_the_end_is_not_said_to_be_lost() {
    let said = said("back", 20, |k| (8..11).contains(&k), &[]);
    assert!(said.contains("Following an object"), "{said}");
    assert!(!said.contains(LOST), "{said}");
    assert!(!said.contains("Stopped at frame"), "{said}");
}
