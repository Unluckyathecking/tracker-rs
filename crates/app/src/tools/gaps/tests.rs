use super::estimate::estimate;
use super::model::{empty, fill, gaps};
use super::*;
use crate::model::testing::{FRAMES, circle, opened, place, step, tracked};
use crate::model::{Job, Opened, Unit};
use calamine::{Reader, Xlsx, open_workbook_from_rs};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use throw::Coverage;
use tracker_core::analysis::Quantity;
use tracker_core::calibration::Scale;
use tracker_core::export::{Graph, Origin, clipboard, csv, png, svg, xlsx};
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{Bounce, ClipRange, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;
use tracker_core::table::{Decimal, Table, Value};

/// The made-up throws that the core tests its own uncertainties with.
#[allow(dead_code, reason = "this needs only some of it")]
#[path = "../../../../core/tests/throw/mod.rs"]
mod throw;

fn ball(marks: impl IntoIterator<Item = (usize, Mark)>) -> TrackedObject {
    TrackedObject {
        marks: marks.into_iter().collect(),
        ..TrackedObject::new("Ball")
    }
}

fn with(object: TrackedObject) -> Session {
    let mut opened = opened();
    opened.project.objects.push(object);
    Session::new(opened)
}

/// Followed from one click through the whole clip, but not found in these frames.
fn without(missing: &[usize]) -> Session {
    let there = (0..FRAMES).filter(|n| !missing.contains(n));
    with(ball(there.map(|n| (n, tracked(n, 0, 0)))))
}

/// Open the clip again with a changed project.
fn change(session: &mut Session, change: impl FnOnce(&mut Project)) {
    let mut project = session.project().clone();
    change(&mut project);
    *session = Session::new(Opened {
        clip: session.clip.clone(),
        project,
        file: None,
        recovered: None,
    });
}

/// The estimates on show, as the window works them out.
fn shown(session: &Session) -> Vec<Place> {
    let tool = Gaps::default();
    tool.look(session);
    let looked = tool.looked.borrow();
    estimates(&looked).copied().collect()
}

fn frames(session: &Session) -> Vec<usize> {
    shown(session).iter().map(|place| place.at.frame).collect()
}

/// As the window does after every change.
fn catch_up(session: &mut Session) {
    let found = Gaps::default().estimates(session);
    session.set_estimates(found.into_iter().collect());
}

fn gap(after: usize, before: usize) -> Gap {
    Gap {
        after,
        before,
        first: after + 1,
        last: before - 1,
        missing: before - after - 1,
    }
}

/// What the note under the results counts.
fn told_missing(session: &Session) -> usize {
    let mut notes = session.analysis().notes.iter();
    let note = notes.find(|note| note.contains("between the first and last point"));
    note.map_or(0, |note| {
        note.split_once(' ').unwrap().0.parse().expect("a number")
    })
}

fn check_gaps(session: &Session, wanted: &[Gap]) {
    let found = gaps(session);
    assert_eq!(found, wanted);
    let missing: usize = found.iter().map(|gap| gap.missing).sum();
    assert_eq!(missing, told_missing(session));
}

#[test]
fn every_gap_is_listed_and_the_note_counts_the_same_frames() {
    check_gaps(&without(&[10, 11, 12, 20, 59]), &[gap(9, 13), gap(19, 21)]);
    check_gaps(&without(&[]), &[]);
    let names: Vec<_> = [gap(9, 13), gap(19, 21)].iter().map(Gap::name).collect();
    assert_eq!(names, ["Frames 10 to 12", "Frame 20"]);
}

#[test]
fn frames_that_nobody_wanted_are_no_gap() {
    let mut session = without(&[10, 11, 12, 13, 14, 20]);
    change(&mut session, |p| {
        p.objects[0].left_out = [10, 12, 14, 20, 30].into();
    });
    let found = Gap {
        first: 11,
        last: 13,
        missing: 2,
        ..gap(9, 15)
    };
    check_gaps(&session, &[found]);
    assert_eq!(found.name(), "2 of the frames 11 to 13");
    // One that was left out was left out for a reason.
    fill(&mut session, &found).unwrap();
    assert_eq!(frames(&session), [11, 13]);

    let mut session = without(&[10, 11, 12, 13, 21]);
    change(&mut session, |p| {
        p.range = Some(ClipRange {
            start: 0,
            end: FRAMES - 1,
            step: 2.try_into().unwrap(),
        });
    });
    let found = Gap {
        first: 10,
        last: 12,
        missing: 2,
        ..gap(8, 14)
    };
    check_gaps(&session, &[found]);
}

#[test]
fn only_frames_that_were_searched_are_missing_beside_a_point_put_by_hand() {
    let by_hand = |n: usize| (n, Mark::by_hand(n as f64 / 60.0, place(n), 12.0));
    let mut session = with(ball([
        by_hand(0),
        by_hand(10),
        (20, tracked(20, 20, 0)),
        (21, tracked(21, 20, 0)),
    ]));
    check_gaps(&session, &[]);
    change(&mut session, |p| p.objects[0].missed = [5, 15, 17].into());
    let found = Gap {
        first: 15,
        last: 17,
        missing: 2,
        ..gap(10, 20)
    };
    check_gaps(&session, &[found]);
    let why = fill(&mut session, &found).unwrap_err();
    assert!(why.contains("different clicks"), "{why}");
}

#[test]
fn a_gap_is_filled_only_when_asked_for_and_can_be_emptied() {
    let mut session = without(&[20, 21, 30]);
    let [first, other] = gaps(&session)[..] else {
        panic!("{:?}", gaps(&session));
    };
    assert!(shown(&session).is_empty());
    let before = session.project().clone();
    fill(&mut session, &first).unwrap();
    assert_eq!(frames(&session), [20, 21]);
    assert!(session.is_unsaved());
    let filled = session.project().clone();
    session.undo();
    assert_eq!(session.project(), &before);
    assert!(shown(&session).is_empty());
    session.redo();
    assert_eq!(session.project(), &filled);
    fill(&mut session, &other).unwrap();
    assert_eq!(frames(&session), [20, 21, 30]);
    empty(&mut session, &other).unwrap();
    empty(&mut session, &first).unwrap();
    assert_eq!(session.project(), &before);
}

#[test]
fn an_estimate_is_close_to_where_the_object_was() {
    let mut session = without(&[20, 21, 22]);
    change(&mut session, |p| {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(100.0, 0.0));
        p.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
        // So that no point is the zero, and each has the error of its click.
        p.calibration.origin = Some(Point::new(0.0, 0.0));
    });
    let found = gaps(&session)[0];
    fill(&mut session, &found).unwrap();
    let analysis = session.analysis();
    let beside = |quantity| analysis.value(&analysis.rows[19], quantity).unwrap().sigma;
    for Place { pixel, at } in shown(&session) {
        let truth = place(at.frame);
        assert!(pixel.distance(truth) < 0.05);
        assert_eq!(at.time, at.frame as f64 / 60.0);
        for (value, truth, quantity) in [
            (at.x, truth.x / 100.0, Quantity::X),
            (at.y, -truth.y / 100.0, Quantity::Y),
        ] {
            assert!((value.value - truth).abs() < 1.96 * value.sigma);
            assert!(value.sigma > 0.95 * beside(quantity), "{value:?}");
        }
    }
}

