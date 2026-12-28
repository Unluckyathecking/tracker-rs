//! Whether the contact is still found for objects that were followed. Neighbouring places
//! are off together then, which the tests of the core do not try.

use super::super::reading::Reading;
use super::count::Case;
use super::measure::{SEEDS, any};
use super::*;

/// Strongest link between the errors of neighbours that the core allows for.
const LINK: f64 = 0.85;

/// As the tests of the core ask for places with separate errors: no frame from the wrong
/// side is used, and few are lost.
#[test]
fn the_contact_of_followed_objects_is_found_and_left_out() {
    for link in [0.0, LINK] {
        let (mut missed, mut left_out, mut count) = (0, 0, 0);
        for seed in SEEDS.take(300) {
            let (case, mut noise) = any(seed);
            let case = Case {
                followed: Some(link),
                lasts: 0.0,
                ..case
            };
            let Reading { sides, .. } = reading(&case.session(&mut noise));
            count += 1;
            let Ok(sides) = sides else {
                missed += 1;
                continue;
            };
            // They touch between frames 29 and 30.
            let is_clear = sides.before.to <= 29 && sides.after.from >= 30;
            assert!(is_clear, "seed {seed}, link {link}: {sides:?}");
            left_out += sides.after.from - sides.before.to - 1;
        }
        let each = f64::from(left_out as u32) / f64::from(count - missed);
        println!("Contact, link {link}: {missed} of {count} missed, {each:.1} left out");
        assert!(
            missed <= count / 50,
            "{missed} missed with a link of {link}"
        );
        assert!(each < 2.5, "{each} left out with a link of {link}");
    }
}

/// Whoever says the frames may have a marked bounce among them, and so may what is found.
#[test]
fn no_line_is_fitted_across_a_marked_bounce() {
    let mut project = metre();
    // Too little to be seen as a change of speed.
    for (frame, mark) in &mut project.objects[0].marks {
        let after = frame.saturating_sub(41) as f64 / RATE;
        let before = 18_usize.saturating_sub(*frame) as f64 / RATE;
        mark.pixel.x += 0.01 * PIXELS_PER_METRE * (after - before);
    }
    let mut session = weighed(project.clone());
    let whole = reading(&session).sides.unwrap();
    assert!(whole.before.from < 19 && whole.after.to > 41, "{whole:?}");
    let numbers = [0, 1].map(|k| session.objects()[k].number);
    let marks = vec![
        Bounce::after(18),
        Bounce::after(29),
        Bounce {
            before: 39,
            after: 42,
        },
    ];
    project.objects[0].bounces = marks;
    session = weighed(project);
    for is_chosen in [false, true] {
        if is_chosen {
            let choice = Choice {
                objects: Some(numbers),
                sides: Some(whole),
                masses: Choice::of(&session).unwrap().masses,
            };
            choice.save(&mut session, "frames").unwrap();
        }
        let reading = reading(&session);
        let sides = reading.sides.unwrap();
        assert_eq!((sides.before.from, sides.after.to), (19, 39));
        let told = reading.warnings.iter().chain(&reading.notes);
        assert!(told.clone().any(|note| note.contains("marked bounce")));
        let found = reading.collision.unwrap().unwrap();
        assert_eq!(found.before.frames, sides.before.to - 18);
        assert_eq!(found.after.frames, 40 - sides.after.from);
    }
    // With too few left, that is the reason given.
    let mut project = session.project().clone();
    project.objects[1].bounces = vec![Bounce::after(32)];
    let few = reading(&weighed(project)).collision.unwrap().unwrap_err();
    assert!(few.contains("marked bounce"), "{few}");
    // Nothing is left of a side with only points inside a mark.
    let wide = Bounce {
        before: 29,
        after: FRAMES - 1,
    };
    let mut project = session.project().clone();
    project.objects[1].bounces = vec![wide];
    let mut session = open(project);
    let mut choice = Choice::of(&session).unwrap();
    choice.sides = whole.with(Edge::AfterTo, 50);
    choice.save(&mut session, "frames").unwrap();
    let why = reading(&session).sides.unwrap_err();
    assert!(why.contains("marked bounce"), "{why}");
}
