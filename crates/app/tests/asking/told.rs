//! What is said to somebody who does not use a mouse, or does not see the window.

use super::*;
use eframe::egui::Role;
use eframe::egui::accesskit::Live;
use egui_kittest::kittest::NodeT;

/// What a screen reader reads out when it comes or changes. It is one text, or the hint
/// could be read before the question.
fn read_out(person: &Person<'_>) -> String {
    let is_live =
        |node: &AccessKitNode<'_>| node.role() == Role::Label && node.live() == Live::Polite;
    let node = person.window.get_by(is_live).accesskit_node();
    node.value().unwrap()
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
        let all = format!("Is this the object? {how}");
        assert_eq!(read_out(&person), all, "at {size}");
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
        let all = format!("No clear edge found here. {how}");
        assert_eq!(read_out(&person), all, "at {size}");
        person.press(Key::Enter);
        let all = "Now the edge of the object. Arrow keys move the cross, Enter sets the edge.";
        assert_eq!(read_out(&person), all, "at {size}");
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

/// The words on show are the same for each of them, so nothing would be read.
#[test]
fn turning_to_another_circle_says_which_one_it_is() {
    let all = [20.0, 40.0, 60.0].map(|radius| object(Point::new(160.0, 120.0), radius));
    for size in [LAPTOP_AT_200, LAPTOP] {
        let (mut person, held) = person_at(size);
        enter_in_the_middle(&mut person, &held, Guess::Unclear(all.to_vec()));
        key(&mut person, Key::Enter, false);
        pass(&mut person, 0.6);
        assert!(!read_out(&person).contains(" of 3"), "at {size}");
        for n in [2, 3, 1, 2] {
            person.press(Key::ArrowRight);
            let said = read_out(&person);
            let which = format!("Is this the object? Circle {n} of 3. If so, ");
            assert!(said.starts_with(&which), "{said} at {size}");
        }
    }
}
