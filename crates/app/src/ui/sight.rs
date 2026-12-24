//! What the person can see, which is not always what was drawn last.
//!
//! A picture takes time to reach the screen, a second or more if graphics are slow.
//! Nobody can say which picture a click made meanwhile was meant for. So it counts
//! only if one picture, in one place, was certainly on the screen from before the
//! button went down until it was let go. Whatever does not count is said to be lost,
//! and stays said until the person can have read it.

use super::view::View;
use super::{cross, keys};
use crate::model::{Aim, Session};
use eframe::egui::{Context, Event, Id, LayerId, Order, Painter, PointerButton, Pos2, Ui};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tracker_core::geom::Point;

/// Time from the end of the drawing until the screen shows it for certain. The
/// graphics driver and the system can each hold a picture back for a moment.
const ON_ITS_WAY: Duration = Duration::from_millis(50);

/// When to draw again if nothing has been heard. The system can leave a picture out.
const UNHEARD: Duration = Duration::from_secs(1);

/// How long something has to be on the screen for the person to have read it.
const READING: Duration = Duration::from_secs(2);

/// Has a function called once everything painted so far has been drawn.
pub type WhenDrawn = fn(&Painter, Box<dyn Fn() + Send + Sync>);

/// A picture that was sent to the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sent {
    pub frame: usize,
    pub view: View,
    /// Whether it says that there is no picture for this frame. One may still come.
    pub is_blank: bool,
    /// The pass that sent it first.
    pass: u64,
}

/// Something done to a picture, with the mouse or a key.
#[derive(Clone, Copy, Debug)]
pub struct Act {
    /// What could be seen all the time. Nothing if that is not certain.
    pub on: Option<Sent>,
    /// What it was for, as far as the person could know.
    pub aim: Aim,
    /// Why it does not count, if there is nothing that it is on.
    why: Why,
    /// Tells it from all others, so that none is counted twice.
    nth: u64,
}

impl Act {
    /// An earlier click in the same pass may have asked for another frame.
    pub fn unless_another_is_asked_for(self, session: &Session) -> Self {
        let is_asked_for = |on: &Sent| on.frame == session.frame() || session.is_following();
        Self {
            on: self.on.filter(is_asked_for),
            ..self
        }
    }
}

/// Why something done to a picture did not count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// It was not certain which picture could be seen.
    Early,
    /// Something else that came with it may have changed what it was for.
    Changed,
    /// It was meant as a click, and the mouse moved.
    Dragged,
    /// The frame is not one of those to mark.
    Unused,
    /// The clip has no picture for this frame.
    Blank,
}

/// What did not count since the person last knew of it.
#[derive(Debug)]
struct Refused {
    why: Why,
    acts: BTreeSet<u64>,
    /// The frame asked for then.
    frame: usize,
    /// The pass that said so first.
    said: Option<u64>,
    /// Since when that has been on the screen.
    since: Option<Instant>,
}

impl Refused {
    fn is_read(&self) -> bool {
        self.since.is_some_and(|since| since.elapsed() >= READING)
    }
}

/// The button went down on the picture, and was let go or not yet.
#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub act: Act,
    pub from: Pos2,
    /// Whether it began on the picture, and not on something beside or over it.
    is_inside: bool,
    /// Whether it has moved something by now.
    pub has_moved: bool,
    /// The project as it was.
    revision: u64,
    /// The line that was there before, if it had no length yet.
    line: Option<(Point, Point)>,
}

/// How far the cross of the keyboard has got since it was last put on the video.
#[derive(Debug, Default)]
struct Cross {
    /// The pass that painted it first.
    painted: Option<u64>,
    /// Whether it had reached the screen when this pass began.
    arrived: bool,
    /// Whether it was on the screen when the keys of this pass were pressed.
    seen: bool,
}

pub struct Sight {
    /// Without it, as in tests, everything is on the screen at once.
    when_drawn: Option<WhenDrawn>,
    /// Counts the passes that drew the video.
    pass: u64,
    /// Whether the clicks and keys so far have been dealt with.
    has_listened: bool,
    sent: Option<Sent>,
    /// Whether what was sent had reached the screen when this pass began.
    arrived: bool,
    /// What the screen showed for certain before that. It may show it still.
    before: Option<Sent>,
    /// What the screen showed when the clicks and keys of this pass were made.
    seen: Option<Sent>,
    /// What clicks and keys were for when those of this pass were made.
    aim: Aim,
    /// The project when this pass began to draw.
    revision: u64,
    /// The latest picture to be drawn, by the pass that sent it, and when it was.
    drawn: Arc<Mutex<Option<(u64, Instant)>>>,
    press: Option<Press>,
    cross: Cross,
    /// How many things have been done so far.
    acts: u64,
    refused: Option<Refused>,
}

