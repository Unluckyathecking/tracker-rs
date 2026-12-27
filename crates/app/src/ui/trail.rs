//! The line that joins the points of a track, and the labels beside them.

use super::looks;
use super::objects::short_name;
use super::to_check::sign;
use super::view::View;
use crate::model::{Listed, Session};
use eframe::egui::{
    Color32, FontId, Painter, Rect, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::ops::RangeInclusive;
use tracker_core::geom::Point;
use tracker_core::trail::{Label, Reach, Room, Trail, Wish, pieces};

const LETTERS: f32 = 12.0;
/// Around the letters of a label.
const EDGE: Vec2 = vec2(4.0, 1.0);
/// Between a point and its label.
const GAP: f64 = 7.0;

/// Join the points of these frames. The colour is that of the object. The line is only a thin
/// one where a click means something.
pub fn line(
    painter: &Painter,
    session: &Session,
    object: &Listed,
    frames: RangeInclusive<usize>,
    view: View,
    (colour, takes_clicks): (Color32, bool),
) {
    let project = session.project();
    let object = &project.objects[object.place];
    for piece in pieces(object, project.range, frames) {
        let places = piece.iter().map(|frame| object.marks[frame].pixel);
        let places: Vec<_> = places.map(|at| view.to_screen(at)).collect();
        if !takes_clicks {
            let edge = Stroke::new(3.0, Color32::from_black_alpha(170));
            painter.add(Shape::line(places.clone(), edge));
        }
        painter.add(Shape::line(places, Stroke::new(1.0, colour)));
    }
}

/// Say of which objects some places to check are not drawn, in a corner of the picture. No
/// choice may hide that there are any. It is fainter where a click means something.
pub fn out_of_sight(
    ui: &Ui,
    painter: &Painter,
    session: &Session,
    view: View,
    now: usize,
    takes_clicks: bool,
) {
    /// More would hide much of the picture.
    const MOST: usize = 3;
    const SIDE: f32 = 18.0;
    let strength = if takes_clicks { 0.5 } else { 1.0 };
    let has_several = session.has_several();
    let objects = session.marks().filter_map(|(object, _)| {
        let count = session.checks_out_of_sight(object, now)?;
        Some((object, count))
    });
    let mut objects: Vec<_> = objects.collect();
    // The one that is chosen comes first.
    objects.reverse();
    let mut rows: Vec<(usize, String)> = Vec::new();
    for (object, count) in objects.iter().take(MOST) {
        let name = if has_several {
            format!("{}: ", short_name(&object.name))
        } else {
            String::new()
        };
        rows.push((object.look, format!("{name}{count} to check")));
    }
    if let Some((_, text)) = rows.last_mut().filter(|_| objects.len() > MOST) {
        *text = format!("{} more objects to check", objects.len() + 1 - MOST);
    }
    let mut bottom = view.rect.bottom() - 3.0;
    for (look, text) in rows.into_iter().rev() {
        let white = Color32::WHITE.gamma_multiply(strength);
        let text = painter.layout_no_wrap(text, FontId::proportional(13.0), white);
        let size = vec2(text.size().x + SIDE + 6.0, text.size().y + 4.0);
        let min = pos2(view.rect.left() + 3.0, bottom - size.y);
        let plate = Rect::from_min_size(min, size);
        let dark = Color32::from_black_alpha(190).gamma_multiply(strength);
        painter.rect_filled(plate, 4.0, dark);
        let at = pos2(min.x + 0.5 * SIDE + 1.0, plate.center().y + 1.0);
        let colour = looks::colour(ui, look).gamma_multiply(strength);
        // As the points have them, with an edge that shows on the plate.
        sign(painter, at, 5.0, Stroke::new(3.0, white));
        sign(painter, at, 5.0, Stroke::new(1.5, colour));
        painter.galley(min + vec2(SIDE + 2.0, 2.0), text, white);
        bottom = min.y - 2.0;
    }
}

/// The labels on show. Finding room for them takes too long to do again for each picture that
/// is drawn, so their places are kept until something changes.
#[derive(Default)]
pub struct Beside {
    made_for: Option<MadeFor>,
    /// Those of tracks whose points stay, over the whole of each track. Or they would jump
    /// about while the clip plays.
    lasting: Vec<One>,
    /// What room they leave.
    room: Option<Room>,
    /// Those of the other tracks, and the frame that they are for.
    passing: (usize, Vec<One>),
    /// The labels drawn for each object, by its number, and all that were asked for.
    counts: Vec<(u32, usize, usize)>,
}

#[derive(Clone, PartialEq)]
struct MadeFor {
    revision: u64,
    rect: Rect,
    trails: Vec<(u32, Trail)>,
}

/// A label that was asked for.
struct One {
    object: u32,
    look: usize,
    /// The first frame that has it.
    from: usize,
    /// Where it is and what it says, if there is room.
    placed: Option<(Rect, String)>,
}

impl Beside {
    /// There are to be none now.
    pub fn clear(&mut self) {
        self.counts.clear();
    }

    pub fn count(&self, number: u32) -> Option<(usize, usize)> {
        let counts = self.counts.iter();
        let mut own = counts.filter(|(object, ..)| *object == number);
        own.next().map(|(_, drawn, all)| (*drawn, *all))
    }

    pub fn show(&mut self, ui: &Ui, painter: &Painter, session: &Session, view: View, now: usize) {
        self.counts.clear();
        let labelled: Vec<Labelled> = session
            .marks()
            .filter_map(|(object, _)| Labelled::new(painter, session, object))
            .collect();
        if labelled.is_empty() {
            return;
        }
        let trails = session.marks();
        let trails = trails.map(|(object, _)| (object.number, session.trail(object)));
        let made_for = MadeFor {
            revision: session.revision(),
            rect: view.rect,
            trails: trails.collect(),
        };
        if self.made_for.as_ref() != Some(&made_for) || self.room.is_none() {
            let mut room = room(session, &labelled, view);
            self.lasting = place(&mut room, session, &labelled, view, None);
            self.passing = (
                now,
                place(&mut room.clone(), session, &labelled, view, Some(now)),
            );
            self.room = Some(room);
            self.made_for = Some(made_for);
        } else if self.passing.0 != now
            && let Some(room) = &self.room
        {
            let placed = place(&mut room.clone(), session, &labelled, view, Some(now));
            self.passing = (now, placed);
        }
        self.counts = labelled
            .iter()
            .map(|one| (one.object.number, 0, 0))
            .collect();
        let lasting = self.lasting.iter().filter(|one| one.from <= now);
        for one in lasting.chain(&self.passing.1) {
            let mut counts = self.counts.iter_mut();
            if let Some((_, drawn, all)) = counts.find(|(object, ..)| *object == one.object) {
                *all += 1;
                *drawn += usize::from(one.placed.is_some());
            }
            if let Some((rect, text)) = &one.placed {
                let edge = Stroke::new(1.0, looks::colour(ui, one.look));
                painter.rect_filled(*rect, 3.0, Color32::from_black_alpha(190));
                painter.rect_stroke(*rect, 3.0, edge, StrokeKind::Inside);
                let text = painter.layout_no_wrap(text.clone(), font(), Color32::WHITE);
                let corner = rect.center() - text.size() / 2.0;
                painter.galley(corner, text, Color32::WHITE);
            }
        }
    }
}

fn font() -> FontId {
    FontId::proportional(LETTERS)
}

/// An object whose points have labels.
struct Labelled<'a> {
    object: &'a Listed,
    trail: Trail,
    what: Label,
    /// Enough for each of its labels.
    size: Vec2,
}

