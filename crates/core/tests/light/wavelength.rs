use crate::lamp::{LEVEL, lamp, read, says};
use tracker_core::geom::Measured;
use tracker_core::light::{
    CAMERA_LIMIT, Channel, KnownLine, LAMP_LINES, LAMP_PAIRS, Mark, Peak, ScaleError,
    WavelengthScale, light_spectrum, peaks,
};
use tracker_core::synth::Noise;

/// Where a camera facing a grating of 600 lines a millimetre sees a wavelength
/// in the first order: sin(angle) = wavelength / spacing, and the picture is flat.
fn place(wavelength: f64) -> f64 {
    let angle = (wavelength / (1e6 / 600.0)).asin();
    2300.0 * angle.tan() - 550.0
}

fn mark(distance: f64, sigma: f64, wavelength: f64) -> Mark {
    Mark {
        distance: Measured::new(distance, sigma),
        wavelength,
    }
}

#[test]
fn a_lamp_sets_the_scale_for_an_unknown_line() {
    let mut rng = Noise::new(7);
    let known: Vec<f64> = LAMP_LINES
        .iter()
        .filter(|l| l.element == "Mercury" && l.wavelength < 578.0)
        .map(|l| l.wavelength)
        .collect();
    assert_eq!(known.len(), 4);
    let unknown = 501.57;
    let lines: Vec<(f64, f64, f64)> = known
        .iter()
        .chain([&unknown])
        .map(|w| (place(*w), 90.0, 2.4))
        .collect();
    let (mut inside, mut sigmas) = (0, 0.0);
    for _ in 0..200 {
        let image = lamp((330, 24), LEVEL, &lines, 5.0, &mut rng);
        let profile = read(&image, LEVEL, 329.0, 5.0);
        let found = peaks(&profile, Channel::Overall).peaks;
        let near = |wavelength: f64| {
            let near = |p: &&Peak| (p.distance.value - place(wavelength)).abs() < 3.0;
            found.iter().find(near).unwrap().distance
        };
        let marks: Vec<Mark> = known
            .iter()
            .map(|w| Mark {
                distance: near(*w),
                wavelength: *w,
            })
            .collect();
        let scale = WavelengthScale::new(&marks).unwrap();
        let answer = scale.at(near(unknown)).unwrap().value;
        inside += u32::from((answer.value - unknown).abs() < 1.96 * answer.sigma);
        sigmas += answer.sigma / 200.0;
        let spectrum = light_spectrum(&profile, &scale);
        assert!(says(&spectrum.notes, CAMERA_LIMIT) && says(&spectrum.notes, "outer marks"));
    }
    let coverage = f64::from(inside) / 200.0;
    println!(
        "PASSMARK an unknown wavelength: typical error bar {sigmas:.3} nm , \
         coverage {:.1} %",
        100.0 * coverage
    );
    assert!((0.90..=0.99).contains(&coverage), "{coverage}");
}

#[test]
fn two_marks_carry_their_own_error() {
    // By hand: at the middle the two errors average, and as far again beyond
    // the second mark the errors are 1 and 2 times those of the marks.
    let scale = WavelengthScale::new(&[mark(100.0, 0.5, 600.0), mark(0.0, 0.5, 400.0)]).unwrap();
    for (x, wavelength, sigma) in [
        (0.0, 400.0, 1.0),
        (50.0, 500.0, 0.5f64.sqrt()),
        (200.0, 800.0, 5.0f64.sqrt()),
    ] {
        let found = scale.at(Measured::new(x, 0.0)).unwrap().value;
        assert!((found.value - wavelength).abs() < 1e-9, "{found:?}");
        assert!((found.sigma - sigma).abs() < 1e-9, "{found:?}");
    }
    let blurred = scale.at(Measured::new(0.0, 1.0)).unwrap().value;
    assert!((blurred.sigma - 1.0f64.hypot(2.0)).abs() < 1e-9);
    assert!(scale.miss.is_none() && says(&scale.notes, "third"));
    let beyond = |x: f64| scale.at(Measured::new(x, 0.0)).unwrap().beyond_marks;
    assert!(beyond(101.0) && beyond(-1.0) && !beyond(99.0));
}

