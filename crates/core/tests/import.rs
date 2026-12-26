//! What a project from Tracker becomes.

mod trk;

use std::io::Cursor;
use tracker_core::calibration::Scale;
use tracker_core::geom::{Cov2, Point};
use tracker_core::import::tracker::{TIMES_A_CLICK, read};
use tracker_core::import::{self, ImportError, Imported};
use tracker_core::project::Project;
use tracker_core::video::Video;
use trk::{FRAMES, SAVED, TRK, changed, video};

fn usual() -> Video {
    video((640, 480), FRAMES, 30)
}

fn import(text: &str) -> Imported {
    read(text.as_bytes()).unwrap().project(&usual()).unwrap()
}

/// A video that is upside down has the right size too.
const CHECK: &str = "Check that the points lie on the objects.";

/// Whether one of the lines starts like this.
fn says(lines: &[String], start: &str) -> bool {
    lines.iter().any(|line| line.starts_with(start))
}

#[test]
fn positions_and_times_are_those_that_tracker_shows() {
    let project = import(TRK).project;
    let ball = &project.objects[0];
    assert_eq!(ball.name, "Ball");
    let rows = project.analyse(ball).unwrap().rows;
    let shown: Vec<[f64; 3]> = rows
        .iter()
        .map(|row| {
            [
                row.state.time,
                row.state.position.x.value,
                row.state.position.y.value,
            ]
        })
        .collect();
    // Its time starts at 0.5 s in frame 10, and its y axis points up.
    let wanted = [[0.5, 1.0, 2.0], [0.5 + 2.0 / 30.0, 1.1, 2.195]];
    assert_eq!(shown.len(), wanted.len());
    for (shown, wanted) in shown.iter().flatten().zip(wanted.iter().flatten()) {
        assert!((shown - wanted).abs() < 1e-9, "{shown} is not {wanted}");
    }
}

/// What Tracker showed in its own table for the file that it saved: t, x and y.
const SHOWN: [[f64; 3]; 18] = [
    [0.040, 0.479, 0.478],
    [0.080, 0.697, 0.633],
    [0.120, 0.918, 0.762],
    [0.160, 1.127, 0.877],
    [0.200, 1.333, 0.977],
    [0.240, 1.534, 1.051],
    [0.280, 1.739, 1.109],
    [0.320, 1.931, 1.143],
    [0.360, 2.122, 1.170],
    [0.400, 2.305, 1.165],
    [0.440, 2.495, 1.149],
    [0.480, 2.672, 1.112],
    [0.520, 2.844, 1.050],
    [0.560, 3.014, 0.980],
    [0.600, 3.185, 0.877],
    [0.640, 3.346, 0.767],
    [0.680, 3.503, 0.633],
    [0.720, 3.656, 0.483],
];

#[test]
fn a_file_saved_by_tracker_gives_the_numbers_that_it_showed() {
    let opened = import::open(Cursor::new(SAVED)).unwrap();
    assert_eq!(opened.packed_video(), Some("throw.gif"));
    let project = opened.project(&video((640, 480), 20, 25)).unwrap().project;
    let rows = project.analyse(&project.objects[0]).unwrap().rows;
    // The first row was out of sight in the table.
    assert_eq!(rows.len(), SHOWN.len() + 1);
    for (row, [t, x, y]) in rows[1..].iter().zip(SHOWN) {
        let place = row.state.position;
        let off = [row.state.time - t, place.x.value - x, place.y.value - y];
        // Its table is rounded to a thousandth.
        assert!(off.iter().all(|off| off.abs() < 0.000_51), "{t}: {off:?}");
    }
}

/// The time at the first point, which is in the first frame that is used.
fn first_time(project: &Project) -> f64 {
    project.analyse(&project.objects[0]).unwrap().rows[0]
        .state
        .time
}

