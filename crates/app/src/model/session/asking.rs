//! Tracking begins only with a circle that the user has seen. The program looks for one
//! where the pointer rests. Where it is not sure, and after a click that came before any
//! circle, it asks.

use super::{Aim, Session};
use crate::model::{Job, Pictures};
use tracker_core::follow::Circle;
use tracker_core::geom::Point;
use tracker_core::project::Mark;
use tracker_core::track::{Guess, Miss, Object};

/// A click this share of the radius outside an outline still means it.
const NEAR: f64 = 0.35;

#[derive(Clone, Debug, Default)]
pub(super) struct Asking {
    place: Option<Place>,
    /// Looks asked for so far. The last one has this number.
    looks: u64,
    /// The look that has not been answered. There is one at a time, so that a slow
    /// computer never has a row of them to do.
    under_way: Option<u64>,
    question: Option<Question>,
    /// Grows with each question, and when nothing is asked any more.
    questions: u64,
    /// The circle being drawn.
    circle: Option<(Point, f64)>,
}

/// A place in the video to find a circle for.
#[derive(Clone, Debug)]
struct Place {
    frame: usize,
    at: Point,
    /// Whether it was clicked, and not only pointed at.
    is_click: bool,
    look: Look,
}

#[derive(Clone, Debug)]
enum Look {
    Wanted,
    UnderWay(u64),
    Done(Guess),
}

/// What the user has to say before tracking can begin in this frame.
#[derive(Clone, Debug)]
struct Question {
    frame: usize,
    /// The place that was clicked.
    at: Option<Point>,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    Is(Choice),
    Draw,
    /// Tracking lost the object at once with this circle.
    DrawAgain(Point, f64, Miss),
}

/// Whether the outline on show is the object.
#[derive(Clone, Debug)]
struct Choice {
    all: Vec<Object>,
    /// The first of them, the likeliest, until the user turns to another.
    shown: usize,
    /// Whether the user has turned to the one on show.
    is_chosen: bool,
}

impl Choice {
    fn of(all: Vec<Object>) -> Kind {
        Kind::Is(Self {
            is_chosen: all.len() == 1,
            all,
            shown: 0,
        })
    }
}

impl Session {
    /// The pointer rests here, so look for a circle to show.
    pub fn look_at(&mut self, frame: usize, at: Point) {
        if !self.is_in_part(frame) {
            self.look_away();
            return;
        }
        let is_known = |p: &Place| p.is_click || (p.frame == frame && p.at == at);
        if !self.asking.place.as_ref().is_some_and(is_known) {
            self.look_for(frame, at, false, Look::Wanted);
        }
    }

    /// The pointer has gone from where it was.
    pub fn look_away(&mut self) {
        self.asking.place.take_if(|place| !place.is_click);
    }

    fn look_for(&mut self, frame: usize, at: Point, is_click: bool, look: Look) {
        self.asking.place = Some(Place {
            frame,
            at,
            is_click,
            look,
        });
    }

    /// The next look at a picture, if one is wanted and the one before is done.
    pub fn next_look(&mut self, pictures: &Pictures) -> Option<Job> {
        let asking = &mut self.asking;
        if asking.under_way.is_some() {
            return None;
        }
        let place = asking.place.as_mut()?;
        let Look::Wanted = place.look else {
            return None;
        };
        let picture = pictures.get(place.frame)?;
        asking.looks += 1;
        asking.under_way = Some(asking.looks);
        place.look = Look::UnderWay(asking.looks);
        Some(Job::Look {
            request: asking.looks,
            picture: picture.image.clone(),
            at: place.at,
        })
    }

    /// What was found. It counts only if the same place is still wanted.
    pub fn looked(&mut self, request: u64, guess: Guess) {
        self.asking.under_way.take_if(|look| *look == request);
        let is_it = |p: &&mut Place| matches!(p.look, Look::UnderWay(look) if look == request);
        let Some(place) = self.asking.place.as_mut().filter(is_it) else {
            return;
        };
        if !place.is_click {
            place.look = Look::Done(guess);
            return;
        }
        let (frame, at) = (place.frame, place.at);
        self.asking.place = None;
        // The user has gone on to another frame since.
        if frame == self.frame {
            self.ask(frame, at, guess);
        }
    }

    /// Whether there is a look to begin.
    pub fn wants_look(&self) -> bool {
        let place = self.asking.place.as_ref();
        let is_wanted = place.is_some_and(|p| matches!(p.look, Look::Wanted));
        is_wanted && self.asking.under_way.is_none()
    }

    /// What was found where the pointer rests, once that is known.
    pub fn guess_here(&self) -> Option<&Guess> {
        let place = self.asking.place.as_ref()?;
        match &place.look {
            Look::Done(guess) if place.frame == self.frame => Some(guess),
            _ => None,
        }
    }