/// It holds frames that nobody has agreed to fill.
#[test]
fn a_gap_that_has_grown_has_to_be_asked_for_again() {
    for beside in [19, 22] {
        let mut session = without(&[20, 21]);
        let found = gaps(&session)[0];
        fill(&mut session, &found).unwrap();
        session.show(beside);
        session.remove_point();
        assert_eq!(gaps(&session)[0].missing, 3);
        assert!(shown(&session).is_empty(), "{beside}");
        // Whoever still has the old one on the screen changes nothing.
        let before = session.project().clone();
        assert!(fill(&mut session, &found).is_err());
        assert_eq!(session.project(), &before);
        session.undo();
        assert_eq!(frames(&session), [20, 21]);
    }
}

/// Even if the new run misses the same frames, nobody has seen how that gap looks now.
#[test]
fn a_gap_that_is_followed_again_has_to_be_asked_for_again() {
    let mut session = without(&[20, 21, 40, 41]);
    for found in gaps(&session) {
        fill(&mut session, &found).unwrap();
    }
    assert_eq!(frames(&session), [20, 21, 40, 41]);
    let aside = Point::new(0.3, 0.2);
    session.show(30);
    session.track(30, circle(place(30) + aside));
    let run = match session.take_jobs()[..] {
        [.., Job::Follow { run, .. }] => run,
        ref other => panic!("{other:?}"),
    };
    for frame in 30..FRAMES {
        let mut mark = tracked(frame, 30, run);
        mark.pixel = mark.pixel + aside;
        let found = match [40, 41].contains(&frame) {
            true => Err(tracker_core::track::Miss::Unlike),
            false => Ok(mark),
        };
        session.follow_step(&step(frame, found));
    }
    session.follow_ended();
    session.caught_up();
    let again: Vec<Gap> = gaps(&session);
    assert!(again.contains(&gap(39, 42)), "{again:?}");
    assert_eq!(frames(&session), [20, 21]);
}