#[test]
fn an_uneven_spread_is_bent_or_admitted() {
    let truth = |x: f64| 400.0 + 1.1 * x - 0.0012 * x * x;
    let marks: Vec<Mark> = [5.0, 60.0, 110.0, 170.0, 230.0]
        .iter()
        .map(|x| mark(*x, 0.2, truth(*x)))
        .collect();
    let scale = WavelengthScale::new(&marks).unwrap();
    assert!((scale.at(Measured::new(140.0, 0.0)).unwrap().value.value - truth(140.0)).abs() < 1e-9);
    assert!(scale.notes.is_empty() && scale.miss.unwrap() < 1e-9);
    let scale = WavelengthScale::new(&marks[1..4]).unwrap();
    assert!(says(&scale.notes, "do not agree"));
    // The error bar has grown to cover the misfit.
    let found = scale.at(Measured::new(140.0, 0.0)).unwrap().value;
    assert!(
        (found.value - truth(140.0)).abs() < 2.0 * found.sigma,
        "{found:?}"
    );
}

#[test]
fn unusable_marks_are_refused() {
    let new = |marks: &[Mark]| WavelengthScale::new(marks).unwrap_err();
    let (a, b) = (mark(1.0, 0.5, 400.0), mark(9.0, 0.5, 500.0));
    assert_eq!(new(&[a]), ScaleError::TooFewMarks);
    assert_eq!(new(&[a, mark(9.0, 0.0, 500.0)]), ScaleError::BadMark);
    assert_eq!(new(&[a, mark(f64::NAN, 0.5, 500.0)]), ScaleError::BadMark);
    assert_eq!(new(&[a, mark(1.0, 0.5, 500.0)]), ScaleError::Repeated);
    assert_eq!(new(&[a, mark(9.0, 0.5, 400.0)]), ScaleError::Repeated);
    assert_eq!(new(&[a, b, mark(5.0, 0.5, 600.0)]), ScaleError::Disordered);
}

#[test]
fn a_grating_is_not_an_even_scale() {
    let mut rng = Noise::new(8);
    let lines = [404.66, 435.83, 546.07, 579.07];
    let mut inside = 0;
    for _ in 0..1000 {
        let marks: Vec<Mark> = lines
            .iter()
            .map(|w| mark(place(*w) + 0.1 * rng.gaussian(), 0.1, *w))
            .collect();
        let scale = WavelengthScale::new(&marks).unwrap();
        let seen = Measured::new(place(501.57) + 0.1 * rng.gaussian(), 0.1);
        let found = scale.at(seen).unwrap().value;
        inside += u32::from((found.value - 501.57).abs() < 1.96 * found.sigma);
    }
    println!(
        "PASSMARK coverage with a grating: {:.1} %",
        f64::from(inside) / 10.0
    );
    assert!((920..=985).contains(&inside), "{inside}");
    // With three marks the unevenness cannot be measured well, so say so.
    let marks: Vec<Mark> = lines[..3]
        .iter()
        .map(|w| mark(place(*w), 0.5, *w))
        .collect();
    let scale = WavelengthScale::new(&marks).unwrap();
    assert!(says(&scale.notes, "fourth"), "{:?}", scale.notes);
}

