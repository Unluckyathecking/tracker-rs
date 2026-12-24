//! Which doubts a fit to marks made by hand comes with.

use tracker_core::fit::{Doubt, Model};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const CLICK: f64 = 0.5;

struct Film {
    count: usize,
    rate: f64,
    seed: u64,
    /// Pixels at a time.
    place: fn(f64) -> f64,
    /// Which marks to treat as followed from a click.
    is_tracked: fn(usize) -> bool,
}

fn ball(t: f64) -> f64 {
    400.0 - 600.0 * t + 1000.0 * t * t
}

/// Slows by 15 of its 200 pixels a second in a second and a half.
fn cart(t: f64) -> f64 {
    80.0 + 200.0 * t - 5.0 * t * t
}

/// Marks by hand on a thrown ball.
fn thrown(count: usize) -> Film {
    Film {
        count,
        rate: 30.0,
        seed: 8,
        place: ball,
        is_tracked: |_| false,
    }
}

/// Marks by hand on a cart, spread over a second and a half.
fn slowing(count: usize, seed: u64) -> Film {
    Film {
        count,
        rate: count as f64 / 1.5,
        seed,
        place: cart,
        is_tracked: |_| false,
    }
}

impl Film {
    fn project(&self) -> Project {
        let clip = Clip {
            name: "a.mp4".into(),
            width: 640,
            height: 480,
            frames: 100,
            rate: self.rate,
        };
        let mut project = Project::new(clip);
        project.objects.push(TrackedObject::new("Ball"));
        let mut rng = Noise::new(self.seed);
        for frame in 0..self.count {
            let t = frame as f64 / self.rate;
            let error = Point::new(rng.gaussian(), rng.gaussian()) * CLICK;
            let place = Point::new(80.0, (self.place)(t)) + error;
            let by_hand = Mark::by_hand(t, place, 14.0);
            let mark = if (self.is_tracked)(frame) {
                Mark {
                    cov: Cov2::round(CLICK),
                    run: Some(0),
                    ..by_hand
                }
            } else {
                by_hand
            };
            project.put(0, frame, mark);
        }
        project
    }

    fn doubts(&self, model: Model) -> Vec<Doubt> {
        self.doubts_between(model, None)
    }

    fn doubts_between(&self, model: Model, between: Option<(f64, f64)>) -> Vec<Doubt> {
        let project = self.project();
        let choice = FitChoice {
            axis: Axis::Y,
            model,
            between,
        };
        let analysis = project.analyse(&project.objects[0]).unwrap();
        analysis.fit(choice).unwrap().doubts
    }
}

#[test]
fn few_marks_by_hand_raise_no_doubt() {
    for count in [6, 10, 15, 25] {
        let found = thrown(count).doubts(Model::Parabola);
        assert_eq!(found, [], "{count} marks");
    }
}

#[test]
fn the_same_points_raise_one_if_any_was_tracked() {
    for count in [6, 10, 15, 25] {
        let kinds: [fn(usize) -> bool; 3] = [|_| true, |frame| frame >= 3, |frame| frame == 2];
        for is_tracked in kinds {
            let film = Film {
                is_tracked,
                ..thrown(count)
            };
            let found = film.doubts(Model::Parabola);
            assert_eq!(found, [Doubt::TooShort], "{count} marks");
        }
    }
}

/// Only the points in the fit count.
#[test]
fn a_part_with_only_marks_by_hand_raises_no_doubt() {
    let film = Film {
        is_tracked: |frame| frame >= 12,
        ..thrown(24)
    };
    let until = |frame: f64| Some((0.0, (frame + 0.5) / 30.0));
    assert_eq!(film.doubts_between(Model::Parabola, until(11.0)), []);
    let mixed = film.doubts_between(Model::Parabola, until(12.0));
    assert_eq!(mixed, [Doubt::TooShort]);
}

#[test]
fn marks_by_hand_still_show_that_the_curve_is_wrong() {
    assert_eq!(thrown(25).doubts(Model::Line), [Doubt::Misses]);
}

/// Far too close to the line for [`Doubt::Misses`], but its first speed is 4 % out.
#[test]
fn marks_by_hand_show_a_curve_that_is_nearly_right() {
    for seed in 0..40 {
        let found = slowing(40, seed).doubts(Model::Line);
        assert_eq!(found, [Doubt::Linked], "{seed}");
    }
}

#[test]
fn the_right_curve_through_marks_by_hand_is_seldom_doubted() {
    const TRIALS: u64 = 500;
    for (count, most) in [(28, 7.0), (40, 5.0), (60, 3.0)] {
        let is_doubted = |seed: &u64| !slowing(count, *seed).doubts(Model::Parabola).is_empty();
        let doubted = (0..TRIALS).filter(is_doubted).count() as f64;
        let share = 100.0 * doubted / TRIALS as f64;
        println!("PASSMARK {count} marks by hand, right curve: {share:.1} % doubted");
        assert!(share <= most, "{count} marks: {share}");
    }
}
