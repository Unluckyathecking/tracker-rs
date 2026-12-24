//! How often the speeds and accelerations in the table are as certain as they say.

mod throw;

use std::collections::BTreeMap;
use throw::{Coverage, G, analyse, follow_linked, project, time};
use tracker_core::analysis::Quantity;
use tracker_core::synth::Noise;

const CLIPS: usize = 6000;
const FRAMES: usize = 40;

/// The usual smoothing, and the most there is.
const WINDOWS: [usize; 2] = [7, 31];

/// Speed and acceleration in the middle and at the end of a clip followed from one click,
/// for each smoothing. `link` is between the errors of neighbouring frames.
fn speeds(link: f64) -> Vec<(String, Coverage)> {
    let places = [("mid-clip", FRAMES / 2), ("at the end", FRAMES - 1)];
    let kinds = [("speed", Quantity::Vy), ("acceleration", Quantity::Ay)];
    let mut rng = Noise::new(41);
    let mut held: Vec<(String, Coverage)> = Vec::new();
    for _ in 0..CLIPS {
        let mut project = project(follow_linked(0..FRAMES, 0, link, &mut rng));
        let mut found = Vec::new();
        for window in WINDOWS {
            project.window = window;
            let analysis = analyse(&project);
            for (place, frame) in places {
                let truth = [1275.0 - G * time(frame), -G];
                for ((kind, quantity), truth) in kinds.into_iter().zip(truth) {
                    let value = analysis.value(&analysis.rows[frame], quantity).unwrap();
                    let name = format!("{kind} {place} over {window} points, link {link}");
                    found.push((name, value, truth));
                }
            }
        }
        held.resize_with(found.len(), Default::default);
        for ((label, coverage), (name, value, truth)) in held.iter_mut().zip(found) {
            *label = name;
            coverage.add(value, truth);
        }
    }
    held
}

#[test]
fn speeds_are_as_certain_as_they_say_when_errors_are_separate() {
    for (name, coverage) in speeds(0.0) {
        coverage.check(&name);
    }
}

/// Known shortfalls, and not a pass: an interval should hold the truth 92 to 98 % of the
/// time. Until that is mended these must at least get no worse than their floors, about
/// 1 % below what each holds. At 92 % the test asks for its line to be taken out.
const KNOWN_SHORTFALLS: [(&str, f64); 16] = [
    ("speed mid-clip over 7 points, link 0.2", 0.875),
    ("acceleration mid-clip over 7 points, link 0.2", 0.895),
    ("speed at the end over 7 points, link 0.2", 0.885),
    ("acceleration at the end over 7 points, link 0.2", 0.885),
    ("speed mid-clip over 31 points, link 0.2", 0.84),
    ("acceleration mid-clip over 31 points, link 0.2", 0.855),
    ("speed at the end over 31 points, link 0.2", 0.86),
    ("acceleration at the end over 31 points, link 0.2", 0.86),
    ("speed mid-clip over 7 points, link 0.45", 0.73),
    ("acceleration mid-clip over 7 points, link 0.45", 0.815),
    ("speed at the end over 7 points, link 0.45", 0.80),
    ("acceleration at the end over 7 points, link 0.45", 0.81),
    ("speed mid-clip over 31 points, link 0.45", 0.62),
    ("acceleration mid-clip over 31 points, link 0.45", 0.655),
    ("speed at the end over 31 points, link 0.45", 0.655),
    ("acceleration at the end over 31 points, link 0.45", 0.665),
];

#[test]
fn linked_errors_make_speeds_less_certain_than_they_say_by_no_more_than_is_known() {
    let mut floors = BTreeMap::from(KNOWN_SHORTFALLS);
    for (name, coverage) in [0.2, 0.45].into_iter().flat_map(speeds) {
        let share = coverage.share(&name);
        if let Some(floor) = floors.remove(name.as_str()) {
            println!("KNOWN SHORTFALL: {name} holds {share:.3}, and should hold 0.92 to 0.98");
            assert!((floor..0.92).contains(&share), "{name}: {share}");
        } else {
            assert!((0.92..=0.98).contains(&share), "{name}: {share}");
        }
    }
    assert!(floors.is_empty(), "{floors:?}");
}
