//! What the numbers come to, without a window.

use super::model::{Chosen, Half, Over, Saved, Shown, Sign, View};
use super::work::{Found, Question, about, equation, in_own_units, numbers};
use super::*;
use crate::model::testing::{followed, session};
use tracker_core::fit::Model;
use tracker_core::notation::{self, Decimal, Notation, Style, Time, Units};
use tracker_core::project::Project;

/// A pendulum by hand: lengths and periods with g = 9.81, each off by a little.
const PENDULUM: &str = "Length (m)\tPeriod (s)\t± (s)\n\
    0.20\t0.91\t0.03\n0.40\t1.26\t0.03\n0.60\t1.56\t0.03\n0.80\t1.78\t0.03\n1.00\t2.02\t0.03";

fn saved(text: &str) -> Saved {
    let mut saved = Saved::default();
    saved.set_text(text);
    saved
}

fn view(saved: &Saved) -> View {
    let shown = Shown::of(saved.clone());
    shown.view.expect("a table").expect("a graph")
}

fn why_no_view(saved: &Saved) -> String {
    let shown = Shown::of(saved.clone());
    shown.view.expect("a table").expect_err("no graph")
}

fn fitted(curve: &Chosen, view: &View) -> Found {
    let question = Question::of(curve, view).unwrap();
    question.answer(&|| true).unwrap()
}

fn typed(text: &str) -> Chosen {
    Chosen::Typed(text.into())
}

fn all_notes(view: &View) -> String {
    let notes: Vec<&str> = view.notes.iter().map(|(note, _)| note.as_str()).collect();
    notes.join("\n")
}

#[test]
fn a_text_comes_back_as_it_was() {
    for text in ["", "1", "1\t2\n", "\n\na,b;c  d\t\t\n1\t", PENDULUM] {
        assert_eq!(saved(text).text(), text);
    }
    for length in [254, 255, 256, 509, 510, 511, 5000] {
        let long = "±".repeat(length);
        for text in [long.clone(), format!("{long}\t{long}\t\n\t{long}\n1")] {
            let saved = saved(&text);
            assert_eq!(saved.text(), text, "{length}");
            let pieces = saved.lines.iter().flatten();
            assert!(pieces.map(|p| p.chars().count()).all(|count| count <= 255));
        }
    }
    assert_eq!(saved(""), Saved::default());
    assert_eq!(
        model::tidy("a\r\nb\rc\u{200b}\u{7}\td"),
        "a\nb\nc\u{fffd}\u{fffd}\td"
    );
    assert_eq!(model::tidy("\u{feff}1"), "1");
}

#[test]
fn a_pendulum_by_hand_gives_g_with_units() {
    let view = view(&saved(PENDULUM));
    assert_eq!((view.columns, view.halves), ([0, 1], [None, Some(2)]));
    assert_eq!(view.across.label(), "Length (m)");
    assert_eq!(view.up.label(), "Period (s)");
    assert!(view.notes.is_empty(), "{:?}", view.notes);
    // T² = 4π² L / g, so T = a √L with a = 2.006 s per root of a metre.
    let root = typed("a*sqrt(x)");
    let found = fitted(&root, &view);
    let a = found.fit.parameters[0];
    assert!((a.value - 2.006).abs() < 1.96 * a.sigma, "{a:?}");
    // A half-width of 0.03 on five points: never surer than the points allow.
    let least = 0.03 / 1.96 / 3.0_f64.sqrt();
    assert!(a.sigma >= 0.999 * least, "{a:?} {least}");
    let (told, without) = numbers(&root, &found.fit, &view);
    assert!(
        told[0].starts_with("a = 2.0") && told[0].contains('±'),
        "{told:?}"
    );
    assert_eq!(without, ["a"], "nobody writes the root of a metre");
    // With g in the equation there is a number of its own.
    let line = Chosen::Ready(Model::Line);
    let (told, without) = numbers(&line, &fitted(&line, &view).fit, &view);
    assert!(
        told[0].starts_with("Intercept a = ") && told[0].ends_with(" s"),
        "{told:?}"
    );
    assert!(
        told[1].starts_with("Gradient b = ") && told[1].ends_with(" s m⁻¹"),
        "{told:?}"
    );
    assert!(without.is_empty());
}

