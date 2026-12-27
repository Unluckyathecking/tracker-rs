//! Takes out the motion of a camera, with things in the background that stand still.

mod model;

use super::{Canvas, Plugin, Touch};
use crate::model::{Answer, Session, Work};
use crate::ui::theme::palette;
use crate::ui::{is_meant, main_button, say};
use eframe::egui::{Color32, ProgressBar, RichText, Stroke, Ui};
use model::{Chosen, Followed, KEY};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// How often to look how far it is.
const LOOK: Duration = Duration::from_millis(100);

/// What it cannot do. The first is the one that people walk into.
const LIMITS: &str = "The camera may turn, tilt and zoom, but not be carried along: near things \
     then shift more than far ones. The points should be about as far away as the motion. A quick \
     shake can bend the picture, which is not undone.";

#[derive(Default)]
pub struct SteadyCamera {
    /// Things that have not been followed yet.
    chosen: Vec<Chosen>,
    going: Option<Going>,
    /// The program is to look for some, once the picture is at hand.
    is_looking: bool,
    /// Why the last thing asked for was not done, or not all of it.
    problem: Option<String>,
}

struct Going {
    done: Arc<AtomicUsize>,
    all: usize,
}

impl SteadyCamera {
    fn choose(&mut self, session: &Session, one: Chosen) {
        self.problem = model::is_full(session, &self.chosen);
        if self.problem.is_none() {
            self.chosen.push(one);
        }
    }

    fn start(&mut self, session: &mut Session) {
        self.problem = None;
        let end = session.used_part().1;
        let done = Arc::new(AtomicUsize::new(0));
        self.going = Some(Going {
            done: done.clone(),
            all: model::frames_to_follow(&self.chosen, end),
        });
        let chosen = self.chosen.clone();
        session.start_work(Work::new(KEY, move |video, is_wanted| {
            // It is asked once for each picture.
            let count = || {
                done.fetch_add(1, Ordering::Relaxed);
                is_wanted()
            };
            model::follow(video, &chosen, end, &count)
        }));
    }

    fn progress(&mut self, ui: &mut Ui, session: &mut Session) {
        let Some(going) = &self.going else {
            return;
        };
        let done = going.done.load(Ordering::Relaxed).min(going.all);
        ui.label("Following the fixed points.");
        let part = done as f32 / going.all.max(1) as f32;
        ui.add(ProgressBar::new(part).text(format!("{done} of {} frames", going.all)));
        ui.ctx().request_repaint_after(LOOK);
        if is_meant(&ui.button("Stop following")) {
            session.stop_work(KEY);
            self.going = None;
            self.problem = Some("Stopped, so nothing was kept.".into());
        }
    }

    fn waiting(&mut self, ui: &mut Ui, session: &mut Session) {
        if is_meant(&main_button(ui, "Follow them")) {
            self.start(session);
        }
        let before = model::points(session).len();
        let mut gone = None;
        for (k, one) in self.chosen.iter().enumerate() {
            let name = model::name(before + k + 1);
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{name}, in frame {}", one.frame));
                if is_meant(&ui.button(format!("Remove {name}"))) {
                    gone = Some(k);
                }
            });
        }
        if let Some(gone) = gone {
            self.chosen.remove(gone);
            self.problem = None;
        }
    }

    fn kept(&mut self, ui: &mut Ui, session: &mut Session) {
        let alert = palette(ui).on_alert;
        match model::motion(session, session.frame()) {
            Some(Ok(told)) => drop(ui.label(told)),
            Some(Err(why)) => drop(ui.label(RichText::new(why).color(alert))),
            None => {}
        }
        let doubts = session
            .camera_motion()
            .and_then(|steady| steady.as_ref().ok());
        if doubts.is_some_and(|steady| steady.disagree) {
            let told = "The points do not move together. One of them moves, or the camera was \
                        carried along. Do not trust the results.";
            ui.label(RichText::new(told).color(alert));
        }
        self.frame_of_length(ui, session);
        let mut gone = None;
        for place in 0..model::points(session).len() {
            let name = model::name(place + 1);
            let (told, is_bad) = model::about(session, place);
            ui.label(RichText::new(&name).strong());
            say(ui, &told, is_bad);
            if is_meant(&ui.button(format!("Remove {name}"))) {
                gone = Some(place);
            }
        }
        if let Some(gone) = gone {
            self.problem = model::remove(session, gone).err();
        }
    }

    /// A length drawn before the first fixed point could belong to any frame.
    fn frame_of_length(&mut self, ui: &mut Ui, session: &mut Session) {
        let Some(set_in) = session.project().camera.as_ref().map(|camera| camera.frame) else {
            return;
        };
        let frame = session.frame();
        if session.project().calibration.scale.is_none() || frame == set_in {
            return;
        }
        let told = format!(
            "Your known length counts as drawn in frame {set_in}. If it was drawn in this one, \
             {frame}, say so."
        );
        say(ui, &told, false);
        if is_meant(&ui.button("It was drawn in this frame")) {
            self.problem = model::set_frame(session, frame).err();
        }
    }
}

