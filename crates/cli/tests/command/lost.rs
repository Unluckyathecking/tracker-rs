//! The reason given when following stops.

use super::*;

/// A ball that rolls towards the right edge and is out of sight in some pictures. Gives the
/// line that says why following stopped.
fn stopped(name: &str, is_hidden: impl Fn(u64) -> bool) -> String {
    let folder = Folder::new(name);
    let pictures = (0..45).map(|k| {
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
    let track = "track a.mkv --at 500,200 --radius 14";
    let said = folder.works(&track.split(' ').collect::<Vec<_>>()).notes;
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
