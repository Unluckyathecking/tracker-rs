//! Where to click in each clip, decided before any answer was seen.
//!
//! Credits. The clips are fetched for each run and never kept here.
//! - `a-`: Oziane Lima de Andrade and Jackson Martins de Souza, CC BY 4.0,
//!   <https://zenodo.org/records/23146349>. The clicks and scale lines are the
//!   authors' own, rounded to a whole pixel, and so are the places in
//!   `a-places.csv`.
//! - `b-`: Delfys75 by Castañeda Garcia, Warchocki, van Gemert, Brinks and
//!   Tömen, <https://arxiv.org/abs/2410.01376>, shared by Jaswar on Kaggle
//!   under the MIT licence.
//! - `d`: Ege Gürkan, Berkay Beyaz and Boran Özüpak, CC BY 4.0,
//!   <https://zenodo.org/records/25400296>.
//! - `e`: Rhetos, CC BY-SA 4.0, "Fadenpendelgeschwindigkeit (2 grad)" on
//!   Wikimedia Commons.

use std::path::Path;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::Axis;

/// A scale line. Without a length, answers are in pixels.
#[derive(Clone)]
pub struct Ruler {
    pub name: &'static str,
    pub a: Point,
    pub b: Point,
    pub length: Option<f64>,
}

#[derive(Clone)]
pub struct Trial {
    pub name: String,
    pub file: String,
    /// The frame clicked, and the last to search.
    pub frame: usize,
    pub last: usize,
    pub click: Point,
    pub radius: Option<f64>,
    pub axis: Axis,
    pub model: Model,
    pub rulers: Vec<Ruler>,
    pub check_times: bool,
}

/// Frame, place clicked, and the ends of a line 0.06 m long in the middle.
type Drop = (usize, f64, f64, f64, f64);

const SLR: [Drop; 10] = [
    (204, 1877.0, 482.0, 890.1, 1023.1),
    (236, 1820.0, 484.0, 889.9, 1023.0),
    (183, 1804.0, 480.0, 889.9, 1022.2),
    (188, 1807.0, 480.0, 889.9, 1022.7),
    (191, 1870.0, 482.0, 889.7, 1023.1),
    (179, 1849.0, 476.0, 889.7, 1023.1),
    (168, 1827.0, 476.0, 890.0, 1023.4),
    (180, 1844.0, 476.0, 890.3, 1023.4),
    (172, 1838.0, 477.0, 889.8, 1022.6),
    (129, 1828.0, 478.0, 890.0, 1022.3),
];

/// Turned upright, as these clips are shown.
const PHONE: [Drop; 10] = [
    (15, 438.0, 66.0, 891.4, 1020.0),
    (16, 435.0, 76.0, 890.2, 1020.3),
    (19, 440.0, 42.0, 892.5, 1021.1),
    (4, 440.0, 58.0, 893.2, 1022.0),
    (8, 439.0, 60.0, 893.2, 1022.0),
    (27, 437.0, 39.0, 890.5, 1020.7),
    (8, 434.0, 87.0, 890.5, 1021.2),
    (6, 435.0, 112.0, 890.4, 1021.0),
    (10, 437.0, 119.0, 890.0, 1019.9),
    (10, 436.0, 80.0, 890.3, 1020.1),
];

/// Marks 0.02 m apart, all seen by the fixed camera of the `a-slr` clips.
const MARKS: [f64; 45] = [
    10.0, 51.7, 91.1, 131.2, 173.1, 214.3, 255.9, 298.4, 340.8, 382.9, 425.8, 469.7, 513.2, 557.2,
    600.9, 644.2, 688.7, 734.0, 778.0, 822.2, 867.3, 911.3, 956.0, 1001.3, 1044.9, 1090.1, 1132.7,
    1177.5, 1221.4, 1264.3, 1308.3, 1352.2, 1394.6, 1437.3, 1479.6, 1520.7, 1563.4, 1606.4, 1647.1,
    1687.7, 1727.9, 1766.1, 1805.8, 1844.8, 1884.5,
];
const MARKS_Y: f64 = 543.0;

/// The circles drawn round a sliding block, as shares of the one from its outline.
const DRAWN: [(&str, f64); 3] = [
    ("outline", 1.0),
    ("outline-small", 0.9),
    ("outline-large", 1.1),
];

/// Every clip as clicked, then the clips where the size chosen from the click
/// was wrong, again with a size given by hand, then the sliding blocks from their outline.
pub fn trials(clips: &Path) -> Vec<Trial> {
    let sized = clicked(clips).into_iter().filter_map(with_size);
    let drawn = clicked(clips)
        .into_iter()
        .filter_map(|trial| with_outline(clips, &trial));
    clicked(clips)
        .into_iter()
        .chain(sized)
        .chain(drawn.flatten())
        .collect()
}

/// A sliding block with the circle that has the middle and the area of the dataset's own
/// outline in the picture clicked, and with that circle a tenth too small and too large.
fn with_outline(clips: &Path, trial: &Trial) -> Option<[Trial; 3]> {
    if !trial.name.starts_with("b-slid") {
        return None;
    }
    let text = std::fs::read_to_string(clips.join(format!("{}-circle.txt", trial.name))).ok()?;
    let mut numbers = text.split_whitespace().map(str::parse::<f64>);
    let mut next = || numbers.next()?.ok();
    let (x, y, radius) = (next()?, next()?, next()?);
    Some(DRAWN.map(|(way, share)| Trial {
        name: format!("{}-{way}", trial.name),
        click: Point::new(x, y),
        radius: Some(radius * share),
        ..trial.clone()
    }))
}

