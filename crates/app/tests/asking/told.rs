//! What is said to somebody who does not use a mouse, or does not see the window.

use super::*;
use eframe::egui::Role;
use eframe::egui::accesskit::Live;
use egui_kittest::kittest::NodeT;

/// Whether a screen reader reads these words out when they come.
fn is_read_out(person: &Person<'_>, words: &str) -> bool {
    let is_it = |node: &AccessKitNode<'_>| {
        node.role() == Role::Label && node.value().is_some_and(|value| value == words)
    };
    person.window.get_by(is_it).accesskit_node().live() == Live::Polite
}

#[test]
fn the_question_is_read_out() {
    let ball = object(HERE, 20.0);
    let how = "If so, click in it. If not, drag from the object's middle to its edge.";
    for size in SIZES {
        let (mut person, held) = person_at(size);
        let at = person.on_screen(HERE);
        move_to(&mut person, at);
        quick_click(&mut person, at);
        held.answer(Guess::Unclear(vec![ball]));
        pass(&mut person, 0.6);
        assert!(is_read_out(&person, "Is this the object?"), "at {size}");
        assert!(is_read_out(&person, how), "at {size}");
    }
}

#[test]
fn drawing_a_circle_with_the_keyboard_has_its_own_words() {
    let how = "Arrow keys move the cross. Press Enter on its middle, then on its edge.";
    for size in SIZES {
        let (mut person, held) = person_at(size);
        enter_in_the_middle(&mut person, &held, Guess::Nothing);
        key(&mut person, Key::Enter, false);
        pass(&mut person, 0.6);
        let middle = Point::new(160.0, 120.0);
        let place = person.on_screen(middle);
        assert!(is_read_out(&person, "No clear edge found here."));
        assert!(is_read_out(&person, how), "at {size}");
        person.press(Key::Enter);
        assert!(is_read_out(&person, "Now the edge of the object."));
        let edge = "Arrow keys move the cross, Enter sets the edge.";
        assert!(is_read_out(&person, edge), "at {size}");
        assert_eq!(person.on_screen(middle), place, "at {size}");

        // With the mouse it is as it was.
        for x in [3.0, 9.0, 15.0] {
            move_to(&mut person, Pos2::new(x, 3.0));
        }
        pass(&mut person, 0.1);
        assert!(person.sees("Click the edge of the object."), "at {size}");
        assert_eq!(person.on_screen(middle), place, "at {size}");
    }
}
