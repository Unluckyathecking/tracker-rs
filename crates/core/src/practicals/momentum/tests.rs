use super::*;
use crate::analysis::{AboutLine, Distance};
use crate::calibration::Scale;
use crate::geom::{Cov2, Point};
use crate::project::{Bounce, Clip, Mark, TrackedObject};
use crate::synth::Noise;

const RATE: f64 = 60.0;
const PIXELS_PER_METRE: f64 = 300.0;

/// Two objects on a line that meet about half way through the clip.
#[derive(Clone, Copy, Debug)]
struct Case {
    masses: [f64; 2],
    /// Speeds in m/s right before and right after they meet.
    speeds: [[f64; 2]; 2],
    /// Slowing down, in m/s^2.
    friction: f64,
    /// Frames with points on each side.
    each: usize,
    /// When they meet, counted in frames.
    contact: f64,
    /// 1 for all the errors that are allowed for, and 0 for none.
    errors: f64,
}

/// Worked out by hand for 0.2 kg and 0.3 kg and a coefficient of restitution of 0.8. The
/// momentum is 0.08 kg m/s, and the energy goes from 0.124 J to 0.0817 J.
const BOUNCE: Case = Case {
    masses: [0.2, 0.3],
    speeds: [[1.0, -0.4], [-0.512, 0.608]],
    friction: 0.0,
    each: 20,
    contact: 29.5,
    errors: 1.0,
};

impl Case {
    fn moved(&self, which: usize, time: f64) -> f64 {
        let speed = self.speeds[usize::from(time >= 0.0)][which];
        speed * time - speed.signum() * self.friction * time * time / 2.0
    }

    /// Both marked by hand, with the length in this unit.
    fn project(&self, noise: &mut Noise, unit: &str, length: f64) -> Project {
        let mut project = Project::new(Clip {
            name: "clip.mp4".into(),
            width: 640,
            height: 480,
            frames: 60,
            rate: RATE,
        });
        let click = self.errors * project.calibration.click_error();
        let mut off = || Point::new(noise.gaussian(), noise.gaussian()) * click;
        for (which, name) in ["Red", "Green"].into_iter().enumerate() {
            let mut object = TrackedObject::new(name);
            for frame in 30 - self.each..30 + self.each {
                let moved = self.moved(which, (frame as f64 - self.contact) / RATE);
                let x = 300.0 + 60.0 * which as f64 + PIXELS_PER_METRE * moved;
                let mark = Mark::by_hand(frame as f64 / RATE, Point::new(x, 260.0) + off(), 14.0);
                object.marks.insert(frame, mark);
            }
            project.objects.push(object);
        }
        project.calibration.scale = Some(Scale::Line {
            a: Point::new(100.0, 400.0) + off(),
            b: Point::new(400.0, 400.0) + off(),
            length,
        });
        project.calibration.unit = unit.into();
        project
    }

    fn look(&self, seed: u64) -> Meeting {
        let project = self.project(&mut Noise::new(seed), "m", 1.0);
        meet(&project, self.masses, Moment::default()).unwrap()
    }
}

fn meet(project: &Project, masses: [f64; 2], moment: Moment) -> Result<Meeting, String> {
    weighed(project, masses.map(|m| Some(Measured::new(m, 0.0))), moment)
}

fn weighed(
    project: &Project,
    masses: [Option<Measured>; 2],
    moment: Moment,
) -> Result<Meeting, String> {
    let analyses = [0, 1].map(|k| project.analyse(&project.objects[k]).unwrap());
    let objects = [0, 1].map(|k| Object {
        place: k,
        name: &project.objects[k].name,
        analysis: &analyses[k],
        mass: masses[k],
    });
    look(project, objects, moment)
}

fn found(meeting: &Meeting) -> &Outcome {
    meeting.outcome.as_ref().unwrap().as_ref().unwrap()
}

fn follow(project: &mut Project, object: usize) {
    for (frame, mark) in &mut project.objects[object].marks {
        mark.run = Some(1);
        mark.cov = Cov2::round(if *frame == 10 { 0.0 } else { 0.2 });
    }
}

