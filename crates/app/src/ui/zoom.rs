//! The picture itself, enlarged and moved about. It is only for looking and pointing, so it
//! is in no project, and each clip begins with the whole picture.
//!
//! What is asked for here takes effect once everything has been drawn. So a click always
//! means the pixel that was under the pointer on the screen.

use super::asking::is_covered;
use super::overlay::plate;
use super::screen::Screen;
use super::view::View;
use crate::model::Clip;
use eframe::egui::{Context, Event, Id, Key, Modifiers, PointerButton, Pos2, Rect, Ui, Vec2, vec2};
use tracker_core::geom::Point;
use tracker_core::notation::written;

/// As far as every picture can be enlarged. A large one goes on until its pixels can be
/// told apart.
const MOST: f32 = 16.0;
const LARGEST_PIXEL: f32 = 8.0;

/// Points that the wheel turns for a picture about 2.7 times as large.
const WHEEL: f32 = 300.0;

/// Points that an arrow key moves the picture.
const NUDGE: f32 = 40.0;

/// How far inside the edge something is brought that was out of sight, in points.
const INSIDE: f32 = 30.0;

/// What a key or a button has asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    Larger,
    Smaller,
    Whole,
    /// Move the picture by this much on the screen.
    Move(Vec2),
}

#[derive(Default)]
pub struct Zoom {
    /// How many times as large as what fits, and what is in the middle. The whole picture
    /// has neither.
    close: Option<(f32, Point)>,
    wishes: Vec<Wish>,
}

impl Zoom {
    pub fn times(&self) -> f32 {
        self.close.map_or(1.0, |(times, _)| times)
    }

    pub fn is_whole(&self) -> bool {
        self.close.is_none()
    }

    /// What is in the middle of an enlarged picture.
    pub fn middle(&self) -> Option<Point> {
        self.close.map(|(_, middle)| middle)
    }

    pub fn wish(&mut self, wish: Wish) {
        self.wishes.push(wish);
    }

    /// Where the picture is, in this space.
    pub fn view(&self, space: Rect, clip: &Clip) -> View {
        let whole = View::fit(space, clip);
        match self.close {
            Some((times, middle)) => whole.enlarged(space, times, middle),
            None => whole,
        }
    }

    /// Make it `by` times as large. What is `at` this place on the screen stays there, as
    /// long as no gap beside the picture gets wider by that.
    fn enlarge(&mut self, by: f32, at: Pos2, space: Rect, clip: &Clip) {
        let view = self.view(space, clip);
        let whole = View::fit(space, clip);
        let most = (LARGEST_PIXEL / whole.scale).max(MOST);
        let times = (self.times() * by).min(most);
        if times < 1.01 {
            self.close = None;
            return;
        }
        let fixed = view.to_video(at);
        let at = view.rect.clamp(at);
        let away = (space.center() - at) / (whole.scale * times);
        let middle = fixed + Point::new(f64::from(away.x), f64::from(away.y));
        self.put(times, middle, space, clip);
    }

    /// Bring this place to the middle, or as near to it as the edges allow.
    fn put(&mut self, times: f32, middle: Point, space: Rect, clip: &Clip) {
        let view = View::fit(space, clip).enlarged(space, times, middle);
        let middle = (space.center() - view.rect.min) / view.scale;
        let middle = Point::new(f64::from(middle.x), f64::from(middle.y));
        self.close = Some((times, middle));
    }

    fn move_by(&mut self, by: Vec2, space: Rect, clip: &Clip) {
        if let Some((times, middle)) = self.close {
            let by = by / self.view(space, clip).scale;
            let by = Point::new(f64::from(by.x), f64::from(by.y));
            self.put(times, middle - by, space, clip);
        }
    }

