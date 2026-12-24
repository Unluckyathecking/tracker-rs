//! What the student has to know before trusting a number.

use super::*;
use tracker_core::fit::Doubt;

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

/// The graph gives way to explanations only if somebody wants them.
#[test]
fn explanations_get_more_room_when_they_are_asked_for() {
    let mut person = Person::at(Vec2::new(1200.0, 720.0));
    graph_the_sample(&mut person);
    person.click("Parabola");
    draw(&mut person, Kind::Velocity);
    // The bar for the places to check takes the room in which they would show unasked.
    assert!(person.graph_height() >= 250.0);
    let session = person.window.state_mut().desk.session_mut().unwrap();
    for frame in session.to_check() {
        session.show(frame);
        session.confirm();
    }
    assert!(session.to_check().is_empty());
    person.look();
    let by_itself = person.graph_height();
    // Closed, and opened again.
    person.click("More detail");
    person.click("More detail");
    let asked_for = person.graph_height();
    assert!(
        by_itself >= 250.0 && by_itself - asked_for > 30.0,
        "{by_itself} {asked_for}"
    );
}

/// The readout above the graph and the band around its points have one too.
#[test]
fn plus_or_minus_is_explained_without_a_curve() {
    const MEANS: &str = "± allows for small errors in placing the object and your marks.";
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
        assert_eq!(count(&person, "95 %"), 0, "at {size}");
    }
}

fn doubts(person: &Person<'_>) -> Vec<Doubt> {
    let (_, fit) = person.session().fit().expect("a curve was chosen");
    fit.as_ref().expect("it fits").doubts.clone()
}

/// The first sentence in sight, and the rest at most one click away.
fn assert_doubted(person: &mut Person<'_>, why: &str, size: Vec2) {
    assert_eq!(count(person, why), 1, "at {size}");
    let told = person.window.get_by_label_contains(why).rect();
    let all = person.window.ctx.content_rect();
    assert!(all.contains_rect(told), "at {size}: {told:?}");
    let height = LAPTOP.x / size.x * person.graph_height();
    assert!(height >= 250.0, "{height} at {size}");
    if size == LAPTOP_AT_200 {
        person.click("More detail");
    }
    assert!(person.sees("Long stretches on one side of the curve may mean it is the wrong shape."));
}

/// Usual for a clip from school.
#[test]
fn too_few_points_to_trust_the_uncertainty_are_told() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        person.drag_on_video(RULE.0, RULE.1);
        person.type_text("1");
        person.press(Key::Enter);
        for _ in 0..30 {
            person.press(Key::ArrowRight);
        }
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        let time = person.session().clip.time(30);
        person.click_the_circle_at(demo::pixel(time));
        person.wait("tracking to end", |p| p.is_tracked());
        person.click("Parabola");
        assert_eq!(doubts(&person), [Doubt::TooShort]);
        assert_doubted(
            &mut person,
            "because there are too few points to tell.",
            size,
        );
    }
}

#[test]
fn neighbours_that_miss_the_curve_together_are_told() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.click("Parabola");
        let session = person.window.state_mut().desk.session_mut().unwrap();
        for frame in 0..demo::FRAMES {
            session.show(frame);
            // As a lens that bends the picture could do. These points lie within a
            // twentieth of a pixel of their neighbours' path, so a curve that missed
            // them by a whole pixel would be wrong by far.
            let bend = (std::f64::consts::TAU * frame as f64 / 15.0).sin();
            session.nudge(Point::new(0.0, 0.25 * bend));
            session.settle();
        }
        person.look();
        assert_eq!(doubts(&person), [Doubt::Linked]);
        let why = "because neighbouring points lie off the curve together.";
        assert_doubted(&mut person, why, size);
    }
}

/// The last places before the object was lost may be wrong already.
#[test]
fn a_curve_through_places_to_check_says_so_beside_its_number() {
    // It is fast before it goes behind the post, so this comes before how many there are.
    const WHY: &str =
        "The object was lost, and it moved fast for its size, so some places may be wrong.";
    const ASK: &str = "Check the last 5 places before this.";
    let folder = new_folder("unchecked");
    let clip = clips::hidden(&folder);
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        person.drop_file(&clip);
        person.wait("the clip to open", |p| p.shows_video());
        person.click("Skip");
        person.click_the_circle_at(demo::pixel(0.0));
        person.wait("tracking to stop", |p| p.is_tracked());
        person.session().trouble().expect("the post hides it");
        assert!(person.sees(ASK), "at {size}");
        // Without a curve it only stands with what ± means, which a short window leaves out.
        let with_the_meaning = usize::from(size == LAPTOP);
        assert_eq!(count(&person, WHY), with_the_meaning, "at {size}");

        person.click("Parabola");
        assert!(person.sees(ASK), "at {size}");
        assert_eq!(count(&person, WHY), 1, "at {size}");
        if size == LAPTOP {
            let height = person.graph_height();
            assert!(
                height >= 250.0,
                "{height} while it says where tracking stopped"
            );
        }

        person.click("Finish here");
        assert!(!person.sees(ASK), "at {size}");
        assert_eq!(count(&person, WHY), 1, "at {size}");
        let told = person.window.get_by_label_contains(WHY).rect();
        let all = person.window.ctx.content_rect();
        assert!(all.contains_rect(told), "at {size}: {told:?}");
        // As a pixel on the screen of the laptop.
        let height = LAPTOP.x / size.x * person.graph_height();
        assert!(height >= 250.0, "{height} at {size}");
    }
    once_free(|| std::fs::remove_dir_all(&folder));
}

