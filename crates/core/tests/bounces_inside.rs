//! Marks with points between their two frames: a bounce in a frame, or in a gap that was filled.

mod bounced;

use bounced::{Flight, G, analyse, clicked, followed, project, times};
use std::f64::consts::PI;
use tracker_core::analysis::{Analysis, Quantity};
use tracker_core::fit::Model;
use tracker_core::geom::{Measured, Point};
use tracker_core::project::{Axis, Bounce, FitChoice, Mark, Project};
use tracker_core::stats::gradient;
use tracker_core::synth::Noise;

const CLIPS: usize = 1000;
const SHARE: f64 = 0.8;
const COUNT: usize = 50;

/// How often 95 % intervals hold, by name.
#[derive(Default)]
struct Held(Vec<(&'static str, usize, usize)>);

impl Held {
    fn add(&mut self, name: &'static str, found: Measured, truth: f64) {
        let is_held = (found.value - truth).abs() < 1.96 * found.sigma;
        let k = self.0.iter().position(|(other, ..)| *other == name);
        let k = k.unwrap_or_else(|| {
            self.0.push((name, 0, 0));
            self.0.len() - 1
        });
        self.0[k].1 += usize::from(is_held);
        self.0[k].2 += 1;
    }

    fn check(&self, of: &str, least: f64) {
        let shares = self
            .0
            .iter()
            .map(|(name, held, all)| (name, *held as f64 / *all as f64));
        let shares: Vec<_> = shares.collect();
        for (name, share) in &shares {
            println!("PASSMARK {of}, {name}: {:.1} %", 100.0 * share);
        }
        for (name, share) in shares {
            assert!(share >= least, "{of}, {name}: {share}");
        }
    }
}

/// Comes down at 4 m/s at this time.
fn falling(hit: f64) -> Flight {
    Flight {
        place: Point::new(0.5, 4.0 * hit - G * hit * hit / 2.0),
        velocity: Point::new(0.4, -4.0 + G * hit),
        gravity: G,
        hits: vec![(hit, Point::new(0.9, -SHARE))],
    }
}

/// The bounce happens at any moment of the mark.
fn within(mark: Bounce, times: &[f64], rng: &mut Noise) -> Flight {
    let (from, to) = (times[mark.before], times[mark.after]);
    falling(from + (to - from) * rng.uniform())
}

fn add(held: &mut Held, analysis: &Analysis, flight: &Flight, times: &[f64], mark: Bounce) {
    let bounce = &analysis.bounces()[0];
    held.add("just before", bounce.before.unwrap().y, -4.0);
    held.add("just after", bounce.after.unwrap().y, 4.0 * SHARE);
    if let Ok(ratio) = bounce.ratio {
        held.add("ratio", ratio, SHARE);
    }
    held.add("time", bounce.time.unwrap(), flight.hits[0].0 - times[0]);
    for frame in [mark.before - 1, mark.before, mark.after, mark.after + 1] {
        let row = analysis.rows.iter().find(|row| row.frame == frame).unwrap();
        let speed = analysis.value(row, Quantity::Vy).unwrap();
        held.add("speeds beside it", speed, flight.at(times[frame]).1.y);
        let change = analysis.value(row, Quantity::Ay).unwrap();
        held.add("accelerations beside it", change, -G);
    }
}

#[test]
fn a_bounce_marked_in_a_frame_can_be_on_either_side_of_it() {
    let mark = Bounce::during(20).unwrap();
    for (rate, link) in [(30.0, 0.0), (60.0, 0.45), (120.0, 0.85)] {
        let mut rng = Noise::new(31);
        let mut held = Held::default();
        for _ in 0..CLIPS {
            let times = times(COUNT, rate, 0.3, &mut rng);
            let flight = within(mark, &times, &mut rng);
            let marks = followed(&flight, &times, 0..COUNT, 0, link, &mut rng);
            let mut project = project(rate, marks);
            project.objects[0].bounces = vec![mark];
            add(&mut held, &analyse(&project), &flight, &times, mark);
        }
        held.check(&format!("in a frame at {rate} a second"), 0.92);
    }
    let mut rng = Noise::new(32);
    let mut held = Held::default();
    for _ in 0..CLIPS {
        let times = times(COUNT, 60.0, 0.3, &mut rng);
        let flight = within(mark, &times, &mut rng);
        let mut project = project(60.0, clicked(&flight, &times, 0..COUNT, &mut rng));
        project.objects[0].bounces = vec![mark];
        add(&mut held, &analyse(&project), &flight, &times, mark);
    }
    held.check("in a frame by hand", 0.92);
}

/// A ball presses into the ground for a while, anywhere within the mark.
#[test]
fn a_bounce_that_lasts_holds_if_it_is_marked_in_a_frame() {
    let mark = Bounce::during(25).unwrap();
    for rate in [30.0, 60.0, 240.0] {
        for lasts in [0.5, 1.0, 1.5, 2.0] {
            let mut rng = Noise::new(36);
            let mut held = Held::default();
            for _ in 0..CLIPS / 2 {
                let times = times(COUNT, rate, 0.0, &mut rng);
                let room = times[mark.after] - times[mark.before] - lasts / rate;
                let begins = times[mark.before] + room * rng.uniform();
                let ends = begins + lasts / rate;
                let height = |t: f64| {
                    let (falls, rises) = (t - begins, t - ends);
                    if falls < 0.0 {
                        -4.0 * falls - G * falls * falls / 2.0
                    } else if rises < 0.0 {
                        -0.02 * (PI * falls / (ends - begins)).sin()
                    } else {
                        4.0 * SHARE * rises - G * rises * rises / 2.0
                    }
                };
                // Only the errors, on a ball at rest.
                let still = Flight {
                    place: Point::default(),
                    velocity: Point::default(),
                    gravity: 0.0,
                    hits: Vec::new(),
                };
                let mut marks = followed(&still, &times, 0..COUNT, 0, 0.45, &mut rng);
                for (frame, mark) in &mut marks {
                    let place = Point::new(0.5, 0.1 + height(times[*frame]));
                    let moved = bounced::pixel(place) - bounced::pixel(Point::default());
                    mark.pixel = mark.pixel + moved;
                }
                let mut project = project(rate, marks);
                project.objects[0].bounces = vec![mark];
                let bounce = &analyse(&project).bounces()[0];
                held.add("just before", bounce.before.unwrap().y, -4.0);
                held.add("just after", bounce.after.unwrap().y, 4.0 * SHARE);
                held.add("ratio", bounce.ratio.unwrap(), SHARE);
            }
            held.check(
                &format!("touching for {lasts} frames at {rate} a second"),
                0.92,
            );
        }
    }
}

const GAP: Bounce = Bounce {
    before: 20,
    after: 25,
};

/// Lost for four frames about the bounce, and those filled by hand or not.
fn lost(flight: &Flight, times: &[f64], is_filled: bool, rng: &mut Noise) -> Project {
    let mut marks: Vec<(usize, Mark)> = followed(flight, times, 0..COUNT, 0, 0.45, rng);
    marks.retain(|(frame, _)| !GAP.between().contains(frame));
    if is_filled {
        marks.extend(clicked(flight, times, GAP.between(), rng));
    }
    let mut project = project(60.0, marks);
    project.objects[0].bounces = vec![GAP];
    project
}

#[test]
fn filling_a_gap_with_a_bounce_in_it_spoils_nothing() {
    for (name, is_filled) in [("a gap", false), ("a filled gap", true)] {
        let mut rng = Noise::new(33);
        let mut held = Held::default();
        for _ in 0..CLIPS {
            let times = times(COUNT, 60.0, 0.3, &mut rng);
            let flight = within(GAP, &times, &mut rng);
            let analysis = analyse(&lost(&flight, &times, is_filled, &mut rng));
            add(&mut held, &analysis, &flight, &times, GAP);
        }
        held.check(name, 0.92);
    }
}

#[test]
fn points_between_the_sides_have_a_place_and_nothing_else() {
    let mut rng = Noise::new(34);
    let times = times(COUNT, 60.0, 0.0, &mut rng);
    let flight = within(GAP, &times, &mut rng);
    let project = lost(&flight, &times, true, &mut rng);
    let analysis = analyse(&project);
    let inside = |frame: usize| GAP.between().contains(&frame);
    assert_eq!(analysis.rows.len(), COUNT);
    for row in &analysis.rows {
        assert_eq!(
            row.state.velocity.is_none(),
            inside(row.frame),
            "{}",
            row.frame
        );
        assert_eq!(row.state.acceleration.is_none(), inside(row.frame));
        assert!(analysis.value(row, Quantity::Y).is_some());
    }
    assert_eq!(analysis.bounces()[0].inside, 4);
    // Even a curve asked for there alone has nothing to go through.
    let choice = |from: usize, to: usize| FitChoice {
        model: Model::Parabola,
        axis: Axis::Y,
        between: Some((analysis.rows[from].state.time, analysis.rows[to].state.time)),
    };
    assert!(analysis.fit_with_notes(choice(21, 24)).is_err());
    let (one_side, notes) = analysis.fit_with_notes(choice(10, 24)).unwrap();
    let (only, _) = analysis.fit_with_notes(choice(10, 20)).unwrap();
    assert_eq!(one_side.parameters, only.parameters);
    let told = notes.iter().any(|note| note.contains("frames 10 to 20"));
    assert!(told, "{:?}", notes);
    // Nor does a gradient go across.
    let (at, y) = analysis.readings(Quantity::Y);
    let middle = analysis.rows[22].state.time;
    assert!(gradient(&at, &y, middle, 7).is_err());
}

/// Points placed by hand can be rougher after a bounce, when the ball is blurred.
#[test]
fn rougher_points_after_a_bounce_nearly_hold() {
    let mark = Bounce::after(20);
    for rougher in [1.0, 2.0, 3.0] {
        let mut rng = Noise::new(35);
        let mut held = Held::default();
        for _ in 0..CLIPS {
            let times = times(COUNT, 60.0, 0.3, &mut rng);
            let flight = within(mark, &times, &mut rng);
            let mut marks = clicked(&flight, &times, 0..COUNT, &mut rng);
            for (frame, mark) in &mut marks[21..] {
                let truth = bounced::pixel(flight.at(times[*frame]).0);
                mark.pixel = truth + (mark.pixel - truth) * rougher;
            }
            let mut project = project(60.0, marks);
            project.objects[0].bounces = vec![mark];
            add(&mut held, &analyse(&project), &flight, &times, mark);
        }
        held.check(&format!("by hand, {rougher} times rougher after"), 0.80);
    }
}
