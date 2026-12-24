//! Curves through places of which each was clicked by itself.

mod throw;

use throw::{Coverage, G, HEIGHT, analyse, follow_linked, project, time};
use tracker_core::project::{FitChoice, Project};
use tracker_core::synth::Noise;

/// Followed for four frames, then clicked in each of the next `alone`, as nothing more was
/// found, then followed for four frames again.
fn clicked_again_and_again(alone: usize, rng: &mut Noise) -> Project {
    let mut marks = follow_linked(0..4, 0, 0.0, rng);
    for frame in 4..4 + alone {
        marks.extend(follow_linked(frame..frame + 1, frame as u32, 0.0, rng));
    }
    let last = 4 + alone;
    marks.extend(follow_linked(last..last + 4, last as u32, 0.0, rng));
    project(marks)
}

/// The part from the last place of the first run to frame `to`.
fn part(to: usize) -> FitChoice {
    FitChoice {
        between: Some((time(3), time(to))),
        ..HEIGHT
    }
}

#[test]
fn four_places_of_separate_clicks_are_enough_for_a_parabola() {
    let analysis = analyse(&clicked_again_and_again(3, &mut Noise::new(31)));
    let (fit, notes) = analysis.fit_with_notes(part(6)).unwrap();
    assert_eq!(fit.offsets, [None]);
    assert_eq!(notes, [""; 0]);
    assert_eq!(analysis.left_over(part(6), &fit).len(), 4);
    // Three are not, however they were placed.
    assert!(analysis.fit(part(5)).is_err());
}

#[test]
fn g_is_right_from_places_of_separate_clicks() {
    let mut rng = Noise::new(32);
    let mut held = Coverage::default();
    for _ in 0..1500 {
        // Both runs have one place in this part.
        let analysis = analyse(&clicked_again_and_again(8, &mut rng));
        let fit = analysis.fit(part(12)).unwrap();
        assert_eq!(analysis.left_over(part(12), &fit).len(), 10);
        held.add(fit.parameters[2], -G);
    }
    held.check("g from ten clicks, two of them followed");
}
