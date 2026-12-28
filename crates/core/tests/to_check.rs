//! Places that following may have got wrong: which are marked, for how long, and what is said.

use tracker_core::analysis::Analysis;
use tracker_core::export::{Graph, clipboard, csv, svg};
use tracker_core::fit::Model;
use tracker_core::follow::{GIVE_UP, Step};
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{
    Axis, BEFORE_A_MISS, Clip, ClipRange, FAST, FitChoice, Mark, Project, TrackedObject,
};
use tracker_core::table::Decimal;
use tracker_core::track::Miss;

const FRAMES: usize = 60;
const UNSURE: &str = "and the uncertainty does not allow for that.";

fn empty() -> Project {
    let clip = Clip {
        name: "fall.mp4".into(),
        width: 640,
        height: 480,
        frames: FRAMES,
        rate: 30.0,
    };
    let mut project = Project::new(clip);
    project.objects.push(TrackedObject::new("Ball"));
    project
}

/// It never moves fast for its size, which would be a reason of its own to doubt a run.
fn by_hand(frame: usize) -> Mark {
    let t = frame as f64 / 30.0;
    Mark::by_hand(t, Point::new(100.0 + 90.0 * t, 50.0 + 80.0 * t * t), 8.0)
}

/// Click in frame `start` and follow; see [`go_on`].
fn follow(project: &mut Project, start: usize, seen: &str) {
    let run = project.objects[0].next_run();
    go_on(project, run, start, &format!("!{seen}"));
}

/// What a run finds from frame `from` on. In `seen` a dot is a frame where the object is
/// found, an x is one where it is missed, and ! is the click.
fn go_on(project: &mut Project, run: u32, from: usize, seen: &str) {
    for (frame, seen) in (from..).zip(seen.chars()) {
        let sigma = if seen == '!' { 0.0 } else { 0.05 };
        let mark = Mark {
            cov: Cov2::round(sigma),
            run: Some(run),
            ..by_hand(frame)
        };
        let step = Step {
            frame,
            found: if seen == 'x' {
                Err(Miss::Unlike)
            } else {
                Ok(mark)
            },
            end: FRAMES - 1,
            picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
            slid: None,
            block: None,
        };
        project.record(0, &step);
    }
}

fn followed(start: usize, seen: &str) -> Project {
    let mut project = empty();
    follow(&mut project, start, seen);
    project
}

fn gone() -> String {
    "x".repeat(GIVE_UP)
}

/// Found in frames 0 to 19, then lost for good.
fn stopped() -> Project {
    followed(0, &(".".repeat(19) + &gone()))
}

fn curve(between: Option<(usize, usize)>) -> FitChoice {
    let time = |frame: usize| frame as f64 / 30.0;
    FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: between.map(|(from, to)| (time(from) - 0.001, time(to) + 0.001)),
    }
}

fn analyse(project: &Project) -> Analysis {
    project.analyse(&project.objects[0]).unwrap()
}

fn warning(project: &Project, choice: FitChoice) -> Option<String> {
    analyse(project).unchecked(choice)
}

#[test]
fn a_clip_followed_without_a_miss_shows_nothing_new() {
    let project = followed(0, &".".repeat(FRAMES - 1));
    assert_eq!(project.objects[0].to_check, [].into());
    assert!(project.to_check(0).is_empty());
    assert_eq!(project.check_before(0, FRAMES), None);
    assert_eq!(warning(&project, curve(None)), None);
}