#[test]
fn every_ready_curve_has_a_letter_for_each_number() {
    let rows = (0..60).map(|k| {
        let x = f64::from(k) * 0.1;
        format!(
            "{x}\t{}",
            1.0 + (-0.3 * x).exp() * (3.0 * x + 0.5).sin() + 0.01 * (7.0 * x).cos()
        )
    });
    let text = rows.collect::<Vec<_>>().join("\n");
    let view = view(&saved(&format!("t (s)\ty (m)\n{text}")));
    for model in Model::ALL {
        let curve = Chosen::Ready(model);
        let question = Question::of(&curve, &view).unwrap();
        let Ok(found) = question.answer(&|| true) else {
            assert_eq!(model, Model::Exponential, "it is no such curve");
            continue;
        };
        let (told, without) = numbers(&curve, &found.fit, &view);
        assert_eq!(told.len(), model.parameters().len());
        assert!(without.is_empty());
        for told in told {
            let name = told
                .split(" = ")
                .next()
                .unwrap()
                .split(' ')
                .next_back()
                .unwrap();
            assert!(
                equation(&curve).contains(name),
                "{name} in {}",
                equation(&curve)
            );
        }
    }
}

#[test]
fn without_a_half_the_words_say_that_it_rests_on_the_scatter() {
    let mut pendulum = saved(PENDULUM);
    let line = Chosen::Ready(Model::Line);
    let with = view(&pendulum);
    assert!(about(&fitted(&line, &with).fit, &with).contains("rests on your ± and on how far"));
    pendulum.half_up = Half::None;
    let without = view(&pendulum);
    assert!(!without.has_half());
    let fit = fitted(&line, &without).fit;
    assert!(fit.is_known());
    let told = about(&fit, &without);
    assert!(
        told.contains("You gave no ±") && told.contains("scatter alone"),
        "{told}"
    );

    // Three points that happen to be on a line tell nothing about their errors.
    let exact = view(&saved("1\t2\n2\t4\n3\t6"));
    let fit = fitted(&line, &exact).fit;
    let (told, _) = numbers(&line, &fit, &exact);
    assert!(
        told.iter()
            .all(|told| told.ends_with("uncertainty not known")),
        "{told:?}"
    );
    assert!(
        fit.doubts[0]
            .to_string()
            .contains("nothing tells how uncertain")
    );
}

#[test]
fn a_half_is_found_by_its_name_and_only_used_in_the_same_unit() {
    let halves = |text: &str| view(&saved(text)).halves;
    assert_eq!(
        halves("x,y,± x,± y\n1,2,0.1,0.2\n2,3,0.1,0.2"),
        [Some(2), Some(3)]
    );
    assert_eq!(
        halves("x,± x,y,± y\n1,0.1,2,0.2\n2,0.1,3,0.2"),
        [Some(1), Some(3)]
    );
    assert_eq!(halves("L,T,error in T\n1,2,0.1\n2,3,0.2"), [None, Some(2)]);
    assert_eq!(
        halves("L,T,standard deviation\n1,2,0.1\n2,3,0.2"),
        [None, None]
    );
    let other = view(&saved("L (m),± L (mm),T\n1,2,3\n2,2,4\n3,2,6"));
    assert_eq!(other.halves, [None, None]);
    assert!(all_notes(&other).contains("is in mm, but the numbers of “L” are in m"));
}

#[test]
fn rows_that_cannot_be_used_are_named() {
    let text =
        "L (m)\tT (s)\t± T (s)\n1\t2\t0.1\n2\t\t0.1\nthree\t3\t0.1\n4\t4.1\t\n5\t5\t0\n6\t6.2\t0.1";
    let view = view(&saved(text));
    assert_eq!(view.points.len(), 4);
    assert_eq!(view.left_out, [3, 4]);
    let notes = all_notes(&view);
    assert!(notes.contains("Row 3, T: the cell is empty."), "{notes}");
    assert!(
        notes.contains("Row 4, L: “three” is not a number."),
        "{notes}"
    );
    assert!(
        notes.contains("Rows 5, 6: “± T” has no ± above 0 there"),
        "{notes}"
    );
    assert!(view.notes.iter().take(3).all(|(_, is_warning)| *is_warning));
    // Many of them do not fill the window.
    let rows: String = (0..50)
        .map(|k| format!("{k}\t{}\n", if k % 2 == 0 { "1" } else { "?" }))
        .collect();
    let many = self::view(&saved(&rows));
    assert_eq!(many.notes.len(), 6);
    assert!(all_notes(&many).ends_with("20 more cells are like that."));
}

