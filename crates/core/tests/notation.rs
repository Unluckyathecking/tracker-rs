//! Units and the way numbers are written, all the way into the files.

use tracker_core::analysis::Quantity;
use tracker_core::export::{FORMATS, Graph, Origin, PICTURES, Picture, Sheet, Subject, clipboard};
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::notation::{
    self, Angle, Decimal, Figures, Mass, Notation, Powers, Style, Time, Units,
};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject, UNITS};
use tracker_core::table::{Column, Table, Value};

/// A ball that falls for a second.
fn project() -> Project {
    let mut project = Project::new(Clip {
        name: "fall.mp4".into(),
        width: 640,
        height: 480,
        frames: 26,
        rate: 25.0,
    });
    project.objects.push(TrackedObject::new("ball"));
    for frame in 0..25 {
        let time = frame as f64 / 25.0;
        let wobble = 0.3 * f64::from(frame as u32 * 7 % 5) - 0.6;
        let at = Point::new(100.0 + 40.0 * time, 20.0 + 400.0 * time * time + wobble);
        project.put(0, frame, Mark::by_hand(time, at, 6.0));
    }
    project
}

const FALL: FitChoice = FitChoice {
    axis: Axis::Y,
    model: Model::Parabola,
    between: None,
};

fn units(time: Time) -> Units {
    Units {
        mass: Some(Mass::Grams),
        time,
        angle: Some(Angle::Radians),
    }
}

/// Everything that is written for people, as one text for each kind of file.
fn files(project: &Project) -> Vec<Vec<u8>> {
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let table = analysis.table();
    let origin = Origin::of(project);
    let mut files: Vec<Vec<u8>> = Vec::new();
    files.push((FORMATS[0].write)(&table, &origin).unwrap());
    files.push(clipboard(&table, notation::now().style.decimal).into_bytes());
    files.push(picture(project).into_bytes());
    let (graph, _) = Graph::of_fit(&analysis, FALL, Decimal::Point).unwrap();
    let svg = tracker_core::export::svg(&table, &graph, notation::now().style.decimal);
    files.push(svg.unwrap().into_bytes());
    files
}

fn picture(project: &Project) -> String {
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let subject = Subject {
        name: "",
        look: 0,
        analysis: &analysis,
    };
    let decimal = notation::now().style.decimal;
    let picture = Picture::of_motion(&[(0, subject)], Quantity::Y, decimal).unwrap();
    let (fit, notes) = analysis.fit_with_notes(FALL).unwrap();
    let picture = picture.with_curve((&analysis, FALL, Quantity::Y), &fit, &notes);
    // Pictures are drawn on another thread, which knows of no choice.
    let picture = picture.unwrap();
    std::thread::scope(|all| {
        let drawn = all.spawn(|| (PICTURES[1].write)(&picture).unwrap());
        String::from_utf8(drawn.join().unwrap()).unwrap()
    })
}

fn words(svg: &str) -> Vec<&str> {
    let texts = svg.split("<text ").skip(1);
    texts
        .filter_map(|text| text.split_once('>')?.1.split_once("</text>"))
        .map(|(words, _)| words)
        .collect()
}

#[test]
fn choosing_what_is_usual_changes_no_file() {
    let project = project();
    let before = files(&project);
    let usual = Notation {
        units: Units {
            mass: Some(Mass::Kilograms),
            time: Time::Seconds,
            angle: Some(Angle::Radians),
        },
        style: Style::default(),
    };
    assert_eq!(notation::within(usual, || files(&project)), before);
    assert_eq!(files(&project), before);
}

#[test]
fn a_file_has_every_digit_in_the_unit_that_was_chosen() {
    let project = project();
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let table = analysis.table();
    let notation = Notation {
        units: units(Time::Milliseconds),
        style: Style {
            decimal: Decimal::Comma,
            figures: Figures::at_most(1).unwrap(),
            powers: Powers::Always,
        },
    };
    let text = notation::within(notation, || {
        (FORMATS[0].write)(&table, &Origin::default()).unwrap()
    });
    let text = String::from_utf8(text).unwrap();
    let mut lines = text.lines();
    let heading = lines.next().unwrap();
    assert!(
        heading.starts_with("\u{feff}Frame;\"Video time / ms\";\"t / ms\";"),
        "{heading}"
    );
    let speeds = heading.split(';').position(|cell| cell.starts_with("\"vy"));
    let speeds = speeds.expect(heading);
    let column = table.columns().iter().find(|c| c.symbol == "vy").unwrap();
    for (row, line) in lines.enumerate() {
        let cells: Vec<&str> = line.split(';').collect();
        let time: f64 = cells[1].replace(',', ".").parse().unwrap();
        assert_eq!(time, 40.0 * row as f64);
        if let Some(value) = column.value(row) {
            let written: f64 = cells[speeds].replace(',', ".").parse().unwrap();
            assert!((1000.0 * written / value.value() - 1.0).abs() < 1e-15);
        }
    }
}

#[test]
fn a_picture_is_drawn_in_the_units_it_was_made_with() {
    let project = project();
    let usual = picture(&project);
    assert!(words(&usual).contains(&"Time (s)"));
    let notation = Notation {
        units: units(Time::Milliseconds),
        style: Style::with(Decimal::Comma),
    };
    let chosen = notation::within(notation, || picture(&project));
    let chosen = words(&chosen);
    assert!(chosen.contains(&"Time (ms)"), "{chosen:?}");
    assert!(chosen.contains(&"200"), "{chosen:?}");
    let value = |start: &str| {
        let found = chosen.iter().find(|text| text.starts_with(start));
        found.unwrap_or_else(|| panic!("{start} in {chosen:?}"))
    };
    assert!(value("v₀ = ").contains("px ms⁻¹"), "{chosen:?}");
    assert!(value("a = ").contains("px ms⁻²"), "{chosen:?}");
    assert!(!value("v₀ = ").contains('.'), "{chosen:?}");
}

