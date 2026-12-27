//! What the guide saves and says, without a window.

use super::model::*;
use super::words;
use crate::model::testing::{followed, session};
use crate::model::{Kind as Drawn, Session, Unit, Way};
use tracker_core::analysis::Distance;
use tracker_core::fit::{Doubt, Model};
use tracker_core::geom::{Measured, Point};
use tracker_core::practicals::{Kind, Practical, find};

fn practical(key: &str) -> &'static Practical {
    find(key).unwrap()
}

fn set_length(session: &mut Session) {
    session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
    session.length_text = "2".into();
    session.set_length();
}

/// A throw that is followed to its end with a curve through it.
fn thrown(gone: std::ops::Range<usize>) -> Session {
    let mut session = followed(gone);
    set_length(&mut session);
    session.draw(Drawn::Position, Way::Up);
    session.set_curve(Some(Model::Parabola));
    Guide::choose(&mut session, Some("free fall")).unwrap();
    session
}

fn clip(value: f64) -> Kept {
    Kept {
        clip: format!("{value}.mp4"),
        value,
        own: 0.02,
        shared: 0.004,
        misses: false,
        short: 0.0,
        is_unsure: false,
        is_doubtful: false,
        doubts: Vec::new(),
        filmed_at: None,
        warnings: Vec::new(),
        left_out: false,
    }
}

#[test]
fn every_step_is_read_from_the_project() {
    let mut session = session();
    assert!(Now::of(&session).is_none(), "nothing is chosen");
    Guide::choose(&mut session, Some("free fall")).unwrap();
    let left = |session: &Session| Now::of(session).unwrap().next();
    assert_eq!(left(&session), [Stage::Length]);
    // The spring has no such step.
    Guide::choose(&mut session, Some("spring")).unwrap();
    assert_eq!(left(&session), [Stage::Object]);

    let mut session = thrown(60..60);
    assert_eq!(left(&session), []);
    session.set_curve(Some(Model::Line));
    assert_eq!(left(&session), [Stage::Part, Stage::Curve]);
    assert!(Now::of(&session).unwrap().found.is_none());
    // A part of the clip is chosen, whatever the curve is.
    session.show(10);
    session.start_here();
    assert_eq!(left(&session), [Stage::Curve]);
    // Across, the same curve says nothing of g.
    session.set_curve(Some(Model::Parabola));
    assert_eq!(left(&session), []);
    session.draw(Drawn::Position, Way::Across);
    assert_eq!(left(&session), [Stage::Curve]);
}

#[test]
fn a_chosen_practical_of_a_newer_version_is_no_reason_to_stop() {
    let mut session = session();
    Guide::choose(&mut session, Some("rolling")).unwrap();
    assert!(Guide::of(&session).is_ok());
    assert!(Now::of(&session).is_none());
}

#[test]
fn numbers_that_make_no_sense_are_refused() {
    let own = |own: Own| Guide {
        chosen: Some("spring".into()),
        own: vec![own],
        ..Guide::default()
    };
    let right = Own {
        practical: "spring".into(),
        typed: Some(0.2),
        half: 0.001,
        known: Some(25.0),
        earlier: vec![clip(9.8)],
        this_left_out: false,
    };
    let wrong = [
        Own {
            typed: Some(-0.2),
            ..right.clone()
        },
        Own {
            half: 0.2,
            ..right.clone()
        },
        Own {
            half: -0.1,
            ..right.clone()
        },
        Own {
            typed: None,
            ..right.clone()
        },
        Own {
            known: Some(0.0),
            ..right.clone()
        },
        Own {
            earlier: vec![clip(-9.8)],
            ..right.clone()
        },
        Own {
            earlier: vec![Kept {
                own: -1.0,
                ..clip(9.8)
            }],
            ..right.clone()
        },
        Own {
            earlier: vec![clip(9.8); 50],
            ..right.clone()
        },
        Own {
            earlier: vec![Kept {
                filmed_at: Some(0.0),
                ..clip(9.8)
            }],
            ..right.clone()
        },
    ];
    let read = |guide: &Guide| {
        let mut session = session();
        session.set_part(KEY, "test", guide).unwrap();
        Guide::of(&session).is_ok()
    };
    assert!(read(&own(right)));
    for wrong in wrong {
        let guide = own(wrong);
        assert!(!read(&guide), "{guide:?}");
    }
}