#[test]
fn a_spread_too_uneven_and_a_misplaced_mark_are_both_noted() {
    let lines = [404.66, 435.83, 546.07, 576.96, 579.07];
    // 1000 lines a millimetre, with the camera turned to face the middle, and a
    // glass prism, which bends light by an amount that goes as 1 / wavelength^2.
    let strong = |w: f64| 2300.0 * ((w / 1000.0).asin() - 0.492f64.asin()).tan();
    let prism = |w: f64| 1600.0 - 2.5e8 / (w * w);
    // On a weaker grating the second mark is put ten pixels off.
    let misplaced = |w: f64| place(w) + if w == 435.83 { 10.0 } else { 0.0 };
    type Place<'a> = &'a dyn Fn(f64) -> f64;
    let cases: [(&str, Place); 3] = [
        ("strong grating", &strong),
        ("prism", &prism),
        ("misplaced", &misplaced),
    ];
    let mut rng = Noise::new(10);
    for (name, place) in cases {
        let mut noted = [0, 0];
        for _ in 0..200 {
            let five = lines.map(|w| mark(place(w) + 0.1 * rng.gaussian(), 0.1, w));
            let four = [five[0], five[1], five[2], five[4]];
            for (count, marks) in noted.iter_mut().zip([&four[..], &five[..]]) {
                let notes = WavelengthScale::new(marks).unwrap().notes;
                *count += u32::from(says(&notes, "spread very unevenly"));
                assert!(!says(&notes, "wrong line"), "{name} {notes:?}");
            }
        }
        assert!(noted.iter().all(|n| *n >= 190), "{name} {noted:?}");
    }
}

#[test]
fn wavelengths_beyond_the_marks_are_flagged() {
    let mut rng = Noise::new(9);
    let (mut inside, mut worst) = (0, 0.0f64);
    for _ in 0..200 {
        let marks =
            [404.66, 435.83, 546.07, 579.07].map(|w| mark(place(w) + 0.1 * rng.gaussian(), 0.1, w));
        let scale = WavelengthScale::new(&marks).unwrap();
        let red = scale.at(Measured::new(place(656.28), 0.1)).unwrap();
        assert!(red.beyond_marks);
        let miss = (red.value.value - 656.28).abs();
        inside += u32::from(miss < 1.96 * red.value.sigma);
        worst = worst.max(miss);
    }
    println!("PASSMARK 656.28 nm from mercury marks: {inside} of 200 inside, worst {worst:.2} nm");
    assert!(inside >= 190, "{inside}");
    // This curve turns back at 458, where it would give a wavelength twice.
    let truth = |x: f64| 400.0 + 1.1 * x - 0.0012 * x * x;
    let marks = [5.0, 60.0, 110.0, 230.0].map(|x| mark(x, 0.2, truth(x)));
    let scale = WavelengthScale::new(&marks).unwrap();
    assert!(scale.at(Measured::new(440.0, 0.2)).unwrap().beyond_marks);
    assert_eq!(scale.at(Measured::new(480.0, 0.2)), None);
    let marks = [5.0, 60.0, 110.0, 170.0, 230.0].map(|x| mark(x, 0.2, truth(x)));
    let scale = WavelengthScale::new(&marks).unwrap();
    assert_eq!(scale.at(Measured::new(480.0, 0.2)), None);
}

