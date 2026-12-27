use crate::lamp::{LEVEL, SLANTED, Track, agrees, fringes, lamp, read, says};
use crate::picture::draw;
use tracker_core::geom::Point;
use tracker_core::light::{Channel, Peak, peaks};
use tracker_core::synth::Noise;

#[test]
fn a_peak_between_pixels_is_placed_to_a_fraction_of_one() {
    let mut rng = Noise::new(1);
    let mut worst = 0.0f64;
    for track in [LEVEL, SLANTED] {
        for tenth in 0..10 {
            let truth = 40.0 + f64::from(tenth) / 10.0;
            let lines = [(truth, 150.0, 2.0)];
            let image = lamp((110, 60), track, &lines, 0.0, &mut rng);
            let found = peaks(&read(&image, track, 90.0, 6.0), Channel::Overall);
            assert_eq!(found.peaks.len(), 1, "{found:?}");
            let peak = found.peaks[0];
            worst = worst.max((peak.distance.value - truth).abs());
            assert!((peak.height.value - 150.0).abs() < 20.0, "{peak:?}");
            assert!(
                (peak.width.value / (2.355 * 2.0) - 1.0).abs() < 0.15,
                "{peak:?}"
            );
        }
    }
    println!("PASSMARK worst place of a peak without noise: {worst:.4} px");
    assert!(worst < 0.03, "{worst}");
}

#[test]
fn stated_95_percent_intervals_hold_the_place_of_a_peak() {
    let mut rng = Noise::new(2);
    for (name, track, width) in [
        ("level, 1 px wide", LEVEL, 1.0),
        (
            "level between rows, 1 px wide",
            Track {
                from: Point::new(0.9, 12.0),
                ..LEVEL
            },
            1.0,
        ),
        ("slanted, 1 px wide", SLANTED, 1.0),
        ("slanted, 8 px wide", SLANTED, 8.0),
    ] {
        let (mut inside, mut total) = (0u32, 0u32);
        for _ in 0..400 {
            let truth = 40.0 + rng.uniform();
            let lines = [(truth, 90.0, 2.5)];
            let image = lamp((100, 60), track, &lines, 4.0, &mut rng);
            for peak in peaks(&read(&image, track, 85.0, width), Channel::Overall).peaks {
                // A stray bump elsewhere is another matter.
                if (peak.distance.value - truth).abs() < 3.0 {
                    let miss = (peak.distance.value - truth).abs();
                    inside += u32::from(miss < 1.96 * peak.distance.sigma);
                    total += 1;
                }
            }
        }
        let coverage = f64::from(inside) / f64::from(total);
        println!(
            "PASSMARK coverage of a peak's place, {name}: {:.1} %",
            100.0 * coverage
        );
        assert!(total >= 396, "{name} {total}");
        assert!((0.90..=0.98).contains(&coverage), "{name} {coverage}");
    }
}

#[test]
fn noise_alone_rarely_makes_a_peak() {
    let mut rng = Noise::new(3);
    let mut count = 0;
    for _ in 0..100 {
        let image = lamp((300, 24), LEVEL, &[], 5.0, &mut rng);
        count += peaks(&read(&image, LEVEL, 299.0, 5.0), Channel::Overall)
            .peaks
            .len();
    }
    println!("PASSMARK peaks found in 100 profiles of pure noise: {count}");
    assert!(count <= 3, "{count}");
}

#[test]
fn overlapping_lines_do_not_pull_each_other() {
    let mut rng = Noise::new(4);
    let lines = [(40.3, 120.0, 2.2), (47.1, 80.0, 2.2)];
    let image = lamp((110, 60), SLANTED, &lines, 2.0, &mut rng);
    let found = peaks(&read(&image, SLANTED, 90.0, 8.0), Channel::Overall);
    assert_eq!(found.peaks.len(), 2, "{found:?}");
    for (peak, (truth, _, _)) in found.peaks.iter().zip(lines) {
        agrees(peak.distance, truth);
        assert!(peak.distance.sigma < 0.1);
    }
}

#[test]
fn an_overexposed_peak_is_placed_by_its_sides_and_flagged() {
    let mut rng = Noise::new(5);
    let lines = [(44.37, 600.0, 3.0)];
    let image = lamp((110, 60), SLANTED, &lines, 1.0, &mut rng);
    let found = peaks(&read(&image, SLANTED, 90.0, 6.0), Channel::Overall);
    assert_eq!(found.peaks.len(), 1, "{found:?}");
    assert!(found.peaks[0].clipped && says(&found.notes, "overexposed"));
    agrees(found.peaks[0].distance, 44.37);
}