#[test]
fn a_length_and_a_mass_read_in_the_usual_units() {
    for (kind, text, value) in [
        (Kind::Length, "0.7", 0.7),
        (Kind::Length, "70 cm", 0.7),
        (Kind::Length, "2mm", 0.002),
        (Kind::Mass, "0,2", 0.2),
        (Kind::Mass, "8.2 g", 0.0082),
        (Kind::Mass, "1.5kg", 1.5),
        (Kind::Mass, "0,125 kg", 0.125),
    ] {
        let read = read(kind, text, "200 g").unwrap();
        assert!((read / value - 1.0).abs() < 1e-12, "{text}: {read}");
    }
    // What is typed is what is shown again.
    assert_eq!(read(Kind::Mass, "8.2 g", "").unwrap().to_string(), "0.0082");
    for text in ["", "g", "-3 g", "0", "2 lb", "2 m", "nan", "inf", "1,200 g"] {
        assert!(read(Kind::Mass, text, "200 g").is_err(), "{text}");
    }
    let known = |text| read_known(practical("free fall"), text);
    assert_eq!(known("9.81 m s⁻²"), Ok(9.81));
    assert_eq!(known(" 9,8 "), Ok(9.8));
    assert!(known("ten").unwrap_err().contains("such as 9.81"));
}

#[test]
fn agrees_is_said_only_when_nothing_speaks_against_it() {
    let g = practical("free fall");
    let fine = Whole {
        result: Measured::new(9.79, 0.04),
        misses: false,
        limit: Some(0.0),
        is_doubtful: false,
        may_be_small: false,
        count: 1,
        is_from_clips: false,
        shared: 0.0,
    };
    let told = |whole: &Whole, known| words::comparison(g, whole, known, false);
    let agrees = "Your g agrees with 9.81 within the ±.";
    assert_eq!(told(&fine, 9.81), agrees);
    let warned = words::comparison(g, &fine, 9.81, true);
    assert!(warned.starts_with(agrees) && warned.contains("Read the warnings"));
    let off = told(&fine, 9.5);
    assert!(off.contains("does not agree") && off.contains("3.1 % higher"));
    let small = Whole {
        may_be_small: true,
        ..fine.clone()
    };
    let loose = told(&small, 9.5);
    assert!(loose.contains("the ± may be too small"), "{loose}");
    let all = [
        Whole {
            misses: true,
            ..fine.clone()
        },
        Whole {
            is_doubtful: true,
            ..fine.clone()
        },
        Whole {
            limit: Some(0.02),
            ..fine.clone()
        },
        Whole {
            limit: None,
            ..fine.clone()
        },
    ];
    for whole in all {
        let told = told(&whole, 9.81);
        assert!(!told.contains("Your g agrees"), "{told}");
        assert!(
            told.contains("less than") || told.contains("0.2 % lower"),
            "{told}"
        );
    }
}

/// It went out of sight, so the places before that are in doubt.
#[test]
fn what_makes_the_points_doubtful_makes_the_comparison_wait() {
    let fall = practical("free fall");
    assert!(!is_doubtful(&thrown(60..60), fall));
    let session = thrown(30..40);
    assert!(!session.to_check().is_empty());
    assert!(is_doubtful(&session, fall));
    let kept = Now::of(&session).unwrap().kept(&session).unwrap();
    assert!(kept.is_doubtful && !kept.warnings.is_empty(), "{kept:?}");

    // A length at another distance puts g out, but no time.
    let mut session = thrown(60..60);
    let (line, motion) = (2.5, 2.0);
    session
        .set_distance(Distance::Other { line, motion })
        .unwrap();
    assert!(is_doubtful(&session, fall));
    assert!(!is_doubtful(&session, practical("spring")));
}

#[test]
fn one_doubtful_clip_makes_the_average_doubtful_unless_it_is_left_out() {
    let odd = Kept {
        is_doubtful: true,
        misses: true,
        short: 0.02,
        warnings: vec!["Lost.".into()],
        ..clip(9.9)
    };
    let mut clips = vec![clip(9.78), clip(9.82), odd];
    let all = whole(&clips).unwrap();
    assert!(all.is_doubtful && all.misses && all.limit == Some(0.02));
    assert_eq!(
        words::of_clips(&clips),
        ["There are warnings in the list, at clip 3."]
    );
    clips[2].left_out = true;
    let two = whole(&clips).unwrap();
    assert!(!two.is_doubtful && !two.misses && two.limit == Some(0.0));
    assert!((two.result.value - 9.8).abs() < 1e-9 && two.count == 2);
    assert!(words::of_clips(&clips).is_empty());
    // One clip has no average.
    clips[1].left_out = true;
    assert_eq!(whole(&clips), None);
    // The same video twice is one measurement.
    let twice = [clip(9.8), clip(9.8)];
    assert!(words::of_clips(&twice)[0].contains("the same name"));
}

