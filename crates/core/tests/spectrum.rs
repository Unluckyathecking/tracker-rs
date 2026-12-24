//! Frequencies of made-up motions whose sines are known.

use std::f64::consts::TAU;
use tracker_core::fit::Datum;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::{Sample, differentiate};
use tracker_core::spectrum::{MIN_POINTS, Peak, Spectrum, SpectrumError, spectrum};
use tracker_core::synth::Noise;

fn data(times: &[f64], sigma: f64, value: impl FnMut(f64) -> f64) -> Vec<Datum> {
    let values = times.iter().copied().map(value);
    times
        .iter()
        .zip(values)
        .map(|(time, value)| Datum {
            time: *time,
            value,
            sigma,
        })
        .collect()
}

fn even(frames: u32, rate: f64) -> Vec<f64> {
    (0..frames).map(|i| f64::from(i) / rate).collect()
}

/// Frames that come up to a quarter of a frame early or late, with some missing.
fn wandering(frames: u32, rate: f64, rng: &mut Noise) -> Vec<f64> {
    (0..frames)
        .filter(|i| !(frames / 3..frames / 3 + 4).contains(i))
        .map(|i| (f64::from(i) + 0.5 * rng.uniform() - 0.25) / rate)
        .collect()
}

fn near(found: Measured, truth: f64, tolerance: f64) {
    assert!(
        (found.value - truth).abs() < tolerance,
        "{found:?} is not {truth}"
    );
}

/// Within 3.5 stated uncertainties, which chance alone breaks once in 2000.
fn agrees(found: Measured, truth: f64) {
    assert!(found.sigma > 0.0);
    near(found, truth, 3.5 * found.sigma);
}

fn says(found: &Spectrum, words: &str) -> bool {
    found.notes.iter().any(|note| note.contains(words))
}

#[test]
fn a_sine_on_a_slope_between_steps_of_the_search_is_exact() {
    let mut rng = Noise::new(1);
    let times: Vec<f64> = wandering(100, 30.0, &mut rng)
        .iter()
        .map(|t| t + 12.0)
        .collect();
    let start = times[0];
    let found = spectrum(&data(&times, 0.01, |time| {
        let t = time - start;
        5.0 - 0.8 * t + 0.25 * (TAU * 2.3717 * t + 1.1).sin()
    }))
    .unwrap();
    assert_eq!(found.peaks.len(), 1, "{:?}", found.peaks);
    let peak = &found.peaks[0];
    near(peak.frequency, 2.3717, 1e-7);
    near(peak.amplitude, 0.25, 1e-7);
    near(peak.phase, 1.1, 1e-6);
    assert!(peak.decay.is_none() && found.start == start);
    let tallest = found
        .curve
        .iter()
        .max_by(|a, b| a.amplitude.total_cmp(&b.amplitude))
        .unwrap();
    assert!((tallest.frequency - 2.3717).abs() < 0.05);
    assert!((tallest.amplitude - 0.25).abs() < 0.01);
}

#[test]
fn error_bars_match_the_published_formula() {
    // Montgomery and O'Donoghue 1999: for N even points over T with noise s,
    // sigma(f) = sqrt(6 / N) s / (pi T A) and sigma(A) = sqrt(2 / N) s.
    let (n, rate, amplitude, noise) = (600u32, 60.0, 1.0, 0.2);
    let mut rng = Noise::new(3);
    let found = spectrum(&data(&even(n, rate), noise, |t| {
        amplitude * (TAU * 3.21 * t).sin() + noise * rng.gaussian()
    }))
    .unwrap();
    let length = f64::from(n) / rate;
    let expected_f =
        (6.0 / f64::from(n)).sqrt() * noise / (std::f64::consts::PI * length * amplitude);
    let expected_a = (2.0 / f64::from(n)).sqrt() * noise;
    let peak = &found.peaks[0];
    assert!((peak.frequency.sigma / expected_f - 1.0).abs() < 0.1);
    assert!((peak.amplitude.sigma / expected_a - 1.0).abs() < 0.1);
}

