//! A camera that moved, and what in the background shows how.

use super::check::{is_sound, need};
use super::{Clip, Mark, Project};
use crate::calibration::Calibration;
use crate::steady::MOST;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What takes the motion of the camera out. See [`crate::steady`] for how.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CameraMoves {
    /// The frame that every place is taken back to. The scale was drawn in it, and lengths in
    /// pixels are those of its picture.
    pub frame: usize,
    /// The frame that the axes were set in, if it is another one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axes_in: Option<usize>,
    /// Things in the background that stand still.
    pub points: Vec<FixedPoint>,
}

/// Something that stands still, and so shows how the camera moved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FixedPoint {
    /// Where it was seen, by frame. As for an object, places followed from one click share a
    /// run.
    pub marks: BTreeMap<usize, Mark>,
}

impl CameraMoves {
    /// The scale was set in this frame, so everything is taken back to it from now on. Axes
    /// that were set before stay where they are.
    pub fn scale_set_in(&mut self, frame: usize, calibration: &Calibration) {
        let has_axes = calibration.origin.is_some() || calibration.angle != 0.0;
        if has_axes {
            self.axes_in.get_or_insert(self.frame);
        }
        self.frame = frame;
        self.axes_in = self.axes_in.filter(|axes| *axes != frame);
    }

    pub fn axes_set_in(&mut self, frame: usize) {
        self.axes_in = Some(frame).filter(|frame| *frame != self.frame);
    }
}

impl Project {
    /// The camera, if its motion is to be taken out. Without any fixed point there is nothing
    /// to do that with, and everything is as if it had stood still.
    pub fn moving_camera(&self) -> Option<&CameraMoves> {
        let camera = self.camera.as_ref();
        camera.filter(|camera| !camera.points.is_empty())
    }
}

/// What is wrong with it, in words.
pub(super) fn check(camera: &CameraMoves, clip: &Clip) -> Result<(), String> {
    need(camera.points.len() <= MOST, "It has too many fixed points.")?;
    let last = camera
        .points
        .iter()
        .filter_map(|point| Some(*point.marks.last_key_value()?.0));
    need(
        last.chain(camera.axes_in)
            .chain([camera.frame])
            .all(|frame| frame < clip.frames),
        "Its fixed points mention a frame that its video does not have.",
    )?;
    let marks = camera.points.iter().flat_map(|point| &point.marks);
    for (frame, mark) in marks {
        if !is_sound(mark, clip) {
            return Err(format!(
                "The position of a fixed point in frame {frame} is impossible."
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    use crate::project::{ProjectError, TrackedObject};

    fn project() -> Project {
        let clip = Clip {
            name: "a.mp4".into(),
            width: 640,
            height: 480,
            frames: 100,
            rate: 30.0,
        };
        let mark = |frame: usize| Mark::by_hand(frame as f64 / 30.0, Point::new(9.0, 8.0), 5.0);
        let point = FixedPoint {
            marks: [(3, mark(3)), (40, mark(40))].into(),
        };
        Project {
            objects: vec![TrackedObject::new("A")],
            camera: Some(CameraMoves {
                frame: 3,
                axes_in: Some(40),
                points: vec![point.clone(), point],
            }),
            ..Project::new(clip)
        }
    }

    #[test]
    fn it_is_saved_and_read_again() {
        let project = project();
        let bytes = project.to_bytes().unwrap();
        assert_eq!(Project::from_bytes(&bytes).unwrap(), project);
        let still = Project {
            camera: None,
            ..project
        };
        let text = String::from_utf8(still.to_bytes().unwrap()).unwrap();
        assert!(!text.contains("camera"), "{text}");
    }

    #[test]
    fn what_is_impossible_is_refused() {
        let bad: [&dyn Fn(&mut CameraMoves); 7] = [
            &|camera| camera.frame = 100,
            &|camera| camera.axes_in = Some(100),
            &|camera| camera.points = vec![FixedPoint::default(); MOST + 1],
            &|camera| {
                let mark = camera.points[0].marks[&3];
                camera.points[0].marks.insert(100, mark);
            },
            &|camera| camera.points[1].marks.get_mut(&3).unwrap().pixel.x = f64::NAN,
            &|camera| camera.points[1].marks.get_mut(&3).unwrap().cov.xx = -1.0,
            &|camera| camera.points[1].marks.get_mut(&3).unwrap().radius = 1e9,
        ];
        for (k, spoil) in bad.iter().enumerate() {
            let mut project = project();
            spoil(project.camera.as_mut().unwrap());
            let refused = project.to_bytes();
            assert!(matches!(refused, Err(ProjectError::Unsound(_))), "{k}");
        }
    }

    /// From any text in its place, a project is read whole or not at all.
    #[test]
    fn damaged_text_does_no_harm() {
        let text = String::from_utf8(project().to_bytes().unwrap()).unwrap();
        let start = text.find("\"camera\"").unwrap();
        for part in [
            "\"camera\":7",
            "\"camera\":{}",
            "\"camera\":{\"frame\":-1,\"points\":[]}",
            "\"camera\":{\"frame\":1e99,\"points\":[]}",
            "\"camera\":{\"frame\":1,\"points\":[{\"marks\":{\"x\":1}}]}",
        ] {
            let spoiled = format!("{}{part}}}", &text[..start]);
            let read = Project::from_bytes(spoiled.as_bytes());
            assert!(matches!(read, Err(ProjectError::Damaged(_))), "{part}");
        }
        for end in (start..text.len()).step_by(7) {
            assert!(Project::from_bytes(&text.as_bytes()[..end]).is_err());
        }
    }

    #[test]
    fn the_axes_stay_in_their_frame_when_the_length_moves_to_another() {
        let mut project = project();
        let mut camera = CameraMoves::default();
        camera.scale_set_in(7, &project.calibration);
        // No axes were set, so they need no frame.
        assert_eq!((camera.frame, camera.axes_in), (7, None));
        project.calibration.origin = Some(Point::new(1.0, 2.0));
        camera.scale_set_in(9, &project.calibration);
        assert_eq!((camera.frame, camera.axes_in), (9, Some(7)));
        camera.scale_set_in(7, &project.calibration);
        assert_eq!((camera.frame, camera.axes_in), (7, None));
        camera.axes_set_in(8);
        assert_eq!((camera.frame, camera.axes_in), (7, Some(8)));
        camera.axes_set_in(7);
        assert_eq!((camera.frame, camera.axes_in), (7, None));
    }
}
