//! What the student has to know before trusting a number.

use super::*;

/// How the core begins its sentence on what no uncertainty here covers.
const LEFT_OUT: &str = "The uncertainty does not cover ";

/// How many texts have this in them.
fn count(person: &Person<'_>, text: &str) -> usize {
    person.window.query_all_by_label_contains(text).count()
}

fn draw(person: &mut Person<'_>, kind: Kind) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().draw(kind, Way::Up);
    person.look();
}

/// Told once, and all of it inside the window.
fn assert_told(person: &Person<'_>, what: &str) {
    assert_eq!(count(person, LEFT_OUT), 1, "{what}");
    let told = person.window.get_by_label_contains(LEFT_OUT).rect();
    let all = person.window.ctx.content_rect();
    assert!(all.contains_rect(told), "{what}: {told:?}");
}

#[test]
fn what_no_uncertainty_covers_stays_in_sight() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        for kind in Kind::ALL {
            draw(&mut person, kind);
            assert_told(&person, &format!("{kind:?} at {size}"));
        }
        draw(&mut person, Kind::Position);
        for curve in ["Parabola", "Straight line"] {
            person.click(curve);
            assert_told(&person, &format!("{curve} at {size}"));
            // As a pixel on the screen of the laptop.
            let height = LAPTOP.x / size.x * person.graph_height();
            assert!(height >= 250.0, "{height} at {size}");
        }
        person.click("Move point");
        assert_told(&person, &format!("moving a point at {size}"));
        person.click("Done");
        if size == LAPTOP_AT_200 {
            person.click("More detail");
        }
        assert_told(&person, &format!("with the rest at {size}"));
    }
}

/// The readout above the graph and the band around its points have one too.
#[test]
fn plus_or_minus_is_explained_without_a_curve() {
    const MEANS: &str = "± gives a 95 % interval.";
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        assert!(person.sees(" ± "));
        if size == LAPTOP_AT_200 {
            person.click("More detail");
        }
        assert_eq!(count(&person, MEANS), 1, "at {size}");
        person.click("Parabola");
        assert_eq!(count(&person, MEANS), 1, "at {size}");
    }
}