/// The size a person would draw round the object, read off the clicked picture or the
/// outline that came with it.
pub fn size(name: &str) -> f64 {
    match name {
        name if name.starts_with("a-") => 20.0,
        name if name.starts_with("b-pend") => 110.0,
        name if name.starts_with("b-slid") => 58.0,
        "d" => 40.0,
        "clip-e-hook" => 70.0,
        "clip-e-ball" => 280.0,
        _ => unreachable!("{name} is not in the plan"),
    }
}

fn with_size(trial: Trial) -> Option<Trial> {
    if trial.name.starts_with("b-pend") || trial.name == "clip-e-ball" {
        return None;
    }
    Some(Trial {
        name: format!("{}-sized", trial.name),
        radius: Some(size(&trial.name)),
        ..trial
    })
}

fn clicked(clips: &Path) -> Vec<Trial> {
    let slr = SLR.iter().enumerate().map(|(i, drop)| falling(i, drop));
    let phone = PHONE.iter().enumerate().map(|(i, drop)| dropped(i, drop));
    let swings = [45, 90, 150]
        .into_iter()
        .flat_map(|size| (1..=5).map(move |n| format!("b-pend-{size}-{n:02}")));
    let slides = ["low", "mid", "high"]
        .into_iter()
        .flat_map(|size| (1..=5).map(move |n| format!("b-slid-{size}-{n:02}")));
    slr.chain(phone)
        .chain(swings.filter_map(|name| first_seen(clips, name, Model::DampedSine)))
        .chain(slides.filter_map(|name| first_seen(clips, name, Model::Parabola)))
        .chain([
            spring(),
            slow_swing("clip-e-ball", 960.0),
            slow_swing("clip-e-hook", 600.0),
        ])
        .collect()
}

fn plain(name: String, file: String, frame: usize, click: Point) -> Trial {
    Trial {
        name,
        file,
        frame,
        last: usize::MAX,
        click,
        radius: None,
        axis: Axis::X,
        model: Model::Parabola,
        rulers: vec![Ruler {
            name: "pixels",
            a: click,
            b: click,
            length: None,
        }],
        check_times: false,
    }
}

fn falling(i: usize, &(frame, x, y, a, b): &Drop) -> Trial {
    let name = format!("a-slr-{:02}", i + 1);
    let marks: Vec<Point> = MARKS.iter().map(|x| Point::new(*x, MARKS_Y)).collect();
    let between = |name, from: usize, to: usize| Ruler {
        name,
        a: marks[from],
        b: marks[to],
        length: Some(0.02 * (to - from) as f64),
    };
    let rulers = vec![
        between("whole 0.88 m", 0, 44),
        across("middle 0.06 m", a, b, 0.06),
        between("middle 0.2 m", 17, 27),
        between("left 0.2 m", 0, 10),
        between("right 0.2 m", 34, 44),
    ];
    Trial {
        rulers,
        ..plain(name.clone(), format!("{name}.mov"), frame, Point::new(x, y))
    }
}

fn across(name: &'static str, a: f64, b: f64, length: f64) -> Ruler {
    Ruler {
        name,
        a: Point::new(a, MARKS_Y),
        b: Point::new(b, MARKS_Y),
        length: Some(length),
    }
}

fn dropped(i: usize, &(frame, x, y, a, b): &Drop) -> Trial {
    let name = format!("a-phone-{:02}", i + 1);
    // These lie down the picture, but only their length matters.
    let mut rulers = vec![across("middle 0.06 m", a, b, 0.06)];
    if i == 0 {
        rulers.push(across("bottom 0.1 m", 1663.0, 1875.8, 0.1));
    }
    Trial {
        axis: Axis::Y,
        rulers,
        ..plain(name.clone(), format!("{name}.mp4"), frame, Point::new(x, y))
    }
}

/// Click the middle of the object where the dataset's own outline first shows
/// all of it, to the nearest 5 pixels, as a person might.
fn first_seen(clips: &Path, name: String, model: Model) -> Option<Trial> {
    let text = std::fs::read_to_string(clips.join(format!("{name}-click.txt"))).ok()?;
    let mut numbers = text.split_whitespace().map(str::parse::<f64>);
    let mut next = || numbers.next()?.ok();
    let (frame, x, y) = (next()?, next()?, next()?);
    let file = format!("{name}-video.mp4");
    Some(Trial {
        model,
        ..plain(name, file, frame as usize, Point::new(x, y))
    })
}

fn spring() -> Trial {
    Trial {
        axis: Axis::Y,
        model: Model::DampedSine,
        check_times: true,
        ..plain("d".into(), "d.mp4".into(), 0, Point::new(205.0, 320.0))
    }
}

/// The first stretch of clip E at its true speed, from a turning point on. The
/// ball is cut off by the bottom of the picture, so its hook is tried as well.
fn slow_swing(name: &str, y: f64) -> Trial {
    Trial {
        last: 1820,
        model: Model::Sine,
        ..plain(name.into(), "e.webm".into(), 1703, Point::new(614.0, y))
    }
}
