use super::model::{Known, encoding, read_wavelength};
use super::read::{Reading, Seen, Which, look};
use super::*;
use crate::model::testing::session;
use serde::{Deserialize, Serialize};
use tracker_core::image::Yuv;
use tracker_core::light::Channel;
use tracker_core::synth::Noise;
use tracker_core::table::Cells;

const Y: f64 = 40.0;

fn at(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn part(session: &Session) -> Spectrum {
    Spectrum::of(session).unwrap()
}

/// Where a line of light is on the pictures here: through a grating of 600 lines a
/// millimetre, with a camera that faces it and has a flat picture.
fn place(wavelength: f64) -> f64 {
    let turned = (wavelength * 600.0 / 1e6).asin();
    1800.0 * turned.tan() - 400.0
}

/// Grey lines of light on a dark ground: wavelength and height.
fn lamp(lines: &[(f64, f64)], noise: f64, rng: &mut Noise) -> Yuv {
    let (w, h) = (640, 80);
    let mut data = vec![128; Yuv::byte_len(w, h)];
    for (k, stored) in data[..w * h].iter_mut().enumerate() {
        let x = (k % w) as f64 + 0.5;
        let bell =
            |(l, height): &(f64, f64)| height * (-0.5 * ((x - place(*l)) / 2.4).powi(2)).exp();
        let level = 20.0 + lines.iter().map(bell).sum::<f64>() + noise * rng.gaussian();
        *stored = (16.0 + level.clamp(0.0, 255.0) * 219.0 / 255.0).round() as u8;
    }
    Yuv::new(w, h, data).unwrap()
}

fn strip() -> Strip {
    Strip {
        from: at(10.5, Y),
        to: at(630.5, Y),
        width: 5.0,
    }
}

fn read(image: &Yuv, known: Vec<Known>, may_bend: bool) -> (Which, Seen) {
    let part = Spectrum {
        line: Some(strip()),
        known,
        may_bend,
        ..Spectrum::default()
    };
    let which = Which { frame: 0, part };
    let seen = look(image, encoding(&session()), &which).unwrap();
    (which, seen)
}

/// A mark at the peak there, as a click on it makes.
fn on_peak(image: &Yuv, wavelength: f64) -> Known {
    let (which, seen) = read(image, Vec::new(), false);
    let along = place(wavelength) - strip().from.x;
    let peak = seen.peak_at(along, 5.0).expect("a peak is there");
    Known {
        spot: seen.spot(&which, peak).unwrap(),
        wavelength,
        unsure: 0.0,
    }
}

fn by_hand(wavelength: f64, off: f64, error: f64) -> Known {
    Known {
        spot: Spot {
            at: at(place(wavelength) + off, Y),
            angle: 0.0,
            error,
            frame: 0,
            width: 5.0,
            is_clipped: false,
        },
        wavelength,
        unsure: 0.0,
    }
}

/// From a picture to a wavelength, all the way: peaks are found, marked and read.
#[test]
fn the_error_bar_of_a_peak_holds_its_wavelength_95_times_in_100() {
    const TURNS: u32 = 1000;
    let error = session().project().calibration.click_error();
    let unknown = 521.3;
    for (seed, known, is_by_hand, may_bend) in [
        (2, &[434.05, 486.13, 656.28][..], false, false),
        (3, &[404.66, 435.83, 546.07, 579.07, 656.28], false, false),
        (4, &[404.66, 435.83, 546.07, 579.07, 656.28], false, true),
        (6, &[434.05, 486.13, 656.28], true, false),
        (7, &[404.66, 435.83, 546.07, 579.07, 656.28], true, true),
    ] {
        let mut rng = Noise::new(seed);
        let mut held = 0;
        for _ in 0..TURNS {
            let lines = known.iter().chain([&unknown]).map(|w| (*w, 90.0));
            let image = lamp(&lines.collect::<Vec<_>>(), 5.0, &mut rng);
            let marks = known.iter().map(|w| match is_by_hand {
                true => by_hand(*w, error * rng.gaussian(), error),
                false => on_peak(&image, *w),
            });
            let (which, seen) = read(&image, marks.collect(), may_bend);
            let along = place(unknown) - strip().from.x;
            let peak = seen.peak_at(along, 3.0).expect("the unknown line");
            let Reading::At(there) = seen.reading(&which, peak) else {
                panic!("{:?}", seen.reading(&which, peak));
            };
            assert!(there.is_judged);
            held += u32::from((there.value.value - unknown).abs() <= 1.96 * there.value.sigma);
        }
        let percent = 100.0 * f64::from(held) / f64::from(TURNS);
        let how = if is_by_hand { "by hand" } else { "on peaks" };
        println!(
            "PASSMARK {} known lines {how}, may bend {may_bend}: {percent:.1} % held",
            known.len()
        );
        // As asked for, less what luck does to a count of this many. A straight scale is
        // off by the bend of the real one, always to the same side, and may say too much.
        assert!(percent >= 92.5, "{seed}: {percent}");
        assert!(!may_bend || percent <= 98.4, "{seed}: {percent}");
    }
}

#[test]
fn a_known_line_is_named_and_one_beyond_has_no_error_bar() {
    let mut rng = Noise::new(3);
    let image = lamp(
        &[(434.05, 90.0), (546.07, 90.0), (656.28, 90.0)],
        3.0,
        &mut rng,
    );
    let marks = vec![on_peak(&image, 434.05), on_peak(&image, 546.07)];
    let (which, seen) = read(&image, marks.clone(), false);
    let readings: Vec<Reading> = seen.peaks.iter().map(|p| seen.reading(&which, p)).collect();
    let [Reading::Known(0), Reading::Known(1), Reading::At(red)] = readings[..] else {
        panic!("{readings:?}");
    };
    // The scale is not even, and two lines cannot tell.
    let off = (red.value.value - 656.28).abs();
    assert!(red.beyond_marks && off > 1.0 && off < 20.0, "{red:?}");
    let text = read::say(&red);
    assert!(
        text.starts_with("about 6") && text.ends_with(" nm, uncertainty not known"),
        "{text}"
    );
    // Two lines fit any straight scale, and that is said.
    let warnings = seen.warnings(&which);
    assert!(
        warnings.iter().any(|w| w.contains("Mark a third")),
        "{warnings:?}"
    );
    assert!(seen.scaled().unwrap().miss().is_none());

    // In another picture the light at that place may be of something else.
    let later = Which { frame: 1, ..which };
    let reading = seen.reading(&later, &seen.peaks[0]);
    assert!(matches!(reading, Reading::At(_)), "{reading:?}");
    let warnings = seen.warnings(&later);
    assert!(warnings.iter().any(|w| w.contains("another picture")));

    // With two lines no row of the table has a ±, and with three those between them do.
    let half_at = |known: Vec<Known>, nm: f64| {
        let (which, seen) = read(&image, known, false);
        let table = table::table(&seen, &which).unwrap();
        let wavelengths = &table.columns()[0];
        assert!(wavelengths.note.starts_with("Spectrum: a straight scale"));
        let far = |row: &usize| (wavelengths.value(*row).unwrap().value() - nm).abs();
        let row = (0..table.rows()).min_by(|a, b| far(a).total_cmp(&far(b)));
        let value = wavelengths.value(row.unwrap()).unwrap();
        assert_eq!(value.is_not_known(), value.half().is_none());
        value.half()
    };
    assert_eq!(half_at(marks.clone(), 500.0), None);
    let three = [marks, vec![by_hand(500.0, 0.0, 0.5)]].concat();
    assert!(half_at(three.clone(), 520.0).is_some());
    assert_eq!(half_at(three, 656.28), None);
}

/// Two lines of hydrogen say nothing of how uneven the scale is, wherever that is told.
#[test]
fn between_two_known_lines_the_uncertainty_is_not_known() {
    let lines = [(434.05, 90.0), (587.57, 90.0), (656.28, 90.0)];
    let image = lamp(&lines, 3.0, &mut Noise::new(8));
    let marks = vec![on_peak(&image, 434.05), on_peak(&image, 656.28)];
    let (which, seen) = read(&image, marks, false);
    let Reading::At(yellow) = seen.reading(&which, &seen.peaks[1]) else {
        panic!("{:?}", seen.peaks);
    };
    assert!((yellow.value.value - 587.57).abs() > 1.0, "{yellow:?}");
    assert!(!yellow.beyond_marks);
    let text = read::say(&yellow);
    assert!(
        text.starts_with("about 58") && text.ends_with("uncertainty not known"),
        "{text}"
    );
}

/// In a wide photo that is shown small a hand is near to 60 pixels of it.
#[test]
fn a_click_beside_a_peak_is_not_taken_for_it() {
    let image = lamp(&[(546.07, 90.0)], 3.0, &mut Noise::new(9));
    let (_, seen) = read(&image, Vec::new(), false);
    let peak = seen.peaks[0];
    let (at, wide) = (peak.distance.value, peak.width.value);
    assert!(seen.peak_at(at + 0.9 * wide, 60.0).is_some());
    assert!(seen.peak_at(at + 1.1 * wide, 60.0).is_none());
    // Near for a hand still counts where a pixel is large, and on the peak always.
    assert!(seen.peak_at(at + 0.9 * wide, 0.6 * wide).is_none());
    assert!(seen.peak_at(at + 0.4 * wide, 0.0).is_some());
}

/// A pair that the picture shows as one is offered as one, and as two where it can be both.
#[test]
fn a_close_pair_is_offered_as_what_can_be_seen() {
    let offered = |lamp: &str, wide| -> Vec<String> {
        let lines = panel::lines_of(lamp, wide).into_iter();
        lines
            .map(|(nm, more)| format!("{:.2}{more}", nm.value))
            .collect()
    };
    let both = ["589.00", "589.30, 2 seen as 1", "589.59"];
    assert_eq!(offered("Sodium", None), both);
    assert_eq!(offered("Sodium", Some(0.4)), both);
    assert_eq!(offered("Sodium", Some(3.0)), both[1..2]);
    assert_eq!(offered("Mercury", Some(1.0)).len(), 6);
    assert_eq!(offered("Mercury", Some(3.0)).len(), 4);
    assert_eq!(offered("Helium", Some(3.0)), offered("Helium", None));

    let lines = [(434.05, 90.0), (546.07, 90.0), (656.28, 90.0)];
    let image = lamp(&lines, 3.0, &mut Noise::new(10));
    let known = vec![on_peak(&image, 434.05), on_peak(&image, 656.28)];
    let (_, seen) = read(&image, known, false);
    let there = place(546.07) - strip().from.x;
    // Drawn 2.355 times 2.4 pixels wide.
    let real = 5.65 * 2.0 / (place(547.07) - place(545.07));
    let wide = seen.nanometres_wide(there).unwrap();
    assert!((wide - real).abs() < 0.2 * real, "{wide} {real}");
    assert_eq!(seen.nanometres_wide(there + 40.0), None);
}

#[test]
fn an_overexposed_line_is_doubted_wherever_it_counts() {
    let mut rng = Noise::new(4);
    let image = lamp(&[(434.05, 900.0), (656.28, 90.0)], 3.0, &mut rng);
    let known = vec![on_peak(&image, 434.05), on_peak(&image, 656.28)];
    assert!(known[0].spot.is_clipped && !known[1].spot.is_clipped);
    let (which, seen) = read(&image, known, false);
    let warnings = seen.warnings(&which).join(" ");
    assert!(
        warnings.contains("Overexposed where it was marked: 434.05 nm"),
        "{warnings}"
    );
    let table = table::table(&seen, &which).unwrap();
    let last = table.columns().last().unwrap();
    assert_eq!(last.name, "Overexposed");
    assert!(matches!(&last.cells, Cells::Text(cells) if cells.iter().any(|c| c == "yes")));
}

#[test]
fn known_lines_that_cannot_be_right_are_refused_in_words() {
    let mut session = session();
    Spectrum::draw(&mut session, at(10.0, Y), at(630.0, Y)).unwrap();
    Spectrum::add_known(&mut session, by_hand(434.05, 0.0, 0.5)).unwrap();
    let before = session.project().clone();
    // The same place, the same wavelength, and none that a camera sees.
    let mut second = by_hand(434.05, 0.4, 0.5);
    second.wavelength = 500.0;
    let why = Spectrum::add_known(&mut session, second).unwrap_err();
    assert!(why.contains("at this place already: 434.05 nm"), "{why}");
    let mut second = by_hand(656.28, 0.0, 0.5);
    second.wavelength = 434.05;
    let why = Spectrum::add_known(&mut session, second).unwrap_err();
    assert!(why.contains("434.05 nm is marked already"), "{why}");
    second.wavelength = 6562.8;
    let why = Spectrum::add_known(&mut session, second).unwrap_err();
    assert!(why.contains("between 200 and 2000"), "{why}");
    assert_eq!(session.project(), &before);

    // A line drawn over them would leave them where nobody marked them.
    let why = Spectrum::draw(&mut session, at(10.0, 60.0), at(600.0, 60.0)).unwrap_err();
    assert!(why.contains("Drag its ends"), "{why}");

    let image = lamp(&[(434.05, 90.0)], 3.0, &mut Noise::new(5));
    let mut swapped = [434.05, 546.07, 656.28].map(|w| by_hand(w, 0.0, 0.5));
    (swapped[0].wavelength, swapped[1].wavelength) = (546.07, 434.05);
    let (_, seen) = read(&image, swapped.to_vec(), false);
    let why = seen.scale.unwrap().unwrap_err();
    assert!(why.contains("in the wrong order"), "{why}");
}

/// A mark is of a line of light, which goes on above and below where it was clicked.
#[test]
fn marks_hold_when_the_line_is_turned_or_moved() {
    let known = by_hand(500.0, 0.0, 0.5);
    let turned = Strip {
        from: at(10.5, 20.0),
        to: at(610.5, 70.0),
        width: 5.0,
    };
    let place = known.spot.place(&turned).unwrap();
    let (sin, cos) = turned.angle().sin_cos();
    let there = turned.from + at(cos, sin) * place.value;
    assert!((there.x - known.spot.at.x).abs() < 1e-9, "{there:?}");
    assert!((place.sigma - 0.5 / cos).abs() < 1e-9);
    let across = Strip {
        from: at(300.0, 10.0),
        to: at(300.0, 70.0),
        width: 5.0,
    };
    assert_eq!(known.spot.place(&across), None);

    // Lines of light may be slanted, so a mark is only sure where it was made. It is said
    // even if the mark is still on what a wide line covers.
    let image = lamp(&[], 1.0, &mut Noise::new(1));
    let warned = |line: Strip| {
        let part = Spectrum {
            line: Some(line),
            known: vec![known],
            ..Spectrum::default()
        };
        let which = Which { frame: 0, part };
        let seen = look(&image, encoding(&session()), &which).unwrap();
        let said = seen.warnings(&which);
        said.iter()
            .any(|w| w.contains("since these were marked: 500 nm"))
    };
    let base = strip();
    assert!(!warned(base));
    let shorter = Strip {
        to: at(600.0, Y),
        ..base
    };
    assert!(!warned(shorter), "it runs as before");
    assert!(warned(Strip {
        width: 30.0,
        ..base
    }));
    assert!(warned(Strip {
        from: at(10.5, Y + 2.0),
        to: at(630.5, Y + 2.0),
        ..base
    }));
    assert!(warned(turned));
    let image = lamp(&[], 0.0, &mut Noise::new(1));
    let part = Spectrum {
        line: Some(across),
        known: vec![known, by_hand(600.0, 0.0, 0.5)],
        ..Spectrum::default()
    };
    let seen = look(&image, encoding(&session()), &Which { frame: 0, part }).unwrap();
    let why = seen.scale.unwrap().unwrap_err();
    assert!(why.contains("turned too far"), "{why}");
}

#[test]
fn a_typed_wavelength_is_as_good_as_its_digits() {
    for (text, value, half) in [
        ("656", 656.0, 0.5),
        (" 546.1 nm", 546.1, 0.05),
        ("589,30", 589.3, 0.005),
    ] {
        let read = read_wavelength(text).unwrap();
        assert!((read.value - value).abs() < 1e-9);
        assert!((read.sigma - half / 3f64.sqrt()).abs() < 1e-9, "{text}");
    }
    for text in ["", "nm", "red", "-500", "5e2", "1.2.3", "inf", "NaN", "."] {
        assert!(read_wavelength(text).is_err(), "{text}");
    }
}

#[test]
fn numbers_from_a_file_are_checked() {
    let mut session = session();
    let good = Spectrum {
        line: Some(Strip {
            from: at(10.0, Y),
            to: at(630.0, Y),
            width: 5.0,
        }),
        known: vec![by_hand(434.05, 0.0, 0.5), by_hand(656.28, 0.0, 0.5)],
        may_bend: true,
        colour: Channel::Blue,
    };
    session.set_part(KEY, "", &good).unwrap();
    assert_eq!(part(&session), good);
    type Harm = fn(&mut Spectrum);
    let harms: [Harm; 14] = [
        |s| s.line = None,
        |s| s.known = vec![s.known[0]; 13],
        |s| s.known[0].wavelength = -1.0,
        |s| s.known[0].wavelength = 1e9,
        |s| s.known[0].unsure = -1.0,
        |s| s.known[0].unsure = 1e9,
        |s| s.known[0].spot.at.x = -5.0,
        |s| s.known[0].spot.at.y = 1e9,
        |s| s.known[0].spot.error = -0.1,
        |s| s.known[0].spot.error = 1e9,
        |s| s.known[0].spot.width = 0.0,
        |s| s.line.as_mut().unwrap().width = 0.0,
        |s| s.line.as_mut().unwrap().width = 1e6,
        |s| s.line.as_mut().unwrap().to.x = 1e6,
    ];
    for (k, harm) in harms.iter().enumerate() {
        let mut bad = good.clone();
        harm(&mut bad);
        session.set_part(KEY, "", &bad).unwrap();
        let kept = session.project().clone();
        assert!(Spectrum::of(&session).is_err(), "{k}");
        let tool = SpectrumTool::default();
        assert!(tool.why_not(&session).unwrap().contains("makes no sense"));
        assert!(Spectrum::delete_line(&mut session).is_err());
        assert_eq!(session.project(), &kept, "{k}");
    }
    // The same place twice can come from a file, and is refused in words.
    let image = lamp(&[], 1.0, &mut Noise::new(1));
    let twice = vec![
        good.known[0],
        Known {
            wavelength: 500.0,
            ..good.known[0]
        },
    ];
    let (_, seen) = read(&image, twice, false);
    assert!(
        seen.scale
            .unwrap()
            .unwrap_err()
            .contains("at the same place")
    );
}

/// What a newer version may add.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Later {
    colour: Channel,
    may_bend: bool,
    line: Option<Strip>,
    known: Vec<Known>,
    order: u32,
}