impl<'a> Labelled<'a> {
    fn new(painter: &Painter, session: &Session, object: &'a Listed) -> Option<Self> {
        let trail = session.trail(object);
        let what = trail.labels?.what;
        let marks = &session.project().objects[object.place].marks;
        // The first and the last have the most digits.
        let ends = [marks.first_key_value()?.0, marks.last_key_value()?.0];
        let sizes = ends.map(|frame| {
            let text = says(session, object, what, *frame);
            let text = painter.layout_no_wrap(text, font(), Color32::WHITE);
            text.size() + 2.0 * EDGE
        });
        Some(Self {
            object,
            trail,
            what,
            size: sizes[0].max(sizes[1]).ceil(),
        })
    }
}

fn says(session: &Session, object: &Listed, what: Label, frame: usize) -> String {
    match what {
        Label::Name => short_name(&object.name),
        Label::Frame => frame.to_string(),
        Label::Time => session.clock(frame),
    }
}

fn from_corner(view: View, at: Point) -> Point {
    let at = view.to_screen(at) - view.rect.min;
    Point::new(f64::from(at.x), f64::from(at.y))
}

fn point(size: Vec2) -> Point {
    Point::new(f64::from(size.x), f64::from(size.y))
}

/// The picture without labels, and what they should not cover.
fn room(session: &Session, labelled: &[Labelled<'_>], view: View) -> Room {
    let sizes = labelled.iter().map(|one| one.size);
    let largest = sizes.fold(Vec2::ZERO, Vec2::max);
    let mut room = Room::new(point(view.rect.size()), point(largest), GAP);
    for (object, marks) in session.marks() {
        let is_lasting = session.trail(object).reach.is_lasting();
        let to_check = session.project().to_check(object.place);
        for (frame, mark) in marks {
            let at = from_corner(view, mark.pixel);
            if to_check.binary_search(frame).is_ok() {
                room.keep_free(at);
            } else if is_lasting {
                room.avoid(at);
            }
        }
    }
    room
}

/// Find places for the labels of the tracks whose points stay, or else for those of the
/// others in this frame.
fn place(
    room: &mut Room,
    session: &Session,
    labelled: &[Labelled<'_>],
    view: View,
    now: Option<usize>,
) -> Vec<One> {
    if let Some(now) = now {
        for (object, marks) in session.marks() {
            let reach = session.trail(object).reach;
            let frames = reach.frames(marks, now).filter(|_| !reach.is_lasting());
            for (_, mark) in frames.into_iter().flat_map(|frames| marks.range(frames)) {
                room.avoid(from_corner(view, mark.pixel));
            }
            if let Some(mark) = marks.get(&now) {
                let radius = (mark.radius as f32 * view.scale).max(6.0);
                room.ring(from_corner(view, mark.pixel), f64::from(radius));
            }
        }
    }
    let (mut wishes, mut from) = (Vec::new(), Vec::new());
    for one in labelled {
        let reach = one.trail.reach;
        if reach.is_lasting() != now.is_none() {
            continue;
        }
        let object = &session.project().objects[one.object.place];
        let frames = reach.frames(&object.marks, now.unwrap_or(usize::MAX));
        let Some(frames) = frames else { continue };
        for (frame, order) in one.trail.labelled(object, frames) {
            wishes.push(Wish {
                at: from_corner(view, object.marks[&frame].pixel),
                size: point(one.size),
                order,
            });
            from.push((one, frame));
        }
    }
    let corners = room.place(&wishes).into_iter().zip(from);
    let placed = corners.map(|(corner, (one, frame))| One {
        object: one.object.number,
        look: one.object.look,
        from: match one.trail.reach {
            Reach::Whole => 0,
            _ => frame,
        },
        placed: corner.map(|corner| {
            let min = view.rect.min + pos2(corner.x as f32, corner.y as f32).to_vec2();
            let text = says(session, one.object, one.what, frame);
            (Rect::from_min_size(min, one.size), text)
        }),
    });
    placed.collect()
}