impl Default for Sight {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Sight {
    pub fn new(when_drawn: Option<WhenDrawn>) -> Self {
        Self {
            when_drawn,
            pass: 0,
            has_listened: false,
            sent: None,
            arrived: false,
            before: None,
            seen: None,
            aim: Aim::Nothing,
            revision: 0,
            drawn: Arc::default(),
            press: None,
            cross: Cross::default(),
            acts: 0,
            refused: None,
        }
    }

    /// A pass begins. What it hears of was done after the one before began, and that
    /// one may have changed the screen. `aim` is as that one left it.
    pub fn begin(&mut self, aim: Aim) {
        // A window that is covered or late begins without drawing, and hears of the same
        // things again when it does draw.
        if std::mem::take(&mut self.has_listened) {
            self.pass += 1;
            self.seen = self.sent.filter(|_| self.arrived);
            self.cross.seen = self.cross.arrived;
            self.aim = aim;
        }
        self.arrived = self.arrived || self.sent.is_some_and(|sent| self.is_drawn(sent.pass));
        let painted = self.cross.painted;
        self.cross.arrived = painted.is_some_and(|pass| self.cross.arrived || self.is_drawn(pass));
        let said = self.refused.as_ref().and_then(|refused| refused.said);
        let is_said = said.is_some_and(|pass| self.is_drawn(pass));
        if let Some(refused) = self.refused.as_mut().filter(|_| is_said) {
            refused.since.get_or_insert_with(Instant::now);
        }
    }

    /// This pass is about to draw. The buttons come before the video, so they can change
    /// the project before a click on it that was made first.
    pub fn note(&mut self, session: &Session) {
        self.revision = session.revision();
    }

    fn is_drawn(&self, pass: u64) -> bool {
        self.when_drawn.is_none() || self.on_its_way(pass) == Some(Duration::ZERO)
    }

    /// How long until the screen shows for certain what a pass painted, once that has
    /// been drawn.
    fn on_its_way(&self, pass: u64) -> Option<Duration> {
        let drawn = *self.drawn.lock().unwrap_or_else(PoisonError::into_inner);
        let (_, at) = drawn.filter(|(drawn, _)| *drawn >= pass)?;
        Some(ON_ITS_WAY.saturating_sub(at.elapsed()))
    }

    /// The latest pass that painted something not yet known to be on the screen.
    fn awaited(&self) -> Option<u64> {
        let picture = self.sent.filter(|_| !self.arrived).map(|sent| sent.pass);
        let cross = self.cross.painted.filter(|_| !self.cross.arrived);
        let words = self.refused.as_ref().filter(|r| r.since.is_none());
        let words = words.and_then(|refused| refused.said);
        picture.max(cross).max(words)
    }

    /// This pass paints a frame here, or says that it has no picture.
    pub fn send(&mut self, ui: &Ui, frame: usize, view: View, is_blank: bool) {
        let same = |sent: &Sent| (sent.frame, sent.view, sent.is_blank) == (frame, view, is_blank);
        if !self.sent.as_ref().is_some_and(same) {
            let pass = self.pass;
            if self.arrived {
                self.before = self.sent;
            }
            self.sent = Some(Sent {
                frame,
                view,
                is_blank,
                pass,
            });
            self.arrived = false;
        }
        let Some(awaited) = self.awaited() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let Some(when_drawn) = self.when_drawn else {
            ctx.request_repaint();
            return;
        };
        if let Some(left) = self.on_its_way(awaited) {
            // Any other repaint cancels the one asked for when it was drawn.
            ctx.request_repaint_after(left);
            return;
        }
        ctx.request_repaint_after(UNHEARD);
        let drawn = Arc::clone(&self.drawn);
        let top = LayerId::new(Order::Debug, Id::unique("drawn"));
        when_drawn(
            &ui.ctx().layer_painter(top),
            Box::new(move || {
                let mut drawn = drawn.lock().unwrap_or_else(PoisonError::into_inner);
                if drawn.is_none_or(|(pass, _)| pass < awaited) {
                    *drawn = Some((awaited, Instant::now()));
                    ctx.request_repaint_after(ON_ITS_WAY);
                }
            }),
        );
    }

