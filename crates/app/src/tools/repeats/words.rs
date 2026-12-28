//! What is said beside the average.

use super::model::{Listed, counted, is_known, name};
use std::collections::BTreeMap;
use tracker_core::fit::Doubt;
use tracker_core::stats::Average;
use tracker_core::table::Value;

/// With fewer runs than this, their spread says little.
const ENOUGH: usize = 6;

/// Which runs the average is of, and which it is not.
pub fn which(list: &[Listed]) -> Vec<String> {
    let count = counted(list).len();
    let names = |is_one: fn(&Listed) -> bool| {
        let names = list.iter().enumerate().filter(|(_, listed)| is_one(listed));
        let names: Vec<String> = names.map(|(place, _)| name(place)).collect();
        (!names.is_empty()).then(|| names.join(", "))
    };
    let left_out = names(|listed| listed.run.left_out);
    let unlike = names(|listed| !listed.run.left_out && listed.unlike.is_some());
    let average = match count {
        0 | 1 => "An average needs two runs or more.".to_owned(),
        n => format!("Average of {n} runs."),
    };
    [
        Some(average),
        left_out.map(|names| format!("Left out: {names}.")),
        unlike.map(|names| format!("Not counted: {names}. The list says why.")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The names in a sentence.
fn all_of(names: &[String]) -> String {
    match names {
        [most @ .., last] if !most.is_empty() => format!("{} and {last}", most.join(", ")),
        _ => names.concat(),
    }
}

/// What the ± is made of, if there is one. `unit` is that of the average.
pub fn about(average: &Average, list: &[Listed], unit: &str) -> Vec<String> {
    if !is_known(list) {
        return Vec::new();
    }
    let count = counted(list).len();
    let only = "The ± counts these errors only, and the uncertainty of each run can be too small. So the true value may be outside it.";
    let half = |sigma: f64| {
        // Two figures, as in the average itself.
        let half = format!("{:.1e}", 1.96 * sigma).parse().unwrap_or(f64::NAN);
        let half = Value::new(half, None).map(|half| half.told_up(unit));
        half.unwrap_or_else(|| "not known".into())
    };
    let random = half(average.random);
    let random = if average.is_from_runs {
        format!(
            "± {random} is from the uncertainty of each run, because the runs agree better than that. More runs usually make it smaller."
        )
    } else {
        format!("± {random} is from how much the runs differ. More runs usually make it smaller.")
    };
    let scale = (average.scale > 0.0).then(|| {
        format!(
            "± {} is from placing the line on the known length. With the same line, more runs do not make it smaller.",
            half(average.scale)
        )
    });
    let few = (count < ENOUGH).then(|| {
        // Runs that agree by luck have a ± that is not wide at all.
        let so = if average.is_from_runs {
            "they may agree by chance"
        } else {
            "the ± is wide"
        };
        format!("With only {count} runs, {so}. {ENOUGH} or more show better how much they differ.")
    });
    let all = [Some(random), scale, Some(only.into()), few];
    all.into_iter().flatten().collect()
}

/// Runs that agree look like a proof that the curve is right.
const SAME_SHAPE: &str =
    "A curve of the wrong shape puts every run out in the same way, so the average cannot show it.";

/// Why the uncertainty of a run may be too small, once for all the runs that count.
pub fn notes(list: &[Listed]) -> Vec<String> {
    if !is_known(list) {
        return Vec::new();
    }
    let counted = counted(list);
    let note = |doubt: Doubt| {
        let runs = counted
            .iter()
            .filter(|&&k| list[k].run.doubts.contains(&doubt));
        let names: Vec<String> = runs.map(|&k| name(k)).collect();
        (!names.is_empty()).then(|| format!("{}: {doubt}", all_of(&names)))
    };
    let all = [Doubt::Linked, Doubt::TooShort];
    let mut notes: Vec<String> = all.into_iter().filter_map(note).collect();
    if !notes.is_empty() {
        notes.push(SAME_SHAPE.into());
    }
    notes
}

/// What could make the average wrong, from the runs that count.
pub fn warnings(list: &[Listed]) -> Vec<String> {
    let counted = counted(list);
    let runs = || counted.iter().map(|&place| (place, &list[place].run));
    let mut warnings: Vec<String> = own_warnings(list).into_iter().collect();
    let misses: Vec<String> = runs()
        .filter(|(_, run)| run.misses())
        .map(|(place, _)| name(place))
        .collect();
    // One run alone says it in the list.
    if !misses.is_empty() && counted.len() > 1 {
        warnings.push(format!(
            "The curve misses the points in {}, so the uncertainty of the average is not known.",
            all_of(&misses)
        ));
    }
    let mut clips: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (place, run) in runs() {
        clips.entry(&run.clip).or_default().push(name(place));
    }
    for names in clips.values().filter(|names| names.len() > 1) {
        warnings.push(format!(
            "{} have videos of the same name. The same video twice is not a repeat.",
            all_of(names)
        ));
    }
    let objects: Vec<&str> = runs().map(|(_, run)| run.object.as_str()).collect();
    if objects.windows(2).any(|two| two[0] != two[1]) {
        warnings.push(
            "The object does not have the same name in every run. Check that it is the same one."
                .into(),
        );
    }
    let speeds: Vec<Option<f64>> = runs().map(|(_, run)| run.filmed_at).collect();
    if speeds.windows(2).any(|two| two[0] != two[1]) {
        warnings.push(
            "The slow motion setting is not the same in every run. Check it in each clip.".into(),
        );
    }
    let mut parts = runs().map(|(_, run)| run.in_part);
    let first = parts.next();
    if parts.any(|part| Some(part) != first) {
        warnings.push(
            "Some runs use only a part of the motion and others all of it. Choose the same part in each."
                .into(),
        );
    }
    warnings
}

/// Which runs in the average have warnings of their own. Those are in the list, further
/// down than somebody who only wants the average may look.
fn own_warnings(list: &[Listed]) -> Option<String> {
    let counted = counted(list);
    let warned = counted
        .iter()
        .filter(|&&k| !list[k].run.warnings.is_empty());
    let warned: Vec<String> = warned.map(|&k| name(k)).collect();
    let have = match warned.len() {
        _ if counted.len() < 2 => return None,
        0 => return None,
        1 => "has",
        _ => "have",
    };
    Some(format!(
        "{} {have} warnings. Read them in the list before you use the average.",
        all_of(&warned)
    ))
}

const SAME_MOMENT: &str = "This number depends on where t = 0 is. It has to be the same moment in every clip, such as the moment of letting go.";

const SAME_ZERO: &str = "This number depends on where the zero of the axes is. It has to be the same place in every clip. If you have not placed it, it is the first point of each clip.";

/// What to check before averaging the number at this place of a curve, which has this name.
pub fn cautions(place: usize, name: &str) -> Vec<&'static str> {
    let moment = name.contains("t = 0").then_some(SAME_MOMENT);
    // Every curve starts with the height it is drawn at, and nothing else moves with the axes.
    let zero = (place == 0).then_some(SAME_ZERO);
    moment.into_iter().chain(zero).collect()
}

/// What no number here can show.
pub fn not_covered(has_lengths: bool) -> &'static str {
    if has_lengths {
        "The average cannot show what puts every run out in the same way: a wrong known length, a ruler nearer to the camera or further away than the object, or a lens that bends the picture. Check in each clip that the axes and slow motion are right too."
    } else {
        "A wrong slow motion setting puts every run out in the same way, so the average cannot show it. Check it in each clip."
    }
}

pub const FROZEN: &str = "Earlier runs are as they were when you went on to the next clip.";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::repeats::model::{Number, Run};
    use tracker_core::fit::Model;
    use tracker_core::project::Axis;

    fn run(clip: &str) -> Listed {
        let number = Number {
            value: 2.0,
            sigma: 0.1,
        };
        Listed {
            run: Run {
                clip: clip.into(),
                object: "Ball".into(),
                axis: Axis::X,
                model: Model::Line,
                unit: "m".into(),
                numbers: vec![number; 2],
                scale_error: 0.01,
                doubts: Vec::new(),
                warnings: Vec::new(),
                filmed_at: None,
                in_part: false,
                left_out: false,
            },
            unlike: None,
        }
    }

    #[test]
    fn a_run_left_out_is_named_beside_the_average() {
        let mut list = vec![run("a"), run("b"), run("c"), run("d")];
        list[1].run.left_out = true;
        list[3].unlike = Some("Not counted.".into());
        assert_eq!(
            which(&list),
            [
                "Average of 2 runs.",
                "Left out: Run 2.",
                "Not counted: Run 4. The list says why."
            ]
        );
        list[0].run.left_out = true;
        assert_eq!(which(&list)[0], "An average needs two runs or more.");
    }

    #[test]
    fn the_two_parts_of_the_uncertainty_are_told_apart() {
        let average = Average {
            mean: -9.8,
            random: 0.1,
            scale: 0.05,
            is_from_runs: false,
        };
        let runs = vec![run("a"); ENOUGH];
        let about_few = about(&average, &runs[..3], "m s⁻²");
        assert_eq!(
            about_few[0],
            "± 0.2 m s⁻² is from how much the runs differ. More runs usually make it smaller."
        );
        assert_eq!(
            about_few[1],
            "± 0.098 m s⁻² is from placing the line on the known length. With the same line, more runs do not make it smaller."
        );
        let caution = "the true value may be outside it.";
        assert!(about_few[2].ends_with(caution), "{about_few:?}");
        assert!(about_few[3].starts_with("With only 3 runs, the ± is wide."));
        assert_eq!(about(&average, &runs, "m s⁻²").len(), 3);
        let lucky = Average {
            is_from_runs: true,
            ..average
        };
        assert_eq!(
            about(&lucky, &runs[..2], "m s⁻²")[3],
            "With only 2 runs, they may agree by chance. 6 or more show better how much they differ."
        );
        // A time needs no known length.
        let time = Average {
            scale: 0.0,
            is_from_runs: true,
            ..average
        };
        let about_time = about(&time, &runs, "s");
        assert_eq!(about_time.len(), 2);
        assert!(about_time[0].contains("agree better"), "{about_time:?}");
        // It rests on what the runs say of themselves here, which can be too little.
        assert!(about_time[1].ends_with(caution), "{about_time:?}");
        let all = [about_few, about_time].concat();
        assert!(!all.iter().any(|text| text.contains("95 %")), "{all:?}");
        assert!(not_covered(true).contains("length") && !not_covered(false).contains("length"));
    }

    #[test]
    fn what_makes_runs_unlike_each_other_is_said() {
        let plain = vec![run("a"), run("b")];
        assert!(warnings(&plain).is_empty());
        let changed = |change: fn(&mut Run)| {
            let mut list = plain.clone();
            change(&mut list[1].run);
            let told = warnings(&list);
            assert_eq!(told.len(), 1, "{told:?}");
            // One that does not count is no trouble.
            list[1].run.left_out = true;
            assert!(warnings(&list).is_empty());
            told[0].clone()
        };
        assert!(changed(|run| run.clip = "a".into()).starts_with("Run 1 and Run 2 have videos"));
        assert!(changed(|run| run.doubts = vec![Doubt::Misses]).contains("in Run 2, so"));
        assert!(changed(|run| run.object = "Trolley".into()).contains("the same name"));
        assert!(changed(|run| run.filmed_at = Some(240.0)).contains("slow motion"));
        assert!(changed(|run| run.in_part = true).contains("a part of the motion"));
        assert_eq!(
            changed(|run| run.warnings = vec!["Too few points.".into()]),
            "Run 2 has warnings. Read them in the list before you use the average."
        );
    }

    /// The graph says it only for the clip that is open.
    #[test]
    fn why_an_uncertainty_may_be_too_small_is_still_said_of_earlier_runs() {
        let mut list = vec![run("a"), run("b"), run("c")];
        assert!(notes(&list).is_empty());
        for k in [0, 2] {
            list[k].run.doubts = vec![Doubt::TooShort];
        }
        list[1].run.doubts = vec![Doubt::Linked];
        assert_eq!(
            notes(&list),
            [
                format!("Run 2: {}", Doubt::Linked),
                format!("Run 1 and Run 3: {}", Doubt::TooShort),
                SAME_SHAPE.into()
            ]
        );
        // Without a ± there is nothing to be too small.
        list[1].run.doubts.push(Doubt::Misses);
        assert!(notes(&list).is_empty());
        // It is no trouble in a run that does not count.
        for k in [0, 1] {
            list[k].run.left_out = true;
        }
        assert_eq!(notes(&list)[0], format!("Run 3: {}", Doubt::TooShort));
    }

    #[test]
    fn every_run_with_a_warning_is_named_beside_the_average() {
        let mut list = vec![run("a"), run("b"), run("c")];
        for k in [0, 2] {
            list[k].run.warnings = vec!["Too few points.".into(); 2];
        }
        assert_eq!(
            warnings(&list),
            ["Run 1 and Run 3 have warnings. Read them in the list before you use the average."]
        );
        // It is no trouble in a run that does not count.
        list[0].run.left_out = true;
        assert!(warnings(&list)[0].starts_with("Run 3 has warnings."));
        list[2].unlike = Some("Not counted.".into());
        list.push(run("d"));
        assert!(warnings(&list).is_empty());
        // One run alone is not an average.
        list.truncate(1);
        list[0].run.left_out = false;
        assert!(warnings(&list).is_empty());
    }

    fn with_one_figure<T>(work: impl FnOnce() -> T) -> T {
        use tracker_core::notation::{Figures, Notation, Style, within};
        let style = Style {
            figures: Figures::at_most(1).unwrap(),
            ..Style::default()
        };
        let units = Default::default();
        within(Notation { units, style }, work)
    }

    /// One that is shown too small would claim more than is known.
    #[test]
    fn a_part_of_the_uncertainty_is_never_shown_smaller_than_it_is() {
        let average = Average {
            mean: -9.8,
            random: 0.123,
            scale: 0.0,
            is_from_runs: false,
        };
        let said = with_one_figure(|| about(&average, &vec![run("a"); ENOUGH], "m s⁻²"));
        assert!(said[0].starts_with("± 0.3 m s⁻²"), "{said:?}");
    }
}