/// How high the graph must be, as a pixel on the screen of the laptop. Before the user goes
/// on, the video and the reason for stopping need the room of a short window.
fn least_height(size: Vec2, has_stopped: bool) -> f32 {
    if has_stopped && size == LAPTOP_AT_200 {
        150.0
    } else {
        250.0
    }
}

/// A curve through what is behind the object looks as good as any other. That it may be the
/// wrong thing matters more than the places to check, which are one click away.
#[test]
fn an_object_that_hardly_moved_is_told_before_anything_else() {
    const WHY: &str = "This object hardly moved in the picture.";
    const CHECK: &str = "The curve uses 5 unchecked places.";
    let folder = new_folder("at rest");
    let clip = clips::at_rest(&folder);
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        person.drop_file(&clip);
        person.wait("the clip to open", |p| p.shows_video());
        person.click("Skip");
        person.click_the_circle_at(demo::pixel(0.0));
        person.wait("tracking to stop", |p| p.is_tracked());
        person.session().trouble().expect("it is gone");
        for button in [
            None,
            Some("Parabola"),
            Some("Finish here"),
            Some("Straight line"),
        ] {
            if let Some(button) = button {
                person.click(button);
            }
            assert_eq!(count(&person, WHY), 1, "{button:?} at {size}");
            let told = person.window.get_by_label_contains(WHY).rect();
            let all = person.window.ctx.content_rect();
            assert!(all.contains_rect(told), "{button:?} at {size}: {told:?}");
            // In a short window a second line of it would come off the graph.
            assert!(told.height() < 20.0 || size == LAPTOP, "{told:?}");
            // The strip above the video asks for them until the user goes on.
            let asks = person.sees("Check the last 5 places before this.");
            let has_stopped = person.session().trouble().is_some();
            assert_eq!(asks, has_stopped, "at {size}");
            let height = LAPTOP.x / size.x * person.graph_height();
            let least = least_height(size, has_stopped);
            assert!(height >= least, "{height}, {button:?} at {size}");
        }
        assert!(person.session().trouble().is_none());
        if size == LAPTOP_AT_200 {
            assert_eq!(count(&person, CHECK), 0);
            person.click("More detail");
        }
        // What was cut short above is there in full.
        let whole = Doubt::HardlyMoved.to_string();
        assert_eq!(count(&person, &whole), 1, "with the rest at {size}");
        assert_eq!(count(&person, CHECK), 1, "with the rest at {size}");
    }
    once_free(|| std::fs::remove_dir_all(&folder));
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    assert_eq!(count(&person, WHY), 0);
}

/// Half the period of a pendulum looks like a good answer, so this is said before anything
/// else.
#[test]
fn the_height_of_a_swing_sends_you_to_its_sideways_position() {
    const ADVICE: &str = "For the period of the swing, plot the sideways position (x).";
    const WHY: &str = "so this T is only half the period.";
    // Two swings on a string of 300 pixels.
    let bob = |frame: usize| {
        let turns = 2.0 * frame as f64 / demo::FRAMES as f64;
        let angle = 0.4 * (std::f64::consts::TAU * turns).cos();
        Point::new(320.0 + 300.0 * angle.sin(), 60.0 + 300.0 * angle.cos())
    };
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let session = person.window.state_mut().desk.session_mut().unwrap();
        for frame in 0..demo::FRAMES {
            session.show(frame);
            let from = session.object().marks[&frame].pixel;
            session.nudge(bob(frame) - from);
            session.settle();
        }
        // The window would rather show the sideways position of a swing.
        draw(&mut person, Kind::Position);
        person.click("More");
        person.click("Sine wave");
        assert_eq!(doubts(&person)[0], Doubt::TwiceEachSwing, "at {size}");
        assert_eq!(count(&person, ADVICE), 1, "at {size}");
        let told = person.window.get_by_label_contains(ADVICE).rect();
        let all = person.window.ctx.content_rect();
        assert!(all.contains_rect(told), "at {size}: {told:?}");
        let height = LAPTOP.x / size.x * person.graph_height();
        assert!(height >= 250.0, "{height} at {size}");
        if size == LAPTOP_AT_200 {
            person.click("More detail");
        }
        assert!(person.sees(WHY), "at {size}");

        // There the period is the one of the swing, and nothing is said.
        let desk = &mut person.window.state_mut().desk;
        let session = desk.session_mut().unwrap();
        session.draw(Kind::Position, Way::Across);
        session.set_curve(Some(Model::Sine));
        person.look();
        assert!(!person.sees(WHY) && !person.sees(ADVICE), "at {size}");
    }
}
