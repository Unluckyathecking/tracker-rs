use super::*;
use crate::model::testing::{FRAMES, opened, tracked};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::project::{Mark, TrackedObject};

/// Falls to the ground at 180 pixels a second and comes up at 120, a third of the way from
/// frame 29 to frame 30.
fn bounced(frames: impl IntoIterator<Item = usize>) -> Session {
    let ground = 29.0 + 1.0 / 3.0;
    let mark = |frame: usize| {
        let late = frame as f64 - ground;
        let y = 400.0 - if late < 0.0 { -3.0 * late } else { 2.0 * late };
        let pixel = Point::new(100.0 + frame as f64, y);
        let mark = Mark {
            pixel,
            ..tracked(frame, 0, 0)
        };
        (frame, mark)
    };
    let mut opened = opened();
    opened.project.objects.push(TrackedObject {
        marks: frames.into_iter().map(mark).collect(),
        ..TrackedObject::new("Ball")
    });
    Session::new(opened)
}

#[test]
fn what_can_be_marked_goes_by_the_points() {
    let mut session = bounced((5..FRAMES - 5).filter(|n| !(28..31).contains(n)));
    let mut at = |frame| {
        session.show(frame);
        let here = model::here(&session);
        [here.between, here.during].map(|b| b.map(|b| (b.before, b.after)))
    };
    assert_eq!(at(4), [None, None]);
    assert_eq!(at(5), [Some((5, 6)), None]);
    assert_eq!(at(10), [Some((10, 11)), Some((9, 11))]);
    assert_eq!(at(27), [Some((27, 31)), Some((26, 31))]);
    assert_eq!(at(29), [Some((27, 31)), None]);
    assert_eq!(at(FRAMES - 6), [None, None]);
}

#[test]
fn nothing_is_offered_that_would_be_refused() {
    let mut session = bounced(0..FRAMES);
    session.mark_bounce(Bounce::after(29), None).unwrap();
    for frame in 0..FRAMES {
        session.show(frame);
        let here = model::here(&session);
        for bounce in [here.between, here.during].into_iter().flatten() {
            session.mark_bounce(bounce, None).unwrap();
            session.undo();
        }
        assert_eq!(here.between.is_none(), [29, FRAMES - 1].contains(&frame));
    }
}

#[test]
fn places_are_named_by_what_was_seen() {
    let session = bounced((0..FRAMES).filter(|n| *n != 40));
    let place = |before, after| model::place(session.object(), Bounce { before, after });
    assert_eq!(place(28, 29), "between frames 28 and 29");
    assert_eq!(place(28, 30), "in frame 29");
    assert_eq!(place(39, 41), "between frames 39 and 41");
    assert_eq!(place(20, 25), "between frames 20 and 25");
}

#[test]
fn a_proposal_is_only_marked_when_it_is_accepted() {
    let mut session = bounced(0..FRAMES);
    let mut tool = Bounces::default();
    let known = tool.known(&session);
    assert!(session.object().bounces.is_empty() && known.marked.is_empty());
    let [proposal] = known.proposed[..] else {
        panic!("{:?}", known.proposed);
    };
    assert_eq!(proposal.bounce, Bounce::after(29));
    session.mark_bounce(proposal.bounce, None).unwrap();
    let known = tool.known(&session);
    assert!(known.proposed.is_empty());
    let lines = model::lines(&session, &known.marked[0]);
    assert!(lines[0].starts_with("Speed just before: "), "{lines:?}");
    assert!(
        lines[..3].iter().all(|line| line.contains('±')),
        "{lines:?}"
    );
    let ratio = known.marked[0].ratio.unwrap();
    assert!((ratio.value - 2.0 / 3.0).abs() < 1e-6);
}

/// They are worked out once for each state of the project, and not at every picture.
#[test]
fn nothing_is_worked_out_twice() {
    let mut session = bounced(0..FRAMES);
    let mut tool = Bounces::default();
    tool.known(&session);
    // This would be gone if it were worked out again.
    let (_, known) = tool.known.as_mut().unwrap();
    known.proposed.clear();
    session.show(12);
    assert!(tool.known(&session).proposed.is_empty());
    session.mark_bounce(Bounce::after(10), None).unwrap();
    assert!(!tool.known(&session).proposed.is_empty());
}

/// Enter takes the first tool that is found, and this one is near the top of the list.
#[test]
fn no_word_for_another_tool_leads_here() {
    let words = |tool: &dyn Plugin| {
        let text = format!("{} {} {}", tool.name(), tool.search(), tool.about());
        text.to_lowercase()
    };
    let mine = words(&Bounces::default());
    for tool in super::super::all() {
        if tool.key() == model::KEY {
            continue;
        }
        let theirs = words(&*tool);
        let theirs = theirs.split(|c: char| !c.is_alphanumeric());
        // Someone who looks for a bounce means this tool.
        let is_told = |word: &&str| word.len() > 3 && !["bounce", "that"].contains(word);
        for word in theirs.filter(is_told) {
            assert!(!mine.contains(word), "{word} is for {}", tool.name());
        }
    }
}

