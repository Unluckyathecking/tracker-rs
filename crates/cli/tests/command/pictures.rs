//! The graph as each kind of picture.

use super::{Folder, made_up, with};
use std::fs;
use tracker_core::analysis::Quantity;
use tracker_core::export::PICTURES;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{Axis, FitChoice};

const EXPORT: [&str; 2] = ["export", "a"];

#[test]
fn every_kind_of_picture_can_be_asked_for() {
    let folder = Folder::new("kinds of picture");
    folder.save("a", &made_up(&["Ball"]));
    for command in ["export", "track"] {
        let help = folder.works(&[command, "--help"]).results;
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for format in PICTURES {
            let told = format!(".{} ({})", format.ending, format.name);
            assert!(help.contains(&told), "{told} in {help}");
        }
    }
    for format in PICTURES {
        let endings = [format.ending.to_owned(), format.ending.to_uppercase()];
        for (name, ending) in ["small", "capitals"].into_iter().zip(endings) {
            let name = format!("{name}.{ending}");
            let said = folder.works(&["export", "a", "--picture", &name]);
            assert!(said.notes.contains(&format!("Wrote {name}")));
            // Nobody asked for the table.
            assert_eq!(said.results, "");
            assert!(folder.0.join(name).metadata().unwrap().len() > 0);
        }
    }
    let png = fs::read(folder.0.join("small.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n"));
}

#[test]
fn a_tracked_throw_becomes_a_picture_with_its_curve() {
    let folder = Folder::with_clip("picture of a throw");
    let more = "--fit y=parabola --table a.csv --picture y.svg --project a.motion";
    let more: Vec<_> = more.split(' ').collect();
    let said = folder.works(&with(&more));
    assert!(said.notes.contains("Wrote y.svg"), "{}", said.notes);
    assert!(said.results.contains("y = "), "{}", said.results);
    let y = folder.read("y.svg");
    for words in ["Position up, y (m)", "Time (s)", "Best fit: y = ", "± "] {
        assert!(y.contains(words), "{words} in {y}");
    }
    // The same again from the project, and what the curve says about the speed.
    let again = ["export", "a.motion", "--picture"];
    folder.works(&[&again[..], &["again.svg"]].concat());
    assert_eq!(folder.read("again.svg"), y);
    folder.works(&[&again[..], &["vy.svg", "--quantity", "vy"]].concat());
    let vy = folder.read("vy.svg");
    assert!(vy.contains("Velocity up, vy (m s⁻¹)"), "{vy}");
    assert!(vy.contains("Slope of the curve fitted to the positions"));
    folder.works(&[&again[..], &["vx.svg", "--quantity", "vx"]].concat());
    assert!(!folder.read("vx.svg").contains("curve fitted"));
}

#[test]
fn without_a_curve_it_shows_the_position_that_changes() {
    let folder = Folder::new("which position");
    let mut project = made_up(&["Ball"]);
    folder.save("a", &project);
    folder.works(&[&EXPORT[..], &["--picture", "across.svg"]].concat());
    assert!(folder.read("across.svg").contains(Quantity::X.on_axis()));
    // The one that a curve is fitted to comes first.
    project.objects[0].fit = Some(FitChoice {
        axis: Axis::Y,
        model: Model::Line,
        between: None,
    });
    folder.save("fitted", &project);
    folder.works(&["export", "fitted", "--picture", "up.svg"]);
    assert!(folder.read("up.svg").contains(Quantity::Y.on_axis()));
}

#[test]
fn a_picture_of_one_of_several_objects_says_which() {
    let folder = Folder::new("picture of one of two");
    folder.save("two", &made_up(&["Ball", "<script>&\"'"]));
    let export = ["export", "two", "--object-number", "2", "--picture"];
    folder.works(&[&export[..], &["b.svg"]].concat());
    let picture = folder.read("b.svg");
    assert!(picture.contains("&lt;script>&amp;") || picture.contains("&lt;script&gt;&amp;"));
    assert!(!picture.contains("<script"), "{picture}");
}

