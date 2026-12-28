//! Lines, arrows, shapes and words on the video, to explain it. Nothing is measured from them.

mod model;
mod paint;
mod panel;

use super::{Canvas, Plugin, Touch};
use crate::model::{Aim, Session};
use eframe::egui::{Key, Modifiers, Popup, Ui};
use model::{Drawings, Kind};
use paint::Place;
use tracker_core::drawing::{Colour, Drawing, Figure, When, tidy};
use tracker_core::geom::Point;

/// How near to a line a click chooses it, on the screen.
const NEAR: f64 = 8.0;

/// How strong the drawings are while an object has to be clicked, which they could hide.
const FAINT: f32 = 0.5;

#[derive(Default)]
pub struct DrawOnVideo {
    kind: Kind,
    colour: Colour,
    /// The number of the one that can be changed.
    chosen: Option<u32>,
    /// A click chooses a drawing, instead of making one. Only then there are handles, which
    /// would be in the way of an arrow from where another one begins.
    is_moving: bool,
    /// The one that is dragged along by its line, as it was before.
    grabbed: Option<(u32, Figure)>,
    draft: Draft,
    /// Words of the chosen one that are being changed.
    words: Option<TypedWords>,
    frames: Option<TypedFrames>,
    /// Why the last change was not made.
    problem: Option<String>,
    /// Those on show.
    places: Vec<Place>,
    /// Points on the screen for each pixel of the video.
    scale: f64,
}

/// What is not a drawing yet.
#[derive(Default)]
enum Draft {
    #[default]
    Nothing,
    /// One end is there.
    Begun(Point),
    Dragged(Point, Point),
    /// Words are being typed for this place.
    Words {
        at: Point,
        text: String,
        /// The drawing that has them already.
        number: Option<u32>,
        /// The box for them has not been shown yet.
        is_new: bool,
    },
}

/// What is in the box now. The project has it too, but for words that are no words.
struct TypedWords {
    text: String,
    before: String,
}

/// What is in the boxes now. The project has it too, if it makes sense.
struct TypedFrames {
    texts: [String; 2],
    before: When,
    refused: Option<String>,
}

impl DrawOnVideo {
    fn choose(&mut self, number: Option<u32>) {
        self.chosen = number;
        self.words = None;
        self.frames = None;
        self.problem = None;
    }

    fn add(&mut self, session: &mut Session, figure: Figure) {
        match Drawings::add(session, figure, self.colour) {
            Ok(number) => self.choose(Some(number)),
            Err(why) => self.problem = Some(why),
        }
    }

    fn add_between(&mut self, session: &mut Session, from: Point, to: Point) {
        if model::are_apart(from, to)
            && let Some(figure) = self.kind.between(from, to)
        {
            self.add(session, figure);
        }
    }

    /// Nothing more is typed, so the next change is another step to undo. What makes no sense
    /// is refused with a reason.
    fn end_typing(&mut self, session: &mut Session) {
        if let Draft::Words {
            number: Some(number),
            ..
        } = self.draft
        {
            self.draft = Draft::Nothing;
            self.choose(Some(number));
        }
        if let Some(typed) = self.words.take()
            && tidy(&typed.text).is_empty()
        {
            self.problem = Some("Type some words, or delete this text.".into());
        }
        if let Some(typed) = &mut self.frames {
            typed.refused = model::typed_frames(session, &typed.texts).err();
            if typed.refused.is_none() {
                self.frames = None;
            }
        }
        session.settle();
    }

    /// The one at a place, with the topmost first.
    fn at(&self, at: Point) -> Option<u32> {
        let near = NEAR / self.scale.max(1e-6);
        let is_here = |place: &&Place| place.is_on_plate(at) || place.distance(at) < near;
        let place = self.places.iter().rev().find(is_here)?;
        Some(place.number)
    }

    /// Say why nothing more can be drawn, before anybody goes to the trouble.
    fn has_room(&mut self, session: &Session) -> bool {
        let full = Drawings::is_full(session);
        if let Some(why) = full {
            self.draft = Draft::Nothing;
            self.choose(None);
            self.problem = Some(why.into());
        }
        full.is_none()
    }

    fn click(&mut self, session: &mut Session, at: Point) {
        if let Draft::Begun(from) = self.draft {
            if model::are_apart(from, at) {
                self.draft = Draft::Nothing;
                self.add_between(session, from, at);
            }
            return;
        }
        if !self.has_room(session) {
            return;
        }
        self.choose(None);
        self.draft = match self.kind {
            Kind::Text => Draft::Words {
                at,
                text: String::new(),
                number: None,
                is_new: true,
            },
            _ => Draft::Begun(at),
        };
    }

