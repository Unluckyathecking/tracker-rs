//! A person with the spectrum tool: a lamp of which three lines are known and one is not.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Event, Key, Modifiers, OutputCommand, PointerButton, ThemePreference, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::go_to;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::{Path, PathBuf};
use std::process::Command;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::notation::{self, Decimal, Notation, Style};
use tracker_core::video::{Codec, encode, find_ffmpeg};

const SIZE: (usize, usize) = (640, 480);

/// Wavelength, and red, green and blue. The third is not of hydrogen.
const LAMP: [(f64, [f64; 3]); 4] = [
    (434.05, [90.0, 10.0, 180.0]),
    (486.13, [0.0, 170.0, 190.0]),
    (587.56, [190.0, 160.0, 0.0]),
    (656.28, [190.0, 10.0, 10.0]),
];
const HELIUM: f64 = 587.56;

const LINE: (Point, Point) = (Point { x: 40.0, y: 240.0 }, Point { x: 600.0, y: 240.0 });

/// Where a wavelength is on the picture.
fn place(wavelength: f64) -> f64 {
    60.4 + 1.9 * (wavelength - 400.0)
}

/// How bright the lines are, 1 being as in [`LAMP`].
fn picture(height: f64) -> Yuv {
    let (w, h) = SIZE;
    let colour = |x: usize, y: usize| {
        let bell = |l: f64| (-0.5 * ((x as f64 + 0.5 - place(l)) / 2.5).powi(2)).exp();
        let is_lit = (120..360).contains(&y);
        let of = |k: usize| {
            let light = LAMP.iter().map(|(l, rgb)| height * rgb[k] * bell(*l));
            12.0 + if is_lit { light.sum::<f64>() } else { 0.0 }
        };
        [of(0), of(1), of(2)].map(|c| c.min(255.0) / 255.0)
    };
    let luma = |[r, g, b]: [f64; 3]| 0.299 * r + 0.587 * g + 0.114 * b;
    let mut data = Vec::with_capacity(Yuv::byte_len(w, h));
    for k in 0..w * h {
        data.push((16.0 + 219.0 * luma(colour(k % w, k / w))).round() as u8);
    }
    let mut chroma = |channel: usize, scale: f64| {
        for y in 0..h / 2 {
            for x in 0..w / 2 {
                let rgb = colour(2 * x, 2 * y);
                let by = (rgb[channel] - luma(rgb)) / scale;
                data.push((128.0 + 224.0 * by).round() as u8);
            }
        }
    };
    chroma(2, 1.772);
    chroma(0, 1.402);
    Yuv::new(w, h, data).unwrap()
}

fn film(folder: &Path, height: f64) -> PathBuf {
    let path = folder.join(format!("lamp {height}.mkv"));
    let pictures = (0..6).map(|_| picture(height));
    encode(&path, 24.0, Codec::Lossless, None, pictures).unwrap();
    path
}

fn open(size: Vec2, path: &Path) -> Person<'static> {
    let mut person = Person::at(size);
    person.drop_file(path);
    person.wait("the clip to open", |p| p.shows_video());
    person
}

/// Find it by another name than its own.
fn take_spectrum(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("wavelength");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("spectrum"));
}

fn texts(person: &Person<'_>) -> Vec<String> {
    let all = person.window.query_all_by(|_| true);
    let values = all.filter_map(|node| node.accesskit_node().value());
    values.map(|text| text.replace('\u{a0}', " ")).collect()
}

/// What is said of a peak, from the left.
fn peak(person: &Person<'_>, number: usize) -> Option<String> {
    let start = format!("{number}: ");
    let all = texts(person).into_iter();
    all.filter_map(|text| Some(text.strip_prefix(&start)?.to_owned()))
        .next()
}

/// Press something that may be out of sight.
fn press(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).scroll_to_me();
    person.look();
    person.click(name);
    person.look();
}

fn wait_for_peaks(person: &mut Person<'_>) {
    person.wait("the peaks", |p| peak(p, LAMP.len()).is_some());
}

/// Click a line of light and type which it is.
fn mark(person: &mut Person<'_>, wavelength: f64) {
    person.click_on_video(Point::new(place(wavelength), LINE.0.y));
    assert!(
        person.sees("Which wavelength is this"),
        "{:?}",
        texts(person)
    );
    person.type_text(&wavelength.to_string());
    person.press(Key::Enter);
    let known = format!("{wavelength} nm, known");
    person.wait("the known line", |p| {
        texts(p).iter().any(|text| text.ends_with(&known))
    });
}

