//! `opt-track track`: from a click to motion.

use crate::output::{check_new, name, note, pasted, print, shown, write_new};
use crate::parse::Rectangle;
use crate::picture_file::{PictureFile, PictureOptions, need_two_names};
use crate::table_file::{TableFile, TableOptions};
use crate::{open_any, parse, report};
use anyhow::{Context, Result, anyhow, ensure};
use clap::Args;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf, absolute};
use std::time::Instant;
use tracker_core::calibration::{CalibrationError, Scale, go_round, in_order};
use tracker_core::export::Origin;
use tracker_core::follow::{FollowError, Run, TAKEN_BACK, Target, if_blurred_at_once};
use tracker_core::geom::{Measured, Point};
use tracker_core::kinematics::DEFAULT_WINDOW;
use tracker_core::project::{ClipRange, FitChoice, Project, ProjectError, TrackedObject};
use tracker_core::track::Object;
use tracker_core::video::Video;

#[derive(Args)]
pub struct Options {
    /// A video, or numbered pictures: one of them, several, or their folder
    #[arg(required = true)]
    pub video: Vec<PathBuf>,
    /// Where the object is in the first frame used, in pixels from the top left
    #[arg(long, value_name = "X,Y", value_parser = parse::point, allow_hyphen_values = true)]
    at: Point,
    /// Radius of the object in pixels, if finding it automatically goes wrong
    #[arg(long, value_name = "PIXELS", value_parser = parse::positive, allow_hyphen_values = true)]
    radius: Option<f64>,
    /// First frame to use, counting from 0
    #[arg(long, value_name = "FRAME", default_value_t = 0)]
    start: usize,
    /// Last frame to use
    #[arg(long, value_name = "FRAME")]
    end: Option<usize>,
    /// Two points a known distance apart, such as 33,410,33,150=1.0m
    #[arg(long, value_name = "X1,Y1,X2,Y2=LENGTH", value_parser = parse::scale, allow_hyphen_values = true)]
    scale: Option<(Scale, String)>,
    /// For a tilted camera: the four corners of something rectangular and its real width and
    /// height. Begin at the bottom left and go round by the bottom right, as the width is
    /// from the first corner to the second. It is used in place of --scale. Only motion flat
    /// against it comes out right
    #[arg(
        long,
        value_name = "X1,Y1,...,X4,Y4=WIDTHxHEIGHT",
        value_parser = parse::rectangle,
        allow_hyphen_values = true,
        conflicts_with = "scale"
    )]
    rectangle: Option<Rectangle>,
    /// For a lens that bends the picture: at least 4 points, better 5, along an edge that is
    /// really straight. Choose a long one near a side of the picture
    #[arg(
        long,
        value_name = "X1,Y1,X2,Y2,X3,Y3,...",
        value_parser = |text: &str| parse::edge(text).map(Edge),
        allow_hyphen_values = true
    )]
    straight_edge: Option<Edge>,
    /// Where the axes cross, in pixels. Usually where the object is in the first frame used
    #[arg(long, value_name = "X,Y", value_parser = parse::point, allow_hyphen_values = true)]
    origin: Option<Point>,
    /// Anticlockwise tilt of the x axis in degrees
    #[arg(
        long,
        value_name = "DEGREES",
        value_parser = parse::number,
        default_value_t = 0.0,
        allow_hyphen_values = true
    )]
    angle: f64,
    /// Frames a second when filmed, for a clip that plays in slow motion
    #[arg(long, value_name = "RATE", value_parser = parse::positive, allow_hyphen_values = true)]
    filmed_at: Option<f64>,
    /// For numbered pictures: the time from one picture to the next, where none is
    /// missing. They do not say it themselves. Pictures a second, with --filmed-at, do as well
    #[arg(long, value_name = "SECONDS", value_parser = parse::positive, allow_hyphen_values = true, conflicts_with = "filmed_at")]
    every: Option<f64>,
    /// Mass of the object in kilograms, to keep in the project, such as 0.200+-0.001.
    /// It should be within the second number 95 % of the time
    #[arg(long, value_name = "KG", value_parser = parse::mass, allow_hyphen_values = true, requires = "project")]
    mass: Option<Measured>,
    /// How many points each speed and acceleration is worked out from
    #[arg(long, value_name = "POINTS", value_parser = parse::window, default_value_t = DEFAULT_WINDOW)]
    smooth: usize,
    #[arg(
        long,
        value_name = "AXIS=CURVE",
        value_parser = parse::fit,
        help = format!("Fit a curve to x or y: {}", parse::curves())
    )]
    fit: Option<FitChoice>,
    #[command(flatten)]
    table: TableOptions,
    #[command(flatten)]
    picture: PictureOptions,
    /// Where to save the project, such as throw.motion
    #[arg(long, value_name = "FILE")]
    project: Option<PathBuf>,
    /// Say how long each stage took
    #[arg(long)]
    timings: bool,
}

