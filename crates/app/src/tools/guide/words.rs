//! What the guide says.

use super::model::{Kept, Now, Stage, Whole, known_turn};
use tracker_core::geom::Measured;
use tracker_core::notation::{self, written};
use tracker_core::practicals::{Practical, Verdict, compare};
use tracker_core::table::Value;

/// With fewer clips than this, how much they differ says little.
const ENOUGH: usize = 6;

pub const NEEDS_ONE: &str = "Which practical do you want to do?";
pub const EARLIER: &str = "Earlier clips are as they were when you went on.";
pub const MISSES: &str = "The curve misses the points, so the ± is not known. Something else \
    may be in the clip, or another curve may fit better.";
pub const ONLY_THIS: &str = "If there is nothing else in the clip, go on with the curve.";
pub const REFUSED: &str = "Something you typed could not be read. Put it right first, or empty \
    its box.";
pub const NOT_IN_IT: &str = "The average cannot show what puts every clip out in the same way, \
    such as a wrong known length or filming speed.";

/// The name of a step, as in "2. Follow the object".
pub fn name(stage: Stage, practical: &Practical) -> String {
    match stage {
        Stage::Length => "Set a known length".into(),
        Stage::Object => "Follow the object".into(),
        Stage::Part => "Choose the right part".into(),
        Stage::Curve => "Fit the curve".into(),
        Stage::Typed => {
            let symbol = practical.typed.map_or("", |typed| typed.symbol);
            format!("Type {symbol}")
        }
    }
}

/// What to do at a step.
pub fn task(stage: Stage, practical: &Practical) -> &'static str {
    match stage {
        Stage::Length => practical.length.unwrap_or_default(),
        Stage::Object => practical.object,
        Stage::Part => practical.part,
        Stage::Curve => practical.curve,
        Stage::Typed => practical.typed.map_or("", |typed| typed.how),
    }
}

/// On the button that leads to where it is done.
pub fn go(stage: Stage) -> &'static str {
    match stage {
        Stage::Length => "Go and set it",
        Stage::Object => "Go and click it",
        _ => "Go and choose it",
    }
}

/// `g = 9.79 ± 0.08 m s⁻²`, kept on one line as far as it goes.
pub fn result(practical: &Practical, result: Measured, misses: bool) -> String {
    let told = practical.told(result, misses).replace(' ', "\u{a0}");
    format!("{} = {told}", practical.symbol).replace(",\u{a0}", ", ")
}

/// How the result stands beside the value that was typed. Only here is it said to agree.
pub fn comparison(practical: &Practical, whole: &Whole, known: f64, has_warnings: bool) -> String {
    let value = whole.result.value;
    let percent = 100.0 * (value / known - 1.0);
    let off = match format!("{:.1}", percent.abs()) {
        same if same == "0.0" => "It is less than 0.1 % away.".to_owned(),
        off if percent > 0.0 => format!("It is {off} % higher."),
        off => format!("It is {off} % lower."),
    };
    let symbol = practical.symbol;
    // The unit is told if the result on show has another one.
    let turn = known_turn(practical);
    let shown = written(&turn.value(known).to_string());
    let shown = match turn == notation::now().units.turn(practical.unit) {
        true => shown,
        false => format!("{shown} {}", turn.unit).replace(' ', "\u{a0}"),
    };
    let off = written(&off);
    if whole.misses {
        return format!(
            "The ± is not known, so nobody can say whether {symbol} agrees with {shown}. {off}"
        );
    }
    if whole.is_doubtful {
        return format!(
            "It is too early to compare {symbol} with {shown}. A warning here can change the \
             result by more than its ±. {off}"
        );
    }
    let but = if has_warnings {
        " Read the warnings too: the ± does not cover them."
    } else {
        ""
    };
    match compare(whole.result, whole.limit, known) {
        Verdict::Agrees => format!("Your {symbol} agrees with {shown} within the ±.{but}"),
        Verdict::Differs if whole.may_be_small => format!(
            "Your {symbol} does not agree with {shown} within the ±, but the ± may be too small, \
             as it says here. {off}{but}"
        ),
        Verdict::Differs => format!(
            "Your {symbol} does not agree with {shown}: the ± does not reach it. {off} Check the \
             filming speed and everything that was typed.{but}"
        ),
        Verdict::CannotTell => format!(
            "Nobody can say whether your {symbol} agrees with {shown}, because of what the \
             formula leaves out here. {off}"
        ),
    }
}

/// What the ± of an average is made of.
pub fn average(practical: &Practical, whole: &Whole) -> String {
    let from = if whole.is_from_clips {
        "The clips agree better than their own ± allow, so the ± comes from those."
    } else {
        "The ± comes from how much the clips differ."
    };
    let shared = Value::new(two_figures(whole.shared), None).filter(|_| whole.shared > 0.0);
    let shared = shared.map_or(String::new(), |shared| {
        let shared = shared.told_up(practical.unit);
        format!(" ± {shared} of it is shared by all clips, so more clips do not make it smaller.")
    });
    let few = if whole.count < ENOUGH {
        format!(" {ENOUGH} clips or more would show better how much they differ.")
    } else {
        String::new()
    };
    format!("{from}{shared}{few}")
}

fn two_figures(number: f64) -> f64 {
    format!("{number:.1e}").parse().unwrap_or(number)
}

/// What to know of the clips in an average besides their own warnings.
pub fn of_clips(clips: &[Kept]) -> Vec<String> {
    let counted = || clips.iter().enumerate().filter(|(_, clip)| !clip.left_out);
    let mut said = Vec::new();
    let is_twice = counted().any(|(k, clip)| {
        let mut before = clips[..k].iter();
        before.any(|other| !other.left_out && other.clip == clip.clip)
    });
    if is_twice {
        said.push(
            "Two of these videos have the same name. The same video twice is not a repeat.".into(),
        );
    }
    let mut speeds = counted().map(|(_, clip)| clip.filmed_at);
    let first = speeds.next();
    if speeds.any(|speed| Some(speed) != first) {
        said.push(
            "The slow motion setting is not the same in every clip. Check it in each.".into(),
        );
    }
    let warned = counted().filter(|(_, clip)| !clip.warnings.is_empty());
    let warned: Vec<String> = warned.map(|(k, _)| (k + 1).to_string()).collect();
    if !warned.is_empty() {
        let list = warned.join(", ");
        said.push(format!("There are warnings in the list, at clip {list}."));
    }
    said
}

/// Which clips before the open one have a ± that may be too small. The graph says it only for
/// the open one.
pub fn small_clips(clips: &[Kept], earlier: usize) -> Option<String> {
    let clips = clips.iter().take(earlier).enumerate();
    let clips = clips.filter(|(_, clip)| !clip.left_out && !clip.doubts.is_empty());
    let clips: Vec<String> = clips.map(|(k, _)| (k + 1).to_string()).collect();
    (!clips.is_empty()).then(|| {
        let list = clips.join(", ");
        format!("The ± of these may be too small, and the list says why: clip {list}.")
    })
}

/// What the typed value adds, if it has no ±.
pub fn exact(now: &Now) -> Option<String> {
    let typed = now.practical.typed?;
    let is_exact = now.own.typed.is_some() && now.own.half == 0.0;
    is_exact.then(|| {
        let symbol = typed.symbol;
        format!("You typed no ± for {symbol}, so the ± here leaves out how well you measured it.")
    })
}