/// The value and its ±, as "(587.56 ± 0.03) nm" says them.
fn value(text: &str) -> (f64, f64) {
    let inner = text.trim_start_matches('(').split(')').next().unwrap();
    let (value, half) = inner.split_once(" ± ").unwrap_or_else(|| panic!("{text}"));
    let half = half.split(' ').next().unwrap();
    (value.parse().unwrap(), half.parse().unwrap())
}

fn is_helium(text: &str) {
    let (value, half) = value(text);
    assert!((value - HELIUM).abs() <= half && half < 1.0, "{text}");
}

fn copied(person: &mut Person<'_>) -> String {
    let button = person.window.get_by_label("Copy numbers");
    button.scroll_to_me();
    person.look();
    let pos = person.find("Copy numbers");
    person.window.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        person.window.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    let found = (0..4).find_map(|_| {
        person.window.step();
        let commands = &person.window.output().platform_output.commands;
        commands.iter().find_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
    });
    found.expect("something was copied")
}

#[test]
fn a_lamp_is_measured_with_the_mouse_at_every_size_and_look() {
    let folder = tempfile::tempdir().unwrap();
    let path = film(folder.path(), 1.0);
    for (size, theme) in [
        (SMALLEST, ThemePreference::Dark),
        (LAPTOP_AT_200, ThemePreference::Light),
        (LAPTOP, ThemePreference::Dark),
    ] {
        let mut person = open(size, &path);
        person.window.ctx.set_theme(theme);
        take_spectrum(&mut person);
        assert!(person.sees("Draw a line across the spectrum"));
        person.drag_on_video(LINE.0, LINE.1);
        wait_for_peaks(&mut person);
        assert!(peak(&person, 1).unwrap().ends_with(" px"));

        // One of them with a button for its lamp.
        person.click_on_video(Point::new(place(434.05), LINE.0.y));
        press(&mut person, "434.05 nm violet");
        assert!(person.sees("One more is needed for a scale"));
        mark(&mut person, 656.28);
        // Nothing checks a scale through two lines, so there is no ±.
        let told = peak(&person, 3).unwrap();
        assert_eq!(told, "about 588 nm, uncertainty not known");
        assert!(person.sees("Two marks cannot show"), "{:?}", texts(&person));

        // A third one shows how well they fit.
        mark(&mut person, 486.13);
        is_helium(&peak(&person, 3).unwrap());
        assert!(person.sees("nm off the scale"), "{:?}", texts(&person));
        assert!(
            person
                .window
                .query_by_label("Let the scale bend slightly")
                .is_none()
        );

        for _ in 0..3 {
            person.press_with(Modifiers::COMMAND, Key::Z);
        }
        person.wait("no known lines", |p| p.sees("None yet"));
        for _ in 0..3 {
            person.press_with(Modifiers::COMMAND, Key::Y);
        }
        person.wait("the scale", |p| {
            peak(p, 3).is_some_and(|t| t.ends_with(" nm"))
        });
        is_helium(&peak(&person, 3).unwrap());
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        assert_eq!(person.session().project().tools.len(), 1);
    }
}

#[test]
fn a_lamp_is_measured_with_the_keyboard_alone() {
    let folder = tempfile::tempdir().unwrap();
    let path = film(folder.path(), 1.0);
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = open(size, &path);
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("spectrum");
        person.press(Key::Enter);
        assert_eq!(person.session().in_hand(), Some("spectrum"));
        person.tab_to("Video. ");
        go_to(&mut person, Point::new(320.0, 240.0), LINE.0);
        person.press(Key::Enter);
        go_to(&mut person, LINE.0, LINE.1);
        person.press(Key::Enter);
        wait_for_peaks(&mut person);
        for (number, wavelength) in [(1, "434.05"), (2, "486.13"), (4, "656,28")] {
            person.tab_to(&format!("Set the wavelength of peak {number}"));
            person.press(Key::Enter);
            // The box has the keyboard.
            person.type_text(wavelength);
            person.press(Key::Enter);
            person.wait("the known line", |p| {
                peak(p, number).is_some_and(|t| t.ends_with(" nm, known"))
            });
        }
        is_helium(&peak(&person, 3).unwrap());
        let drawn = person.session().project().tools.clone();
        person.tab_to("Second end of the line");
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        assert_ne!(person.session().project().tools, drawn);
        // The marks go with the lines of light, so the scale still holds.
        person.wait("the line to be read again", |p| {
            peak(p, 3).is_some_and(|t| t.ends_with(" nm")) && p.sees("since these were marked")
        });
        is_helium(&peak(&person, 3).unwrap());
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project().tools, drawn);
    }
}

