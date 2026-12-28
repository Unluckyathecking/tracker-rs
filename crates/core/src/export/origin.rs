//! How the numbers in a file were made.

use crate::calibration::Scale;
use crate::notation::written;
use crate::project::Project;
use crate::table::unit_text;

/// How the numbers were made, in words, so that someone else could check them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Origin {
    /// Name of the video.
    pub video: String,
    /// Such as `1.00 m is 512.3 pixels`.
    pub scale: String,
    /// Such as `240 frames a second, played back at 30`.
    pub frame_rate: String,
    /// Such as `Each speed is from a curve through 7 points`.
    pub smoothing: String,
    /// Warnings and anything else worth keeping with the data.
    pub notes: Vec<String>,
}

impl Origin {
    /// What the settings of a project say. The notes are left empty.
    pub fn of(project: &Project) -> Self {
        Self {
            video: project.clip.name.clone(),
            scale: scale(project),
            frame_rate: frame_rate(project),
            smoothing: format!(
                "Each speed and acceleration is from a curve through {} points",
                project.window
            ),
            notes: Vec::new(),
        }
    }
}

/// What was measured in the video, and how long the user said it is.
fn scale(project: &Project) -> String {
    let calibration = &project.calibration;
    let unit = unit_text(&calibration.unit);
    let scale = match calibration.scale {
        Some(Scale::Line { a, b, length }) => {
            let marks = match calibration.marks_between.len() {
                0 => String::new(),
                1 => ", with 1 mark between its ends,".into(),
                n => format!(", with {n} marks between its ends,"),
            };
            let pixels = written(&format!("{:.1}", a.distance(b)));
            let length = written(&length.to_string());
            format!("A line {pixels} pixels long{marks} was set as {length} {unit}")
        }
        Some(Scale::Rectangle { width, height, .. }) => {
            let [width, height] = [width, height].map(|side| written(&side.to_string()));
            format!("A rectangle in the video was set as {width} {unit} by {height} {unit}")
        }
        None => "None, so lengths are in pixels".into(),
    };
    match calibration.edge.len() {
        0 => scale,
        n => format!("{scale}. The lens is corrected with {n} points along a straight edge"),
    }
}

/// Empty if the video does not tell.
fn frame_rate(project: &Project) -> String {
    let rate = written(&((100.0 * project.clip.rate).round() / 100.0).to_string());
    match project.filmed_at {
        Some(taken) if project.pictures.is_some() => {
            let between = rounded(1.0 / taken);
            written(&format!(
                "{taken} pictures a second, or one every {between} s, as typed by the user"
            ))
        }
        _ if project.clip.rate <= 0.0 => String::new(),
        Some(filmed) => {
            let filmed = written(&filmed.to_string());
            format!("Filmed at {filmed} frames a second, played back at {rate}")
        }
        None => format!("{rate} frames a second"),
    }
}

/// To six digits, wherever they begin.
fn rounded(value: f64) -> f64 {
    format!("{value:.5e}").parse().unwrap_or(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    use crate::project::Clip;

    fn project() -> Project {
        Project::new(Clip {
            name: "throw.mp4".into(),
            width: 640,
            height: 480,
            frames: 100,
            rate: 29.97003,
        })
    }

    #[test]
    fn the_scale_is_told_as_it_was_set() {
        let mut project = project();
        assert_eq!(Origin::of(&project).scale, "None, so lengths are in pixels");
        let point = Point::new;
        let (a, b, length) = (point(0.0, 0.0), point(30.0, 40.0), 0.5);
        project.calibration.unit = "m".into();
        project.calibration.scale = Some(Scale::Line { a, b, length });
        let line = |marks: &str| format!("A line 50.0 pixels long{marks} was set as 0.5 m");
        assert_eq!(Origin::of(&project).scale, line(""));
        project.calibration.marks_between = vec![point(15.0, 20.0)];
        let marks = ", with 1 mark between its ends,";
        assert_eq!(Origin::of(&project).scale, line(marks));
        project.calibration.marks_between = Vec::new();
        project.calibration.scale = Some(Scale::Rectangle {
            corners: [a, b, a, b],
            width: 2.0,
            height: 1.5,
        });
        let told = "A rectangle in the video was set as 2 m by 1.5 m";
        assert_eq!(Origin::of(&project).scale, told);
        project.calibration.edge = vec![a, b, a];
        let told = format!("{told}. The lens is corrected with 3 points along a straight edge");
        assert_eq!(Origin::of(&project).scale, told);
    }

    #[test]
    fn slow_motion_is_told_and_an_unknown_rate_is_not_made_up() {
        let mut project = project();
        assert_eq!(Origin::of(&project).frame_rate, "29.97 frames a second");
        project.filmed_at = Some(240.0);
        let told = "Filmed at 240 frames a second, played back at 29.97";
        assert_eq!(Origin::of(&project).frame_rate, told);
        project.clip.rate = 0.0;
        assert_eq!(Origin::of(&project).frame_rate, "");
    }

    #[test]
    fn the_time_between_pictures_has_the_comma_that_was_chosen() {
        use crate::notation::{Decimal, Notation, Style, within};
        let mut project = project();
        project.pictures = serde_json::from_str(r#"{"step":1,"stretches":[[1,9]]}"#).ok();
        project.filmed_at = Some(12.5);
        assert!(project.pictures.is_some());
        let point = Origin::of(&project).frame_rate;
        assert!(point.starts_with("12.5 pictures a second, or one every 0.08 s,"));
        let style = Style::with(Decimal::Comma);
        let notation = Notation {
            style,
            ..Notation::default()
        };
        let comma = within(notation, || Origin::of(&project).frame_rate);
        assert!(
            comma.starts_with("12,5 pictures a second, or one every 0,08 s,"),
            "{comma}"
        );
    }
}