    /// The circle that the program is sure of where the pointer rests.
    pub fn found_here(&self) -> Option<Object> {
        match self.guess_here()? {
            Guess::Clear(object) => Some(*object),
            _ => None,
        }
    }

    /// Where a click waits for what is found there.
    pub fn looks_at(&self) -> Option<Point> {
        let place = self.asking.place.as_ref();
        place.filter(|place| place.is_click).map(|place| place.at)
    }

    pub fn is_looking(&self) -> bool {
        self.looks_at().is_some()
    }

    /// This was clicked, but no circle was on show. So nothing begins, and the user sees
    /// what would.
    pub(super) fn ask_about(&mut self, frame: usize, at: Point) {
        self.pause();
        if !self.is_in_part(frame) {
            self.show_nearest_used(frame);
            return;
        }
        let known = self.asking.place.take();
        let known = known.filter(|p| p.frame == frame && p.at == at);
        self.stop_asking();
        self.show(frame);
        match known.map_or(Look::Wanted, |place| place.look) {
            Look::Done(guess) => self.ask(frame, at, guess),
            look => self.look_for(frame, at, true, look),
        }
    }

    fn ask(&mut self, frame: usize, at: Point, guess: Guess) {
        let kind = match guess {
            Guess::Clear(only) | Guess::Far(only) => Choice::of(vec![only]),
            Guess::Unclear(all) => Choice::of(all),
            Guess::Nothing => Kind::Draw,
        };
        self.open(frame, Some(at), kind);
    }

    fn open(&mut self, frame: usize, at: Option<Point>, kind: Kind) {
        self.stop_asking();
        self.asking.question = Some(Question { frame, at, kind });
    }

    /// None of the outlines fits, so the user draws one.
    pub fn draw_outline(&mut self) {
        self.ask_to_draw(self.frame);
    }

    pub(super) fn ask_to_draw(&mut self, frame: usize) {
        self.open(frame, None, Kind::Draw);
    }

    /// The object was lost at once with the circle of this mark, which is gone again.
    pub(super) fn ask_again(&mut self, frame: usize, clicked: Mark, why: Miss) {
        self.show(frame);
        let again = Kind::DrawAgain(clicked.pixel, clicked.radius, why);
        self.open(frame, None, again);
    }

    /// The question in the frame asked for.
    fn question(&self) -> Option<&Kind> {
        let question = self.asking.question.as_ref()?;
        (question.frame == self.frame).then_some(&question.kind)
    }

    /// Whether tracking waits for an answer.
    pub fn is_asking(&self) -> bool {
        self.question().is_some()
    }

    /// The place that the question is about.
    pub fn asked_at(&self) -> Option<Point> {
        self.asking.question.as_ref()?.at
    }

    /// Grows with each question and when one is dropped, so that an answer to one before can
    /// be told.
    pub fn questions(&self) -> u64 {
        self.asking.questions
    }

    /// What a click means while an answer is needed.
    pub(super) fn asked_aim(&self) -> Option<Aim> {
        self.question().map(|kind| match kind {
            Kind::Is(_) => Aim::Outline,
            Kind::Draw | Kind::DrawAgain(..) => Aim::Circle,
        })
    }

    /// Whether tracking has just lost the object at once, so that nothing was kept.
    pub fn was_lost_at_once(&self) -> bool {
        self.why_lost_at_once().is_some()
    }

    pub(super) fn why_lost_at_once(&self) -> Option<Miss> {
        match self.question()? {
            Kind::DrawAgain(.., why) => Some(*why),
            _ => None,
        }
    }

    /// The outlines that the object may have, and which of them is on show.
    fn choices(&self) -> (&[Object], usize) {
        match self.question() {
            Some(Kind::Is(choice)) => (&choice.all, choice.shown),
            _ => (&[], 0),
        }
    }

    /// The only outline that a yes can mean: the one on show.
    pub fn offered(&self) -> Option<Object> {
        let (all, shown) = self.choices();
        all.get(shown).copied()
    }

    /// Whether the outline on show is the only one, or the user has turned to it. Enter needs
    /// that, as it is pressed out of habit where a click is made on what it means.
    pub fn is_chosen(&self) -> bool {
        matches!(self.question(), Some(Kind::Is(choice)) if choice.is_chosen)
    }

    /// Which of several outlines the user has turned to, counted from one, and how many
    /// there are.
    pub fn which_chosen(&self) -> Option<(usize, usize)> {
        let (all, shown) = self.choices();
        (self.is_chosen() && all.len() > 1).then_some((shown + 1, all.len()))
    }

    pub fn has_other_outlines(&self) -> bool {
        self.choices().0.len() > 1
    }