/// Following may have gone wrong around a miss.
#[test]
fn estimates_wait_until_the_places_beside_them_are_checked() {
    let mut session = without(&[20, 21]);
    let found = gaps(&session)[0];
    fill(&mut session, &found).unwrap();
    let before = shown(&session);
    for (doubted, why) in [
        (&[19][..], "The place in frame 19 may be wrong"),
        (&[17, 18, 19, 22], "Some places from frame 17 to 22 may be"),
    ] {
        change(&mut session, |p| {
            p.objects[0].to_check = doubted.iter().copied().collect();
        });
        assert!(shown(&session).is_empty());
        let refused = estimate(&session, &found).unwrap_err();
        assert!(refused.contains(why), "{refused}");
        change(&mut session, |p| p.confirm(0, doubted));
        assert_eq!(shown(&session), before);
    }
    // A missing frame is no place to check, and following marks it too.
    change(&mut session, |p| {
        p.objects[0].to_check = [20, 21].into();
    });
    assert_eq!(frames(&session), [20, 21]);
    // The estimates follow the other places.
    change(&mut session, |p| {
        p.objects[0].marks.get_mut(&30).unwrap().pixel.y += 0.02;
    });
    assert_ne!(shown(&session)[0].pixel, before[0].pixel);
}

#[test]
fn a_gap_that_is_not_safe_says_why_and_changes_nothing() {
    let kept = |frame: &usize| !(20..23).contains(frame);
    // Turned back somewhere in the gap.
    let bounced = |frame: usize| {
        let mut mark = tracked(frame, 0, 0);
        if frame > 21 {
            mark.pixel.x = 2.0 * place(22).x - mark.pixel.x;
        }
        (frame, mark)
    };
    let from_two = |frame: usize| (frame, tracked(frame, 0, u32::from(frame > 21)));
    let far = [(0, tracked(0, 0, 0)), (55, tracked(55, 0, 0))];
    let mut ruler = without(&[20, 21]);
    let marks = (0..7).map(|n| Point::new(320.0, 440.0 - 66.0 * f64::from(n)));
    let marks: Vec<Point> = marks.collect();
    change(&mut ruler, |p| {
        p.calibration = p.calibration.with_marks(&marks, 0.1).unwrap().calibration;
    });
    let mut tilted = without(&[20, 21]);
    let corners = [
        (100.0, 400.0),
        (400.0, 380.0),
        (390.0, 120.0),
        (110.0, 100.0),
    ];
    let corners = corners.map(|(x, y)| Point::new(x, y));
    tilted
        .set_rectangle(corners, (1.0, 0.9), Unit::Metres)
        .unwrap();
    for (mut session, why) in [
        (without(&[2, 3]), "needs at least 6 measured points"),
        (
            with(ball((0..FRAMES).filter(kept).map(bounced))),
            "There may have been a bounce",
        ),
        (
            with(ball((0..FRAMES).filter(kept).map(from_two))),
            "come from different clicks",
        ),
        (with(ball(far)), "This gap is too long"),
        (ruler, "marks along a ruler"),
        (tilted, "corrected with a rectangle"),
    ] {
        let found = gaps(&session)[0];
        let (before, revision) = (session.project().clone(), session.revision());
        let refused = fill(&mut session, &found).unwrap_err();
        assert!(refused.contains(why), "{refused}");
        assert!(refused.contains("by hand"), "{refused}");
        assert_eq!((session.project(), session.revision()), (&before, revision));
        assert!(shown(&session).is_empty());
    }
}