    /// The picture that a key or click of this pass is about. Nothing if that is not
    /// certain, or if another has been asked for. Tracking runs ahead of the
    /// pictures, so meanwhile it is whichever is on show.
    pub fn now(&self, session: &Session) -> Option<Sent> {
        self.seen
            .filter(|seen| seen.frame == session.frame() || session.is_following())
    }

    /// A key was pressed, to do something to the picture.
    pub fn act(&mut self, session: &Session) -> Act {
        self.acts += 1;
        Act {
            on: self.now(session),
            aim: session.aim(),
            why: Why::Early,
            nth: self.acts,
        }
    }

    /// Something was done to the picture earlier in this pass than anything drawn so
    /// far. `is_after` tells whether a key that changes things came before it.
    fn act_before(&mut self, session: &Session, is_after: bool) -> Act {
        let aim = self.aim;
        let act = Act {
            aim,
            ..self.act(session)
        };
        self.doubt(act, session, is_after)
    }

    /// It does not count if something else has changed the project since.
    fn doubt(&self, act: Act, session: &Session, is_after: bool) -> Act {
        if is_after || session.revision() != self.revision {
            let (on, why) = (None, Why::Changed);
            Act { on, why, ..act }
        } else {
            act
        }
    }

    /// The keyboard clicked where the cross is. The person has to have seen that too.
    pub fn act_at_cross(&mut self, session: &Session, is_after: bool) -> Act {
        let act = self.act_before(session, is_after);
        Act {
            on: act.on.filter(|_| self.cross.seen),
            ..act
        }
    }

    /// Whether the cross is on the video from now on. It may move meanwhile, for the
    /// person knows by how much.
    pub fn keep_cross(&mut self, ctx: &Context, is_there: bool) {
        if !is_there {
            self.cross = Cross::default();
        } else if self.cross.painted.is_none() {
            self.cross.painted = Some(self.pass);
            ctx.request_repaint();
        }
    }

    /// Follow the button through this pass. Returns the presses that ended, and where.
    /// A slow computer hears of several at once, and of where the pointer went after.
    pub fn listen(&mut self, ui: &Ui, session: &mut Session) -> Vec<(Press, Pos2)> {
        self.has_listened = true;
        self.keep_to_one_picture(ui.ctx(), session);
        let mut ended = Vec::new();
        let mut is_after = false;
        for event in ui.input(|i| i.events.clone()) {
            let is_for_cross = self.cross.painted.is_some() && cross::is_for(&event);
            is_after = is_after || (keys::changes(&event) && !is_for_cross);
            let Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                ..
            } = event
            else {
                continue;
            };
            if pressed {
                let act = self.act_before(session, is_after);
                // The picture may have moved, and the click still be meant for it.
                let places = match self.seen {
                    None => [self.sent, self.before],
                    seen => [seen, None],
                };
                let mut places = places.iter().flatten();
                let above = ui.ctx().layer_id_at(pos).filter(|l| *l != ui.layer_id());
                let is_inside = places.any(|p| p.view.rect.contains(pos)) && above.is_none();
                self.press = Some(Press {
                    act,
                    from: pos,
                    is_inside,
                    has_moved: false,
                    revision: session.revision(),
                    line: session.line().filter(|_| session.is_drafting()),
                });
            } else if let Some(press) = self.press.take().filter(|press| press.is_inside) {
                let act = self.doubt(press.act, session, is_after);
                ended.push((Press { act, ..press }, pos));
            }
        }
        // Nothing else asks once a handle has been let go.
        let has_moved = |(press, _): &(Press, Pos2)| press.has_moved && press.act.on.is_some();
        let has_moved = ended.iter().any(has_moved);
        self.stop_saying(|refused| has_moved || refused.frame != session.frame());
        ended
    }

    /// The button may still be down when another picture comes, or when it moves. What
    /// was being done is then for neither, and what it had moved goes back.
    fn keep_to_one_picture(&mut self, ctx: &Context, session: &mut Session) {
        let seen = self.seen;
        let Some(press) = self.press.as_mut().filter(|press| press.act.on != seen) else {
            return;
        };
        press.act.on = None;
        let act = press.act;
        if !std::mem::take(&mut press.has_moved) {
            return;
        }
        if session.is_drafting() {
            // This takes back the line that has no length yet.
            session.undo();
            if let Some((a, b)) = press.line {
                session.draw_line(a, b);
            }
        } else {
            while session.revision() > press.revision {
                session.undo();
            }
        }
        self.refuse(ctx, session, act, Why::Early);
    }

