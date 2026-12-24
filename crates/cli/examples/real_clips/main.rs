//! Follows a click through published clips and fits the motion, to compare the
//! answer and its stated uncertainty with what is known about each clip.
//!
//! `real_clips <folder of clips> <new folder for results> <file of names> [hand]`
//!
//! With `hand` it uses the places in `a-places.csv` and follows nothing. With `student`
//! it counts what a student has to do, with the places in `known.csv` in the folder of
//! the names.
//!
//! `plan.rs` says where to click and who made the clips. Nothing in the tracker
//! or here is adjusted to suit them.

mod ask;
mod crop;
mod plan;
mod student;

use anyhow::{Context, Result, ensure};
use plan::Trial;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;
use student::{Answer, Student};
use tracker_core::calibration::Scale;
use tracker_core::fit::Fit;
use tracker_core::follow::{FollowError, Run, Target};
use tracker_core::geom::Point;
use tracker_core::project::{Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::video::{Picture, Video};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let clips = PathBuf::from(args.next().context("Say where the clips are.")?);
    let out = PathBuf::from(args.next().context("Say where to put the results.")?);
    let listed = PathBuf::from(args.next().context("Say which trials to run.")?);
    let names = std::fs::read_to_string(&listed)?;
    let how = args.next().unwrap_or_default();
    let known = listed.with_file_name("known.csv");
    std::fs::create_dir(&out)?;
    let mut stopped = 0;
    for trial in plan::trials(&clips)
        .iter()
        .filter(|t| names.lines().any(|n| n == t.name))
    {
        println!("\n## {}", trial.name);
        // One clip that cannot be followed must not hide the others.
        let done = match how.as_str() {
            "hand" => by_hand(trial, &clips),
            "student" => as_a_student(trial, &clips, &known, &out),
            _ => measure(trial, &clips, &out),
        };
        if let Err(why) = done {
            println!("STOPPED: {why:#}");
            stopped += 1;
        }
    }
    // Counting one as the program asking for help would hide a fault here.
    ensure!(stopped == 0, "{stopped} clips could not be tried");
    Ok(())
}

fn measure(trial: &Trial, clips: &Path, out: &Path) -> Result<()> {
    let video = Video::open(&clips.join(&trial.file))?;
    if trial.check_times {
        check_times(&video, &out.join(format!("{}-times.csv", trial.name)))?;
    }
    let target = Target {
        at: trial.click,
        radius: trial.radius,
    };
    match Run::start(&video, trial.frame, trial.last, target, 0) {
        Ok(run) => follow(trial, &video, run, out),
        Err(why @ FollowError::Nothing) => {
            println!("{why}");
            Ok(())
        }
        Err(why) => match ask::offered(&why) {
            None => Err(why.into()),
            Some(choices) => ask::choose(trial, choices, out)?
                .iter()
                .try_for_each(|chosen| measure(chosen, clips, out)),
        },
    }
}

fn follow(trial: &Trial, video: &Video, mut run: Run, out: &Path) -> Result<()> {
    let begun = Instant::now();
    let mut project = Project::new(Clip::of(video));
    project.objects = vec![TrackedObject::new("Object")];
    let mut text = String::from("frame,time,x,y,sigma_x,sigma_y,radius,missed\n");
    let mut seen = crop::Seen::new(&trial.name, out, trial.click);
    let mut frames = 0;
    for step in run.by_ref() {
        let step = step?;
        seen.show(&step)?;
        project.record(0, &step);
        frames += 1;
        write!(text, "{},{:.6},", step.frame, video.time(step.frame))?;
        match step.found {
            Ok(m) => writeln!(
                text,
                "{:.4},{:.4},{:.5},{:.5},{:.3},",
                m.pixel.x,
                m.pixel.y,
                m.cov.sigma_x(),
                m.cov.sigma_y(),
                m.radius
            )?,
            Err(why) => {
                println!("  frame {}: {why}", step.frame);
                writeln!(text, ",,,,,{why:?}")?;
            }
        }
    }
    let took = begun.elapsed().as_secs_f64();
    println!(
        "found {} of {frames} frames{}, {took:.1} s, {:.0} frames a second",
        project.objects[0].marks.len(),
        if run.gave_up() { " and gave up" } else { "" },
        frames as f64 / took,
    );
    std::fs::write(out.join(format!("{}.csv", trial.name)), text)?;
    answers(trial, project)
}