#[test]
fn lamp_lines_are_those_of_the_handbook() {
    // Read off the NIST tables, in tenths of a nanometre, with the strengths.
    let handbook: [(&str, &[(f64, f64)]); 28] = [
        ("Hydrogen", &[(4101.74, 15.0)]),
        ("Hydrogen", &[(4340.462, 30.0)]),
        (
            "Hydrogen",
            &[(4861.2786, 30.0), (4861.2870, 10.0), (4861.3615, 60.0)],
        ),
        (
            "Hydrogen",
            &[(6562.7110, 90.0), (6562.7248, 30.0), (6562.8518, 180.0)],
        ),
        ("Helium", &[(4471.479, 200.0), (4471.68, 25.0)]),
        ("Helium", &[(4713.146, 30.0), (4713.38, 4.0)]),
        ("Helium", &[(4921.931, 20.0)]),
        ("Helium", &[(5015.678, 100.0)]),
        (
            "Helium",
            &[(5875.6148, 500.0), (5875.6404, 250.0), (5875.9663, 120.0)],
        ),
        ("Helium", &[(6678.1517, 200.0)]),
        (
            "Helium",
            &[(7065.1771, 100.0), (7065.2153, 60.0), (7065.7086, 20.0)],
        ),
        ("Neon", &[(5400.5618, 200.0)]),
        ("Neon", &[(5852.4879, 200.0)]),
        ("Neon", &[(6143.0626, 100.0)]),
        ("Neon", &[(6402.248, 200.0)]),
        ("Neon", &[(6506.5281, 150.0)]),
        ("Neon", &[(7032.4131, 800.0)]),
        ("Sodium", &[(5889.950, 1000.0)]),
        ("Sodium", &[(5895.924, 500.0)]),
        ("Cadmium", &[(4678.149, 100.0)]),
        ("Cadmium", &[(4799.912, 150.0)]),
        ("Cadmium", &[(5085.822, 500.0)]),
        ("Cadmium", &[(6438.470, 1000.0)]),
        ("Mercury", &[(4046.563, 400.0)]),
        ("Mercury", &[(4358.328, 1000.0)]),
        ("Mercury", &[(5460.735, 500.0)]),
        ("Mercury", &[(5769.598, 50.0)]),
        ("Mercury", &[(5790.663, 60.0)]),
    ];
    assert_eq!(LAMP_LINES.len(), handbook.len());
    for (line, (element, parts)) in LAMP_LINES.iter().zip(handbook) {
        let strength: f64 = parts.iter().map(|p| p.1).sum();
        let mean = parts.iter().map(|p| p.0 * p.1).sum::<f64>() / strength / 10.0;
        assert_eq!(line.element, element);
        assert!((line.wavelength - mean).abs() < 0.00501, "{line:?} {mean}");
    }
}

/// Marks at these wavelengths, each off by as much as is said of it.
fn marked(
    rng: &mut Noise,
    place: impl Fn(f64) -> f64,
    lines: &[f64],
    sigma: f64,
) -> Vec<KnownLine> {
    let line = |w: &f64| KnownLine {
        place: Measured::new(place(*w) + sigma * rng.gaussian(), sigma),
        wavelength: Measured::new(*w, 0.0),
    };
    lines.iter().map(line).collect()
}

/// Percent of the 95 % intervals that hold the wavelength of a line between the marks.
fn held(
    seed: u64,
    place: impl Fn(f64) -> f64 + Copy,
    lines: &[f64],
    may_bend: bool,
    (sigma, of_peak): (f64, f64),
) -> f64 {
    let mut rng = Noise::new(seed);
    let mut inside = 0;
    for turn in 0..4000 {
        let marks = marked(&mut rng, place, lines, sigma);
        let scale = WavelengthScale::through(&marks, may_bend).unwrap();
        // All over the scale, as the middle is the easiest.
        let truth = lines[0] + (lines[lines.len() - 1] - lines[0]) * f64::from(turn % 40) / 40.0;
        let seen = Measured::new(place(truth) + of_peak * rng.gaussian(), of_peak);
        let found = scale.at(seen).unwrap().value;
        inside += u32::from((found.value - truth).abs() <= 1.96 * found.sigma);
    }
    f64::from(inside) / 40.0
}

#[test]
fn the_error_bars_hold_the_wavelength_95_times_in_100() {
    let even = |w: f64| 1.7 * w - 600.0;
    // Falling along the line, as half of all pictures are.
    let mirrored = |w: f64| 1500.0 - 1.7 * w;
    let mercury = [404.66, 435.83, 546.07, 579.07];
    let six = [404.66, 435.83, 486.13, 546.07, 587.57, 656.28];
    // A fitted peak and a hand, for the marks and for the line that is read.
    for errors in [(0.05, 0.05), (1.0, 0.05), (1.0, 1.0)] {
        let cases = [
            ("2 lines", held(21, even, &[435.83, 656.28], false, errors)),
            ("3 lines", held(22, even, &six[3..], false, errors)),
            ("4 lines", held(23, mirrored, &mercury, false, errors)),
            ("6 lines", held(24, even, &six, false, errors)),
            ("6 lines, bent", held(26, place, &six, true, errors)),
            ("4 lines, bent", held(25, place, &mercury, true, errors)),
        ];
        for (name, held) in cases {
            println!("PASSMARK {name}, off by {errors:?} px: {held:.1} % held");
            assert!((93.0..=98.0).contains(&held), "{name} {errors:?}: {held}");
        }
    }
}