#[test]
fn what_cannot_be_right_is_said() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open(LAPTOP, &film(folder.path(), 1.0));
    take_spectrum(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    wait_for_peaks(&mut person);
    // Not a number, and then one that no camera sees.
    person.click_on_video(Point::new(place(434.05), LINE.0.y));
    person.type_text("violet");
    person.press(Key::Enter);
    assert!(person.sees("Type the wavelength in nanometres"));
    press(&mut person, "Cancel");
    assert!(!person.sees("Which wavelength is this"));
    person.click_on_video(Point::new(100.0, 60.0));
    assert!(person.sees("Click on the line to mark"));

    // Red and violet the wrong way round fit a scale, but not their colours.
    person.click_on_video(Point::new(place(434.05), LINE.0.y));
    person.type_text("656.28");
    person.press(Key::Enter);
    person.click_on_video(Point::new(place(656.28), LINE.0.y));
    person.type_text("434.05");
    person.press(Key::Enter);
    person.wait("the colours", |p| {
        p.sees("Check that the known lines are not swapped")
    });
    // A third one shows it by their order too.
    person.click_on_video(Point::new(place(486.13), LINE.0.y));
    person.type_text("404.7");
    person.press(Key::Enter);
    person.wait("the order", |p| p.sees("in the wrong order"));
    for name in ["Delete 404.7 nm", "Delete 434.05 nm", "Delete 656.28 nm"] {
        press(&mut person, name);
    }
    mark(&mut person, 434.05);
    mark(&mut person, 486.13);
    person.wait("a scale", |p| {
        peak(p, 4).is_some_and(|t| t.contains("about"))
    });
    // Between the peaks the cross tells the wavelength, as well as a hand can place it.
    let at = person.on_screen(Point::new(place(460.0), LINE.0.y));
    person.window.event(Event::PointerMoved(at));
    person.look();
    assert!(person.sees("At the cross: about 460 nm, uncertainty not known"));
    // Where there is no peak, as in a continuous spectrum, the hand decides.
    person.click_on_video(Point::new(place(540.0), LINE.0.y));
    person.type_text("540");
    person.press(Key::Enter);
    person.wait("a mark by hand", |p| p.sees("540 nm: "));
    press(&mut person, "Delete 540 nm");
    // The red one is beyond the two.
    let told = peak(&person, 4).unwrap();
    assert!(
        told.starts_with("about 65") && !told.contains('±'),
        "{told}"
    );
    assert!(person.sees("Beyond the outer known lines"));
    // The same place again, and a new line over all of them.
    person.click_on_video(Point::new(place(434.05), LINE.0.y));
    assert!(person.sees("This is 434.05 nm already"));
    person.drag_on_video(Point::new(50.0, 200.0), Point::new(600.0, 200.0));
    assert!(person.sees("There is a line already"));
}

#[test]
fn overexposed_lines_are_doubted() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open(LAPTOP, &film(folder.path(), 4.0));
    take_spectrum(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    person.wait("the peaks", |p| peak(p, 1).is_some());
    assert!(peak(&person, 1).unwrap().ends_with("overexposed"));
    person.click_on_video(Point::new(place(434.05), LINE.0.y));
    assert!(person.sees("It is overexposed, so its place is unsure"));
    person.type_text("434.05");
    person.press(Key::Enter);
    person.wait("the warning", |p| {
        p.sees("Overexposed where it was marked: 434.05 nm")
    });
}

#[test]
fn numbers_are_copied_and_saved_as_a_table() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open(LAPTOP, &film(folder.path(), 1.0));
    take_spectrum(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    wait_for_peaks(&mut person);
    assert!(copied(&mut person).starts_with("Distance along the line"));
    mark(&mut person, 434.05);
    mark(&mut person, 656.28);
    let text = copied(&mut person);
    let second = text.lines().nth(300).unwrap().split('\t').nth(1);
    assert_eq!(second, Some("not known"), "with two lines");
    mark(&mut person, 486.13);
    let text = copied(&mut person);
    let head = text.lines().next().unwrap();
    let half = text.lines().nth(300).unwrap().split('\t').nth(1).unwrap();
    assert!(half.parse::<f64>().is_ok_and(|half| half > 0.0), "{half}");
    assert!(
        head.contains("nm") && head.contains('±') && head.contains("Brightness"),
        "{head}"
    );
    assert!(text.lines().count() > 500);
    assert!(text.contains("434.05 nm, 486.13 nm, 656.28 nm"));

    press(&mut person, "Save as a table…");
    let question = person.question();
    let to = folder.path().join("lamp.csv");
    person.answer(question, &to);
    person.wait("the table", |_| to.exists());
    let saved = std::fs::read_to_string(&to).unwrap();
    let head: String = saved.chars().take(300).collect();
    assert!(
        head.contains("Wavelength") && saved.lines().count() > 500,
        "{head}"
    );
}