/// Count what a student does, for five sets of clicks, and how far off the places are.
fn as_a_student(trial: &Trial, clips: &Path, known: &Path, out: &Path) -> Result<()> {
    let mut places = BTreeMap::new();
    for line in std::fs::read_to_string(known)?.lines() {
        let parts: Vec<&str> = line.split(',').collect();
        if parts[0] == trial.name && parts[1].parse::<usize>()? >= trial.frame {
            let at = Point::new(parts[2].parse()?, parts[3].parse()?);
            places.insert(parts[1].parse()?, at);
        }
    }
    let Some((&end, _)) = places.last_key_value() else {
        return Ok(());
    };
    let video = Video::open(&clips.join(&trial.file))?;
    // As the window suggests: 25 places a second.
    let every = (video.rate() / 25.0).round().max(1.0) as usize;
    let mut text = String::from(
        "seed,total,clicks,choices,by_hand,stops,longest,worst,after,alone,gives_up\n",
    );
    for seed in 1..=5 {
        let follow = |frame, at, radius| click(&video, frame, end + 10, Target { at, radius });
        let student = || Student::new(&places, plan::size(&trial.name), every, seed, follow);
        let work = student().finish()?;
        let gives_up = student().giving_up().finish()?.total();
        let off = |(frame, at): (&usize, &Point)| Some(at.distance(*places.get(frame)?));
        writeln!(
            text,
            "{seed},{},{},{},{},{},{},{:.1},{},{},{gives_up}",
            work.total(),
            work.clicks,
            work.choices,
            work.by_hand,
            work.stops,
            work.longest,
            work.track.iter().filter_map(off).fold(0.0, f64::max),
            work.track.range(end + 1..).count(),
            places.len().div_ceil(every),
        )?;
    }
    std::fs::write(out.join(format!("{}-student.csv", trial.name)), text)?;
    Ok(())
}

/// Follow one click, as the window does.
fn click(video: &Video, frame: usize, end: usize, target: Target) -> Result<Answer> {
    let run = match Run::start(video, frame, end, target, 0) {
        Ok(run) => run,
        Err(FollowError::Nothing) => return Ok(Answer::Nothing),
        Err(why) => {
            return match ask::offered(&why) {
                Some(choices) => Ok(Answer::Unclear(choices.to_vec())),
                None => Err(why.into()),
            };
        }
    };
    let steps = run.map(|step| step.map(|s| (s.frame, s.found.ok().map(|m| m.pixel))));
    Ok(Answer::Ran(steps.collect::<Result<_, _>>()?))
}

/// The answer from places put by hand, one line for each frame.
fn by_hand(trial: &Trial, clips: &Path) -> Result<()> {
    let video = Video::open(&clips.join(&trial.file))?;
    let mut project = Project::new(Clip::of(&video));
    project.objects = vec![TrackedObject::new("Object")];
    for line in include_str!("a-places.csv").lines() {
        let parts: Vec<&str> = line.split(',').collect();
        if parts[0] == trial.name {
            let frame: usize = parts[1].parse()?;
            let at = Point::new(parts[2].parse()?, parts[3].parse()?);
            let radius = plan::size(&trial.name);
            project.put(0, frame, Mark::by_hand(video.time(frame), at, radius));
        }
    }
    println!(
        "{} places put by hand, {:.2} frames a second",
        project.objects[0].marks.len(),
        video.rate()
    );
    answers(trial, project)
}

/// What the program tells a student, for each scale line in the plan.
fn answers(trial: &Trial, mut project: Project) -> Result<()> {
    let choice = FitChoice {
        axis: trial.axis,
        model: trial.model,
        between: None,
    };
    for ruler in &trial.rulers {
        project.calibration.scale = ruler.length.map(|length| Scale::Line {
            a: ruler.a,
            b: ruler.b,
            length,
        });
        let analysis = project.analyse(&project.objects[0])?;
        match analysis.fit(choice) {
            Ok(found) => println!("  ANSWER {:14} {}", ruler.name, words(&found)),
            Err(why) => println!("  ANSWER {:14} {why}", ruler.name),
        }
        if ruler.name == trial.rulers[0].name {
            for note in &analysis.notes {
                println!("  NOTE {note}");
            }
        }
    }
    Ok(())
}

/// Every number with its 95 % interval, as the program shows it.
fn words(found: &Fit) -> String {
    let each = found.parameters.iter().zip(found.model.parameters());
    let mut text: String = each
        .map(|(value, name)| {
            format!(
                "{} {:.5} ± {:.5}  ",
                name.0,
                value.value,
                1.96 * value.sigma
            )
        })
        .collect();
    let _ = write!(text, "rms {:.6}", found.rms);
    text
}

/// The time of every picture as decoded, beside the time listed for its number.
fn check_times(video: &Video, to: &Path) -> Result<()> {
    let mut text = String::from("place,index,decoded,listed\n");
    for (place, frame) in video.frames(0, Picture::Yuv)?.enumerate() {
        let frame = frame?;
        let listed = video.time(frame.index);
        writeln!(
            text,
            "{place},{},{:.6},{listed:.6}",
            frame.index, frame.time
        )?;
    }
    std::fs::write(to, text)?;
    Ok(())
}
