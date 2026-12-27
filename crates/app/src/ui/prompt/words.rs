//! What the strip says at each step.

use crate::model::{Aim, Session, Step, Tool, Trouble, advice};
use crate::ui::objects::short_name;
use crate::ui::question;
use crate::ui::screen::Screen;
use tracker_core::calibration::CalibrationError;

/// What to do now, naming the object if there are several.
pub fn words(session: &Session, screen: &Screen) -> (String, String) {
    let (title, hint) = plain_words(session, screen);
    (named(session, &title), hint)
}

/// These words with the name of the object, if there are several.
pub fn named(session: &Session, title: &str) -> String {
    if !session.has_several() {
        return title.to_owned();
    }
    naming(title, &short_name(&session.chosen_object().name))
}

fn naming(title: &str, name: &str) -> String {
    if let Some(rest) = title.strip_prefix("Tracking") {
        return format!("Tracking {name}{rest}");
    }
    if title == HAS_POINT {
        return format!("{name} has its point in this frame.");
    }
    title.replace("the object", name)
}

const HAS_POINT: &str = "This frame has its point.";
const PUT_AGAIN: &str = "Click to put it again, or move it with the arrow keys.";
const FIRST_POINT: &str = "Click the middle of the object.";
const EACH_CLICK: &str = "Each click puts a point and moves on to the next frame to mark.";
const NEXT_POINT: &str = "Click where the object is now.";

/// What to do now, and a few words of help with it.
fn plain_words(session: &Session, screen: &Screen) -> (String, String) {
    let own = |title: &str, hint: &str| (title.to_owned(), hint.to_owned());
    if session.is_following() {
        let points = so_far(session.points_used());
        let hint = match session.step_size() {
            1 => format!("{points} The graph grows as they come in."),
            // It has to look at the others, or it could lose the object between two steps.
            n => format!("{points} Every frame is looked at, and one in {n} counts."),
        };
        return ("Tracking".into(), hint);
    }
    if session.aim() == Aim::Length
        && screen.first_end.is_none()
        && let Some((title, hint)) = session.carried()
    {
        return own(title, hint);
    }
    match (session.aim(), session.trouble()) {
        (Aim::Length, _)
            if screen.first_end.is_some()
                && screen.line_before.is_some_and(|before| before.waits())
                && session.takes_length_by_click() =>
        {
            own(
                "Click the other end of a new line.",
                "Did you mean the object? Press Escape, and type the length of your line first.",
            )
        }
        (Aim::Length, _) if screen.first_end.is_some() => {
            own("Click the other end.", "Or drag from one end to the other.")
        }
        (Aim::Length, _) if session.drops_marks() => own(
            "How long is it really?",
            "The marks on the old line go with it. They no longer correct the picture.",
        ),
        (Aim::Length, _) if session.drops_rectangle() => own(
            "How long is it really?",
            "This line replaces your rectangle. A tilted camera is no longer corrected, and the axes are level again.",
        ),
        (Aim::Length, _) if session.takes_length_by_click() => own(
            "How long is it really?",
            "Type the length, then click the object.",
        ),
        (Aim::Length, _) if session.is_drafting() => {
            own("How long is it really?", "Type the length and press Enter.")
        }
        (Aim::Length, _) if session.line().is_some() => match session.same_number() {
            Some((before, now)) => (
                format!("{before} becomes {now}. Is that right?"),
                if session.can_go_to(Step::Graph) {
                    "Use the graph's menu to see other units.".into()
                } else {
                    String::new()
                },
            ),
            None => own(
                "How long is it really?",
                "To draw a new line, start away from this one.",
            ),
        },
        (Aim::Length, _) if session.project().calibration.has_rectangle() => own(
            "Lengths come from your rectangle.",
            "To use a line instead, drag along something. A tilted camera is then no longer corrected.",
        ),
        (Aim::Length, _) if session.clip.sample => own(
            "Drag along the 1 m rule, from one end to the other.",
            "In your own clip, use anything whose length you know.",
        ),
        (Aim::Length, _) => own(
            "Drag along something whose length you know.",
            "Best is something long, as far from the camera as the motion is.",
        ),
        (Aim::Object(_), _) if !session.is_in_part(session.frame()) => own(
            "This frame is outside the part you use.",
            "Click to go to the nearest frame in it, or move its ends on the tape.",
        ),
        (Aim::Object(Tool::Mark), _) if !session.would_count(session.frame()) => own(
            "This frame is between two steps.",
            "Click to go to the nearest frame that counts, or make the step size smaller.",
        ),
        (Aim::Object(_), _) if screen.is_blank() => own(
            "This frame has no picture.",
            "Go on to the next one. The graph does not need every frame.",
        ),
        (Aim::Object(_), _)
            if session.project().has_times() == Err(CalibrationError::OnePicture) =>
        {
            own(
                "Measure lengths and angles with Tools.",
                "One picture shows no motion, so there is nothing to track.",
            )
        }
        (Aim::Outline | Aim::Circle, _) => question::words(session, screen),
        (Aim::Object(Tool::Follow), _) if session.is_looking() => {
            own("Looking at what you clicked.", "")
        }
        (Aim::Object(_), Some(trouble)) if session.tool().is_none() => stopped(session, trouble),
        (Aim::Object(Tool::Mark), _) => marking(session),
        (Aim::Object(Tool::Follow), _) if session.is_stuck() => {
            own("Click the object to track it.", STUCK)
        }
        (Aim::Object(Tool::Follow), _) if !session.would_count(session.frame()) => own(
            "Click the object to track it from this frame on.",
            "This frame is between two steps, so the graph goes on at the next one that counts.",
        ),
        (Aim::Object(Tool::Follow), _) if session.is_done(Step::Object) => own(
            "Click the object to track it from this frame on.",
            "Points before this frame are kept.",
        ),
        (Aim::Object(Tool::Follow), _) => own(
            "Click the object to track it.",
            "Wrong circle? Drag from the object's middle to its edge.",
        ),
        (Aim::Nothing | Aim::InHand, _) if session.project().has_times().is_err() => {
            match session.clip.last() {
                0 => own(
                    "One picture shows no motion.",
                    "Measure lengths and angles with Tools.",
                ),
                _ => own(
                    "Set the times of the pictures.",
                    "There is no graph and no speed until then.",
                ),
            }
        }
        (Aim::Nothing | Aim::InHand, _) => {
            own("Here is your graph.", "Click a point to see that moment.")
        }
    }
}