#[test]
fn a_half_in_per_cent_is_not_taken_for_one_in_the_unit() {
    for name in ["Period error %", "% error", "Relative uncertainty"] {
        let view = view(&saved(&format!(
            "L (m)\tPeriod (s)\t{name}\n1\t0.9\t5\n2\t1.3\t5"
        )));
        assert_eq!(view.halves, [None, None], "{name}");
        assert!(all_notes(&view).contains("such as per cent"), "{name}");
    }
    let view = view(&saved("t (s)\tWater (%)\t± Water (%)\n1\t20\t5\n2\t30\t5"));
    assert_eq!(view.halves, [None, Some(2)]);
}

#[test]
fn a_row_that_does_not_fit_is_told_once() {
    let view = view(&saved("No L T\n1 0.2 0.9\n2  1.35\n3 0.8 1.8"));
    assert_eq!((view.points.len(), &view.left_out[..]), (2, &[3][..]));
    assert_eq!(all_notes(&view).matches("Row 3").count(), 1);
}

#[test]
fn a_sign_that_an_old_file_wrote_is_kept_or_named() {
    let text = sheet::decode(b"T (\xb0C)\tx (m)\n\x965.2\t1\n\x815\t2\n6\t3").unwrap();
    let mut session = session();
    let mut tool = OwnData::default();
    tool.replace(&mut session, &text);
    let view = view(&tool.shown(&session).unwrap().saved);
    assert_eq!(view.pairs[0].x.value, -5.2);
    assert_eq!(view.left_out, [3]);
}

#[test]
fn what_the_project_cannot_keep_is_still_there_after_closing() {
    let mut session = session();
    let mut tool = OwnData::default();
    let words = format!("1\t2\t{}\n2\t3\n4\t5", "long words ".repeat(400));
    tool.replace(&mut session, &words);
    assert_eq!(tool.problem, None);
    assert_eq!(tool.shown(&session).unwrap().text, words);
    tool.problem = Some("too much".into());
    tool.numbers = Draft::of(&session, "typed".into());
    tool.leave(&mut session);
    tool.enter(&mut session);
    assert!(tool.is_open && tool.numbers.is_some() && tool.problem.is_some());
}

#[test]
fn columns_can_be_chosen_and_a_lost_one_is_missed() {
    let mut data = saved("a\tb\tc\n1\t2\t3\n2\t3\t5\n");
    assert_eq!(view(&data).columns, [0, 1]);
    // The side takes the first, so the bottom has to be another.
    data.choose(model::Side::Up, 0);
    assert_eq!(view(&data).columns, [1, 0]);
    data.choose(model::Side::Across, 7);
    assert!(why_no_view(&data).contains("Choose another one"));
    data.forget_columns();
    assert_eq!(view(&data).columns, [0, 1]);
    assert!(why_no_view(&saved("1\n2\n3")).contains("two columns"));
    let named = saved("t\tt\n1\t2\n");
    let Some(Ok(sheet)) = Shown::of(named).sheet else {
        panic!("a table");
    };
    assert_eq!(model::names(&sheet), ["t (column 1)", "t (column 2)"]);
}

#[test]
fn the_decimal_sign_can_be_said() {
    let mut data = saved("1,2\n3,4\n5,7");
    assert_eq!(view(&data).points.len(), 3);
    assert!(all_notes(&view(&data)).contains("The comma was taken to stand between two columns"));
    data.sign = Some(Sign::Comma);
    assert!(why_no_view(&data).contains("two columns"));
}

#[test]
fn what_is_wrong_with_an_equation_is_said_in_words() {
    let view = view(&saved(PENDULUM));
    let why = |text: &str| Question::of(&typed(text), &view).unwrap_err();
    assert!(why("").starts_with("Type an equation"));
    assert!(why("2*x").starts_with("There is nothing to find"));
    assert!(why("a*t").contains("does not use x"));
    let found = |text: &str| Question::of(&typed(text), &view).unwrap().answer(&|| true);
    assert!(found("a*b*x").unwrap_err().contains("cannot be told apart"));
    assert!(
        found("a*x+b*x^2+c*x^3+d*x^4+f*x^5")
            .unwrap_err()
            .contains("at least")
    );
}

