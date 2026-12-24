//! What the program tells a user after following a click: its own list of places to check
//! and every sentence that it says, saved for `warned.py`.

use anyhow::Result;
use std::fmt::Write as _;
use tracker_core::follow::{Run, Step, TAKEN_BACK};
use tracker_core::project::{Mark, Project};
use tracker_core::track::Miss;
use tracker_core::video::Video;

/// One frame that was searched.
pub struct Searched {
    frame: usize,
    found: Result<Mark, Miss>,
    /// The frame from which the circle may have slid, if that is known by now.
    slid: Option<usize>,
}

impl Searched {
    pub fn new(step: &Step) -> Self {
        Self {
            frame: step.frame,
            found: step.found,
            slid: slid(step),
        }
    }
}

/// Set by the workflow when the tracker being scored looks for that.
#[cfg(can_slide)]
fn slid(step: &Step) -> Option<usize> {
    step.slid
}

#[cfg(not(can_slide))]
fn slid(_: &Step) -> Option<usize> {
    None
}

/// A line for each frame, once the program has taken back what it does not keep.
pub fn table(video: &Video, project: &Project, searched: &[Searched]) -> Result<String> {
    let mut text =
        String::from("frame,time,x,y,sigma_x,sigma_y,radius,missed,to_check,may_have_slid\n");
    let to_check = project.to_check(0);
    for one in searched {
        let is_kept = project.objects[0].marks.contains_key(&one.frame);
        writeln!(
            text,
            "{},{:.6},{},{},{}",
            one.frame,
            video.time(one.frame),
            row(one.found, is_kept),
            u8::from(to_check.contains(&one.frame)),
            u8::from(one.slid.is_some())
        )?;
    }
    Ok(text)
}

/// Some versions take back the last places found once they cannot be trusted. Those are
/// not the program's answer, but how far off they were is worth knowing.
fn row(found: Result<Mark, Miss>, is_kept: bool) -> String {
    match found {
        Ok(m) => format!(
            "{:.4},{:.4},{:.5},{:.5},{:.3},{}",
            m.pixel.x,
            m.pixel.y,
            m.cov.sigma_x(),
            m.cov.sigma_y(),
            m.radius,
            if is_kept { "" } else { "TakenBack" }
        ),
        Err(why) => format!(",,,,,{why:?}"),
    }
}

/// The sentences, in the order and the words of the command line.
pub fn words(project: &Project, run: &Run, searched: &[Searched]) -> Result<String> {
    let mut text = String::new();
    if let Some(Searched {
        frame,
        found: Err(why),
        ..
    }) = searched.last().filter(|_| run.gave_up())
    {
        writeln!(text, "Stopped at frame {frame}. {why}")?;
        let ask = project.check_before(0, *frame);
        if let Some(ask) = ask.filter(|_| !run.led_nowhere()) {
            writeln!(text, "{}", ask.words)?;
        }
    }
    if run.led_nowhere() {
        writeln!(text, "{TAKEN_BACK}")?;
    }
    let analysis = project.analyse(&project.objects[0])?;
    for doubt in &analysis.doubts {
        writeln!(text, "Warning: {doubt}")?;
    }
    for note in &analysis.notes {
        writeln!(text, "Note: {note}")?;
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::geom::Point;

    #[test]
    fn a_place_that_the_program_took_back_is_told_from_one_it_kept() {
        let mark = Mark::by_hand(0.0, Point::new(3.0, 4.0), 5.0);
        assert!(row(Ok(mark), true).ends_with(",5.000,"));
        assert!(row(Ok(mark), false).starts_with("3.0000,4.0000,"));
        assert!(row(Ok(mark), false).ends_with(",5.000,TakenBack"));
        assert_eq!(row(Err(Miss::Edge), false), ",,,,,Edge");
    }
}