#[test]
fn stated_95_percent_intervals_hold_the_truth() {
    let mut rng = Noise::new(5);
    let (mut inside, mut total) = ([0u32; 3], 0u32);
    for _ in 0..500 {
        let truth = [1.0 + 4.0 * rng.uniform(), 0.5, 1.0 + 4.0 * rng.uniform()];
        let times = wandering(60, 30.0, &mut rng);
        // The stated sigma is wrong by a factor of two on purpose.
        let clip = data(&times, 0.05, |t| {
            let angle = TAU * truth[0] * (t - times[0]) + truth[2];
            0.3 * t + truth[1] * angle.sin() + 0.1 * rng.gaussian()
        });
        let found = spectrum(&clip).unwrap();
        let peak = &found.peaks[0];
        for (k, m) in [peak.frequency, peak.amplitude, peak.phase]
            .iter()
            .enumerate()
        {
            inside[k] += u32::from((m.value - truth[k]).abs() < 1.96 * m.sigma);
        }
        total += 1;
    }
    for (k, name) in ["frequency", "amplitude", "phase"].iter().enumerate() {
        let coverage = f64::from(inside[k]) / f64::from(total);
        println!("PASSMARK coverage of {name}: {:.1} %", 100.0 * coverage);
        assert!((0.92..=0.98).contains(&coverage), "{name} {coverage}");
    }
}

#[test]
fn noise_alone_rarely_makes_a_peak() {
    let mut rng = Noise::new(8);
    let clips = 1000;
    let fooled = (0..clips)
        .filter(|_| {
            let clip = data(&even(60, 30.0), 1.0, |_| rng.gaussian());
            !spectrum(&clip).unwrap().peaks.is_empty()
        })
        .count();
    println!("PASSMARK peaks found in pure noise: {fooled} of {clips} clips");
    // One in a hundred is the stated rate.
    assert!(fooled <= 20, "{fooled}");
}

#[test]
fn two_close_frequencies_are_told_apart_when_the_clip_allows() {
    let mut rng = Noise::new(13);
    let times = even(120, 30.0);
    let length = times[119];
    let mut pair = |gap: f64| {
        let second = 3.0 + gap / length;
        let clip = data(&times, 0.02, |t| {
            (TAU * 3.0 * t).sin() + 0.7 * (TAU * second * t + 2.0).sin() + 0.02 * rng.gaussian()
        });
        (second, spectrum(&clip).unwrap())
    };
    let (second, found) = pair(1.4);
    assert_eq!(found.peaks.len(), 2, "{:?}", found.peaks);
    agrees(found.peaks[0].frequency, 3.0);
    agrees(found.peaks[0].amplitude, 1.0);
    agrees(found.peaks[1].frequency, second);
    agrees(found.peaks[1].amplitude, 0.7);
    // Closer than one cycle in the clip: say so.
    let (_, found) = pair(0.6);
    let warned = says(&found, "not one steady oscillation") || says(&found, "changes in size");
    assert!(warned, "{:?} {:?}", found.peaks, found.notes);
}

#[test]
fn a_short_clip_is_honest_about_a_slow_swing() {
    let mut rng = Noise::new(21);
    let (mut inside, mut plain) = ([0u32; 2], 0u32);
    let clips = 300;
    for draw in 0..clips {
        // 1.3 cycles on a slope. Taking the slope out first would spoil this.
        let clip = data(&even(40, 30.0), 0.01, |t| {
            2.0 + 0.5 * t + (TAU * t + 0.4).sin() + 0.01 * rng.gaussian()
        });
        let found = spectrum(&clip).unwrap();
        assert!(says(&found, "Only 1.3 cycles"));
        assert!((found.limits.finest - 30.0 / 39.0).abs() < 1e-9);
        let peak = &found.peaks[0];
        for (k, m) in [peak.frequency, peak.amplitude].iter().enumerate() {
            inside[k] += u32::from((m.value - 1.0).abs() < 1.96 * m.sigma);
        }
        if draw == 0 {
            assert_eq!(found.peaks.len(), 1, "{:?}", found.peaks);
            agrees(peak.frequency, 1.0);
            agrees(peak.amplitude, 1.0);
        }
        // One wave, with no drift or fading that is not there.
        plain += u32::from(found.peaks.len() == 1 && found.notes.len() == 4);
    }
    for (k, name) in ["frequency", "amplitude"].iter().enumerate() {
        let coverage = f64::from(inside[k]) / f64::from(clips);
        println!(
            "PASSMARK coverage of {name} over 1.3 cycles: {:.1} %",
            100.0 * coverage
        );
        assert!((0.91..=0.98).contains(&coverage), "{name} {coverage}");
    }
    assert!(plain * 100 >= clips * 97, "{plain} of {clips}");
}

