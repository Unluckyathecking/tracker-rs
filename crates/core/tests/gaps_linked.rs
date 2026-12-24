//! Whether the uncertainties of estimates in a gap hold when neighbouring places are off
//! together, as followed places often are.

#[allow(dead_code, reason = "not every test needs all of it")]
mod throw;

use throw::{Coverage, analyse, follow_linked, place, project, time};
use tracker_core::analysis::Quantity;
use tracker_core::synth::Noise;

const RUNS: usize = 400;
const MISSING: std::ops::Range<usize> = 28..32;

#[test]
fn intervals_hold_for_places_that_are_off_together() {
    for link in [0.0, 0.45, 0.85] {
        let mut rng = Noise::new(41);
        let mut held = Coverage::default();
        let mut filled = 0;
        for _ in 0..RUNS {
            let mut marks = follow_linked(0..60, 0, link, &mut rng);
            marks.retain(|(frame, _)| !MISSING.contains(frame));
            let mut project = project(marks);
            // Places count from the first point, which has an error of its own.
            project.calibration.origin = None;
            let analysis = analyse(&project);
            let gap = analysis.gaps[0];
            let Ok(found) = analysis.estimate(&project, &project.objects[0], &gap, time) else {
                continue;
            };
            filled += 1;
            for estimate in &found.points {
                let truth = place(time(estimate.frame)) - place(time(0));
                for (quantity, truth) in [(Quantity::X, truth.x), (Quantity::Y, truth.y)] {
                    held.add(analysis.estimated(estimate, quantity).unwrap(), truth);
                }
            }
        }
        assert!(filled > RUNS / 2, "{filled} filled with a link of {link}");
        held.check_followed(&format!("estimates in a gap with a link of {link}"));
    }
}