    /// The others that it may be. No click means one of them before it is the one on show.
    pub fn other_outlines(&self) -> impl Iterator<Item = Object> + '_ {
        let (all, shown) = self.choices();
        let others = all.iter().enumerate().filter(move |(n, _)| *n != shown);
        others.map(|(_, outline)| *outline)
    }

    /// Show the next outline that it may be, or the one before.
    pub fn show_other_outline(&mut self, is_next: bool) {
        let (all, shown) = self.choices();
        let count = all.len();
        if count > 1 {
            let step = if is_next { 1 } else { count - 1 };
            self.show_outline((shown + step) % count);
        }
    }

    /// This is a new question, so that the answer to the one before is none to it.
    fn show_outline(&mut self, number: usize) {
        if let Some(Question {
            kind: Kind::Is(choice),
            ..
        }) = &mut self.asking.question
        {
            choice.shown = number;
            choice.is_chosen = true;
            self.asking.questions += 1;
        }
    }

    /// The outline that a click means where several hold it, until the user has turned to
    /// one: the one with the nearest middle, as people click the middle of what they mean.
    /// In 7 such clicks on real clips that was right 6 times, and the smallest 3 times.
    fn singled_out(&self, at: Point) -> Option<usize> {
        if self.is_chosen() {
            return None;
        }
        let away = |o: &Object| at.distance(o.centre);
        let all = self.choices().0.iter().enumerate();
        let holding = all.filter(|(_, o)| away(o) <= o.radius);
        if holding.clone().count() < 2 {
            return None;
        }
        let nearest = holding.min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)));
        nearest.map(|(n, _)| n)
    }

    /// A click inside the outline on show says yes. On another it only shows that one, as
    /// nobody has seen it yet. Where several hold it, it says yes to none, and only asks
    /// about one of them.
    pub(super) fn answer(&mut self, frame: usize, at: Point) {
        if let Some(number) = self.singled_out(at) {
            self.show_outline(number);
            return;
        }
        let (all, shown) = self.choices();
        let outside = |o: &Object| at.distance(o.centre) - o.radius;
        let is_near = |o: &Object| outside(o) <= NEAR * o.radius;
        let others = all.iter().enumerate().filter(|(n, _)| *n != shown);
        let other = others
            .filter(|(_, o)| is_near(o))
            .min_by(|(_, a), (_, b)| a.radius.total_cmp(&b.radius))
            .map(|(n, _)| n);
        match (self.offered(), other) {
            (Some(o), _) if outside(&o) <= 0.0 => self.track(frame, Circle::Found(o)),
            (_, Some(other)) => self.show_outline(other),
            (Some(o), None) if is_near(&o) => self.track(frame, Circle::Found(o)),
            // Something else was meant.
            _ => self.ask_about(frame, at),
        }
    }

    /// Follow what this circle holds. It has to have been on show in that frame.
    pub fn track(&mut self, frame: usize, circle: Circle) {
        if !self.is_in_part(frame) {
            // Nothing found there would reach the graph.
            self.show_nearest_used(frame);
        } else if self.is_settled() {
            self.follow(frame, circle);
        }
    }

    /// The circle being drawn, or else the one that lost the object.
    pub fn circle(&self) -> Option<(Point, f64)> {
        self.asking.circle.or(match self.question() {
            Some(Kind::DrawAgain(middle, radius, _)) => Some((*middle, *radius)),
            _ => None,
        })
    }

    pub fn is_drawing(&self) -> bool {
        self.asking.circle.is_some()
    }

    /// From the middle of the object to its edge.
    pub fn draw_circle(&mut self, middle: Point, edge: Point) {
        self.pause();
        let middle = self.inside(middle);
        self.asking.circle = Some((middle, middle.distance(edge)));
    }

    pub fn drop_circle(&mut self) {
        self.asking.circle = None;
    }

    /// Follow what the circle drawn on this frame holds.
    pub fn finish_circle(&mut self, frame: usize) {
        if let Some((centre, radius)) = self.asking.circle.take() {
            self.track(frame, Circle::Drawn { centre, radius });
        }
    }

    /// Take back what has not begun yet: a circle being drawn, a question, or a click that
    /// waits. Not the question after a loss, as there is a point to bring back first.
    pub(super) fn unask(&mut self) -> bool {
        if self.asking.circle.take().is_some() {
            return true;
        }
        let is_open = self.can_unask();
        if is_open {
            self.stop_asking();
        }
        is_open
    }

    pub(super) fn can_unask(&self) -> bool {
        let is_asked = self.question().is_some() && !self.was_lost_at_once();
        self.is_drawing() || self.is_looking() || is_asked
    }

    /// Another frame is on show, and what was pointed at is not. A question waits in its
    /// own frame.
    pub(super) fn leave_frame(&mut self) {
        self.asking.place = None;
        self.asking.circle = None;
    }

    /// Something else is being done now. An answer still on its way is for nothing, and so
    /// is a button that is still down.
    pub(super) fn stop_asking(&mut self) {
        self.asking.questions += 1;
        self.asking.place = None;
        self.asking.question = None;
        self.asking.circle = None;
    }
}