    /// The press under way, if it began on the picture.
    pub fn press(&self) -> Option<Press> {
        self.press.filter(|press| press.is_inside)
    }

    /// The press under way is about to move something. Returns the picture it is about,
    /// or refuses.
    pub fn moves(&mut self, ctx: &Context, session: &mut Session) -> Option<Sent> {
        let press = self.press.as_mut()?;
        press.has_moved = press.act.on.is_some();
        let act = press.act;
        self.allows(ctx, session, act)
    }

    /// Whether a handle on the picture may be moved, with the button or with a key.
    pub fn can_move(&self, session: &Session, is_dragged: bool) -> bool {
        if is_dragged {
            let act = self.press.map(|press| press.act);
            act.is_some_and(|act| act.on.is_some() && act.aim == session.aim())
        } else {
            self.now(session).is_some()
        }
    }

    /// The same, and it is about to be moved, or this says why not.
    pub fn lets_move(&mut self, ctx: &Context, session: &mut Session, is_dragged: bool) -> bool {
        let on = if is_dragged {
            self.moves(ctx, session)
        } else {
            let act = self.act(session);
            self.allows(ctx, session, act)
        };
        on.is_some()
    }

    /// Something does not count. Say so, and hold the picture still, so that it can be
    /// done again.
    pub fn refuse(&mut self, ctx: &Context, session: &mut Session, act: Act, why: Why) {
        session.pause();
        if session.is_following() && session.aim() != Aim::Nothing {
            session.stop();
            if let Some(sent) = self.sent {
                session.show(sent.frame);
            }
        }
        let before = self.refused.take().map(|refused| refused.acts);
        let mut acts = before.unwrap_or_default();
        acts.insert(act.nth);
        self.refused = Some(Refused {
            why,
            acts,
            frame: session.frame(),
            said: None,
            since: None,
        });
        ctx.request_repaint();
    }

    /// Go on with something done to a picture, or refuse it if it is not certain which,
    /// or what for.
    pub fn allows(&mut self, ctx: &Context, session: &mut Session, act: Act) -> Option<Sent> {
        if act.on.is_none() {
            self.refuse(ctx, session, act, act.why);
        } else if act.aim != session.aim() {
            self.refuse(ctx, session, act, Why::Changed);
            return None;
        } else {
            self.stop_saying(|_| true);
        }
        act.on
    }

    /// The person has gone on, so what did not count need not be said any more. What
    /// they cannot have read yet stays, for others were lost. So does everything while
    /// the button is down, for the picture may move when the words go.
    fn stop_saying(&mut self, has_gone_on: impl Fn(&Refused) -> bool) {
        if self.press.is_none() {
            self.refused
                .take_if(|refused| refused.is_read() && has_gone_on(refused));
        }
    }

    pub fn has_refused(&self) -> bool {
        self.refused.is_some()
    }

    /// What to say about what did not count. It is said until the person has had time to
    /// read it and then does something that counts, or is at another frame.
    pub fn refusal(&mut self, session: &Session) -> Option<(String, String)> {
        let here = self.arrived && self.sent.is_some_and(|sent| sent.frame == session.frame());
        let refused = self.refused.as_mut()?;
        refused.said.get_or_insert(self.pass);
        let (title, hint) = if refused.frame != session.frame() {
            // Something after it counted.
            (
                "Not every click was used.",
                "One click or key was not used. Check what you have so far.",
            )
        } else {
            match refused.why {
                Why::Early if here => (
                    "Now do that again.",
                    "The last time was before this picture came, so it was not used.",
                ),
                Why::Early => (
                    "The next picture is still arriving.",
                    "What you did came too early, so it was not used. Wait a moment.",
                ),
                Why::Changed => (
                    "Your last click or key was not used.",
                    "Something else came at the same moment. Check what you have so far.",
                ),
                Why::Dragged => (
                    "Click without moving the mouse.",
                    "It moved while the button was down, so no point was put.",
                ),
                Why::Unused => (
                    "This is the frame to mark.",
                    "The one you clicked in is left out, so no point was put.",
                ),
                Why::Blank => (
                    "This frame has no picture.",
                    "So no point was put. Go on to the next frame.",
                ),
            }
        };
        let hint = match refused.acts.len() {
            1 => hint.to_owned(),
            count => format!("{count} clicks or keys were not used."),
        };
        Some((title.to_owned(), hint))
    }
}