/// Parts from a damaged file, or from a newer version.
#[test]
fn nothing_strange_in_a_project_does_harm() {
    let mut session = session();
    let good = |text: &str| -> Result<Saved, String> {
        serde_json::from_str(text).map_err(|why: serde_json::Error| why.to_string())
    };
    let all = serde_json::to_string(&Saved::default()).unwrap();
    assert!(good(&all).is_ok());
    assert!(good(&all.replacen('{', "{\"newer\":1,", 1)).is_err());
    let mut strange = saved(PENDULUM);
    strange.across = Some(usize::MAX);
    strange.half_up = Half::In(usize::MAX);
    strange.curve = Some(typed("((("));
    strange.over = Some(Over {
        quantity: "nothing known".into(),
        shift: -1e18,
    });
    // It holds places beyond any number of the file, so it is refused there or harmless here.
    if session.set_part(KEY, STEP, &strange).is_err() {
        strange.across = Some(99);
        strange.half_up = Half::In(99);
        session.set_part(KEY, STEP, &strange).unwrap();
    }
    let tool = OwnData::default();
    assert_eq!(tool.why_not(&session), None);
    assert!(tool.graph_lines(&session).is_empty());
    let shown = tool.shown(&session).unwrap();
    assert!(matches!(shown.view, Some(Err(_))));
}

#[test]
fn a_part_of_a_newer_version_is_refused_and_kept() {
    let mut opened = crate::model::testing::opened();
    let text = r#"{"lines": [["1", "2"]], "colour": "red"}"#;
    let part: serde_json::Value = serde_json::from_str(text).unwrap();
    opened
        .project
        .tools
        .insert(KEY.into(), Arc::new(part.clone()));
    let mut session = Session::new(opened);
    let mut tool = OwnData::default();
    assert!(tool.why_not(&session).is_some());
    tool.replace(&mut session, PENDULUM);
    assert!(tool.problem.is_some());
    assert_eq!(*session.project().tools[KEY], part);
}

#[test]
fn numbers_lie_over_the_graph_of_the_same_quantity_with_their_shift() {
    let mut session = followed(0..0);
    let (quantity, unit) = on_graph(&session);
    let mut data = saved(&format!(
        "Time (s)\tHeight ({unit})\n0.3\t30\n0.1\t10\n0.2\t20"
    ));
    data.over = Some(Over {
        quantity: quantity.name().into(),
        shift: 0.5,
    });
    session.set_part(KEY, STEP, &data).unwrap();
    let tool = OwnData::default();
    let lines = tool.graph_lines(&session);
    assert_eq!(lines[0].name, LINE);
    assert_eq!(lines[0].points, [[0.6, 10.0], [0.7, 20.0], [0.8, 30.0]]);
    // Another quantity is on show, and then another unit.
    let kind = session.kind();
    session.draw(crate::model::Kind::Velocity, session.way());
    assert!(tool.graph_lines(&session).is_empty());
    session.draw(kind, session.way());
    assert_eq!(tool.graph_lines(&session).len(), 1);
    data.set_text("Time (s)\tHeight (furlong)\n0.3\t30\n0.1\t10");
    session.set_part(KEY, STEP, &data).unwrap();
    assert!(tool.graph_lines(&session).is_empty());
}

#[test]
fn a_large_table_is_kept_in_a_project_and_read_quickly() {
    let rows = (0..sheet::MOST_ROWS).map(|k| format!("{k}\t{}\t0.5", 3 * k % 101));
    let text = rows.collect::<Vec<_>>().join("\n");
    let mut session = session();
    let mut tool = OwnData::default();
    let start = std::time::Instant::now();
    tool.replace(&mut session, &text);
    assert_eq!(tool.problem, None);
    let points = view(&tool.shown(&session).unwrap().saved).points.len();
    println!("PASSMARK own data: {points} rows in {:?}", start.elapsed());
    assert_eq!(points, sheet::MOST_ROWS);
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    session.project().save(&file).unwrap();
    assert_eq!(&Project::open(&file).unwrap(), session.project());
    // One more is refused, and what was there stays.
    tool.replace(&mut session, &format!("{text}\n1\t2\t3"));
    assert!(
        tool.problem
            .take()
            .unwrap()
            .contains("more than 10000 rows")
    );
    assert_eq!(tool.shown(&session).unwrap().text, text);
}

#[test]
fn numbers_of_a_person_stay_in_the_units_of_their_table() {
    let units = Units {
        time: Time::Milliseconds,
        ..Units::default()
    };
    let style = Style::with(Decimal::Comma);
    let view = view(&saved(PENDULUM));
    let line = Chosen::Ready(Model::Line);
    let fit = fitted(&line, &view).fit;
    let usual = numbers(&line, &fit, &view).0;
    let (told, about) = notation::within(Notation { units, style }, || {
        in_own_units(|| (numbers(&line, &fit, &view).0, about(&fit, &view)))
    });
    let with_commas: Vec<String> = usual.iter().map(|told| told.replace('.', ",")).collect();
    assert_eq!(told, with_commas);
    assert!(told[1].ends_with(" s m⁻¹"), "{told:?}");
    assert!(about.contains("typically 0,"), "{about}");
}
