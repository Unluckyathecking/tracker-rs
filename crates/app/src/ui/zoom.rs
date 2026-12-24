//! Looking closer at the video, with the wheel, a pinch, buttons or keys.

use super::view::View;
use crate::model::Clip;
use eframe::egui::{
    Align2, Button, Color32, Context, FontId, Key, Layout, Modifiers, MouseWheelSource,
    PointerButton, Pos2, Rangef, Rect, Response, Role, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};
use tracker_core::geom::Point;

/// The smallest that the picture gets, in times the size that just fits.
const LEAST: f32 = 0.25;
/// The largest, unless the video's own pixels are still small then.
const MOST: f32 = 8.0;
/// Nobody needs a pixel of the video larger than this, in points.
const LARGE_PIXEL: f32 = 32.0;
/// What a button or a key does each time.
const STEP: f32 = 1.25;
/// Room for the buttons on one side of the video, in points.
const STRIP: f32 = 36.0;
/// Room for each button, along the strip.
const CELL: f32 = 32.0;

#[derive(Clone, Copy, Debug)]
enum Ask {
    Times(f32),
    Fit,
}

#[derive(Debug)]
pub struct Zoom {
    /// Times the size at which the whole picture just fits.
    times: f32,
    /// The place in the video that is in the middle of its room. Without one it is the
    /// middle of the video.
    middle: Option<Point>,
    asked: Option<Ask>,
    /// A place to bring into sight.
    wanted: Option<Point>,
    /// The frame that was on show last.
    frame: Option<usize>,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            times: 1.0,
            middle: None,
            asked: None,
            wanted: None,
            frame: None,
        }
    }
}

/// Room for the video, and beside or below it for the buttons, wherever they take less
/// from the picture.
pub fn rooms(space: Rect, clip: &Clip) -> (Rect, Rect) {
    let (right, bottom) = (space.right() - STRIP, space.bottom() - STRIP);
    let beside = space.with_max_x(right);
    let above = space.with_max_y(bottom);
    if View::fit(beside, clip).scale >= View::fit(above, clip).scale {
        (beside, space.with_min_x(right))
    } else {
        (above, space.with_min_y(bottom))
    }
}

impl Zoom {
    /// The arrow keys move things by this many of the video's pixels, so that a step
    /// looks no larger closer up.
    pub fn step(&self) -> f32 {
        self.times.max(1.0).recip()
    }

    /// What the middle of the room shows.
    pub fn middle(&self, clip: &Clip) -> Point {
        let whole = Point::new(clip.width as f64, clip.height as f64);
        self.middle.unwrap_or(whole * 0.5)
    }

    fn view(&self, room: Rect, clip: &Clip) -> View {
        let fit = View::fit(room, clip);
        let scale = fit.scale * self.times;
        let size = fit.rect.size() * self.times;
        let middle = self.middle(clip);
        let corner = room.center() - vec2(middle.x as f32, middle.y as f32) * scale;
        let corner = pos2(
            keep(corner.x, size.x, fit.rect.x_range()),
            keep(corner.y, size.y, fit.rect.y_range()),
        );
        View {
            rect: Rect::from_min_size(corner, size),
            scale,
            room,
            step: self.step(),
        }
    }