#[test]
fn what_a_newer_version_saved_is_kept_and_not_read() {
    let mut session = session();
    let later = Later {
        order: 2,
        ..Later::default()
    };
    session.set_part(KEY, "", &later).unwrap();
    let before = session.project().clone();
    assert!(SpectrumTool::default().why_not(&session).is_some());
    assert!(Spectrum::draw(&mut session, at(10.0, Y), at(600.0, Y)).is_err());
    assert_eq!(session.project(), &before);
}

#[test]
fn a_slip_makes_no_line_and_all_can_be_undone() {
    let mut session = session();
    let empty = session.project().clone();
    Spectrum::draw(&mut session, at(10.0, Y), at(10.5, Y)).unwrap();
    assert_eq!(session.project(), &empty);
    Spectrum::draw(&mut session, at(10.0, Y), at(600.0, Y)).unwrap();
    let known = by_hand(434.05, 0.0, 0.5);
    Spectrum::add_known(&mut session, known).unwrap();
    Spectrum::let_bend(&mut session, true).unwrap();
    Spectrum::look_at(&mut session, Channel::Red).unwrap();
    Spectrum::delete_known(&mut session, &known).unwrap();
    Spectrum::delete_line(&mut session).unwrap();
    assert_eq!(part(&session).line, None);
    for _ in 0..6 {
        session.undo();
    }
    assert_eq!(session.project(), &empty);
}
