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
    let kinds = [("vy", Quantity::Vy), ("ay", Quantity::Ay)];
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

/// Known shortfalls, and not a pass: an interval should hold the truth 92 to 98 % of the
/// time. Until that is mended these must at least get no worse than their floors, about
/// 1 % below what each holds. At 92 % the test asks for its line to be taken out.
/// This one holds 91.9 %, so a small change can carry it over. No other is within 91 to 93 %.
const KNOWN_SHORTFALLS: [(&str, f64); 1] = [("vy mid-clip over 7 points, link 0.45", 0.91)];

/// Wider than needed, which is the safe side: these hold the truth more than 98 % of the
/// time. What is stated also leaves room for links and bends that a track this short can't
/// rule out. They may get no wider than their ceilings, up to half a per cent above what each
/// holds. At 98 % the test asks for its line to be taken out.
const WIDER_THAN_NEEDED: [(&str, f64); 9] = [
    ("vy mid-clip over 31 points, link 0", 0.989),
    ("ay mid-clip over 31 points, link 0", 0.995),
    ("vy at the end over 31 points, link 0", 0.994),
    ("ay at the end over 31 points, link 0", 0.997),
    ("ay mid-clip over 31 points, link 0.2", 0.987),
    ("vy at the end over 31 points, link 0.2", 0.986),
    ("ay at the end over 31 points, link 0.2", 0.995),
    ("ay at the end over 7 points, link 0.45", 0.987),
    ("ay at the end over 31 points, link 0.45", 0.992),
];

#[test]
fn speeds_are_as_certain_as_they_say_but_for_what_is_known() {
    let mut floors = BTreeMap::from(KNOWN_SHORTFALLS);
    let mut ceilings = BTreeMap::from(WIDER_THAN_NEEDED);
    let mut wrong = Vec::new();
    for (name, coverage) in [0.0, 0.2, 0.45].into_iter().flat_map(speeds) {
        let share = coverage.share(&name);
        coverage.width(&name);
        let fits = if let Some(floor) = floors.remove(name.as_str()) {
            println!("KNOWN SHORTFALL: {name} holds {share:.3}, and should hold 0.92 to 0.98");
            (floor..0.92).contains(&share)
        } else if let Some(ceiling) = ceilings.remove(name.as_str()) {
            println!("WIDER THAN NEEDED: {name} holds {share:.3}, and should hold 0.92 to 0.98");
            share > 0.98 && share <= ceiling
        } else {
            (0.92..=0.98).contains(&share)
        };
        if !fits {
            wrong.push(format!("{name}: {share}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(
        floors.is_empty() && ceilings.is_empty(),
        "{floors:?} {ceilings:?}"
    );
}