#[test]
fn the_last_places_before_a_miss_are_to_check() {
    let project = stopped();
    let last: Vec<usize> = (20 - BEFORE_A_MISS..20).collect();
    assert_eq!(project.to_check(0), last);
    let ask = project.check_before(0, 20).unwrap();
    assert_eq!(ask.frames, last);
    let n = BEFORE_A_MISS;
    assert_eq!(
        ask.words,
        format!("Check the last {n} places before this. Some may be wrong, {UNSURE}")
    );
    // Not the click itself, nor anything from before it.
    let mut project = followed(0, &".".repeat(9));
    follow(&mut project, 10, &(".".to_owned() + &gone()));
    assert_eq!(project.to_check(0), [11]);
    assert_eq!(
        project.check_before(0, 12).unwrap().words,
        format!("Check the last place before this. It may be wrong, {UNSURE}")
    );
    follow(&mut project, 11, &gone());
    assert_eq!(project.check_before(0, 12), None);
    // Those before a new click stay marked, but they are not the last ones before this.
    let mut project = stopped();
    follow(&mut project, 20, &gone());
    assert_eq!(project.to_check(0), last);
    assert_eq!(project.check_before(0, 21), None);
    // A place put by hand is neither marked nor counted.
    let mut project = empty();
    project.put(0, 17, by_hand(17));
    follow(&mut project, 0, &(".".repeat(19) + &gone()));
    let others = (0..20).filter(|f| *f != 17);
    let others: Vec<usize> = others.skip(19 - BEFORE_A_MISS).collect();
    assert_eq!(project.to_check(0), others);
    // Nor does one in the frame that was missed keep the others from being marked.
    let mut project = empty();
    project.put(0, 8, by_hand(8));
    follow(&mut project, 0, ".......x");
    assert_eq!(
        project.to_check(0),
        (8 - BEFORE_A_MISS..8).collect::<Vec<_>>()
    );
    // A click is never in doubt, whatever a file says.
    project.objects[0].to_check = [0].into();
    assert!(project.to_check(0).is_empty());
}

#[test]
fn everything_found_again_after_a_miss_is_to_check() {
    // Straight after the click there is nothing before the miss to mark.
    let project = followed(0, "x........");
    assert_eq!(project.to_check(0), (2..10).collect::<Vec<_>>());
    // Even where the user has put a place in the frame that was missed.
    let mut project = empty();
    project.put(0, 1, by_hand(1));
    follow(&mut project, 0, "x....");
    assert_eq!(project.to_check(0), [2, 3, 4, 5]);
    assert_eq!(project.objects[0].marks[&1], by_hand(1));
    // It ends with the run.
    follow(&mut project, 6, "....");
    assert_eq!(project.to_check(0), [2, 3, 4, 5]);
    // Both rules at once, up to where it was lost for good.
    let mut project = followed(0, &(".".repeat(20) + "x....x.." + &gone()));
    let both: Vec<usize> = (21 - BEFORE_A_MISS..21)
        .chain(22..26)
        .chain(27..29)
        .collect();
    assert_eq!(project.to_check(0), both);
    // It asks for the last of them only.
    let last = &both[both.len() - BEFORE_A_MISS..];
    assert_eq!(project.check_before(0, 29).unwrap().frames, last);
    // Places that are right already are not asked for again.
    project.confirm(0, &[24]);
    assert_eq!(project.check_before(0, 29).unwrap().frames, [25, 27, 28]);
}

#[test]
fn a_mark_stays_until_the_place_is_put_again_or_confirmed() {
    let mut project = stopped();
    let last = project.to_check(0);
    // Clicking again further on is no reason to trust what came before.
    follow(&mut project, 25, &".".repeat(20));
    assert_eq!(project.to_check(0), last);
    project.put(0, last[1], by_hand(last[1]));
    let rest: Vec<usize> = last.iter().copied().filter(|f| *f != last[1]).collect();
    assert_eq!(project.to_check(0), rest);
    project.confirm(0, &rest[..1]);
    assert_eq!(project.to_check(0), rest[1..]);
    let before = project.objects[0].marks.clone();
    project.confirm(0, &rest);
    assert!(project.to_check(0).is_empty());
    assert_eq!(project.objects[0].marks, before);
    // Followed again from before them, they are new places.
    let mut project = stopped();
    follow(&mut project, 10, &".".repeat(30));
    assert!(project.to_check(0).is_empty());
    // If that is stopped early the old places have gone, and so have their marks.
    let mut project = stopped();
    follow(&mut project, 10, "..");
    assert_eq!(project.objects[0].to_check, [].into());
}

#[test]
fn a_run_with_a_miss_stays_in_doubt_whatever_is_done_to_its_places() {
    // Placing the missed frame by hand settles that frame alone, during the run or after.
    let mut project = followed(0, "x");
    project.put(0, 1, by_hand(1));
    go_on(&mut project, 0, 2, "..");
    assert_eq!(project.to_check(0), [2, 3]);
    let mut project = followed(0, "........x...");
    let marked = project.to_check(0);
    assert_eq!(marked[BEFORE_A_MISS - 1..], [8, 10, 11, 12]);
    project.put(0, 9, by_hand(9));
    assert_eq!(project.to_check(0), marked);
    // Confirming what was found says nothing of what comes after it.
    project.confirm(0, &marked);
    go_on(&mut project, 0, 13, ".");
    assert_eq!(project.to_check(0), [13]);
}