    /// Choose the drawing that is touched, or drag it along.
    fn touch_to_move(&mut self, session: &mut Session, touch: Touch) {
        let (from, to, is_over) = match touch {
            Touch::Click { at, .. } => {
                self.choose(self.at(at));
                return;
            }
            Touch::Drag { from, to, .. } => (from, to, false),
            Touch::Drop { from, to, .. } => (from, to, true),
        };
        if self.grabbed.is_none() {
            let drawings = Drawings::of(session).unwrap_or_default();
            let found = self.at(from).and_then(|number| drawings.get(number));
            self.choose(found.map(|drawing| drawing.number));
            self.grabbed = found.map(|drawing| (drawing.number, drawing.figure.clone()));
        }
        if let Some((number, figure)) = &self.grabbed {
            let figure = model::moved(session, figure, to - from);
            self.problem = Drawings::move_to(session, *number, figure).err();
        }
        if is_over {
            self.grabbed = None;
            session.settle();
        }
    }

    /// The one that is being made, as it would be now.
    fn unfinished(&self, canvas: &Canvas<'_>) -> Option<Drawing> {
        let figure = match &self.draft {
            Draft::Nothing => None,
            Draft::Begun(from) => self.kind.between(*from, canvas.aim?),
            Draft::Dragged(from, to) => self.kind.between(*from, *to),
            Draft::Words {
                number: Some(_), ..
            } => None,
            Draft::Words { at, .. } => Some(Figure::Text {
                at: *at,
                words: "…".into(),
            }),
        };
        Some(Drawing {
            number: 0,
            figure: figure?,
            colour: self.colour,
            when: When::WholeClip,
        })
    }

    /// Something to take hold of at each end or corner, and in the middle to move all of it.
    fn handles(
        &mut self,
        canvas: &Canvas<'_>,
        session: &mut Session,
        drawing: &Drawing,
        place: &Place,
    ) {
        let name = model::name(drawing);
        let middle = |[a, b]: [Point; 2]| (a + b) * 0.5;
        // Which of the two places each moves, across and down.
        type Moves = [Option<usize>; 2];
        let ways: Vec<(String, Point, Moves)> = match &drawing.figure {
            Figure::Line { ends } | Figure::Arrow { ends } => vec![
                ("middle".into(), middle(*ends), [None; 2]),
                ("start".into(), ends[0], [Some(0); 2]),
                ("end".into(), ends[1], [Some(1); 2]),
            ],
            Figure::Ellipse { corners } | Figure::Rectangle { corners } => {
                let corner = |n: usize, [x, y]: [usize; 2]| {
                    let at = Point::new(corners[x].x, corners[y].y);
                    (format!("corner {n}"), at, [Some(x), Some(y)])
                };
                vec![
                    ("middle".into(), middle(*corners), [None; 2]),
                    corner(1, [0, 0]),
                    corner(2, [1, 0]),
                    corner(3, [1, 1]),
                    corner(4, [0, 1]),
                ]
            }
            Figure::Text { .. } => {
                let hold = place.hold().unwrap_or_default();
                vec![("place".into(), hold, [None; 2])]
            }
        };
        let mut is_let_go = false;
        for (part, at, [across, down]) in ways {
            let grip = canvas.handle(&format!("{name}, {part}"), at);
            is_let_go |= grip.is_let_go;
            let Some(to) = grip.to else { continue };
            let figure = match (across, down) {
                (Some(x), Some(y)) => {
                    let mut figure = drawing.figure.clone();
                    let places = figure.places_mut();
                    places[x].x = to.x;
                    places[y].y = to.y;
                    figure
                }
                _ if matches!(drawing.figure, Figure::Text { .. }) => {
                    let mut figure = drawing.figure.clone();
                    // Words at the edge stand elsewhere than where they were put.
                    figure.places_mut()[0] = to;
                    figure
                }
                _ => model::moved(session, &drawing.figure, to - at),
            };
            self.problem = Drawings::move_to(session, drawing.number, figure).err();
        }
        if is_let_go {
            session.settle();
        }
    }

    /// The key works wherever the keyboard is, but in a box or behind a dialog, and only for
    /// a drawing that is on show.
    fn delete_by_key(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let ctx = canvas.painter().ctx().clone();
        let is_covered = Popup::is_any_open(&ctx) || ctx.memory(|m| m.top_modal_layer().is_some());
        let is_seen = |number: &u32| self.places.iter().any(|place| place.number == *number);
        if let Some(number) = self.chosen.filter(is_seen)
            && !is_covered
            && !ctx.text_edit_focused()
            && ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Delete)
                    || i.consume_key(Modifiers::NONE, Key::Backspace)
            })
        {
            self.delete(session, number);
        }
    }

    fn delete(&mut self, session: &mut Session, number: u32) {
        self.choose(None);
        self.problem = Drawings::delete(session, number).err();
    }
}