impl Plugin for SteadyCamera {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        "Camera that moved"
    }

    fn about(&self) -> &'static str {
        "Take out the motion of a camera that was held in the hand, turned or zoomed."
    }

    fn search(&self) -> &'static str {
        // "Relative motion" comes first for some of these. It stands before this one in the list.
        "handheld shake shaking shaky wobble pan tripod steady stabilise stabilize moving \
         background fixed points"
    }

    fn enter(&mut self, session: &mut Session) {
        // What is followed from here on covers all of the part in use.
        if model::points(session).is_empty() && self.chosen.is_empty() {
            session.show(session.used_part().0);
        }
    }

    fn leave(&mut self, session: &mut Session) {
        session.stop_work(KEY);
        *self = Self::default();
    }

    fn hint(&self, session: &Session) -> String {
        if self.going.is_some() {
            return "Following the fixed points.".into();
        }
        model::hint(session, &self.chosen)
    }

    fn takes_touches(&self) -> bool {
        true
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        if self.going.is_some() {
            return;
        }
        // A drag goes from the middle to the edge, as for an object.
        let (frame, at, radius) = match touch {
            Touch::Click { frame, at } => (frame, at, 0.0),
            Touch::Drop { frame, from, to } => (frame, from, from.distance(to)),
            Touch::Drag { .. } => return,
        };
        // A shorter one was a click with an unsteady hand.
        let least = model::radius(session) / 2.0;
        let radius = if radius < least {
            model::radius(session)
        } else {
            radius
        };
        self.choose(session, Chosen { frame, at, radius });
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let Some(frame) = canvas.frame.filter(|_| canvas.is_active) else {
            return;
        };
        if self.is_looking
            && let Some(picture) = canvas.picture()
        {
            self.is_looking = false;
            match model::propose(session, &self.chosen, frame, &picture) {
                Ok(found) => {
                    self.problem = None;
                    self.chosen.extend(found);
                }
                Err(why) => self.problem = Some(why),
            }
        }
        let ring = |at, radius: f64, number: usize| {
            let middle = canvas.to_screen(at);
            let radius = (radius as f32 * canvas.scale()).max(5.0);
            let painter = canvas.painter();
            painter.circle_stroke(
                middle,
                radius,
                Stroke::new(4.0, Color32::from_black_alpha(170)),
            );
            painter.circle_stroke(middle, radius, Stroke::new(2.0, canvas.colour()));
            canvas.label(at, &number.to_string());
        };
        let fixed = model::points(session);
        for (k, point) in fixed.iter().enumerate() {
            if let Some(mark) = point.marks.get(&frame) {
                ring(mark.pixel, mark.radius, k + 1);
            }
        }
        for (k, one) in self.chosen.iter().enumerate() {
            if one.frame == frame {
                ring(one.at, one.radius, fixed.len() + k + 1);
            }
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        // Another tool may have taken the clip.
        if self.going.is_some() && !session.is_working(KEY) {
            self.going = None;
        }
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        if self.going.is_some() {
            self.progress(ui, session);
            return;
        }
        if !self.chosen.is_empty() {
            self.waiting(ui, session);
        } else if model::points(session).is_empty() {
            ui.label(
                "Choose at least two things in the background that stand still, such as the \
                 corners of a poster. Four or more, far apart, are best: then one that moves is \
                 found out.",
            );
        }
        let is_room = model::is_full(session, &self.chosen).is_none();
        if is_room && is_meant(&ui.button("Suggest some")) {
            self.is_looking = true;
        }
        if self.is_looking {
            ui.label("Looking for some.");
        }
        self.kept(ui, session);
        say(ui, LIMITS, false);
    }

    fn hear(&mut self, session: &mut Session, answer: Result<Answer, String>) {
        if self.going.take().is_none() {
            return;
        }
        let kept = match answer {
            Ok(answer) => match answer.downcast_ref::<Followed>() {
                Some(followed) => model::keep(session, followed),
                None => return,
            },
            Err(why) => Err(why),
        };
        match kept {
            Ok(problem) => {
                self.problem = problem;
                self.chosen.clear();
            }
            Err(why) => self.problem = Some(why),
        }
    }
}