/// Before any time is spent on tracking.
#[test]
fn a_picture_needs_a_name_of_its_own_that_says_what_to_draw() {
    let folder = Folder::with_clip("name of a picture");
    folder.save("a", &made_up(&["Ball"]));
    let refused = |more: &[&str], why: &str| {
        for args in [with(more), [&EXPORT[..], more].concat()] {
            let said = folder.fails(1, &args);
            assert!(said.contains(why), "{said}");
            assert!(!said.contains("Following"), "{said}");
        }
    };
    refused(&["--picture", "graph"], ".png or .svg, such as graph.png");
    refused(&["--picture", "graph.jpg"], ".png or .svg");
    refused(
        &["--csv", "new.png", "--picture", "./new.png"],
        "different names",
    );
    fs::write(folder.0.join("mine.png"), "mine").unwrap();
    refused(&["--picture", "mine.png"], "already exists");
    assert_eq!(folder.read("mine.png"), "mine");
    let same = with(&["--picture", "new.svg", "--project", "./new.svg"]);
    assert!(folder.fails(1, &same).contains("different names"));
    let alone = [&EXPORT[..], &["--quantity", "y"]].concat();
    assert!(folder.fails(2, &alone).contains("--picture"));
}

#[test]
fn a_table_is_written_though_the_picture_cannot_be() {
    let folder = Folder::new("table without picture");
    let mut project = made_up(&["Ball"]);
    // Two marks give no acceleration to draw.
    project.objects[0].marks.retain(|frame, _| *frame < 2);
    folder.save("a", &project);
    let more = ["--table", "a.csv", "--picture", "a.png", "--quantity", "ay"];
    let said = folder.fails(1, &[&EXPORT[..], &more].concat());
    assert!(said.contains("Wrote a.csv"), "{said}");
    assert!(said.contains("nothing to draw"), "{said}");
    assert!(folder.read("a.csv").contains("Time"));
    assert!(!folder.0.join("a.png").exists());
}

#[test]
fn a_name_that_the_font_lacks_stops_nothing() {
    let folder = Folder::new("names in any script");
    folder.save("a", &made_up(&["落体", "🏀"]));
    for number in ["1", "2"] {
        let (table, picture) = (format!("{number}.csv"), format!("{number}.png"));
        let more = [
            "--object-number",
            number,
            "--table",
            &table,
            "--picture",
            &picture,
        ];
        folder.works(&[&EXPORT[..], &more].concat());
        assert!(folder.0.join(table).is_file() && folder.0.join(picture).is_file());
    }
}

#[test]
fn an_unlikely_filming_speed_is_told() {
    let folder = Folder::new("filming speed");
    let mut project = made_up(&["Ball"]);
    project.filmed_at = Some(10.0);
    folder.save("a", &project);
    let said = folder.works(&["export", "a", "--picture", "a.svg"]);
    let doubt = "Note: The filming speed is slower than the clip plays.";
    assert!(said.notes.contains(doubt), "{}", said.notes);
    assert!(folder.read("a.svg").contains(doubt));
}

#[test]
fn a_loose_correction_of_the_camera_is_told_in_the_picture() {
    let folder = Folder::new("picture of a corrected clip");
    let mut project = made_up(&["Ball"]);
    // Small, and far from where the ball goes.
    let corners = [
        (600.0, 470.0),
        (630.0, 466.0),
        (628.0, 440.0),
        (601.0, 441.0),
    ];
    let corners = corners.map(|(x, y)| Point::new(x, y));
    let found = project.calibration.with_rectangle(corners, (0.1, 0.1));
    project.calibration = found.unwrap().calibration;
    folder.save("a", &project);
    folder.works(&[&EXPORT[..], &["--picture", "x.svg", "--quantity", "x"]].concat());
    let picture = folder.read("x.svg");
    assert!(picture.contains("Position across, x (m)"), "{picture}");
    assert!(picture.contains("Lengths could be out"), "{picture}");
}