#[test]
fn a_dying_swing_is_one_frequency_not_several() {
    let mut rng = Noise::new(34);
    let clip = data(&even(300, 30.0), 0.005, |t| {
        (-0.3 * t).exp() * (TAU * 0.81 * t + 0.7).sin() + 0.005 * rng.gaussian()
    });
    let found = spectrum(&clip).unwrap();
    assert_eq!(found.peaks.len(), 1, "{:?}", found.peaks);
    let peak = &found.peaks[0];
    agrees(peak.frequency, 0.81);
    agrees(peak.amplitude, 1.0);
    agrees(peak.phase, 0.7);
    agrees(peak.decay.unwrap(), 0.3);
    assert!(says(&found, "changes in size"));
}

#[test]
fn a_swing_that_is_not_steady_is_one_frequency_with_a_warning() {
    let friction = |t: f64| (1.0 - 0.08 * t) * (TAU * 0.81 * t).sin();
    // Passes through 0.82 Hz half way.
    let sliding = |t: f64| (TAU * (0.8 * t + 0.002 * t * t)).sin();
    let both = |t: f64| (-0.1 * t).exp() * sliding(t);
    type Motion<'a> = &'a dyn Fn(f64) -> f64;
    let motions: [(&str, Motion, f64); 3] = [
        ("friction", &friction, 0.81),
        ("sliding", &sliding, 0.82),
        ("sliding and dying", &both, 0.82),
    ];
    for (name, motion, frequency) in motions {
        for seed in 0..5 {
            let mut rng = Noise::new(1000 + seed);
            let clip = data(&even(300, 30.0), 0.005, |t| {
                motion(t) + 0.005 * rng.gaussian()
            });
            let found = spectrum(&clip).unwrap();
            assert_eq!(found.peaks.len(), 1, "{name} {:?}", found.peaks);
            // Within a twentieth of a cycle over the clip.
            near(found.peaks[0].frequency, frequency, 0.005);
            assert!(says(&found, "motion near 0.8"), "{name} {:?}", found.notes);
            assert!(says(&found, "not one steady"), "{name} {:?}", found.notes);
            assert!(!says(&found, "positions"), "{name} {:?}", found.notes);
        }
    }
}

#[test]
fn a_weak_frequency_is_found_beside_a_swing_with_friction() {
    let mut rng = Noise::new(55);
    let clip = data(&even(300, 30.0), 0.005, |t| {
        let swing = (1.0 - 0.08 * t) * (TAU * 0.81 * t).sin();
        swing + 0.03 * (TAU * 5.3 * t).sin() + 0.005 * rng.gaussian()
    });
    let found = spectrum(&clip).unwrap();
    assert_eq!(found.peaks.len(), 2, "{:?}", found.peaks);
    agrees(found.peaks[1].frequency, 5.3);
    agrees(found.peaks[1].amplitude, 0.03);
}