#[test]
fn only_places_in_use_need_checking() {
    let mut project = stopped();
    let last = project.to_check(0);
    project.objects[0].left_out = [last[0]].into();
    assert_eq!(project.to_check(0), last[1..]);
    assert_eq!(project.check_before(0, 20).unwrap().frames, last[1..]);
    // Bringing it back brings back the doubt.
    project.objects[0].left_out.clear();
    assert_eq!(project.to_check(0), last);
    project.range = Some(ClipRange {
        start: 0,
        end: last[1],
        step: std::num::NonZeroUsize::MIN,
    });
    assert_eq!(project.to_check(0), last[..2]);
}

#[test]
fn a_curve_warns_of_the_doubtful_places_that_it_uses() {
    let mut project = stopped();
    let last = project.to_check(0);
    let several = |n: usize| {
        Some(format!(
            "The curve uses {n} unchecked places. Some may be wrong, {UNSURE}"
        ))
    };
    assert_eq!(warning(&project, curve(None)), several(last.len()));
    assert_eq!(warning(&project, curve(Some((0, last[1])))), several(2));
    let one = format!("The curve uses an unchecked place. It may be wrong, {UNSURE}");
    assert_eq!(warning(&project, curve(Some((0, last[0])))), Some(one));
    assert_eq!(warning(&project, curve(Some((0, last[0] - 1)))), None);
    project.objects[0].left_out = [last[2]].into();
    assert_eq!(warning(&project, curve(None)), several(last.len() - 1));
    project.confirm(0, &last);
    assert_eq!(warning(&project, curve(None)), None);

    // Of the second run only its last place is in this part. Alone it says nothing about
    // the curve, wherever it is.
    let mut project = followed(0, ".....");
    follow(&mut project, 6, &("....".to_owned() + &gone()));
    follow(&mut project, 20, &".".repeat(20));
    assert!(project.to_check(0).contains(&10));
    let choice = curve(Some((10, 40)));
    let analysis = analyse(&project);
    let mut elsewhere = project.clone();
    let moved = elsewhere.objects[0].marks.get_mut(&10).unwrap();
    moved.pixel.y += 40.0;
    let moved = analyse(&elsewhere);
    let height = |fit: &tracker_core::fit::Fit| fit.at(1.0);
    let (a, b) = (analysis.fit(choice).unwrap(), moved.fit(choice).unwrap());
    // The first mark in use sets zero, and it is the same in both.
    assert!((height(&a) - height(&b)).abs() < 1e-6);
    assert_eq!(analysis.unchecked(choice), None);
}

/// Each way that a table leaves the program, as cells.
fn written(analysis: &Analysis) -> [Vec<Vec<String>>; 3] {
    let table = analysis.table();
    let texts = [
        (analysis.csv(), b','),
        (csv(&table, Decimal::Point), b','),
        (clipboard(&table, Decimal::Point), b'\t'),
    ];
    texts.map(|(text, separator)| {
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(separator)
            .has_headers(false)
            .from_reader(text.trim_start_matches('\u{feff}').as_bytes());
        let lines = reader.records().map(|line| line.unwrap());
        lines
            .map(|line| line.iter().map(Into::into).collect())
            .collect()
    })
}