impl Plugin for DrawOnVideo {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Draw on the video"
    }

    // Not "arrows", or Enter would come here when that tool cannot be used.
    fn about(&self) -> &'static str {
        "Explain the clip with lines, rings and text."
    }

    // Not "label", "rectangle" or "highlight", which Enter takes to other tools. Nor "comment",
    // "sketch" and "pencil", which have the "com", "ke" and "pe" of others in them.
    fn search(&self) -> &'static str {
        "drawing annotation note caption write words ellipse oval box explain teacher"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        Drawings::of(session).err()
    }

    fn leave(&mut self, session: &mut Session) {
        self.end_typing(session);
        *self = Self {
            kind: self.kind,
            colour: self.colour,
            ..Self::default()
        };
    }

    fn hint(&self, _session: &Session) -> String {
        if self.is_moving {
            return match self.chosen {
                Some(_) => "Drag it or its handles. Tab takes the keyboard to a handle.",
                None => "Click a drawing to move or change it.",
            }
            .into();
        }
        match (&self.draft, self.kind) {
            (Draft::Words { .. }, _) => "Type the words, then press Enter.",
            (Draft::Begun(_), Kind::Line) => "Click where the line should end.",
            (Draft::Begun(_), Kind::Arrow) => "Click where the arrow should point.",
            (Draft::Begun(_), _) => "Click the opposite corner.",
            (_, Kind::Line) => "Drag on the video to draw a line.",
            (_, Kind::Arrow) => "Drag on the video to where the arrow should point.",
            (_, Kind::Ellipse) => "Drag across something to draw a ring round it.",
            (_, Kind::Rectangle) => "Drag from corner to corner of the rectangle.",
            (_, Kind::Text) => "Click where the words should begin.",
        }
        .into()
    }

    fn takes_touches(&self) -> bool {
        true
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        if self.grabbed.is_none() {
            // Or each bit of a drag would be a step of its own.
            self.end_typing(session);
        }
        if self.is_moving {
            self.touch_to_move(session, touch);
            return;
        }
        let begun = match self.draft {
            Draft::Begun(from) => Some(from),
            _ => None,
        };
        match touch {
            Touch::Click { at, .. } => self.click(session, at),
            Touch::Drag { .. } | Touch::Drop { .. } if !self.has_room(session) => {}
            Touch::Drag { from, to, .. } if self.kind != Kind::Text => {
                let from = match self.draft {
                    Draft::Dragged(from, _) => from,
                    _ => begun.unwrap_or(from),
                };
                self.choose(None);
                self.draft = Draft::Dragged(from, to);
            }
            Touch::Drag { .. } => {}
            Touch::Drop { to, .. } if self.kind == Kind::Text => self.click(session, to),
            Touch::Drop { from, to, .. } => {
                let from = match std::mem::take(&mut self.draft) {
                    Draft::Dragged(from, _) => from,
                    _ => begun.unwrap_or(from),
                };
                self.add_between(session, from, to);
            }
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let Ok(drawings) = Drawings::of(session) else {
            return;
        };
        let size = Point::new(session.clip.width as f64, session.clip.height as f64);
        // They would be in the way of what has to be clicked.
        let is_busy = matches!(session.aim(), Aim::Object(_) | Aim::Outline | Aim::Circle);
        let strength = if is_busy { FAINT } else { 1.0 };
        let shown = |drawing: &&Drawing| canvas.frame.is_some_and(|f| drawing.when.has(f));
        let shown = drawings.all.iter().filter(shown);
        self.scale = f64::from(canvas.scale());
        self.places = shown
            .map(|drawing| paint::draw(canvas, drawing, size, strength))
            .collect();
        if !canvas.is_active {
            return;
        }
        if let Some(unfinished) = self.unfinished(canvas) {
            paint::draw(canvas, &unfinished, size, strength);
        }
        if let Some(number) = self
            .chosen
            .filter(|_| self.is_moving && self.grabbed.is_none())
            && let Some(drawing) = drawings.get(number)
            && let Some(n) = self.places.iter().position(|place| place.number == number)
        {
            let place = self.places.remove(n);
            self.handles(canvas, session, drawing, &place);
            self.places.insert(n, place);
        }
        self.delete_by_key(canvas, session);
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        self.show_panel(ui, session);
    }

    fn drawings(&self, session: &Session) -> Vec<Drawing> {
        Drawings::of(session).unwrap_or_default().all
    }
}

#[cfg(test)]
mod tests;