#[test]
fn a_clip_that_is_not_all_swing_says_that_no_frequency_may_be_real() {
    // Held for a second and let go, and a trolley that slows down and stops.
    let released = |t: f64| 10.0 * (TAU * 0.8 * (t - 1.0).max(0.0)).cos();
    let trolley = |t: f64| 50.0 * t.min(2.0) - 12.5 * t.min(2.0).powi(2);
    type Motion<'a> = &'a dyn Fn(f64) -> f64;
    let motions: [(&str, Motion); 2] = [("released", &released), ("trolley", &trolley)];
    for (name, motion) in motions {
        for (seed, frames) in [(0, 150), (1, 150), (2, 300), (3, 300)] {
            let mut rng = Noise::new(2000 + seed);
            let clip = data(&even(frames, 30.0), 0.05, |t| {
                motion(t) + 0.05 * rng.gaussian()
            });
            let found = spectrum(&clip).unwrap();
            println!("PASSMARK {name}: {} frequencies", found.peaks.len());
            assert!(
                says(&found, "none of these"),
                "{name} {:?} {:?}",
                found.peaks,
                found.notes
            );
            assert!(
                says(&found, "only the part"),
                "{name} {:?} {:?}",
                found.peaks,
                found.notes
            );
        }
    }
}

#[test]
fn fading_that_goes_unnoticed_is_owned_up_to() {
    let mut rng = Noise::new(77);
    let mut unnoticed = 0;
    for _ in 0..60 {
        // Down by 3 % over the clip, in noise of 5 %.
        let clip = data(&even(300, 30.0), 0.05, |t| {
            (-0.003 * t).exp() * (TAU * 0.81 * t).sin() + 0.05 * rng.gaussian()
        });
        let found = spectrum(&clip).unwrap();
        if found.peaks[0].decay.is_none() {
            unnoticed += 1;
            assert!(says(&found, "average over the clip"), "{:?}", found.notes);
        }
    }
    assert!(unnoticed > 30, "{unnoticed}");
}

#[test]
fn a_fast_tone_lost_in_uneven_frames_is_owned_up_to() {
    let (mut found_it, mut lost) = (0, 0);
    for k in 0..30 {
        let mut rng = Noise::new(3000 + k);
        let truth = 16.0 + 2.0 * k as f64;
        // Each frame up to 3 ms early or late.
        let times: Vec<f64> = even(150, 30.0)
            .iter()
            .map(|t| t + 0.006 * (rng.uniform() - 0.5))
            .collect();
        let clip = data(&times, 0.02, |t| {
            (TAU * truth * t).sin() + 0.02 * rng.gaussian()
        });
        let found = spectrum(&clip).unwrap();
        let near = |f: f64| (f - truth).abs() < 0.1;
        let hit = |p: &Peak| near(p.frequency.value) || p.could_also_be.iter().any(|f| near(*f));
        if found.peaks.iter().any(hit) {
            found_it += 1;
        } else {
            lost += 1;
            assert!(
                says(&found, "may be missed"),
                "{truth} {:?} {:?}",
                found.peaks,
                found.notes
            );
        }
    }
    println!("PASSMARK tones faster than half the frame rate: {found_it} found, {lost} lost");
}

#[test]
fn a_clip_too_long_to_search_fully_says_so() {
    // Two takes twenty minutes apart.
    let times: Vec<f64> = even(100, 30.0)
        .iter()
        .flat_map(|t| [*t, t + 1200.0])
        .collect();
    let found = spectrum(&data(&times, 0.1, |t| (TAU * 1.3 * t).sin())).unwrap();
    assert!(says(&found, "were not looked for"), "{:?}", found.notes);
}

#[test]
fn a_curved_drift_is_not_an_oscillation() {
    let mut rng = Noise::new(55);
    let fall = |t: f64| 3.0 * t - 4.905 * t * t;
    let mut noise = || 0.002 * rng.gaussian();
    let found = spectrum(&data(&even(60, 30.0), 0.002, |t| fall(t) + noise())).unwrap();
    assert!(found.peaks.is_empty(), "{:?}", found.peaks);
    assert!(says(&found, "drift") && says(&found, "No frequency"));
    let found = spectrum(&data(&even(60, 30.0), 0.002, |t| {
        fall(t) + 0.05 * (TAU * 4.3 * t).sin() + noise()
    }))
    .unwrap();
    assert_eq!(found.peaks.len(), 1, "{:?}", found.peaks);
    agrees(found.peaks[0].frequency, 4.3);
}