/// Points along an edge. The command line would take a plain list as an option that can be
/// given many times.
#[derive(Clone, Debug)]
struct Edge(Vec<Point>);

pub fn run(options: &Options) -> Result<()> {
    let (file, picture) = check_outputs(options)?;
    let began = Instant::now();
    let video = open_any(&options.video)?;
    let mut project = set_up(&video, options)?;
    let opened = Instant::now();
    // From here on a problem must not lose what has been measured.
    let mut problems = Vec::new();
    problems.extend(follow(&video, &mut project, options)?);
    let tracked = Instant::now();
    let mut saved = None;
    if let Some(path) = &options.project {
        // Before the table, which can be made again from this.
        match save(&project, path) {
            Ok(()) => {
                note(&format!("Saved {}", name(path)));
                saved = Some(pasted(path, "PROJECT"));
                let (what, is_beside) = match project.pictures {
                    Some(_) => ("the pictures", project.pictures_beside(path).is_ok()),
                    None => ("the video", project.video_beside(path).is_some()),
                };
                if !is_beside {
                    note(&format!(
                        "Note: Put a copy of {what} in the same folder as the project, \
                         so that they can be opened together."
                    ));
                }
            }
            Err(why) => problems.push(format!("{why:#}")),
        }
    }
    if let Some(mass) = options.mass.filter(|mass| mass.sigma == 0.0) {
        note(&format!(
            "Note: The mass is treated as exact. To say how far out it could be, add that \
             after +-, such as --mass {}+-0.001",
            mass.value
        ));
    }
    let analysing = Instant::now();
    let analysis = project.analyse(&project.objects[0])?;
    let analysed = Instant::now();
    let curve = options.fit.map(|choice| report::curve(&analysis, choice));
    let curve = curve.transpose();
    let again = |what: &str, option: &str| {
        saved.as_ref().map(|project| {
            format!(
                "Nothing is lost. To make {what} from the project:\n  \
                 opt-track export {project} {option}"
            )
        })
    };
    report::notes(analysis.speed_doubt.as_slice());
    report::notes(&analysis.notes);
    if let Some(file) = &file {
        report::notes(&[analysis.about_uncertainties()]);
        let table = match &curve {
            Ok(Some(curve)) => &curve.table,
            _ => &analysis.table(),
        };
        if let Err(why) = file.write(table, &Origin::of(&project)) {
            problems.push(format!("{why:#}"));
            problems.extend(again("the table", &file.example));
        }
    }
    if let Some(picture) = &picture
        && let Err(why) = picture.write(&analysis, "", options.fit)
    {
        problems.push(format!("{why:#}"));
        problems.extend(again("the picture", &picture.example));
    }
    let mut results = format!("{} positions.\n", analysis.rows.len());
    match curve {
        Ok(Some(curve)) => {
            curve.print_notes();
            results += &curve.text;
        }
        Err(why) => {
            report::warnings_without_curve(&analysis);
            problems.push(format!("The curve does not fit. {why}"));
        }
        Ok(None) => report::warnings_without_curve(&analysis),
    }
    if options.timings {
        note(&format!(
            "Opening {:.1} ms, decoding and tracking {:.1} ms, speeds and accelerations {:.3} ms",
            1e3 * (opened - began).as_secs_f64(),
            1e3 * (tracked - opened).as_secs_f64(),
            1e3 * (analysed - analysing).as_secs_f64()
        ));
    }
    print(&results)?;
    ensure!(problems.is_empty(), problems.join("\n"));
    Ok(())
}

type Outputs<'a> = (Option<TableFile<'a>>, Option<PictureFile<'a>>);

/// Gives the files for the table and the picture, if there are to be any.
fn check_outputs(options: &Options) -> Result<Outputs<'_>> {
    let table = options.table.file()?;
    let picture = options.picture.file()?;
    if let (Some(table), Some(picture)) = (&table, &picture) {
        need_two_names(table, picture)?;
    }
    if let Some(project) = &options.project {
        check_new(project)?;
        let table = table.as_ref().map(|table| ("The table", table.path));
        let picture = picture
            .as_ref()
            .map(|picture| ("The picture", picture.path));
        for (what, path) in table.into_iter().chain(picture) {
            ensure!(
                absolute(path)? != absolute(project)?,
                "{what} and the project need different names."
            );
        }
    }
    Ok((table, picture))
}