/// A hand can be worse than is said of it. The misfit shows that if there are lines to spare.
#[test]
fn marks_three_times_further_off_than_said_widen_the_error_bars() {
    let mut rng = Noise::new(41);
    let lines = [404.66, 435.83, 486.13, 546.07, 587.57, 656.28];
    let mut inside = 0;
    for turn in 0..4000 {
        let mut marks = marked(&mut rng, |w| 1.7 * w - 600.0, &lines, 3.0);
        for mark in &mut marks {
            mark.place.sigma = 1.0;
        }
        let scale = WavelengthScale::through(&marks, false).unwrap();
        let truth = 410.0 + 6.0 * f64::from(turn % 40);
        let found = scale.at(Measured::new(1.7 * truth - 600.0, 0.05)).unwrap();
        inside += u32::from((found.value.value - truth).abs() <= 1.96 * found.value.sigma);
    }
    println!("PASSMARK marks worse than said: {inside} of 4000 held");
    assert!(inside >= 3720, "{inside}");
}

#[test]
fn a_scale_is_bent_only_if_asked_and_if_lines_can_tell() {
    let mut rng = Noise::new(31);
    let four = marked(&mut rng, place, &[404.66, 435.83, 546.07, 579.07], 0.05);
    let straight = WavelengthScale::through(&four, false).unwrap();
    assert!(!straight.is_bent() && straight.bend().is_none());
    assert!(says(&straight.notes, "do not agree"));
    let bent = WavelengthScale::through(&four, true).unwrap();
    let bend = bent.bend().unwrap();
    assert!(bent.is_bent() && bend.value > 1.96 * bend.sigma, "{bend:?}");
    assert!(bent.miss.unwrap() < 0.2 * straight.miss.unwrap());
    let three = WavelengthScale::through(&four[..3], true).unwrap();
    assert!(!three.is_bent());
}

#[test]
fn an_unsure_wavelength_and_marks_side_by_side_are_reckoned_with() {
    let line = |place: f64, wavelength: f64, unsure: f64| KnownLine {
        place: Measured::new(place, 0.5),
        wavelength: Measured::new(wavelength, unsure),
    };
    // At the mark itself: half a pixel of 2 nm each, and 3 nm of doubt.
    let marks = [line(0.0, 400.0, 3.0), line(100.0, 600.0, 0.0)];
    let scale = WavelengthScale::through(&marks, false).unwrap();
    let found = scale.at(Measured::new(0.0, 0.0)).unwrap().value;
    assert!((found.sigma - 1.0f64.hypot(3.0)).abs() < 1e-9, "{found:?}");
    let close = [line(0.0, 400.0, 0.0), line(2.0, 600.0, 0.0)];
    let refused = WavelengthScale::through(&close, false).unwrap_err();
    assert_eq!(refused, ScaleError::TooClose);
    for pair in LAMP_PAIRS {
        let of_lamp = LAMP_LINES.iter().filter(|l| l.element == pair.element);
        let apart = of_lamp.map(|l| (l.wavelength - pair.wavelength.value).abs());
        let near: Vec<f64> = apart.filter(|d| *d < 2.0).collect();
        // Both lie as far off, and no further than is said.
        assert_eq!(near.len(), 2, "{pair:?}");
        assert!(
            near.iter()
                .all(|d| (d - 3.0 * pair.wavelength.sigma).abs() < 1e-9)
        );
    }
}