/// A fast object leaves every place to check, and each has to be looked at by itself.
#[test]
fn only_checked_places_are_used_and_only_the_nearest_have_to_be() {
    let far_off = |frames: &[usize]| {
        let mut session = without(&[20, 21]);
        change(&mut session, |p| {
            p.objects[0].to_check = (0..FRAMES).collect();
            // Wrong, but nobody has looked.
            for frame in (0..14).chain(28..FRAMES) {
                if let Some(mark) = p.objects[0].marks.get_mut(&frame) {
                    mark.pixel.y += 40.0;
                }
            }
            p.confirm(0, frames);
        });
        session
    };
    let found = gap(19, 22);
    let why = estimate(&far_off(&[]), &found).unwrap_err();
    assert!(why.contains("from frame 14 to 27 may be wrong"), "{why}");
    let why = estimate(&far_off(&[14, 15, 16, 17, 18, 19]), &found).unwrap_err();
    assert!(why.contains("from frame 22 to 27 may be wrong"), "{why}");
    let nearest: Vec<usize> = (14..20).chain(22..28).collect();
    let session = far_off(&nearest);
    let estimates = estimate(&session, &found).unwrap();
    for Place { pixel, at } in estimates.places {
        assert!(pixel.distance(place(at.frame)) < 0.1, "{pixel:?}");
    }
}

/// The numbers, the curve and the columns are those of the measured points.
#[test]
fn estimates_change_no_result() {
    let mut session = without(&[20, 21, 30]);
    session.set_curve(Some(Model::Parabola));
    let (analysis, table) = (session.analysis().clone(), session.table());
    let fit = format!("{:?}", session.fit());
    for found in gaps(&session) {
        fill(&mut session, &found).unwrap();
    }
    catch_up(&mut session);
    assert_eq!(session.analysis(), &analysis);
    assert_eq!(format!("{:?}", session.fit()), fit);
    assert_eq!(told_missing(&session), 3);

    let whole = session.table();
    assert_eq!(whole.rows(), table.rows() + 3);
    let (measured, more) = whole.columns().split_at(table.columns().len());
    for (now, before) in measured.iter().zip(table.columns()).skip(3) {
        let numbers = |c: &tracker_core::table::Column, rows: usize| -> Vec<Value> {
            (0..rows).filter_map(|row| c.value(row)).collect()
        };
        let (now_all, before_all) = (numbers(now, whole.rows()), numbers(before, table.rows()));
        assert_eq!(now_all, before_all, "{}", now.name);
        assert!(!now.is_estimate);
    }
    let names: Vec<_> = more.iter().map(|column| &column.name[..]).collect();
    assert_eq!(
        names,
        ["Estimated x", "Estimated y", "Estimated, not measured"]
    );
    // Beside the measured points these are empty, and the other way round.
    let (x, guess) = (&whole.columns()[3], &more[0]);
    for row in 0..whole.rows() {
        assert_ne!(x.value(row).is_some(), guess.value(row).is_some(), "{row}");
    }
    let frames: Vec<f64> = (0..whole.rows())
        .filter(|row| guess.value(*row).is_some())
        .map(|row| whole.columns()[0].value(row).unwrap().value())
        .collect();
    assert_eq!(frames, [20.0, 21.0, 30.0]);

    // A graph of the measured points is the same to the last letter.
    let graph = Graph {
        x: 2,
        y: 4,
        ..Graph::default()
    };
    let drawn = |table: &Table| svg(table, &graph, Decimal::Point).unwrap();
    assert_eq!(drawn(&whole), drawn(&table));
}