fn save(project: &Project, path: &Path) -> Result<()> {
    write_new(path, &project.to_bytes()?)
}

/// A project with nothing tracked yet. Finds mistakes before time is spent on that.
fn set_up(video: &Video, options: &Options) -> Result<Project> {
    let last = video.frame_count() - 1;
    let (start, end) = (options.start, options.end.unwrap_or(last));
    ensure!(
        start.max(end) <= last,
        "Frames are counted from 0, and the last frame is {last}. Choose a smaller number."
    );
    ensure!(
        start <= end,
        "The last frame to use, {end}, comes before the first, {start}."
    );
    let part = (start, end) != (0, last);
    let mut project = Project::of(video);
    project.range = part.then_some(ClipRange {
        start,
        end,
        step: NonZeroUsize::MIN,
    });
    ensure!(
        options.every.is_none() || project.pictures.is_some(),
        "--every is for numbered pictures. For a video that plays in slow motion, use --filmed-at."
    );
    project.filmed_at = options.every.map(|every| 1.0 / every).or(options.filmed_at);
    // Before any time is spent, as nothing could be worked out.
    project.has_times().map_err(|why| match why {
        CalibrationError::NoTimes => anyhow!("{}", crate::TIMES),
        why => why.into(),
    })?;
    project.window = options.smooth;
    project.objects = vec![TrackedObject {
        mass: options.mass,
        fit: options.fit,
        ..TrackedObject::new("Object")
    }];
    let calibration = &mut project.calibration;
    if let Some((scale, unit)) = &options.scale {
        calibration.scale = Some(*scale);
        calibration.unit.clone_from(unit);
    }
    if let Some(Edge(points)) = &options.straight_edge {
        let found = calibration.with_straight_edge(points).context(
            "The points in --straight-edge say too little about the lens. Choose a long edge \
             near a side of the picture, not through its middle, and give up to 50 points along \
             all of it.",
        )?;
        *calibration = found.calibration;
        let could_be = 1.96 * calibration.bulge_error().unwrap_or(f64::INFINITY);
        if calibration.lens.bulge.abs() < could_be {
            note(
                "Note: The points in --straight-edge lie as straight as they can show, so \
                 there is nothing to correct. Results are surer without it.",
            );
        }
    }
    if let Some(given) = &options.rectangle {
        let is_round = go_round(given.corners);
        let corners = if is_round {
            given.corners
        } else {
            in_order(given.corners)
        };
        let found = calibration.with_rectangle(corners, given.size);
        *calibration = found
            .context("Check the numbers in --rectangle.")?
            .calibration;
        calibration.unit.clone_from(&given.unit);
        note(&about_width(given, corners, is_round));
    }
    calibration.angle = options.angle.to_radians();
    calibration.origin = options.origin;
    project.mapping()?;
    project.to_bytes().map_err(|why| match why {
        ProjectError::Unsound(why) => anyhow!(
            "These settings do not make a sound project. {why}\n\
             Check the numbers in --scale, --rectangle, --straight-edge, --origin, --angle, \
             --filmed-at, --every and --mass."
        ),
        why => why.into(),
    })?;
    Ok(project)
}

/// Which side of the rectangle the width was taken for. A mistake there gives a neat curve
/// with wrong numbers.
fn about_width(given: &Rectangle, corners: [Point; 4], is_round: bool) -> String {
    let [a, b, c, _] = corners.map(|corner| format!("{},{}", corner.x, corner.y));
    let Rectangle {
        size: (width, height),
        unit,
        ..
    } = given;
    let guessed = if is_round {
        ""
    } else {
        " The corners did not go round from the bottom left by the bottom right, so this is a guess."
    };
    format!(
        "Note: The width, {width} {unit}, is taken from {a} to {b}, and the height, {height} \
         {unit}, from {b} to {c}.{guessed} If that is wrong, give the corners from the bottom \
         left round by the bottom right."
    )
}

/// Everything that could have been clicked, and what to type for each.
fn unclear(choices: &[Object]) -> String {
    let ask = match choices {
        [_] => {
            "The place given looks different from the rest of what is inside the outline \
             around it. If this is the object, give its middle and radius. If not, give those \
             of the one you want."
        }
        _ => {
            "More than one object could be at the place given. Give the middle and radius of \
             the one you want."
        }
    };
    ask.to_owned() + &to_type(choices)
}