#[test]
fn a_bounce_comes_out_as_worked_out_by_hand() {
    let case = Case {
        errors: 0.0,
        ..BOUNCE
    };
    // The core works in metres, whatever the student does.
    for (unit, length) in [("m", 1.0), ("cm", 100.0), ("mm", 1000.0)] {
        let project = case.project(&mut Noise::new(1), unit, length);
        let meeting = meet(&project, case.masses, Moment::default()).unwrap();
        assert_eq!((meeting.shared.len(), meeting.is_followed), (40, false));
        let outcome = found(&meeting);
        assert_eq!(outcome.answer, Answer::Within, "{unit}: {meeting:?}");
        assert!(outcome.sentence().contains("agrees with conservation"));
        let collision = &outcome.collision;
        for total in [collision.before.total, collision.after.total] {
            let off = total.momentum.x.value - 0.08;
            assert!(off.abs() < 1e-3, "{unit}: {off}");
        }
        let lost = collision.kinetic_energy;
        assert!((lost.change.value + 0.0423).abs() < 1e-3, "{lost:?}");
        assert!((lost.percent.unwrap().value + 34.1).abs() < 0.5, "{lost:?}");
        assert!(outcome.energy_sentence().contains("more than its ±"));
    }
}

/// One of them hits the end of the track in this frame, and comes back a bit slower.
fn knock(project: &mut Project, object: usize, stop: usize) {
    let marks = &mut project.objects[object].marks;
    let Some(at) = marks.get(&stop).map(|mark| mark.pixel.x) else {
        return;
    };
    for (_, mark) in marks.range_mut(stop + 1..) {
        mark.pixel.x = at - 0.7 * (mark.pixel.x - at);
    }
}

#[test]
fn the_uncertainty_holds_the_truth_as_often_as_it_says() {
    holds_the_truth(false);
}

/// The frame nearest to the collision, as somebody would choose it who looks at the clip. In
/// half of the clips one of them hits the end of the track later.
#[test]
fn the_uncertainty_holds_for_a_moment_chosen_by_hand_too() {
    holds_the_truth(true);
}

/// The ± must hold the truth in about 95 % of the clips, with masses, speeds, friction and
/// the moment of the collision drawn anew for each.
fn holds_the_truth(is_chosen: bool) {
    const CLIPS: u64 = 600;
    let (mut held, mut has_result, mut beyond, mut within) = ([0u32; 4], 0u32, 0u32, 0u32);
    for seed in 5000..5000 + CLIPS {
        let mut noise = Noise::new(seed);
        let mut between = |least: f64, most: f64| least + (most - least) * noise.uniform();
        let masses = [between(0.1, 0.5), between(0.1, 0.5)];
        let one = between(0.4, 1.2);
        let other = between(-0.6, (one - 0.4).min(0.3));
        let middle = (masses[0] * one + masses[1] * other) / (masses[0] + masses[1]);
        let parting = between(0.0, 1.0) * (one - other) / (masses[0] + masses[1]);
        let after = [middle - masses[1] * parting, middle + masses[0] * parting];
        let case = Case {
            masses,
            speeds: [[one, other], after],
            friction: between(0.0, 0.1),
            each: between(10.0, 30.0) as usize,
            contact: 29.5 + between(-0.49, 0.49),
            errors: 1.0,
        };
        let mut project = case.project(&mut noise, "m", 1.0);
        // Read from a balance that is good to ± 1 %.
        let read = masses.map(|mass| {
            let read = mass * (1.0 + 0.01 / HALF * noise.gaussian());
            Some(Measured::new(read, 0.01 / HALF * read))
        });
        let mut moment = Moment::default();
        if is_chosen {
            moment.touch = Some(case.contact.round() as usize);
            if seed % 2 == 0 {
                knock(&mut project, (seed / 2 % 2) as usize, 42);
            }
        }
        let meeting = weighed(&project, read, moment).unwrap();
        let Some(Ok(outcome)) = &meeting.outcome else {
            continue;
        };
        has_result += 1;
        beyond += u32::from(outcome.answer == Answer::Beyond);
        within += u32::from(matches!(outcome.answer, Answer::Within | Answer::TooWide));
        let collision = &outcome.collision;
        let real = masses[0] * one + masses[1] * other;
        let energy = |v: [f64; 2]| (masses[0] * v[0] * v[0] + masses[1] * v[1] * v[1]) / 2.0;
        let shown = [
            (collision.before.total.momentum.x, real),
            (collision.after.total.momentum.x, real),
            (collision.momentum_change.x, 0.0),
            (
                collision.kinetic_energy.change,
                energy(after) - energy([one, other]),
            ),
        ];
        for (held, (shown, real)) in held.iter_mut().zip(shown) {
            *held += u32::from((shown.value - real).abs() <= HALF * shown.sigma);
        }
    }
    println!("{has_result} results, held {held:?}, beyond {beyond}, within {within}");
    let part = |count: u32| f64::from(count) / f64::from(has_result);
    assert!(f64::from(has_result) > 0.95 * CLIPS as f64);
    // Chance moves 95 % by 0.9 %.
    assert!(held.iter().all(|held| part(*held) > 0.92), "{held:?}");
    assert!(part(beyond) < 0.07, "{beyond}");
    assert!(part(within) > 0.9, "{within}");
}