    /// Do what was asked since the last frame, and say where the video is now. Buttons
    /// and keys zoom about the place `about`, if it is in sight.
    pub fn act(&mut self, ui: &Ui, room: Rect, clip: &Clip, about: Option<Point>) -> View {
        let view = self.view(room, clip);
        self.beside(ui, view);
        // A press and its release have to mean the same place.
        if ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            return view;
        }
        match self.asked.take() {
            Some(Ask::Fit) => (self.times, self.middle) = (1.0, None),
            Some(Ask::Times(by)) => {
                let about = about.map(|at| view.to_screen(at));
                let about = about.filter(|at| view.seen().contains(*at));
                self.zoom(by, about.unwrap_or(room.center()), view);
            }
            None => self.by_pointer(ui, view),
        }
        if let Some(at) = self.wanted.take() {
            self.bring(at, self.view(room, clip));
        }
        let view = self.view(room, clip);
        self.middle = self.middle.map(|_| view.to_video(room.center()));
        view
    }

    /// Two clicks beside the picture show all of it.
    fn beside(&mut self, ui: &Ui, view: View) {
        let twice = ui.input(|i| i.pointer.button_double_clicked(PointerButton::Primary));
        let at = ui.input(|i| i.pointer.latest_pos());
        let is_beside = at.is_some_and(|at| !view.rect.contains(at));
        if twice && is_beside && ui.rect_contains_pointer(view.room) {
            self.ask(ui.ctx(), Ask::Fit);
        }
    }

    fn by_pointer(&mut self, ui: &Ui, view: View) {
        let at = ui.input(|i| i.pointer.hover_pos());
        let Some(at) = at.filter(|_| ui.rect_contains_pointer(view.room)) else {
            return;
        };
        let (pinch, roll, source) =
            ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta(), i.scroll_source()));
        let fingers = [MouseWheelSource::Trackpad, MouseWheelSource::Momentum];
        if source.is_some_and(|s| fingers.contains(&s)) || roll.x.abs() > roll.y.abs() {
            self.pan(roll, view);
        } else if roll.y != 0.0 {
            self.zoom((roll.y / 200.0).exp(), at, view);
        }
        if pinch != 1.0 {
            self.zoom(pinch, at, view);
        }
    }

    /// Zoom, and keep what is at this place on the screen there.
    fn zoom(&mut self, by: f32, about: Pos2, view: View) {
        let fit = view.scale / self.times;
        let most = MOST.max(LARGE_PIXEL / fit);
        let times = (self.times * by).clamp(LEAST, most);
        // Stop on the way past the size that fits.
        let passes = (self.times - 1.0) * (times - 1.0) < 0.0;
        self.times = if passes || (times - 1.0).abs() < 1e-4 {
            1.0
        } else {
            times
        };
        let off = (view.room.center() - about) / (fit * self.times);
        let held = view.to_video(about);
        let middle = held + Point::new(off.x.into(), off.y.into());
        self.middle = Some(middle).filter(|_| self.times > 1.0);
    }

    /// Move the picture by this much on the screen.
    pub fn pan(&mut self, by: Vec2, view: View) {
        if by != Vec2::ZERO && self.times > 1.0 {
            self.middle = Some(view.to_video(view.room.center() - by));
        }
    }

    /// Drag it with the middle or the right button. Returns whether that is going on.
    pub fn is_pulled(&mut self, video: &Response, view: View) -> bool {
        let with = |button| video.dragged_by(button) || video.drag_stopped_by(button);
        let other = with(PointerButton::Middle) || with(PointerButton::Secondary);
        let is_pulled = other && !video.ctx.input(|i| i.pointer.primary_down());
        if is_pulled {
            self.pan(video.drag_delta(), view);
        }
        is_pulled
    }

    /// Bring a place into sight if it is not, or nearly not.
    pub fn show(&mut self, at: Point) {
        self.wanted = Some(at);
    }

    /// Once another frame is on show, bring the object in it into sight.
    pub fn follow(&mut self, frame: Option<usize>, object: Option<Point>) {
        if self.frame != frame {
            self.frame = frame;
            self.wanted = object.or(self.wanted);
        }
    }

    fn bring(&mut self, at: Point, view: View) {
        let inner = view.room.shrink2(0.15 * view.room.size());
        if self.times > 1.0 && !inner.contains(view.to_screen(at)) {
            self.middle = Some(at);
        }
    }

    fn ask(&mut self, ctx: &Context, what: Ask) {
        self.asked = Some(what);
        ctx.request_repaint();
    }

    pub fn keys(&mut self, ctx: &Context) {
        let keys = [
            (Key::Plus, Ask::Times(STEP)),
            // On the same key as the plus, so nobody has to hold Shift.
            (Key::Equals, Ask::Times(STEP)),
            (Key::Minus, Ask::Times(STEP.recip())),
            (Key::Num0, Ask::Fit),
        ];
        for (key, what) in keys {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                self.ask(ctx, what);
            }
        }
    }

    pub fn buttons(&mut self, ui: &mut Ui, strip: Rect, view: View) {
        let most = MOST.max(LARGE_PIXEL * self.times / view.scale);
        let is_fit = self.times == 1.0;
        let upright = strip.height() > strip.width();
        let cell = |n: usize| {
            let far = CELL * (n as f32 + 0.5);
            let side = STRIP / 2.0 + 3.0;
            let at = if upright {
                strip.min + vec2(side, far)
            } else {
                pos2(strip.right() - 4.0 * CELL + far, strip.top() + side)
            };
            Rect::from_center_size(at, Vec2::splat(28.0))
        };
        let faces = [
            ("+", "Zoom in", self.times < most, Ask::Times(STEP)),
            (
                "−",
                "Zoom out",
                self.times > LEAST,
                Ask::Times(STEP.recip()),
            ),
            ("Fit", "Fit the whole picture", !is_fit, Ask::Fit),
        ];
        for (n, (face, name, enabled, what)) in faces.into_iter().enumerate() {
            if button(ui, cell(n), face, name, enabled).clicked() {
                self.ask(ui.ctx(), what);
            }
        }
        if !is_fit {
            let digits = if self.times < 1.0 { 2 } else { 1 };
            let text = format!("{:.digits$}×", self.times);
            let (middle, font) = (Align2::CENTER_CENTER, FontId::proportional(12.0));
            let ink = Color32::from_gray(225);
            ui.painter().text(cell(3).center(), middle, text, font, ink);
        }
    }
}