#[test]
fn every_table_marks_places_to_check_while_there_are_any() {
    let heading = "Check this place";
    let mut project = stopped();
    let last = project.to_check(0);
    let analysis = analyse(&project);
    for lines in written(&analysis) {
        let column = lines[0].iter().position(|h| h == heading).unwrap();
        let mut marked = Vec::new();
        for line in &lines[1..] {
            // Never "no", which would vouch for the others.
            assert!(["yes", ""].contains(&line[column].as_str()), "{line:?}");
            if line[column] == "yes" {
                marked.push(line[0].parse::<usize>().unwrap());
            }
        }
        assert_eq!(marked, last);
    }
    let words = "Some places near where the object was lost may be wrong. In a saved \
                 table they say yes under \"Check this place\".";
    let shown = format!(" {words} The uncertainty does not allow for that.");
    let about = analysis.about_uncertainties();
    assert!(about.ends_with(&shown), "{about}");
    for lines in written(&analysis) {
        let told = lines
            .iter()
            .filter(|line| line.last().unwrap() == shown.trim());
        assert_eq!(told.count(), 1, "{lines:?}");
    }

    project.confirm(0, &last);
    let analysis = analyse(&project);
    for lines in written(&analysis) {
        assert!(!lines[0].iter().any(|h| h == heading), "{lines:?}");
    }
    let copied = clipboard(&analysis.table(), Decimal::Point);
    let about = analysis.about_uncertainties() + &analysis.csv() + &copied;
    assert!(!about.contains("may be wrong"), "{about}");
}

#[test]
fn an_object_that_is_hard_to_follow_has_its_reason_beside_every_value() {
    let mut project = followed(0, &".".repeat(FRAMES - 1));
    let object = &mut project.objects[0];
    object.hard_to_follow = true;
    // Without a place to check there is nothing to say.
    assert_eq!(warning(&project, curve(None)), None);
    project.objects[0].to_check = (0..FRAMES).collect();
    let count = FRAMES - 1;
    assert_eq!(project.to_check(0).len(), count);
    assert_eq!(
        warning(&project, curve(None)),
        Some(format!(
            "{FAST} The curve uses {count} unchecked places, {UNSURE}"
        ))
    );
    let analysis = analyse(&project);
    let shown = format!(
        "{FAST} In a saved table, places that have not been checked say yes under \"Check this \
         place\". The uncertainty does not allow for that."
    );
    assert!(analysis.about_uncertainties().ends_with(&shown));
    for lines in written(&analysis) {
        let told = lines.iter().filter(|line| line.last() == Some(&shown));
        assert_eq!(told.count(), 1, "{lines:?}");
    }
    // It was never lost, so nothing may say so.
    let table = analysis.table();
    let (graph, _) = Graph::of_fit(&analysis, curve(None), Decimal::Point).unwrap();
    let drawn = svg(&table, &graph, Decimal::Point).unwrap();
    let all = drawn + &analysis.csv() + &analysis.about_uncertainties();
    assert!(!all.contains("lost"), "{all}");
}

/// Nobody looks at forty places when asked for them at once.
#[test]
fn no_more_than_the_last_few_places_are_asked_for_at_once() {
    let mut project = followed(0, &".".repeat(FRAMES - 1));
    project.objects[0].to_check = (0..FRAMES).collect();
    let ask = project.check_before(0, FRAMES).unwrap();
    let last: Vec<usize> = (FRAMES - BEFORE_A_MISS..FRAMES).collect();
    assert_eq!(ask.frames, last);
    assert!(
        ask.words
            .starts_with("Check the last 5 places before this. ")
    );
}

/// Moving doubtful places together puts none of them right, so following again takes them
/// away. What the user looked at stays.
#[test]
fn following_again_replaces_doubtful_places_that_were_only_moved_together() {
    let mut project = stopped();
    let doubtful = project.to_check(0);
    let (last, confirmed) = (doubtful[doubtful.len() - 1], doubtful[0]);
    let moved = |frame: usize| {
        let mut mark = by_hand(frame);
        mark.pixel = mark.pixel + Point::new(30.0, 0.0);
        (frame, mark)
    };
    let all: Vec<_> = [5].into_iter().chain(doubtful.clone()).map(moved).collect();
    project.move_together(0, all);
    assert_eq!(project.to_check(0), doubtful);
    project.confirm(0, &[confirmed]);
    // All of them are found again, and nothing is missed.
    let mut again = project.clone();
    follow(&mut again, 2, &".".repeat(FRAMES - 3));
    let marks = &again.objects[0].marks;
    assert!(marks[&last].run.is_some());
    assert_eq!(marks[&5], moved(5).1);
    assert_eq!(marks[&confirmed], moved(confirmed).1);
    assert!(again.to_check(0).is_empty());
    // One that is missed now has no place left.
    let run = project.objects[0].next_run();
    go_on(&mut project, run, last, "x");
    assert!(!project.objects[0].marks.contains_key(&last));
}