#[test]
fn a_peak_cut_by_the_end_of_the_line_is_not_measured() {
    let mut rng = Noise::new(6);
    let image = lamp((110, 60), LEVEL, &[(60.2, 120.0, 3.0)], 1.0, &mut rng);
    let found = peaks(&read(&image, LEVEL, 60.0, 6.0), Channel::Overall);
    assert!(found.peaks.is_empty(), "{found:?}");
    assert!(says(&found.notes, "may start or end"));
}

#[test]
fn a_violet_line_stands_out_in_blue() {
    // Pure blue at 60 % strength adds 0.6 x 25 to the stored brightness.
    let image = draw(80, 24, |x, _| {
        let t = 0.6 * (-0.5 * ((x - 40.0) / 3.0).powi(2)).exp();
        [16.0 + 25.0 * t, 128.0 + 112.0 * t, 128.0 - 18.0 * t]
    });
    let profile = read(&image, LEVEL, 79.0, 6.0);
    let height = |channel| peaks(&profile, channel).peaks[0].height.value;
    assert!((height(Channel::Blue) - 153.0).abs() < 4.0);
    assert!((height(Channel::Overall) - 0.114 * 153.0).abs() < 2.0);
}

#[test]
fn fringes_too_close_together_are_noted() {
    let mut rng = Noise::new(7);
    for apart in [4.3, 6.0, 8.5, 10.0, 12.0, 14.0, 16.0, 18.0] {
        let image = fringes(400, 5.0, apart, 3.0, &mut rng);
        let found = peaks(&read(&image, LEVEL, 399.0, 5.0), Channel::Overall);
        let resolved = found.peaks.len() as f64 > 0.9 * 390.0 / apart;
        assert!(resolved || apart < 18.0, "{apart} {found:?}");
        assert!(
            resolved || says(&found.notes, "at least 18 pixels"),
            "{apart} {found:?}"
        );
    }
    let mut false_alarms = 0;
    for _ in 0..100 {
        let image = lamp((300, 24), LEVEL, &[], 5.0, &mut rng);
        let found = peaks(&read(&image, LEVEL, 299.0, 1.0), Channel::Overall);
        false_alarms += u32::from(says(&found.notes, "too close"));
    }
    assert!(false_alarms <= 2, "{false_alarms}");
}

#[test]
fn a_line_on_a_glow_is_found_or_noted() {
    let mut rng = Noise::new(8);
    let (mut found, mut silent, mut inside) = (0u32, 0u32, 0u32);
    for _ in 0..100 {
        let truth = 60.0 + 30.0 * rng.uniform();
        let lines = [(75.0, 100.0, 20.0), (truth, 60.0, 2.5)];
        let image = lamp((160, 24), LEVEL, &lines, 2.0, &mut rng);
        let all = peaks(&read(&image, LEVEL, 158.0, 5.0), Channel::Overall);
        let hit = |p: &&Peak| (p.distance.value - truth).abs() < 1.0;
        match all.peaks.iter().find(hit) {
            Some(p) => {
                found += 1;
                inside += u32::from((p.distance.value - truth).abs() < 1.96 * p.distance.sigma);
            }
            None => silent += u32::from(!says(&all.notes, "not measured")),
        }
    }
    println!("PASSMARK a line on a glow: {found} of 100 found, {inside} within the error bar");
    assert!(
        found >= 90 && silent == 0,
        "{found} found, {silent} silently lost"
    );
    assert!(
        f64::from(inside) > 0.88 * f64::from(found),
        "{inside} of {found}"
    );
}

#[test]
fn many_fringes_are_placed_quickly() {
    let mut rng = Noise::new(9);
    let apart = 20.13;
    let image = fringes(1920, 10.0, apart, 3.0, &mut rng);
    let profile = read(&image, LEVEL, 1919.0, 5.0);
    // The fastest of a few, as other tests may keep the computer busy for a while.
    let time = || {
        let clock = std::time::Instant::now();
        let found = peaks(&profile, Channel::Overall);
        (clock.elapsed(), found)
    };
    let tries = [time(), time(), time()];
    let (taken, found) = tries.into_iter().min_by_key(|(taken, _)| *taken).unwrap();
    let count = found.peaks.len();
    let miss = |p: &Peak| {
        let place = (p.distance.value - 10.0) / apart;
        apart * (place - place.round()).abs()
    };
    let worst = found.peaks.iter().map(miss).fold(0.0, f64::max);
    let inside = |p: &&Peak| miss(p) < 1.96 * p.distance.sigma;
    let inside = found.peaks.iter().filter(inside).count();
    println!("PASSMARK {count} fringes take {taken:?}, worst place {worst:.3} px, {inside} inside");
    assert_eq!(count, 95);
    assert!(inside >= 86, "{inside}");
    assert!(worst < 0.3, "{worst}");
    assert!(taken.as_secs_f64() < 2.0, "{taken:?}");
}