#[test]
fn a_frequency_too_fast_for_the_camera_is_flagged() {
    let fast = |t: f64| (TAU * 22.0 * t).sin();
    let whole = even(90, 30.0);
    // Neither missing frames nor times rounded to 1 ms make the copy tell-tale.
    let gappy: Vec<f64> = [&whole[..20], &whole[31..]].concat();
    for times in [&whole, &gappy] {
        let rounded: Vec<Datum> = data(times, 0.01, fast)
            .into_iter()
            .map(|d| Datum {
                time: (1000.0 * d.time).round() / 1000.0,
                ..d
            })
            .collect();
        for clip in [data(times, 0.01, fast), rounded] {
            let found = spectrum(&clip).unwrap();
            let peak = &found.peaks[0];
            near(peak.frequency, 8.0, 0.01);
            let hinted = peak.could_also_be.iter().any(|f| (f - 22.0).abs() < 0.05);
            assert!(hinted, "{peak:?}");
            assert!((found.limits.fastest - 15.0).abs() < 0.01);
            assert!(says(&found, "faster than 15.0 Hz"));
        }
    }
}

#[test]
fn uneven_frames_reveal_a_fast_frequency() {
    let mut rng = Noise::new(89);
    let times = wandering(90, 30.0, &mut rng);
    for truth in [22.0, 8.0] {
        let clip = data(&times, 0.05, |t| {
            (TAU * truth * t).sin() + 0.05 * rng.gaussian()
        });
        let found = spectrum(&clip).unwrap();
        assert_eq!(found.peaks.len(), 1, "{:?}", found.peaks);
        agrees(found.peaks[0].frequency, truth);
        assert!(found.peaks[0].could_also_be.is_empty());
    }
}

#[test]
fn smoothed_speeds_carry_a_warning() {
    let mut rng = Noise::new(144);
    let samples: Vec<Sample> = even(150, 30.0)
        .into_iter()
        .map(|time| Sample {
            time,
            position: Point::new((TAU * 1.7 * time).sin() + 0.01 * rng.gaussian(), 0.0),
            cov: Cov2::round(0.01),
        })
        .collect();
    let speeds: Vec<Datum> = differentiate(&samples, 9)
        .iter()
        .map(|s| {
            let speed = s.velocity.unwrap().x;
            Datum {
                time: s.time,
                value: speed.value,
                sigma: speed.sigma,
            }
        })
        .collect();
    let found = spectrum(&speeds).unwrap();
    near(found.peaks[0].frequency, 1.7, 0.01);
    assert!(says(&found, "not random"), "{:?}", found.notes);
}

#[test]
fn poor_input_is_refused_or_noted() {
    let few = data(&even(MIN_POINTS as u32 - 1, 30.0), 0.1, |t| t);
    assert_eq!(spectrum(&few), Err(SpectrumError::TooFewPoints));
    let still = data(&[1.0; 20], 0.1, |t| t);
    assert_eq!(spectrum(&still), Err(SpectrumError::NoTime));
    // Nothing moves, and nothing is said about uncertainty.
    let level = spectrum(&data(&even(30, 30.0), 0.0, |_| 1234.5)).unwrap();
    assert!(level.peaks.is_empty());
    // Out of order, with a gap in the values.
    let mut clip = data(&even(60, 30.0), 0.0, |t| 1e3 + (TAU * 3.3 * t).sin());
    clip[7].value = f64::NAN;
    clip.reverse();
    let found = spectrum(&clip).unwrap();
    assert_eq!(found.peaks.len(), 1);
    near(found.peaks[0].frequency, 3.3, 1e-6);
    assert!(says(&found, "no proper value: 1."));
}

#[test]
fn time_taken() {
    for frames in [300, 3000] {
        let mut rng = Noise::new(233);
        let clip = data(&even(frames, 60.0), 0.1, |t| {
            (TAU * 1.3 * t).sin() + 0.4 * (TAU * 4.7 * t).sin() + 0.1 * rng.gaussian()
        });
        let clock = std::time::Instant::now();
        assert_eq!(spectrum(&clip).unwrap().peaks.len(), 2);
        println!("PASSMARK {frames} points take {:?}", clock.elapsed());
    }
}