fn page(file: &[u8], name: &str) -> String {
    let mut book: Xlsx<_> = open_workbook_from_rs(Cursor::new(file.to_vec())).unwrap();
    let cells = book.worksheet_range(name).unwrap();
    let cells = cells.rows().flatten().map(ToString::to_string);
    cells.collect::<Vec<_>>().join("\n")
}

/// Someone else may only ever see the file.
#[test]
fn every_export_says_what_is_estimated() {
    let label = "Estimated, not measured";
    let mut session = without(&[20, 21]);
    let measured = session.table();
    let found = gaps(&session)[0];
    fill(&mut session, &found).unwrap();
    catch_up(&mut session);
    let table = session.table();
    let at = table.columns().iter().position(|c| c.name == "Estimated y");
    let of = |y| Graph {
        x: 2,
        y,
        ..Graph::default()
    };
    let graph = of(at.unwrap());
    let file = xlsx(&table, &Origin::default(), Some(&graph)).unwrap();
    let drawing = svg(&table, &graph, Decimal::Point).unwrap();
    for (what, text) in [
        ("csv", csv(&table, Decimal::Point)),
        ("the saved table", session.table_text()),
        ("clipboard", clipboard(&table, Decimal::Point)),
        ("Data", page(&file, "Data")),
        ("svg", drawing.clone()),
    ] {
        assert!(text.contains(label), "{what}: {text}");
    }
    for (what, text) in [
        ("csv", csv(&table, Decimal::Point)),
        ("About", page(&file, "About")),
    ] {
        assert!(text.contains("These are estimates"), "{what}: {text}");
        assert!(text.contains(&NOT_MEASURED[..40]), "{what}: {text}");
    }
    // Each of the two is a ring, and there is one more in the key.
    assert!(!drawing.contains("Measured"), "{drawing}");
    assert_eq!(drawing.matches("<circle").count(), 3);
    assert_eq!(drawing.matches("fill=\"#ffffff\" stroke").count(), 3);
    let plain = svg(&measured, &of(4), Decimal::Point).unwrap();
    assert!(plain.contains("Measured") && !plain.contains(label));
    let picture = |table: &Table, y| png(table, &of(y), Decimal::Point, 800).unwrap();
    assert_ne!(picture(&table, at.unwrap()), picture(&table, 4));

    // Once removed, there is nothing left of them.
    empty(&mut session, &found).unwrap();
    catch_up(&mut session);
    assert_eq!(session.table(), measured);
}

#[test]
fn with_several_objects_each_keeps_its_own() {
    let mut opened = opened();
    let marks = |gone: usize| {
        let there = (0..FRAMES).filter(move |n| *n != gone);
        there.map(|n| (n, tracked(n, 0, 0)))
    };
    let mut other = ball(marks(30));
    other.name = "Cart".into();
    opened.project.objects = vec![ball(marks(20)), other];
    let mut session = Session::new(opened);
    session.choose_object(0);
    let found = gaps(&session)[0];
    fill(&mut session, &found).unwrap();
    session.choose_object(1);
    assert!(shown(&session).is_empty());
    let found = gaps(&session)[0];
    fill(&mut session, &found).unwrap();
    assert_eq!(frames(&session), [30]);
    session.choose_object(0);
    assert_eq!(frames(&session), [20]);
    catch_up(&mut session);
    let text = session.table_text();
    let rows: Vec<&str> = text.lines().collect();
    // The other object was seen in that frame, so it is one row for both.
    assert_eq!(rows.len(), 1 + FRAMES);
    assert!(rows[0].contains("Estimated x (Ball)"), "{}", rows[0]);
    assert!(!rows[0].contains("Estimated x (Cart)"), "{}", rows[0]);
    let estimated = rows.iter().filter(|row| row.contains("\"yes\""));
    assert_eq!(estimated.count(), 1, "{text}");
}