#[test]
fn a_later_knock_does_not_spoil_a_moment_chosen_by_hand() {
    let case = Case { each: 30, ..BOUNCE };
    for object in [0, 1] {
        let mut project = case.project(&mut Noise::new(12), "m", 1.0);
        knock(&mut project, object, 44);
        let moment = Moment {
            touch: Some(30),
            apart: 0,
        };
        let meeting = meet(&project, case.masses, moment).unwrap();
        let sides = meeting.sides.clone().unwrap();
        assert!(sides.after[1] <= 46, "{sides:?}");
        assert_eq!(sides.before, [0, 28]);
        assert_eq!(found(&meeting).answer, Answer::Within, "{meeting:?}");
        assert!(meeting.notes[0].contains("Only the nearer frames"));
        // Nothing is left out, and nothing said, where they move evenly.
        let project = case.project(&mut Noise::new(12), "m", 1.0);
        let meeting = meet(&project, case.masses, moment).unwrap();
        assert_eq!(meeting.sides.clone().unwrap().after, [32, 59]);
        assert!(
            !meeting
                .notes
                .iter()
                .any(|note| note.contains("nearer frames"))
        );
    }
}

#[test]
fn each_side_needs_enough_frames_with_both() {
    let project = BOUNCE.project(&mut Noise::new(13), "m", 1.0);
    let at = |touch| {
        let moment = Moment {
            touch: Some(touch),
            apart: 0,
        };
        meet(&project, BOUNCE.masses, moment).unwrap()
    };
    // The last point is in frame 49.
    let late = at(46);
    assert_eq!(late.lacking, [0, 3]);
    assert!(late.sides.unwrap_err().contains("too few points after"));
    let early = at(12);
    assert_eq!(early.lacking, [4, 0]);
    assert!(early.sides.unwrap_err().contains("too few points before"));
    assert_eq!(at(43).lacking, [0, 0]);
    assert!(at(43).sides.is_ok() && at(44).sides.is_err());
}

/// What the physics says of its own limits is passed on.
#[test]
fn no_note_is_lost() {
    let project = BOUNCE.project(&mut Noise::new(14), "m", 1.0);
    let meeting = meet(&project, [0.2, 0.5], Moment::default()).unwrap();
    let notes = &found(&meeting).collision.notes;
    assert!(!notes.is_empty() && notes.iter().all(|note| meeting.notes.contains(note)));

    let case = Case { each: 30, ..BOUNCE };
    let mut project = case.project(&mut Noise::new(12), "m", 1.0);
    knock(&mut project, 0, 44);
    let meeting = meet(&project, case.masses, Moment::default()).unwrap();
    assert!(meeting.notes[0].contains("Only the nearer frames are"));
}

#[test]
fn a_wrong_mass_is_noticed_and_does_not_look_conserved() {
    let project = BOUNCE.project(&mut Noise::new(2), "m", 1.0);
    let meeting = meet(&project, [0.2, 0.5], Moment::default()).unwrap();
    let outcome = found(&meeting);
    assert_eq!(outcome.answer, Answer::Beyond);
    assert!(outcome.sentence().contains("did not come out the same"));
}

#[test]
fn nothing_is_claimed_of_a_followed_object() {
    let mut project = BOUNCE.project(&mut Noise::new(3), "m", 1.0);
    for object in [1, 0] {
        follow(&mut project, object);
        // One of them is enough.
        let meeting = meet(&project, BOUNCE.masses, Moment::default()).unwrap();
        assert!(meeting.is_followed);
        let outcome = found(&meeting);
        assert_eq!(outcome.answer, Answer::NotKnown);
        assert!(outcome.sentence().contains("± is not known"));
        assert!(!outcome.sentence().contains("agrees"));
        assert_eq!((outcome.energy_sentence(), outcome.both_ways()), ("", None));
    }
}