    /// Bring a place on the screen into sight, if it is not.
    fn follow(&mut self, at: Pos2, space: Rect, clip: &Clip) {
        let inside = space.shrink(INSIDE.min(0.2 * space.size().min_elem()));
        if !self.is_whole() && !space.contains(at) {
            self.move_by(inside.clamp(at) - at, space, clip);
        }
    }

    fn grant(&mut self, wish: Wish, about: Option<Pos2>, space: Rect, clip: &Clip) {
        let at = about.unwrap_or(space.center());
        let now = self.times();
        match wish {
            Wish::Larger => self.enlarge(larger(now) / now, at, space, clip),
            Wish::Smaller => self.enlarge(smaller(now) / now, at, space, clip),
            Wish::Whole => self.close = None,
            Wish::Move(by) => self.move_by(by, space, clip),
        }
    }
}

/// The steps of the keys: 1, 1.5, 2, 3, 4, 6, 8, 12, 16 and so on.
fn steps() -> impl DoubleEndedIterator<Item = f32> {
    (0..12).flat_map(|n| [1.0, 1.5].map(|part| part * 2.0_f32.powi(n)))
}

fn larger(times: f32) -> f32 {
    steps().find(|step| *step > 1.01 * times).unwrap_or(times)
}

fn smaller(times: f32) -> f32 {
    steps().rfind(|step| 1.01 * step < times).unwrap_or(1.0)
}

/// Take the keys for the picture before anything else can. Ctrl with + and - makes the
/// whole window larger, so these are the keys alone. They also work while the arrow keys
/// aim on the video, but not where something is being typed or is in front. While the pointer
/// or the keyboard is on the graph, or the keyboard on its sign, those without Alt are left to it.
pub fn take_keys(ctx: &Context, screen: &mut Screen) {
    // It is drawn after this, if it still is.
    let graph = screen.graph_area.take();
    if ctx.text_edit_focused() || is_covered(ctx) {
        return;
    }
    let mut graphs = screen.graph_zooms.iter();
    let is_for_graph = graph
        .is_some_and(|area| is_on(ctx, area) || graphs.any(|zoom| zoom.has_keyboard_on_sign(ctx)));
    let is_whole = screen.zoom.is_whole();
    let mut wishes = Vec::new();
    ctx.input_mut(|i| {
        i.events.retain(|event| {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            let wish = wish(*key, *modifiers);
            let wish = wish.filter(|_| modifiers.alt || !is_for_graph);
            wishes.extend(wish.filter(|wish| *wish == Wish::Larger || !is_whole));
            // With nothing to move they are taken all the same, or Alt and an arrow key
            // would move the last point.
            wish.is_none()
        });
    });
    for wish in wishes {
        screen.zoom.wish(wish);
    }
}

/// Whether the pointer is over this area, or the keyboard on something in it.
fn is_on(ctx: &Context, area: Rect) -> bool {
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let focused = ctx.memory(|memory| memory.focused());
    let place = focused.and_then(|id| ctx.read_response(id));
    let place = place.map(|response| response.rect.center());
    [pointer, place]
        .into_iter()
        .flatten()
        .any(|at| area.contains(at))
}

fn wish(key: Key, held: Modifiers) -> Option<Wish> {
    if held.ctrl || held.command || held.mac_cmd {
        return None;
    }
    // The picture goes the other way, so that more comes into sight where the arrow points.
    let go = |x: f32, y: f32| Some(Wish::Move(-NUDGE * vec2(x, y)));
    match key {
        Key::ArrowLeft if held.alt => go(-1.0, 0.0),
        Key::ArrowRight if held.alt => go(1.0, 0.0),
        Key::ArrowUp if held.alt => go(0.0, -1.0),
        Key::ArrowDown if held.alt => go(0.0, 1.0),
        _ if held.alt => None,
        Key::Plus | Key::Equals => Some(Wish::Larger),
        Key::Minus => Some(Wish::Smaller),
        Key::Num0 => Some(Wish::Whole),
        _ => None,
    }
}