#[test]
fn points_in_a_marked_gap_are_counted() {
    let mark = Bounce {
        before: 27,
        after: 32,
    };
    let inside = |frames: std::ops::Range<usize>| {
        let mut session = bounced((0..28).chain(frames).chain(32..FRAMES));
        session.mark_bounce(mark, None).unwrap();
        session.analysis().bounces()[0].inside
    };
    assert_eq!([inside(28..28), inside(29..30), inside(28..32)], [0, 1, 4]);
}

#[test]
fn a_side_that_is_too_far_away_says_so() {
    let mut session = bounced((0..FRAMES).filter(|n| !(20..32).contains(n)));
    let mark = Bounce {
        before: 19,
        after: 32,
    };
    session.mark_bounce(mark, None).unwrap();
    let bounce = &session.analysis().bounces()[0];
    let lines = model::lines(&session, bounce);
    assert!(lines[0].contains("too far from the bounce"), "{lines:?}");
    session.undo();
    session.mark_bounce(Bounce::after(1), None).unwrap();
    let lines = model::lines(&session, &session.analysis().bounces()[0]);
    assert!(lines[0].contains("fewer than 3 points"), "{lines:?}");
}

/// Comes down and goes up again at 45°, with a known length so short that hardly anything but
/// its error counts.
fn slanted() -> (Session, f64) {
    let mut opened = opened();
    let ground = 29.0 + 1.0 / 3.0;
    let mark = |frame: usize| {
        let late = frame as f64 - ground;
        let pixel = Point::new(200.0 + 2.0 * late, 400.0 - 2.0 * late.abs());
        let mark = Mark {
            pixel,
            ..tracked(frame, 0, 0)
        };
        (frame, mark)
    };
    opened.project.objects.push(TrackedObject {
        marks: (0..FRAMES).map(mark).collect(),
        ..TrackedObject::new("Ball")
    });
    opened.project.calibration.scale = Some(Scale::Line {
        a: Point::new(100.0, 100.0),
        b: Point::new(110.0, 100.0),
        length: 0.1,
    });
    let part = opened.project.calibration.scale_uncertainty().unwrap();
    let mut session = Session::new(opened);
    session.mark_bounce(Bounce::after(29), None).unwrap();
    (session, part)
}

#[test]
fn the_error_of_the_scale_is_in_a_speed_as_a_whole() {
    let (session, part) = slanted();
    let known = model::Known::of(&session);
    for line in &model::lines(&session, &known.marked[0])[..2] {
        let numbers = line.split(['\u{a0}', ' ']);
        let numbers: Vec<f64> = numbers.filter_map(|word| word.parse().ok()).collect();
        let [speed, error] = numbers[..] else {
            panic!("{line}")
        };
        let real = 1.96 * part * speed;
        assert!((error / real - 1.0).abs() < 0.1, "{line}, not ± {real}");
    }
}

#[test]
fn the_ratio_is_named_as_that_of_the_vertical_speeds() {
    let mut session = bounced(0..FRAMES);
    session.mark_bounce(Bounce::after(29), None).unwrap();
    let known = model::Known::of(&session);
    let lines = model::lines(&session, &known.marked[0]);
    assert!(
        lines[2].starts_with("Vertical speed after ÷ before = 0.6"),
        "{}",
        lines[2]
    );
}

/// The speeds change by a factor of a thousand, so a unit that stayed behind would be a wrong
/// result.
#[test]
fn a_bounce_is_told_in_the_unit_that_stands_beside_it() {
    use tracker_core::notation::{Decimal, Notation, Style, Time, Units, within};
    let told = |time: Time, decimal: Decimal| {
        let units = Units {
            time,
            ..Units::default()
        };
        let style = Style::with(decimal);
        within(Notation { units, style }, || {
            let mut session = bounced(0..FRAMES);
            session
                .set_part(tracker_core::project::UNITS, "units", &units)
                .unwrap();
            session.mark_bounce(Bounce::after(29), None).unwrap();
            let bounce = session.analysis().bounces()[0].clone();
            model::lines(&session, &bounce)
        })
    };
    let number = |line: &str| -> f64 {
        let after = line.rsplit_once(": ").unwrap().1;
        let first = after.split(['\u{a0}', ' ']).next().unwrap();
        first.replace(',', ".").parse().unwrap()
    };
    let usual = told(Time::Seconds, Decimal::Point);
    let other = told(Time::Milliseconds, Decimal::Comma);
    assert_eq!(usual.len(), other.len());
    let time = |lines: &[String]| {
        let is_time = |line: &&String| line.starts_with("Time: ");
        lines.iter().find(is_time).unwrap().clone()
    };
    assert!(
        usual[0].contains("/s") && !usual[0].contains("ms"),
        "{usual:?}"
    );
    assert!(other[0].contains("ms"), "{other:?}");
    assert!(time(&usual).ends_with('s') && !time(&usual).ends_with("ms"));
    assert!(time(&other).ends_with("ms"), "{other:?}");
    for (line, times) in [
        ([&usual[0], &other[0]].map(String::clone), 1e-3),
        ([time(&usual), time(&other)], 1e3),
    ] {
        let [was, now] = line.each_ref().map(|line| number(line));
        assert!((now / (was * times) - 1.0).abs() < 0.02, "{line:?}");
    }
    assert!(other.iter().all(|line| !line.contains('.')), "{other:?}");
}