/// More clips do not shrink the error of the one ruler in all of them.
#[test]
fn what_all_clips_share_stays_in_the_average() {
    let clips: Vec<Kept> = (0..20)
        .map(|k| clip(9.8 + 0.001 * f64::from(k % 3)))
        .collect();
    let whole = whole(&clips).unwrap();
    assert!(whole.result.sigma > 0.004 * 9.8, "{whole:?}");
    let told = words::average(practical("free fall"), &whole);
    assert!(
        told.contains("± 0.077 m s⁻² of it is shared by all clips"),
        "{told}"
    );
}

#[test]
fn going_on_keeps_this_clip_and_its_warnings() {
    let mut session = thrown(30..40);
    Guide::change(&mut session, "test", |own| {
        own.known = Some(9.81);
        own.this_left_out = true;
        Ok(())
    })
    .unwrap();
    let now = Now::of(&session).unwrap();
    let next = Guide::and_this(&session).unwrap();
    let own = next.own(now.practical);
    assert_eq!((own.known, own.this_left_out), (Some(9.81), false));
    assert_eq!(own.earlier.len(), 1);
    assert!(own.earlier[0].left_out && !own.earlier[0].warnings.is_empty());
    assert_eq!(next.chosen.as_deref(), Some("free fall"));
}

/// The graph says it only of the open clip, and slow motion shows nowhere in the list.
#[test]
fn what_is_known_of_earlier_clips_still_counts() {
    let mut clips = vec![clip(9.78), clip(9.82), clip(9.8)];
    let plain = whole(&clips).unwrap();
    assert!(!plain.may_be_small && plain.limit == Some(0.0));
    assert_eq!(words::small_clips(&clips, 2), None);
    clips[1].doubts = vec![Doubt::TooShort];
    assert!(whole(&clips).unwrap().may_be_small);
    assert!(words::small_clips(&clips, 2).unwrap().contains("clip 2."));
    // The open one says it itself.
    assert_eq!(words::small_clips(&clips, 1), None);

    clips[1].filmed_at = Some(240.0);
    assert!(words::of_clips(&clips)[0].contains("slow motion"));
    clips[1].is_unsure = true;
    assert_eq!(whole(&clips).unwrap().limit, None);
    clips[1].left_out = true;
    assert_eq!(
        whole(&clips).unwrap(),
        whole(&[clip(9.78), clip(9.8)]).unwrap()
    );
    assert!(words::of_clips(&clips).is_empty() && words::small_clips(&clips, 2).is_none());
}

/// A curve through few points raises that doubt, and it goes on with the clip.
#[test]
fn a_clip_keeps_its_filming_speed_and_why_its_uncertainty_may_be_too_small() {
    let mut session = thrown(60..60);
    session.show(0);
    session.set_stretch(Some((0.0, 0.3)));
    session.set_filmed_at(Some(240.0));
    let doubts = small_doubts(&session);
    assert!(!doubts.is_empty());
    let next = Guide::and_this(&session).unwrap();
    let kept = &next.own(practical("free fall")).earlier[0];
    assert_eq!((&kept.doubts, kept.filmed_at), (&doubts, Some(240.0)));
}

#[test]
fn a_clip_taken_instead_counts_again() {
    let mut session = thrown(60..60);
    Guide::change(&mut session, "test", |own| {
        own.earlier = vec![clip(9.8)];
        own.this_left_out = true;
        Ok(())
    })
    .unwrap();
    let guide = Guide::of(&session).unwrap();
    let own = guide.without_this().own(practical("free fall"));
    assert!(!own.this_left_out && own.earlier.len() == 1);
}

/// It counts as the known length, and the ± of its corners is in the result.
#[test]
fn a_rectangle_does_in_place_of_a_length() {
    let mut session = followed(60..60);
    session.draw(Drawn::Position, Way::Up);
    session.set_curve(Some(Model::Parabola));
    Guide::choose(&mut session, Some("free fall")).unwrap();
    assert_eq!(Now::of(&session).unwrap().next(), [Stage::Length]);
    let corners = [(50.0, 300.0), (250.0, 300.0), (250.0, 100.0), (50.0, 100.0)];
    let corners = corners.map(|(x, y)| Point::new(x, y));
    session
        .set_rectangle(corners, (2.0, 2.0), Unit::Metres)
        .unwrap();
    session.settle();
    let now = Now::of(&session).unwrap();
    assert_eq!(now.next(), []);
    let found = now.found.as_ref().unwrap().as_ref().unwrap();
    let line = Now::of(&thrown(60..60)).unwrap().found.unwrap().unwrap();
    assert!((found.value / line.value - 1.0).abs() < 1e-3, "{found:?}");
    assert!(
        found.measured().sigma >= 0.8 * line.measured().sigma,
        "{found:?} {line:?}"
    );
    let why = now.kept(&session).unwrap_err();
    assert!(why.contains("rectangle"), "{why}");
}