/// The wheel button and the right button move the picture and nothing else. Call this
/// before anything on the video looks at the pointer.
pub fn keep_other_buttons(ui: &Ui, space: Rect) {
    if is_moving(ui, space) {
        ui.ctx().stop_dragging();
    }
}

fn is_moving(ui: &Ui, space: Rect) -> bool {
    let (from, is_down) = ui.input(|i| {
        let other = [PointerButton::Secondary, PointerButton::Middle];
        let is_down = other.iter().any(|button| i.pointer.button_down(*button));
        (
            i.pointer.press_origin(),
            is_down && !i.pointer.primary_down(),
        )
    });
    is_down && from.is_some_and(|from| space.contains(from) && is_here(ui, from))
}

/// Whether nothing is in front of the video at this place.
fn is_here(ui: &Ui, at: Pos2) -> bool {
    let layer = ui.ctx().layer_id_at(at);
    layer.is_none_or(|layer| layer == ui.layer_id())
}

/// Something with the keyboard has moved, and has to stay in sight.
pub fn look_at(ui: &Ui, at: Pos2) {
    ui.data_mut(|data| data.insert_temp(Id::unique("to keep in sight"), at));
}

/// What is said of handles on the graph is not about the picture.
pub fn begin(ui: &Ui) {
    ui.data_mut(|data| data.remove::<Pos2>(Id::unique("to keep in sight")));
}

/// Do what was asked for, for the next time that the video is drawn. `cross` is where the
/// keyboard aimed before.
pub fn end(ui: &Ui, screen: &mut Screen, space: Rect, clip: &Clip, cross: Option<Point>) {
    let view = screen.zoom.view(space, clip);
    if !screen.zoom.is_whole() {
        let text = format!("×{}", rounded(screen.zoom.times()));
        let at = view.seen.left_bottom();
        plate(
            &ui.painter().with_clip_rect(view.seen),
            view.seen,
            at,
            &text,
        );
    }
    let was = screen.zoom.close;
    let (is_down, pointer, wheel, pinch, delta) = ui.input(|i| {
        let pointer = &i.pointer;
        let wheel = i.smooth_scroll_delta().y;
        let is_down = pointer.primary_down() || pointer.any_released();
        (
            is_down,
            pointer.hover_pos(),
            wheel,
            i.zoom_delta(),
            pointer.delta(),
        )
    });
    // The pointer would mean another place, in the middle of a drag.
    if is_down || (screen.is_held && !is_moving(ui, space)) {
        if !screen.zoom.wishes.is_empty() {
            ui.ctx().request_repaint();
        }
        return;
    }
    let aimed = screen.cross.map(|cross| view.to_screen(cross));
    for wish in std::mem::take(&mut screen.zoom.wishes) {
        screen.zoom.grant(wish, aimed, space, clip);
    }
    let by = (wheel / WHEEL).exp() * pinch;
    let over = pointer.filter(|at| space.contains(*at) && is_here(ui, *at));
    if let Some(at) = over.filter(|_| by != 1.0 && !is_covered(ui.ctx())) {
        screen.zoom.enlarge(by, at, space, clip);
    }
    if is_moving(ui, space) {
        screen.zoom.move_by(delta, space, clip);
    }
    if screen.cross != cross
        && let Some(at) = aimed
    {
        screen.zoom.follow(at, space, clip);
    }
    let handle: Option<Pos2> = ui.data(|data| data.get_temp(Id::unique("to keep in sight")));
    if let Some(at) = handle {
        screen.zoom.follow(at, space, clip);
    }
    if screen.zoom.close != was {
        ui.ctx().request_repaint();
    }
}

