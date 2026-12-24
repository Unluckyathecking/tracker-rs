//! The window shows and saves the same values and uncertainties as every export.

#[path = "../../../core/tests/fall/mod.rs"]
mod fall;

use super::*;
use fall::{FRAMES, QUANTITIES, analyse, check_table, curve, value};
use graph::{draw, text};
use tracker_core::analysis::Quantity;
use tracker_core::export::csv;
use tracker_core::project::Clip;
use tracker_core::table::{Decimal, Value};
use tracker_core::video::Video;

/// As the window writes it, without the unit.
fn written(value: Value) -> String {
    value.rounded(Decimal::Point).replace('-', "−")
}

/// The number at the end of the text that starts like this.
fn number(person: &Person<'_>, start: &str) -> String {
    let text = text(person, start).replace('\u{a0}', " ");
    text.rsplit_once(" = ").unwrap().1.to_owned()
}

#[test]
fn a_fall_is_shown_with_the_same_errors_as_it_is_exported() {
    let folder = new_folder("same");
    let (video, file) = (folder.join("throw.mp4"), folder.join("fall.motion"));
    demo::write(&video).unwrap();
    let mut project = fall::fall();
    project.clip = Clip::of(&Video::open(&video).unwrap());
    project.save(&file).unwrap();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());

    // The first and third only show with "More detail", which is open in a large window.
    draw(&mut person, Kind::Position, Way::Up);
    let names = ["Position at t = 0", "Velocity at t = 0", "Acceleration a"];
    let units = ["m", "m s⁻¹", "m s⁻²"];
    for ((name, unit), value) in names.into_iter().zip(units).zip(curve(&project)) {
        let expected = format!("{} {unit}", written(value));
        assert_eq!(number(&person, name), expected, "{name}");
    }

    // The table of a curve, as the command line writes it.
    let (analysis, choice) = (analyse(&project), project.objects[0].fit.unwrap());
    let fitted = analysis.table_with_fit(choice, &analysis.fit(choice).unwrap());
    let table = person.session().table_text();
    assert!(table.contains("\"Distance from the curve / m\",\"± Distance"));
    assert_eq!(table, csv(&fitted, Decimal::Point));

    for quantity in QUANTITIES {
        let (kind, way, unit) = match quantity {
            Quantity::Y => (Kind::Position, Way::Up, "m"),
            Quantity::Vy => (Kind::Velocity, Way::Up, "m s⁻¹"),
            _ => (Kind::Velocity, Way::Overall, "m s⁻¹"),
        };
        draw(&mut person, kind, way);
        for frame in FRAMES {
            let desk = &mut person.window.state_mut().desk;
            desk.session_mut().unwrap().show(frame);
            person.look();
            person.wait("its picture", |p| p.window.state().is_up_to_date());
            let expected = written(value(&analysis, frame, quantity));
            let shown = number(&person, "t = ");
            assert_eq!(shown, format!("{expected} {unit}"), "{quantity:?}, {frame}");
            // The band around the points is drawn between these.
            let graph = person.session().graph();
            let dot = graph.dots.iter().find(|dot| dot.frame == frame).unwrap();
            let (low, high) = dot.interval();
            let band = Value::new((low + high) / 2.0, Some((high - low) / 2.0));
            assert_eq!(written(band.unwrap()), expected, "{quantity:?}, {frame}");
        }
    }
    check_table(&person.session().table_text(), ',', &analysis);
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}