/// Where the motion leaves room for a bounce.
#[test]
fn a_guess_says_so_everywhere() {
    let doubtful = |seed| {
        let mut session = without(&[20, 21]);
        let mut rng = Noise::new(seed);
        change(&mut session, |p| {
            for mark in p.objects[0].marks.values_mut() {
                mark.pixel.x += 2.0 * rng.gaussian();
                mark.pixel.y += 2.0 * rng.gaussian();
            }
        });
        let found = gaps(&session)[0];
        fill(&mut session, &found).ok()?;
        let guess = estimate(&session, &found).ok()?;
        guess.is_doubtful.then_some((session, guess))
    };
    let (mut session, guess) = (0..50).find_map(doubtful).expect("one that is too rough");
    assert!(guess.warning.contains("only a guess"), "{}", guess.warning);
    assert!(shown(&session).iter().all(|place| place.at.is_guess));
    catch_up(&mut session);
    let text = session.table_text();
    assert_eq!(text.matches("yes, only a guess").count(), 2, "{text}");
    assert!(text.contains(GUESS), "{text}");
}

/// As the file has it, and something that only a later version knows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    object: u32,
    after: usize,
    before: usize,
    from: Point,
    to: Point,
    #[serde(skip_serializing_if = "Option::is_none")]
    newer: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Part {
    asked: Vec<Entry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    newer: Option<u32>,
}

/// A file may come from anybody.
#[test]
fn a_part_that_makes_no_sense_is_not_shown_and_is_kept() {
    let session = without(&[20, 21]);
    let right = Entry {
        object: session.chosen_object().number,
        after: 19,
        before: 22,
        from: place(19),
        to: place(22),
        newer: None,
    };
    let of = |entry: Entry| Part {
        asked: vec![entry],
        newer: None,
    };
    let with_part = |part: &Part| {
        let mut session = without(&[20, 21]);
        change(&mut session, |p| p.set_part("gaps", part).unwrap());
        session
    };
    assert_eq!(frames(&with_part(&of(right.clone()))), [20, 21]);
    for part in [
        of(Entry {
            after: 22,
            ..right.clone()
        }),
        of(Entry {
            newer: Some(1),
            ..right.clone()
        }),
        Part {
            asked: vec![right.clone(); 1001],
            newer: None,
        },
        Part {
            newer: Some(1),
            ..of(right.clone())
        },
    ] {
        let mut session = with_part(&part);
        let before = session.project().clone();
        let why = Gaps::default().why_not(&session);
        assert!(why.is_some_and(|why| why.ends_with('.')));
        assert!(shown(&session).is_empty());
        let found = gaps(&session)[0];
        assert!(fill(&mut session, &found).is_err());
        assert!(empty(&mut session, &found).is_err());
        assert_eq!(session.project(), &before);
    }
    // Gaps that are not there are passed over.
    for entry in [
        Entry {
            after: 5,
            before: 6,
            ..right.clone()
        },
        Entry {
            object: 77,
            ..right.clone()
        },
        Entry {
            from: Point::new(0.0, 0.0),
            ..right
        },
    ] {
        let session = with_part(&of(entry));
        assert_eq!(Gaps::default().why_not(&session), None);
        assert!(shown(&session).is_empty());
    }
}

#[test]
fn only_so_many_gaps_are_estimated() {
    let mut opened = opened();
    let count = 10 * MOST_GAPS;
    opened.clip.times = (0..count).map(|n| n as f64 / 60.0).collect();
    opened.project.clip.frames = count;
    // The first gap has enough points before it.
    let there = (0..count).filter(|n| n % 7 != 3 || *n < 7);
    let marks = there.map(|n| (n, tracked(n, 0, 0)));
    opened.project.objects.push(ball(marks));
    let mut session = Session::new(opened);
    let all = gaps(&session);
    assert!(all.len() > MOST_GAPS);
    for found in &all[..MOST_GAPS] {
        fill(&mut session, found).unwrap();
    }
    assert_eq!(shown(&session).len(), MOST_GAPS);
    let why = fill(&mut session, &all[MOST_GAPS]).unwrap_err();
    assert!(why.contains("too many gaps"), "{why}");
    empty(&mut session, &all[0]).unwrap();
    fill(&mut session, &all[MOST_GAPS]).unwrap();
    assert_eq!(shown(&session).len(), MOST_GAPS);
}