/// Why marking by hand is now the button to press.
const STUCK: &str = "That click found no more points. Mark the rest by hand.";

/// All that [`marking`] can say, with more points than most clips have frames.
pub fn while_marking() -> [(String, String); 3] {
    let own = |title: &str, hint: String| (title.to_owned(), hint);
    [
        own(FIRST_POINT, EACH_CLICK.into()),
        own(HAS_POINT, PUT_AGAIN.into()),
        own(NEXT_POINT, go_on(10_000)),
    ]
}

fn go_on(points: usize) -> String {
    format!("{} Arrow keys move the last one.", so_far(points))
}

fn marking(session: &Session) -> (String, String) {
    let marks = &session.object().marks;
    let points = session.points_used();
    let (title, hint) = if points == 0 {
        (FIRST_POINT, EACH_CLICK.into())
    } else if marks.contains_key(&session.frame()) {
        (HAS_POINT, PUT_AGAIN.into())
    } else {
        (NEXT_POINT, go_on(points))
    };
    (title.into(), hint)
}

fn stopped(session: &Session, trouble: Trouble) -> (String, String) {
    let time = session.clock(trouble.frame);
    let title = format!("Tracking stopped at {time}. {}", trouble.why);
    // The bar below says what to check, and what to do with a place that is on show.
    if session.to_check().contains(&session.frame()) {
        return (title, String::new());
    }
    let hint = if session.is_stuck() {
        STUCK
    } else {
        advice(trouble.why)
    };
    // The places to check come first. There is no room to ask for both.
    let blur = session.if_blurred();
    let blur = blur.filter(|_| session.to_check().is_empty());
    (title, in_one([hint, blur.unwrap_or_default()]))
}

/// These sentences one after another, without the empty ones.
pub fn in_one<const N: usize>(said: [&str; N]) -> String {
    let said = said.into_iter().filter(|words| !words.is_empty());
    said.collect::<Vec<_>>().join(" ")
}

fn so_far(points: usize) -> String {
    match points {
        1 => "1 point so far.".into(),
        n => format!("{n} points so far."),
    }
}

#[cfg(test)]
mod tests {
    use super::{HAS_POINT, naming, words};
    use crate::model::testing::{circle, place, session};
    use crate::model::{Session, Tool};
    use crate::ui::screen::Screen;

    #[test]
    fn the_strip_says_which_object_is_tracked_or_marked() {
        let said = |s: &Session| words(s, &Screen::default()).0;
        let mut s = session();
        s.skip_length();
        s.use_tool(Some(Tool::Mark));
        s.click(3, place(3));
        s.use_tool(None);
        s.add_object();
        s.use_tool(Some(Tool::Follow));
        assert_eq!(said(&s), "Click Object B to track it.");
        s.track(5, circle(place(5)));
        assert_eq!(said(&s), "Tracking Object B");
        s.use_tool(Some(Tool::Mark));
        s.click(5, place(5));
        s.show(5);
        assert_eq!(said(&s), "Object B has its point in this frame.");
    }

    #[test]
    fn what_is_said_names_the_object_if_there_are_several() {
        for (title, named) in [
            ("Tracking", "Tracking Ball"),
            (
                "Tracking stopped at 0.50 s. The outline has reached the edge of the picture.",
                "Tracking Ball stopped at 0.50 s. The outline has reached the edge of the picture.",
            ),
            (HAS_POINT, "Ball has its point in this frame."),
            ("Click where the object is now.", "Click where Ball is now."),
            ("Which circle is the object?", "Which circle is Ball?"),
            ("Is this the object?", "Is this Ball?"),
            ("Here is your graph.", "Here is your graph."),
        ] {
            assert_eq!(naming(title, "Ball"), named);
        }
    }
}