fn to_type(choices: &[Object]) -> String {
    let options = choices.iter().map(|o| {
        format!(
            "\n  --at {:.1},{:.1} --radius {:.1}",
            o.centre.x, o.centre.y, o.radius
        )
    });
    options.collect()
}

/// Fill in the marks. Gives what went wrong if the video could not be read to the end.
fn follow(video: &Video, project: &mut Project, options: &Options) -> Result<Option<String>> {
    let last = video.frame_count() - 1;
    let (start, end) = (options.start, options.end.unwrap_or(last));
    let target = Target {
        at: options.at,
        radius: options.radius,
    };
    let mut run = Run::start(video, start, end, target, 0).map_err(|why| match why {
        FollowError::Outside => anyhow!(
            "{why} The picture is {} by {} pixels, counted from its top left corner.",
            video.width,
            video.height
        ),
        FollowError::Unclear(choices) => anyhow!("{}", unclear(&choices)),
        FollowError::Far(object) => anyhow!(
            "The outline found there has its middle far from the place given. If it is the \
             object, give its middle and radius. If not, give those of the one you want.{}",
            to_type(&[object])
        ),
        why => anyhow!(shown(&why.to_string())),
    })?;
    let mut reached = start;
    // The first frame without it, and why, if it has not been found since.
    let mut lost = None;
    let mut damaged = None;
    for step in run.by_ref() {
        let step = match step {
            Ok(step) => step,
            Err(why) => {
                let why = shown(&why.to_string());
                damaged = Some(format!(
                    "The video could only be read as far as frame {reached}. {why}\n\
                     The results stop there. For the rest, copy the video again."
                ));
                break;
            }
        };
        reached = step.frame;
        match step.found {
            Ok(mark) if mark.is_click() => note(&format!(
                "Following an object of radius {:.1} px at {:.1}, {:.1}",
                mark.radius, mark.pixel.x, mark.pixel.y
            )),
            Ok(_) => lost = None,
            // Later reasons come from looking only where it is expected by then.
            Err(why) => {
                lost.get_or_insert((reached, why));
            }
        }
        project.record(0, &step);
    }
    let led_nowhere = run.led_nowhere();
    let ask = lost.and_then(|_| project.check_before(0, reached));
    let ask = ask.filter(|_| !led_nowhere);
    if let Some((from, why)) = lost {
        note(&if run.gave_up() {
            format!("Stopped at frame {reached}. {why}")
        } else {
            format!("Lost at frame {from}. {why}")
        });
    }
    if let Some(ask) = &ask {
        note(&ask.words);
    }
    if reached < end && damaged.is_none() && !run.gave_up() {
        note(&format!(
            "Note: The video has no pictures after frame {reached}, though it lists more."
        ));
    }
    if led_nowhere {
        project.take_back_click(0, start);
        note(&format!(
            "{TAKEN_BACK} To mark it by hand, open the clip in the window."
        ));
    }
    let blur = lost.and_then(|(from, why)| {
        if led_nowhere {
            if_blurred_at_once(why)
        } else {
            project.if_blurred(0, from, why)
        }
    });
    if let Some(words) = blur {
        note(words);
    }
    tell_of_others(project, ask.map_or(0, |ask| ask.frames.len()));
    Ok(damaged)
}

/// Say if there are more places to check than those just before the object was lost.
fn tell_of_others(project: &Project, asked: usize) {
    let count = project.to_check(0).len();
    let reason = project.objects[0].reason();
    if let Some(words) = reason.of_run().filter(|_| count > 0) {
        note(&format!(
            "{}: {words} Places that have not been checked: {count}.",
            reason.label()
        ));
    } else if count > asked {
        note(&not_checked(count));
    }
}

fn not_checked(count: usize) -> String {
    if count == 1 {
        return "Warning: 1 place near where the object was lost has not been checked. \
                It may be wrong."
            .into();
    }
    format!(
        "Warning: {count} places near where the object was lost have not been checked. \
         Some may be wrong."
    )
}

#[cfg(test)]
mod tests {
    use super::not_checked;

    #[test]
    fn one_place_is_told_as_one() {
        assert!(not_checked(1).contains("1 place near") && not_checked(1).contains(" has not "));
        assert!(not_checked(2).contains("2 places near") && not_checked(2).contains(" have not "));
    }
}