/// The points stay where they are on the paper: only the numbers along the side change.
#[test]
fn a_graph_in_other_units_looks_the_same() {
    let project = project();
    let notation = Notation {
        units: units(Time::Milliseconds),
        style: Style::default(),
    };
    let lines = |svg: &str| svg.lines().filter(|l| l.starts_with("<path")).count();
    let usual = picture(&project);
    let chosen = notation::within(notation, || picture(&project));
    assert_eq!(lines(&usual), lines(&chosen));
}

#[test]
fn a_table_shows_what_its_file_says() {
    let time = Column::numbers("Time", "t", "s", [Value::new(0.0333, None)]);
    let mass = Column::numbers("Mass", "m", "kg", [Value::new(0.0582, Some(0.0002))]);
    let table = Table::new(vec![time, mass]).unwrap();
    let notation = Notation {
        units: units(Time::Milliseconds),
        style: Style::with(Decimal::Comma),
    };
    notation::within(notation, || {
        let sheet = Sheet::new(&table);
        let shown: Vec<_> = sheet.columns().iter().collect();
        let headings: Vec<&str> = shown.iter().map(|c| c.heading.as_str()).collect();
        assert_eq!(headings, ["t / ms", "m / g", "± m / g"]);
        let cells: Vec<String> = shown.iter().map(|c| c.shown(0)).collect();
        assert_eq!(cells, ["33,3", "58,20", "0,20"]);
        assert_eq!(
            clipboard(&table, Decimal::Comma).lines().nth(1),
            Some("33,3\t58,2\t0,2")
        );
    });
}

#[test]
fn units_are_kept_with_the_project_and_damage_does_no_harm() {
    let mut project = project();
    assert_eq!(project.units(), Units::default());
    let chosen = units(Time::Minutes);
    project.set_part(UNITS, &chosen).unwrap();
    assert_eq!(project.units(), chosen);
    project.set_part(UNITS, &Units::default()).unwrap();
    assert_eq!(project.units(), Units::default());

    for damaged in [
        serde_json::json!({"time": "h"}),
        serde_json::json!({"time": 3}),
        serde_json::json!({"mass": "g", "force": "kN"}),
        serde_json::json!([1, 2]),
    ] {
        project.set_part(UNITS, &damaged).unwrap();
        assert_eq!(project.units(), Units::default(), "{damaged}");
        // It is somebody's, so it is not written over.
        assert!(project.set_part(UNITS, &chosen).is_err(), "{damaged}");
        assert_eq!(
            project.part::<serde_json::Value>(UNITS),
            Ok(damaged.clone())
        );
        project = self::project();
    }
}

/// The ends of the axes are kept in seconds, like all the rest, and turned to be drawn.
#[test]
fn a_picture_with_limits_shows_the_same_part_in_other_units() {
    let project = project();
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let subject = Subject {
        name: "ball",
        analysis: &analysis,
        look: 0,
    };
    let drawn = || {
        let style = notation::now().style;
        let mut picture = Picture::of_motion(&[(0, subject)], Quantity::Y, style.decimal).unwrap();
        picture.limits = [Some([0.1, 0.5]), None];
        String::from_utf8((PICTURES[1].write)(&picture).unwrap()).unwrap()
    };
    let usual = drawn();
    let chosen = Notation {
        units: units(Time::Milliseconds),
        ..Notation::default()
    };
    let turned = notation::within(chosen, drawn);
    let note = "10 of 25 points are in view";
    assert!(usual.contains(note) && turned.contains(note), "{turned}");
    assert!(
        usual.contains(">0.30<") && turned.contains(">300<"),
        "{turned}"
    );
}

/// Each of several graphs under one another is turned, also those below the first.
#[test]
fn every_graph_of_a_stack_is_in_the_units_that_were_chosen() {
    let project = project();
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let subject = Subject {
        name: "ball",
        analysis: &analysis,
        look: 0,
    };
    let drawn = || {
        let style = notation::now().style;
        let graphs = [Quantity::Y, Quantity::Vy].map(|quantity| {
            let picture = Picture::of_motion(&[(0, subject)], quantity, style.decimal);
            let mut picture = picture.unwrap();
            picture.limits[0] = Some([0.1, 0.5]);
            picture
        });
        let all = Picture::under_one_another(graphs).unwrap();
        String::from_utf8((PICTURES[1].write)(&all).unwrap()).unwrap()
    };
    let usual = drawn();
    let chosen = Notation {
        units: units(Time::Milliseconds),
        style: Style::with(Decimal::Comma),
    };
    let turned = notation::within(chosen, drawn);
    // Ten points on each, and the one in the key.
    let marks = |svg: &str| svg.matches("fill=\"#00324d\"").count();
    assert_eq!((marks(&usual), marks(&turned)), (21, 21));
    assert!(
        usual.contains("px s⁻¹") && usual.contains("Time (s)"),
        "{usual}"
    );
    // Neither of the two keeps a word of the other unit.
    assert!(
        turned.contains("px ms⁻¹") && turned.contains("Time (ms)"),
        "{turned}"
    );
    assert!(
        !turned.contains("px s⁻¹") && !turned.contains("Time (s)"),
        "{turned}"
    );
    assert!(
        usual.contains(">0.30<") && turned.contains(">300<"),
        "{turned}"
    );
    // It falls at up to 800 px/s, so less than one in a millisecond.
    assert!(
        usual.contains(">−800<") && turned.contains(">−0,8"),
        "{turned}"
    );
}