#[test]
fn few_and_rough_points_do_not_prove_anything() {
    let case = Case {
        each: 8,
        errors: 3.0,
        speeds: [[0.3, 0.0], [0.0, 0.2]],
        ..BOUNCE
    };
    let project = case.project(&mut Noise::new(4), "m", 1.0);
    let moment = Moment {
        touch: Some(30),
        apart: 0,
    };
    let meeting = meet(&project, case.masses, moment).unwrap();
    let outcome = found(&meeting);
    assert_ne!(outcome.answer, Answer::Within, "{meeting:?}");
    assert!(!outcome.sentence().contains("agrees with"));
}

#[test]
fn the_moment_can_be_chosen_and_more_frames_left_out() {
    let project = BOUNCE.project(&mut Noise::new(6), "m", 1.0);
    let at = |touch, apart| meet(&project, BOUNCE.masses, Moment { touch, apart }).unwrap();
    let own = at(None, 0);
    assert!(own.has_more && own.doubts.is_empty(), "{own:?}");
    let sides = at(Some(30), 0).sides.unwrap();
    assert_eq!((sides.before, sides.after), ([10, 28], [32, 49]));
    assert_eq!(at(Some(30), 3).sides.unwrap().gap(), [25, 35]);
    // However many a file says, each side keeps what it needs.
    let least = at(Some(30), usize::MAX);
    assert!(!least.has_more);
    let sides = least.sides.clone().unwrap();
    assert_eq!(sides.after, [45, 49]);
    found(&least);

    // Frames after the bounce are among those before it.
    let wrong = at(Some(36), 0);
    assert!(wrong.doubts[0].contains("part of the collision"));
    assert_eq!(found(&wrong).answer, Answer::TooEarly);
    for touch in [0, 10, 11, 49, 59, usize::MAX] {
        assert!(at(Some(touch), 0).sides.is_err(), "{touch}");
        assert_eq!(at(Some(touch), 0).outcome, None);
    }
}

#[test]
fn objects_that_never_meet_have_no_result() {
    let case = Case {
        speeds: [[0.5, 0.5]; 2],
        ..BOUNCE
    };
    let meeting = case.look(7);
    assert!(meeting.sides.unwrap_err().contains("they touch"));
    assert_eq!(meeting.outcome, None);
}

#[test]
fn it_says_what_is_missing() {
    let mut project = BOUNCE.project(&mut Noise::new(8), "m", 1.0);
    let one = [Some(Measured::new(0.2, 0.0)), None];
    let meeting = weighed(&project, one, Moment::default()).unwrap();
    assert!(meeting.sides.is_ok() && meeting.outcome.is_none());
    // As from a damaged file.
    for mass in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let meeting = meet(&project, [mass, 0.3], Moment::default()).unwrap();
        assert!(meeting.outcome.unwrap().is_err(), "{mass}");
    }

    project.calibration.unit = "ft".into();
    assert!(meet(&project, BOUNCE.masses, Moment::default()).is_err());
    project.calibration.unit = "m".into();
    project.calibration.scale = None;
    assert!(meet(&project, BOUNCE.masses, Moment::default()).is_err());
}

#[test]
fn a_known_length_nearer_than_the_objects_is_only_a_warning() {
    let mut project = BOUNCE.project(&mut Noise::new(9), "m", 1.0);
    let distance = Distance::Other {
        line: 2.0,
        motion: 2.5,
    };
    let about = AboutLine {
        distance,
        ..AboutLine::default()
    };
    project.set_part(AboutLine::KEY, &about).unwrap();
    let meeting = meet(&project, BOUNCE.masses, Moment::default()).unwrap();
    assert_eq!(found(&meeting).answer, Answer::Within);
    // It stretches the momentum before and after alike.
    project.filmed_at = Some(20.0);
    let meeting = meet(&project, BOUNCE.masses, Moment::default()).unwrap();
    assert!(meeting.warnings.iter().any(|w| w.contains("filming speed")));
}

#[test]
fn a_second_click_on_a_followed_object_is_told() {
    let mut project = BOUNCE.project(&mut Noise::new(10), "m", 1.0);
    follow(&mut project, 0);
    let again = project.objects[0].marks.range_mut(20..);
    again.for_each(|(_, mark)| mark.run = Some(2));
    let meeting = meet(&project, BOUNCE.masses, Moment::default()).unwrap();
    let told = meeting.doubts.join(" ");
    assert!(told.contains("Red was clicked again"), "{told}");
}