fn button(ui: &mut Ui, at: Rect, face: &str, name: &str, enabled: bool) -> Response {
    let hint = match face {
        "+" => "Look closer. The + key and the wheel do this too.",
        "Fit" => "Show the whole picture. The 0 key does this too.",
        _ => "See more. The − key and the wheel do this too.",
    };
    let middle = Layout::centered_and_justified(eframe::egui::Direction::TopDown);
    let place = UiBuilder::new().max_rect(at).layout(middle);
    ui.scope_builder(place, |ui| {
        ui.spacing_mut().button_padding = vec2(1.0, 1.0);
        let response = ui.add_enabled(enabled, Button::new(face));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));
        response.on_hover_text(hint).on_disabled_hover_text(hint)
    })
    .inner
}

/// Where the picture begins, one way. It covers all that it covers when it just fits, or
/// stays inside that if it is smaller. So any place in it can stay under the pointer.
fn keep(at: f32, size: f32, fit: Rangef) -> f32 {
    let ends = [fit.min, fit.max - size];
    at.clamp(ends[0].min(ends[1]), ends[0].max(ends[1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip() -> Clip {
        Clip {
            width: 640,
            height: 480,
            ..Clip::default()
        }
    }

    const ROOM: Rect = Rect::from_min_max(pos2(10.0, 50.0), pos2(410.0, 350.0));

    #[test]
    fn zooming_keeps_the_place_under_the_pointer() {
        let mut zoom = Zoom::default();
        let at = pos2(200.0, 180.0);
        let held = zoom.view(ROOM, &clip()).to_video(at);
        for by in [1.3, 2.0, 1.1, 0.7] {
            zoom.zoom(by, at, zoom.view(ROOM, &clip()));
            let now = zoom.view(ROOM, &clip()).to_video(at);
            assert!(now.distance(held) < 1e-2, "{now:?}");
        }
        assert!((zoom.times - 1.3 * 2.0 * 1.1 * 0.7).abs() < 1e-4);
    }

    #[test]
    fn it_stops_at_both_ends_and_on_the_way_past_the_size_that_fits() {
        let mut zoom = Zoom::default();
        let whole = zoom.view(ROOM, &clip());
        let mut by = |by: f32| {
            zoom.zoom(by, ROOM.center(), zoom.view(ROOM, &clip()));
            (zoom.times, zoom.view(ROOM, &clip()))
        };
        // A pixel of the video is 0.625 points here.
        assert_eq!(by(1e9).0, 32.0 / 0.625);
        let (times, view) = by(1e-3);
        assert_eq!((times, view.rect), (1.0, whole.rect));
        assert_eq!(by(1e-9).0, LEAST);
        assert_eq!(by(1e9).0, 1.0);
    }

    #[test]
    fn no_gap_opens_while_there_is_more_to_see() {
        let mut zoom = Zoom::default();
        zoom.zoom(3.0, ROOM.center(), zoom.view(ROOM, &clip()));
        zoom.pan(vec2(1e5, -1e5), zoom.view(ROOM, &clip()));
        let view = zoom.view(ROOM, &clip());
        assert!((view.rect.min.x - ROOM.min.x).abs() < 1e-2);
        assert!((view.rect.max.y - ROOM.max.y).abs() < 1e-2);
    }

    /// Here the picture has room to spare on both sides.
    #[test]
    fn a_place_near_the_edge_stays_under_the_pointer_too() {
        let room = Rect::from_min_max(pos2(0.0, 0.0), pos2(900.0, 300.0));
        let mut zoom = Zoom::default();
        let whole = zoom.view(room, &clip());
        let at = pos2(255.0, 295.0);
        for by in [1.5, 2.0] {
            zoom.zoom(by, at, zoom.view(room, &clip()));
            let now = zoom.view(room, &clip()).to_video(at);
            assert!(now.distance(whole.to_video(at)) < 1e-2, "{now:?}");
        }
        zoom.pan(vec2(-1e5, 0.0), zoom.view(room, &clip()));
        let view = zoom.view(room, &clip());
        assert!((view.rect.right() - whole.rect.right()).abs() < 1e-2);
    }

    #[test]
    fn a_place_out_of_sight_is_brought_back_and_another_is_left() {
        let mut zoom = Zoom::default();
        zoom.zoom(4.0, ROOM.center(), zoom.view(ROOM, &clip()));
        let before = zoom.view(ROOM, &clip()).rect;
        zoom.bring(Point::new(330.0, 250.0), zoom.view(ROOM, &clip()));
        assert_eq!(zoom.view(ROOM, &clip()).rect, before);
        let far = Point::new(500.0, 100.0);
        zoom.bring(far, zoom.view(ROOM, &clip()));
        let view = zoom.view(ROOM, &clip());
        assert!(view.to_screen(far).distance(ROOM.center()) < 1e-2);
    }

    /// The buttons go where a picture of this shape leaves room anyway.
    #[test]
    fn the_buttons_take_little_from_the_picture() {
        let wide = Rect::from_min_size(pos2(0.0, 0.0), vec2(900.0, 300.0));
        let tall = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 900.0));
        for space in [wide, tall] {
            let (room, strip) = rooms(space, &clip());
            assert_eq!(
                View::fit(room, &clip()).scale,
                View::fit(space, &clip()).scale
            );
            assert!(room.intersect(strip).area() == 0.0);
        }
    }
}