/// As short as it can be said.
pub fn rounded(times: f32) -> String {
    let text = format!("{times:.1}");
    written(text.strip_suffix(".0").unwrap_or(&text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn clip() -> Clip {
        Clip {
            width: 640,
            height: 480,
            ..Clip::default()
        }
    }

    fn space() -> Rect {
        Rect::from_min_size(pos2(10.0, 20.0), vec2(500.0, 240.0))
    }

    #[test]
    fn what_is_under_the_pointer_stays_there() {
        let (mut zoom, clip, space) = (Zoom::default(), clip(), space());
        let at = pos2(200.0, 100.0);
        let pixel = zoom.view(space, &clip).to_video(at);
        for by in [2.0, 1.5, 3.0, 0.5] {
            zoom.enlarge(by, at, space, &clip);
            let view = zoom.view(space, &clip);
            assert!(view.to_video(at).distance(pixel) < 1e-2, "{by}");
            assert!(space.contains_rect(view.seen));
        }
        assert!((zoom.times() - 4.5).abs() < 1e-4);
    }

    /// The space is wider than the picture, so there is a gap at first.
    #[test]
    fn a_place_near_the_edge_stays_there_however_slowly_the_wheel_turns() {
        let (mut zoom, clip, space) = (Zoom::default(), clip(), space());
        let pixel = Point::new(638.0, 470.0);
        let at = zoom.view(space, &clip).to_screen(pixel);
        for _ in 0..60 {
            zoom.enlarge(1.03, at, space, &clip);
            assert!(zoom.view(space, &clip).to_screen(pixel).distance(at) < 0.1);
        }
    }

    #[test]
    fn no_gap_gets_wider_and_the_picture_never_gets_smaller_than_what_fits() {
        let (mut zoom, clip, space) = (Zoom::default(), clip(), space());
        zoom.enlarge(4.0, space.center(), space, &clip);
        for by in [vec2(1e5, 1e5), vec2(-1e5, 0.0), vec2(0.0, -1e5)] {
            zoom.move_by(by, space, &clip);
            let view = zoom.view(space, &clip);
            let whole = View::fit(space, &clip).rect;
            assert!(view.rect.expand(0.01).contains_rect(whole), "{view:?}");
        }
        // Moving back takes effect at once.
        let before = zoom.view(space, &clip).rect.min;
        zoom.move_by(vec2(7.0, 5.0), space, &clip);
        let by = zoom.view(space, &clip).rect.min - before;
        assert!((by - vec2(7.0, 5.0)).length() < 0.01, "{by}");
        for _ in 0..100 {
            zoom.enlarge(0.9, space.min, space, &clip);
        }
        assert!(zoom.is_whole());
        assert_eq!(zoom.view(space, &clip).rect, View::fit(space, &clip).rect);
    }

    #[test]
    fn the_keys_go_up_and_down_the_same_steps() {
        let mut up = vec![1.0];
        while *up.last().unwrap() < 16.0 {
            up.push(larger(*up.last().unwrap()));
        }
        assert_eq!(up, [1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0]);
        for pair in up.windows(2) {
            assert_eq!(smaller(pair[1]), pair[0]);
        }
        assert_eq!((smaller(1.0), smaller(1.2), larger(1.7)), (1.0, 1.0, 2.0));
    }

    #[test]
    fn a_picture_with_very_many_pixels_can_be_enlarged_until_they_are_seen() {
        let clip = Clip {
            width: 4000,
            height: 3000,
            ..Clip::default()
        };
        let mut zoom = Zoom::default();
        zoom.enlarge(1e6, space().center(), space(), &clip);
        assert!((zoom.view(space(), &clip).scale - LARGEST_PIXEL).abs() < 1e-3);
    }

    #[test]
    fn what_goes_out_of_sight_is_brought_back() {
        let (mut zoom, clip, space) = (Zoom::default(), clip(), space());
        zoom.enlarge(8.0, space.center(), space, &clip);
        let corner = Point::new(5.0, 470.0);
        let at = zoom.view(space, &clip).to_screen(corner);
        assert!(!space.contains(at));
        zoom.follow(at, space, &clip);
        assert!(space.contains(zoom.view(space, &clip).to_screen(corner)));
    }
}