#[test]
fn it_is_there_when_the_project_is_opened_again_and_damage_is_refused() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("lamp.motion");
    let mut person = open(LAPTOP, &film(folder.path(), 1.0));
    take_spectrum(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    wait_for_peaks(&mut person);
    mark(&mut person, 434.05);
    mark(&mut person, 656.28);
    let told = peak(&person, 3).unwrap();
    let tools = person.session().project().tools.clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());

    let mut later = open(LAPTOP, &file);
    assert_eq!(later.session().project().tools, tools);
    take_spectrum(&mut later);
    later.wait("the same peaks", |p| peak(p, 3).as_ref() == Some(&told));

    let sound = std::fs::read_to_string(&file).unwrap();
    for (from, to, why) in [
        ("434.05", "-434.05", "makes no sense, so it is not shown"),
        ("434.05", "4e9", "makes no sense, so it is not shown"),
        ("\"may_bend\"", "\"may_curve\"", "cannot be read"),
    ] {
        assert!(sound.contains(from), "{from}");
        std::fs::write(&file, sound.replacen(from, to, 1)).unwrap();
        let mut later = open(LAPTOP, &file);
        let saved = later.session().project().tools.clone();
        assert_eq!(saved.len(), 1);
        later.click("Tools");
        later.type_text("wavelength");
        assert!(later.sees(why), "{why} in {:?}", texts(&later));
        later.press(Key::Enter);
        assert_eq!(later.session().in_hand(), None);
        assert_eq!(later.session().project().tools, saved);
    }
    // Numbers that no tool can keep are refused before any tool sees them.
    std::fs::write(&file, sound.replacen("434.05", "4e300", 1)).unwrap();
    let mut later = Person::at(LAPTOP);
    later.drop_file(&file);
    later.wait("the refusal", |p| {
        p.sees("A number that a tool keeps is impossible")
    });
}

/// A photo has no motion, but all that this tool needs.
#[test]
fn a_single_picture_is_read_and_kept_with_the_project() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("lamp.png");
    let done = Command::new(find_ffmpeg().unwrap())
        .args(["-loglevel", "error", "-i"])
        .arg(film(folder.path(), 1.0))
        .args(["-frames:v", "1", "-update", "1"])
        .arg(&photo)
        .status();
    assert!(done.unwrap().success());
    let mut person = open(LAPTOP, &photo);
    take_spectrum(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    wait_for_peaks(&mut person);
    mark(&mut person, 434.05);
    mark(&mut person, 486.13);
    mark(&mut person, 656.28);
    let told = peak(&person, 3).unwrap();
    let (value, half) = value(&told);
    assert!((value - HELIUM).abs() < 0.3 && half < 1.0, "{told}");
    let file = folder.path().join("lamp.motion");
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let mut later = open(LAPTOP, &file);
    take_spectrum(&mut later);
    later.wait("the same peaks", |p| peak(p, 3).as_ref() == Some(&told));
}

/// The style belongs to the whole program, so to the next test on this thread too.
struct AsUsual;

impl Drop for AsUsual {
    fn drop(&mut self) {
        notation::set(Notation::default());
    }
}

#[test]
fn with_the_comma_chosen_every_wavelength_has_one() {
    let _usual = AsUsual;
    let folder = tempfile::tempdir().unwrap();
    let path = film(folder.path(), 1.0);
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        notation::set_style(Style::with(Decimal::Comma));
        let mut person = open(size, &path);
        take_spectrum(&mut person);
        person.drag_on_video(LINE.0, LINE.1);
        wait_for_peaks(&mut person);
        // A point is taken as well, as it can mean nothing else here.
        for typed in ["434,05", "486.13", "656,28"] {
            let wavelength: f64 = typed.replace(',', ".").parse().unwrap();
            person.click_on_video(Point::new(place(wavelength), LINE.0.y));
            person.type_text(typed);
            person.press(Key::Enter);
            let known = format!("{} nm, known", typed.replace('.', ","));
            person.wait("the known line", |p| {
                texts(p).iter().any(|text| text.ends_with(&known))
            });
        }
        let told = peak(&person, 3).unwrap();
        assert!(told.contains(','), "{told}");
        is_helium(&told.replace(',', "."));
        let is_pointed = |text: &str| {
            let letters: Vec<char> = text.chars().collect();
            let is_number = |w: &[char]| w[0].is_ascii_digit() && w[2].is_ascii_digit();
            letters.windows(3).any(|w| w[1] == '.' && is_number(w))
        };
        let pointed: Vec<_> = texts(&person)
            .into_iter()
            .filter(|t| is_pointed(t))
            .collect();
        assert!(pointed.is_empty(), "{pointed:?} at {size}");
        let copied = copied(&mut person);
        assert!(!is_pointed(&copied), "{copied}");
        assert!(copied.contains(','), "{copied}");
    }
}