#[test]
fn the_zero_of_time_does_not_need_the_other_frames() {
    let count = r#""stepcount" type="int">20"#;
    for text in [
        // Past the end of the video.
        changed(count, r#""stepcount" type="int">60"#),
        changed(r#""stepcount""#, r#""readout""#),
        changed(r#""stepsize""#, r#""readout""#),
    ] {
        let imported = import(&text);
        assert_eq!(imported.project.range, None);
        assert!(says(&imported.left_out, "Which frames are used"));
        assert!((first_time(&imported.project) - 0.5).abs() < 1e-9);
        assert!(says(
            &imported.brought,
            "The zero of time: frame 10 is at 0.5 s."
        ));
    }
}

#[test]
fn a_zero_of_time_without_its_frame_is_left_out() {
    let start = r#""startframe" type="int">10"#;
    for text in [
        changed(start, r#""startframe" type="int">60"#),
        changed(r#""startframe""#, r#""readout""#),
    ] {
        let imported = import(&text);
        assert_eq!(imported.project.time_origin, None);
        assert_eq!(first_time(&imported.project), 0.0);
        assert!(says(&imported.left_out, "The zero of time, because"));
    }
    // It is said even if nothing else is known of the frames.
    let text = changed(r#""stepcount""#, r#""readout""#).replace("starttime", "playallsteps");
    let imported = import(&text);
    assert!(says(
        &imported.warnings,
        "The file does not say when its time starts"
    ));
}

#[test]
fn everything_documented_comes_across() {
    let imported = import(TRK);
    let project = &imported.project;
    let range = project.range.unwrap();
    assert_eq!((range.start, range.end, range.step.get()), (10, 48, 2));
    assert_eq!(project.filmed_at, None);
    assert_eq!(project.calibration.origin, Some(Point::new(50.0, 430.0)));
    let stick = Scale::Line {
        a: Point::new(100.0, 400.0),
        b: Point::new(300.0, 400.0),
        length: 2.0,
    };
    assert_eq!(project.calibration.scale, Some(stick));
    assert_eq!(project.calibration.unit, "m");
    let mass = project.objects[0].mass.unwrap();
    assert_eq!((mass.value, mass.sigma), (0.25, 0.0));
    assert_eq!(imported.colours, [Some([255, 0, 16]), None]);
    assert_eq!(project.clip.name, "given.mp4");
    let opened = read(TRK.as_bytes()).unwrap();
    assert_eq!(opened.video_name(), Some("throw.mp4"));
    assert!(says(&imported.brought, "\"Ball\": 2 points, mass 0.25 kg."));
    // A project keeps one of a few set colours, and none from elsewhere.
    assert!(says(&imported.left_out, "The colours of the point masses."));
}

#[test]
fn points_count_as_put_by_hand_with_a_wide_uncertainty() {
    let imported = import(TRK);
    for mark in imported.project.objects[0].marks.values() {
        assert_eq!(mark.run, None);
        assert_eq!(mark.cov, Cov2::round(3.2));
        assert!(mark.radius > 0.0);
    }
    let how = "The file does not say how its points were made.";
    let how = imported.warnings.iter().find(|w| w.starts_with(how));
    for part in ["within about 6 pixels", "found or filled in can all be off"] {
        assert!(how.unwrap().contains(part), "{how:?}");
    }
    assert!(says(&imported.warnings, CHECK));
    assert!(says(&imported.warnings, "Masses count as exact"));
    assert!(says(
        &imported.warnings,
        "The file does not say how well the calibration stick"
    ));
}

/// The screen shows a large picture smaller than it is, so a click covers more of it.
#[test]
fn points_in_a_larger_picture_are_less_certain() {
    let text = changed("640.0", "1920.0").replace("480.0", "1080.0");
    let opened = read(text.as_bytes()).unwrap();
    let imported = opened.project(&video((1920, 1080), FRAMES, 30)).unwrap();
    let project = &imported.project;
    let wanted = TIMES_A_CLICK * project.calibration.click_error();
    assert!(wanted > 9.0, "{wanted}");
    for mark in project.objects[0].marks.values() {
        assert_eq!(mark.cov, Cov2::round(wanted));
    }
    let told = |w: &String| w.contains("within about 19 pixels");
    assert!(
        imported.warnings.iter().any(told),
        "{:?}",
        imported.warnings
    );
}

#[test]
fn axes_turn_anticlockwise_by_degrees() {
    let tilt = |angle: &str| changed("\"angle\" type=\"double\">0.0", angle);
    let turned = tilt("\"angle\" type=\"double\">90.0");
    let project = import(&turned).project;
    let rows = project.analyse(&project.objects[0]).unwrap().rows;
    // 1 m right and 2 m up, on axes whose x runs up and whose y runs left.
    let at = rows[0].state.position;
    assert!((at.x.value - 2.0).abs() < 1e-9 && (at.y.value + 1.0).abs() < 1e-9);

    // Nothing public says whether a file in radians keeps this in radians.
    let radians =
        r#"<property name="radians" type="boolean">true</property><property name="tracks""#;
    let unclear = turned.replace(r#"<property name="tracks""#, radians);
    let imported = import(&unclear);
    assert_eq!(imported.project.calibration.angle, 0.0);
    assert!(says(&imported.left_out, "The tilt of the axes"));
}

#[test]
fn a_slower_or_faster_clock_is_used_and_said() {
    // Filmed at 240 frames a second and played at 30.
    let imported = import(&changed("33.333333333333336", "4.166666666666667"));
    let project = &imported.project;
    assert!((project.filmed_at.unwrap() - 240.0).abs() < 1e-9);
    assert!(says(
        &imported.warnings,
        "In Tracker this video had 240 frames a second"
    ));
    let rows = project.analyse(&project.objects[0]).unwrap().rows;
    let (first, second) = (rows[0].state.time, rows[1].state.time);
    assert!((first - 0.5).abs() < 1e-9 && (second - first - 2.0 / 240.0).abs() < 1e-9);
}

#[test]
fn another_video_is_refused() {
    let opened = read(TRK.as_bytes()).unwrap();
    for other in [
        video((640, 480), FRAMES - 1, 30),
        video((480, 640), FRAMES, 30),
    ] {
        let why = opened.project(&other).unwrap_err();
        assert!(matches!(why, ImportError::OtherVideo(_)), "{why}");
        assert!(
            why.to_string().contains("does not match")
                && why.to_string().contains("640 x 480 pixels and 60 frames"),
            "{why}"
        );
    }
    let unsure = changed("video_framecount", "readout");
    assert!(says(
        &import(&unsure).warnings,
        "The file does not say enough about its video"
    ));
}

#[test]
fn a_scale_without_a_unit_or_a_stick_is_left_out() {
    let cases = [
        (r#""length_unit""#, r#""author""#),
        (r#"type="string">m<"#, r#"type="string">=1+1<"#),
        (
            r#""stickmode" type="boolean">true"#,
            r#""stickmode" type="boolean">false"#,
        ),
        // The stick has been moved since the scale was set.
        (r#""x2" type="double">300.0"#, r#""x2" type="double">301.0"#),
        (
            r#""yscale" type="double">100.0"#,
            r#""yscale" type="double">90.0"#,
        ),
    ];
    for (from, to) in cases {
        let imported = import(&changed(from, to));
        assert_eq!(imported.project.calibration.scale, None, "{to}");
        assert!(
            says(&imported.left_out, "The scale"),
            "{to}: {:?}",
            imported.left_out
        );
    }
}

#[test]
fn axes_that_move_are_left_out() {
    // Git can give the file other ends of lines.
    let text = TRK.replace('\r', "");
    let start = text.find(
        r#"            <property name="[0]" type="object">
            <object class="org.opensourcephysics.media.core.ImageCoordSystem$FrameData">"#,
    );
    let (before, rest) = text.split_at(start.unwrap());
    let end = rest.find("</object>\n            </property>\n").unwrap();
    let (place, after) = rest.split_at(end + "</object>\n            </property>\n".len());
    let second = place.replace("[0]", "[20]");
    let still = import(&format!("{before}{place}{second}{after}"));
    assert!(
        still.project.calibration.origin.is_some() && still.project.calibration.scale.is_some()
    );

    let second = second.replace("50.0", "51.0").replace("100.0", "101.0");
    let moving = import(&format!("{before}{place}{second}{after}"));
    let calibration = &moving.project.calibration;
    assert_eq!((calibration.origin, calibration.scale), (None, None));
    for lost in ["The place of the axes", "The scale, because it changes"] {
        assert!(says(&moving.left_out, lost), "{:?}", moving.left_out);
    }
}

#[test]
fn points_on_a_changed_picture_are_left_out() {
    let filters = r#"throw.mp4</property><property name="filters" type="collection"/>"#;
    let imported = import(&changed("throw.mp4</property>", filters));
    let project = &imported.project;
    assert!(project.objects.iter().all(|o| o.marks.is_empty()));
    assert_eq!(
        (project.calibration.origin, project.calibration.scale),
        (None, None)
    );
    assert!(imported.left_out[0].starts_with("Every point, the axes and the scale."));
    assert!(!says(&imported.warnings, CHECK));
}

/// Tracker keeps the size of the picture as its filters leave it.
#[test]
fn a_video_that_a_filter_turned_is_still_the_right_one() {
    let filters = r#"throw.mp4</property><property name="filters" type="collection"/>"#;
    let text = changed("throw.mp4</property>", filters);
    let opened = read(text.as_bytes()).unwrap();
    let imported = opened.project(&video((480, 640), FRAMES, 30)).unwrap();
    assert!(imported.left_out[0].starts_with("Every point, the axes and the scale."));
    let why = opened.project(&video((480, 640), FRAMES - 1, 30));
    let why = why.unwrap_err().to_string();
    assert!(why.contains("The project's has 60 frames."), "{why}");
}

#[test]
fn masses_that_say_nothing_are_left_out() {
    // Tracker gives 1 to every new point mass.
    assert_eq!(import(TRK).project.objects[1].mass, None);
    assert!(says(
        &import(TRK).left_out,
        "The mass of \"Cart\". It is 1 g"
    ));
    for (from, to) in [
        (r#"type="string">g<"#, r#"type="string">stone<"#),
        (r#""mass_unit""#, r#""author""#),
        ("250.0", "-250.0"),
    ] {
        let imported = import(&changed(from, to));
        assert_eq!(imported.project.objects[0].mass, None, "{to}");
        assert!(
            says(&imported.left_out, "The mass of \"Ball\", because"),
            "{to}"
        );
    }
}

#[test]
fn whatever_is_not_known_is_named() {
    let more = r#"<property name="warp" type="double">2.0</property><property name="tracks""#;
    let imported = import(&changed(r#"<property name="tracks""#, more));
    assert!(says(
        &imported.left_out,
        "Parts that this program does not know: \"warp\""
    ));

    let imported = import(&changed(r#""visible""#, r#""shifted""#));
    assert!(says(
        &imported.warnings,
        "The point masses have parts that this program does not know: \"shifted\""
    ));
    let imported = import(&changed(r#""starttime""#, r#""slip""#));
    assert!(says(
        &imported.warnings,
        "The clip has parts that this program does not know: \"slip\""
    ));
    assert!(says(
        &imported.warnings,
        "The file does not say when its time starts"
    ));

    let imported = import(&changed("tracker.TapeMeasure\"", "tracker.Protractor\""));
    let kinds = "1 track of a kind that this program does not have: \"Protractor\"";
    assert!(says(&imported.left_out, kinds), "{:?}", imported.left_out);
}

/// Put a part that Tracker's files do not have before another.
fn with(before: &str) -> String {
    let part = r#"<property name="warp" type="double">2.0</property>"#;
    changed(before, &format!("{part}{before}"))
}

#[test]
fn unknown_parts_that_could_change_times_or_the_scale_are_warned_of() {
    let time = "The time between frames is kept with parts that this program does not know: ";
    let usual = r#"<property name="rate" type="double">1.0"#;
    let imported = import(&with(usual));
    assert!(says(&imported.warnings, &format!("{time}\"warp\"")));
    // No file seen has another number there, and no public page says what it does.
    let imported = import(&changed(usual, &usual.replace("1.0", "0.5")));
    assert!(says(&imported.warnings, &format!("{time}\"rate\"")));

    let stick = "The calibration stick has parts that this program does not know: \"warp\"";
    for part in [r#"<property name="stickmode""#, r#"<property name="x1""#] {
        assert!(says(&import(&with(part)).warnings, stick), "{part}");
    }
    let warnings = import(TRK).warnings;
    assert!(
        !warnings.iter().any(|w| w.contains("does not know")),
        "{warnings:?}"
    );
}

#[test]
fn parts_that_are_known_but_not_used_are_named() {
    let usual = import(TRK).left_out;
    for lost in [
        "How the video player was set",
        "How the window was laid out",
        "How the calibration stick was drawn",
    ] {
        assert!(says(&usual, lost), "{lost}: {usual:?}");
    }
    let rate = r#"throw.mp4</property><property name="frame_rate" type="double">25.0</property>"#;
    let imported = import(&changed("throw.mp4</property>", rate));
    assert!(says(
        &imported.left_out,
        "The length, frame rate and frame times"
    ));

    let axes = r#"<property name="item" type="object">
        <object class="org.opensourcephysics.cabrillo.tracker.CoordAxes">
            <property name="warp" type="double">2.0</property>
        </object>
        </property>"#;
    let list = r#"class="java.util.ArrayList">"#;
    let imported = import(&changed(list, &format!("{list}{axes}")));
    let kept = "How the axes were drawn, with parts that this program does not know: \"warp\"";
    assert!(says(&imported.left_out, kept), "{:?}", imported.left_out);
}

#[test]
fn points_beyond_the_video_or_the_range_are_told() {
    let imported = import(&changed(r#"name="[12]""#, r#"name="[99]""#));
    assert_eq!(imported.project.objects[0].marks.len(), 1);
    assert!(says(&imported.left_out, "1 point of \"Ball\", in frames"));

    let imported = import(&changed(r#"name="[12]""#, r#"name="[13]""#));
    assert_eq!(imported.project.objects[0].marks.len(), 2);
    assert!(says(
        &imported.warnings,
        "1 point of \"Ball\" came across but will not be used"
    ));

    let long = r#""stepcount" type="int">18446744073709551615"#;
    let imported = import(&changed(r#""stepcount" type="int">20"#, long));
    assert_eq!(imported.project.range, None);
    assert!(says(&imported.left_out, "Which frames are used"));
}