/// Neighbouring places are often off together when they were followed.
#[test]
fn intervals_hold_for_places_that_are_off_together() {
    const RUNS: usize = 400;
    for link in [0.0, 0.45, 0.85] {
        let mut rng = Noise::new(41);
        let mut held = Coverage::default();
        let mut filled = 0;
        for _ in 0..RUNS {
            let mut marks = throw::follow_linked(0..60, 0, link, &mut rng);
            marks.retain(|(frame, _)| !(28..32).contains(frame));
            let mut project = throw::project(marks);
            // Places count from the first point, which has an error of its own.
            project.calibration.origin = None;
            let mut opened = Opened {
                project,
                ..opened()
            };
            opened.clip.times = (0..100).map(throw::time).collect();
            let session = Session::new(opened);
            let Ok(found) = estimate(&session, &gaps(&session)[0]) else {
                continue;
            };
            filled += 1;
            for Place { at, .. } in &found.places {
                let truth = throw::place(at.video_time) - throw::place(0.0);
                held.add(at.x, truth.x);
                held.add(at.y, truth.y);
            }
        }
        assert!(filled > RUNS / 2, "{filled} filled with a link of {link}");
        held.check_followed(&format!("estimates in a gap with a link of {link}"));
    }
}

/// Every tenth frame is a rhythm and no hole, and one more or less is no hole either.
#[test]
fn only_a_break_in_the_rhythm_of_marking_by_hand_is_a_hole() {
    let holes = |frames: &[usize]| {
        let put = |n: &usize| (*n, Mark::by_hand(*n as f64 / 60.0, place(*n), 12.0));
        super::model::passed_over(&with(ball(frames.iter().map(put))))
    };
    assert!(holes(&[0, 10, 20, 30]).is_empty());
    assert!(holes(&[0, 10, 21, 30]).is_empty());
    assert!(holes(&[0]).is_empty());
    assert!(holes(&[]).is_empty());
    assert_eq!(holes(&[0, 1, 2, 4, 5]), [(3, 3)]);
    assert_eq!(holes(&[0, 1, 9]), [(2, 8)]);
    // Every frame without a point is named, whatever the rhythm.
    assert_eq!(holes(&[0, 5, 10, 25, 30]), [(11, 24)]);
    assert_eq!(holes(&[0, 5, 10, 15, 23, 28]), [(16, 22)]);
    // Two holes with one point between them.
    assert_eq!(holes(&[0, 1, 2, 3, 7, 11, 12, 13]), [(4, 6), (8, 10)]);
    // From some frame on only every fifth was marked, or was until then.
    assert!(holes(&[0, 2, 4, 6, 11, 16, 21]).is_empty());
    assert!(holes(&[0, 2, 4, 6, 11, 16]).is_empty());
    assert!(holes(&[0, 5, 10, 12, 14, 16]).is_empty());
    assert_eq!(holes(&[0, 2, 4, 6, 11, 16, 31, 36, 41]), [(17, 30)]);
}

#[test]
fn a_gap_with_a_marked_bounce_is_not_filled_across_it() {
    let missing: Vec<usize> = (30..34).collect();
    let mut session = without(&missing);
    let gap = gaps(&session)[0];
    assert!(estimate(&session, &gap).is_ok());
    let bounce = |before, after| Bounce { before, after };
    session.mark_bounce(bounce(29, 34), None).unwrap();
    let why = estimate(&session, &gap).unwrap_err();
    assert!(why.starts_with("A bounce is marked in this gap"), "{why}");
    session.undo();
    // One beside the gap only takes away the points beyond it.
    session.mark_bounce(bounce(15, 16), None).unwrap();
    assert!(estimate(&session, &gap).is_ok());
}