#[test]
fn only_frames_with_both_are_used() {
    let mut project = BOUNCE.project(&mut Noise::new(11), "m", 1.0);
    for frame in [12, 13, 40] {
        project.objects[0].marks.remove(&frame);
    }
    project.objects[1].marks.remove(&15);
    let meeting = meet(&project, BOUNCE.masses, Moment::default()).unwrap();
    assert_eq!(meeting.shared.len(), 36);
    assert!(meeting.doubts.is_empty(), "{:?}", meeting.doubts);
    found(&meeting);
}

/// The program finds the collision itself in these, and must not take the knock for a part
/// of it.
#[test]
fn a_later_knock_does_not_look_like_lost_momentum() {
    let case = Case { each: 30, ..BOUNCE };
    let mut wrong = 0;
    for seed in 0..60 {
        let mut project = case.project(&mut Noise::new(seed), "m", 1.0);
        knock(&mut project, (seed % 2) as usize, 46);
        let meeting = meet(&project, case.masses, Moment::default()).unwrap();
        let answer = meeting.outcome.map(|outcome| outcome.unwrap().answer);
        wrong += u32::from(answer == Some(Answer::Beyond));
    }
    // Chance alone gives 3.
    assert!(wrong <= 8, "{wrong} of 60");
}

/// The program's own points drift a little, all together, and have a tiny scatter.
#[test]
fn the_drift_of_followed_points_is_no_knock() {
    let case = Case {
        errors: 0.0,
        each: 30,
        ..BOUNCE
    };
    let mut project = case.project(&mut Noise::new(1), "m", 1.0);
    let mut noise = Noise::new(15);
    for object in &mut project.objects {
        for (frame, mark) in &mut object.marks {
            let drift = 0.05 * (*frame as f64 / 7.0).sin();
            mark.pixel.x += drift + 0.005 * noise.gaussian();
            mark.run = Some(1);
            mark.cov = Cov2::round(if *frame == 0 { 0.0 } else { 0.005 });
        }
    }
    let meeting = meet(&project, case.masses, Moment::default()).unwrap();
    assert!(meeting.has_more, "{:?}", meeting.sides);
    let doubts = meeting.doubts.join(" ");
    assert!(!doubts.contains("suddenly changes"), "{doubts}");
}

/// Red is touched again without anybody seeing it in the numbers, once on each side.
fn touched() -> Project {
    let still = Case {
        errors: 0.2,
        ..BOUNCE
    };
    let mut project = still.project(&mut Noise::new(3), "m", 1.0);
    for (frame, mark) in &mut project.objects[0].marks {
        let after = frame.saturating_sub(41) as f64 / RATE;
        let before = 18_usize.saturating_sub(*frame) as f64 / RATE;
        mark.pixel.x += 0.03 * PIXELS_PER_METRE * (after - before);
    }
    project
}

#[test]
fn no_line_is_fitted_across_a_marked_bounce() {
    let unmarked = touched();
    let mut marked = unmarked.clone();
    // The collision itself is marked too, and on one object only.
    marked.objects[0].bounces = vec![
        Bounce::after(18),
        Bounce::after(29),
        Bounce {
            before: 39,
            after: 42,
        },
    ];
    for touch in [None, Some(29)] {
        let moment = Moment { touch, apart: 0 };
        let sides = |project: &Project| {
            let meeting = meet(project, BOUNCE.masses, moment).unwrap();
            (meeting.sides.clone().unwrap(), meeting)
        };
        let (whole, _) = sides(&unmarked);
        assert!(whole.before[0] < 19 && whole.after[1] > 41, "{whole:?}");
        let (cut, meeting) = sides(&marked);
        assert_eq!((cut.before[0], cut.after[1]), (19, 39), "{touch:?}");
        assert!(meeting.notes.contains(&MARKED.to_owned()));
        let found = &found(&meeting).collision;
        for (side, speeds) in [&found.before, &found.after].iter().zip(BOUNCE.speeds) {
            let speed = side.objects[0].velocity.x;
            assert!((speed.value - speeds[0]).abs() < 0.02, "{speed:?}");
        }
    }
}

#[test]
fn a_mark_that_leaves_too_few_frames_is_told() {
    for (touch, frame) in [(None, 33), (Some(29), 33), (None, 24), (Some(29), 25)] {
        let mut project = touched();
        project.objects[1].bounces = vec![Bounce::after(frame)];
        let moment = Moment { touch, apart: 0 };
        let meeting = meet(&project, BOUNCE.masses, moment).unwrap();
        let why = meeting.sides.unwrap_err();
        assert!(why.contains("marked bounce"), "{why}");
        assert_eq!(meeting.outcome, None);
    }
}
