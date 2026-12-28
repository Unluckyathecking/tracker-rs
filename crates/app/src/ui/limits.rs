//! Zooming and moving a graph, and the ends of its axes.
//!
//! It knows a graph by its name in [`Session::limits_of`] and by its places, and nothing about
//! what they mean, so that a graph of a tool can use it too. For every graph there is one
//! [`Zoom`]. Call [`Zoom::turn_to`], draw its [`button`], then the plot with [`apply`] in it, and then call [`act`]
//! and [`note`].

use super::Along;
use super::asking::is_covered;
use super::signs::Sign;
use super::theme::palette;
use super::widgets::{command, sign_button};
use crate::model::{Dot, Limits, Range, Session, moved, read_end, zoomed};
use eframe::egui::{
    Align2, Button, Context, CursorIcon, FontId, Id, Key, Label, Modifiers, PointerButton, Popup,
    PopupCloseBehavior, Pos2, Rect, RichText, Sense, Stroke, TextEdit, Ui, UiBuilder, Vec2, pos2,
    vec2,
};
use egui_plot::{PlotPoint, PlotResponse, PlotTransform, PlotUi};

const NAME: &str = "Zoom and limits of the axes";
/// How much one press of a key or a button zooms and moves.
const ZOOM: f64 = 0.8;
const MOVE: f64 = 0.2;
/// How far to turn the wheel to see 2.7 times as much, in points. A step of most is 50.
const WHEEL: f32 = 200.0;
/// Seconds without anything after which zooming begins another step to undo.
const PAUSE: f64 = 0.7;

/// Whether something is meant for the axis along the bottom, and for the one up the side.
type Axes = [bool; 2];
/// The words along an axis, and how its numbers stand there.
pub type Named = (String, Along);
const BOTH: Axes = [true, true];
const ACROSS: Axes = [true, false];
const UP: Axes = [false, true];

/// What the user does goes on over many drawings.
#[derive(Default)]
pub struct Zoom {
    /// Of which graph the rest is.
    graph: String,
    /// When the graph was last zoomed or moved.
    last: Option<f64>,
    /// What is typed for the ends of both axes, until it is taken.
    typed: [[Option<String>; 2]; 2],
    /// What is wrong with that.
    wrong: [Option<String>; 2],
    /// Where the axes ended when they were last drawn, and where all the points are.
    ends: Option<([Range; 2], [Range; 2])>,
    /// Which corner has the note.
    corner: usize,
    /// The graph could not be zoomed, which the menu says.
    must_say: bool,
    /// The sign with the menu.
    sign: Option<Id>,
    /// Among several graphs under one another, this is not the chosen one.
    pub is_beside: bool,
    /// The keys are for another graph.
    pub is_passed_over: bool,
}

/// What a graph shows, as far as its axes go.
pub struct Places {
    points: Vec<[f64; 2]>,
    /// The ends of all of them together, along both axes.
    all: [Range; 2],
}

impl Places {
    /// `room` are values that the graph has to have room for as well.
    pub fn of(dots: &[Dot], room: &[f64]) -> Self {
        let ends = |all: &mut dyn Iterator<Item = f64>| {
            let start = [f64::INFINITY, f64::NEG_INFINITY];
            all.fold(start, |[low, high], at| [low.min(at), high.max(at)])
        };
        let intervals = dots.iter().map(Dot::interval);
        let values = intervals.flat_map(|(low, high)| [low, high]);
        Self {
            points: dots.iter().map(|dot| [dot.time, dot.value]).collect(),
            all: [
                ends(&mut dots.iter().map(|dot| dot.time)),
                ends(&mut values.chain(room.iter().copied())),
            ],
        }
    }
}

/// Call this first in a plot.
pub fn apply(plot: &mut PlotUi<'_>, limits: Limits) {
    // The plot remembers the ends that it was given.
    plot.set_auto_bounds([limits.x.is_none(), limits.y.is_none()]);
    if let Some([low, high]) = limits.x {
        plot.set_plot_bounds_x(low..=high);
    }
    if let Some([low, high]) = limits.y {
        plot.set_plot_bounds_y(low..=high);
    }
}

fn with(limits: Limits, axis: usize, ends: Range) -> Limits {
    match axis {
        0 => Limits {
            x: Some(ends),
            ..limits
        },
        _ => Limits {
            y: Some(ends),
            ..limits
        },
    }
}

impl Zoom {
    /// Whether the keyboard is on the sign with the menu, which may be outside the graph.
    pub fn has_keyboard_on_sign(&self, ctx: &Context) -> bool {
        let focused = ctx.memory(|memory| memory.focused());
        focused.is_some() && focused == self.sign
    }

    /// Forget what was going on with another graph.
    pub fn turn_to(&mut self, graph: &str) {
        if self.graph != graph {
            *self = Self {
                graph: graph.into(),
                ..Self::default()
            };
        }
    }

    /// Change the ends of some axes. `goes_on` is whether it belongs to what was done just
    /// before, so that undo takes both back.
    fn change(
        &mut self,
        ui: &Ui,
        session: &mut Session,
        axes: Axes,
        goes_on: bool,
        change: impl Fn(usize, Range, Range) -> Range,
    ) {
        let Some((now, all)) = self.ends else {
            return;
        };
        let time = ui.input(|i| i.time);
        let is_near = self.last.is_some_and(|last| time - last < PAUSE);
        if !is_near && !goes_on {
            session.settle();
        }
        let mut limits = session.limits_of(&self.graph);
        for axis in (0..2).filter(|axis| axes[*axis]) {
            let kept = [limits.x, limits.y][axis];
            let ends = kept.unwrap_or(now[axis]);
            limits = with(limits, axis, change(axis, ends, all[axis]));
        }
        self.set(session, |session, graph| session.zoom(graph, limits));
        self.last = Some(time);
        ui.ctx().request_repaint();
    }

    fn set(
        &mut self,
        session: &mut Session,
        set: impl FnOnce(&mut Session, &str) -> Result<(), String>,
    ) {
        self.typed = Default::default();
        self.wrong = Default::default();
        // While points arrive it is plain why nothing else can be done.
        self.must_say = set(session, &self.graph).is_err() && session.is_settled();
    }

    fn zoom(&mut self, ui: &Ui, session: &mut Session, by: f64) {
        self.change(ui, session, BOTH, false, |_, ends, all| {
            zoomed(ends, by, f64::midpoint(ends[0], ends[1]), all)
        });
    }

    fn step(&mut self, ui: &Ui, session: &mut Session, [across, up]: [f64; 2]) {
        for (axes, by) in [(ACROSS, across), (UP, up)] {
            if by != 0.0 {
                self.change(ui, session, axes, false, |_, ends, all| {
                    moved(ends, by, all)
                });
            }
        }
    }

    fn show_all(&mut self, ui: &Ui, session: &mut Session) {
        self.set(session, |session, graph| {
            session.set_limits(graph, Limits::default())
        });
        self.last = None;
        ui.ctx().request_repaint();
    }
}

/// A sign with a menu for all that can be done. `axes` are the words along the bottom and up
/// the side, with how the numbers stand there.
pub fn button(ui: &mut Ui, session: &mut Session, zoom: &mut Zoom, axes: &[Named; 2]) {
    let can = session.is_settled() && zoom.ends.is_some();
    let button = sign_button(ui, can, Sign::Zoom, NAME, NAME);
    zoom.sign = Some(button.id);
    if std::mem::take(&mut zoom.must_say) {
        Popup::open_id(ui.ctx(), Popup::default_response_id(&button));
    }
    let popup = Popup::menu(&button).close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let shown = popup.show(|ui| menu(ui, session, zoom, axes));
    if shown.is_none() {
        zoom.typed = Default::default();
        zoom.wrong = Default::default();
    }
}

/// The same for a window without room above the graph. It is in a corner under the graph that
/// the numbers leave free. Call this once the graph is drawn.
pub fn corner_button(
    ui: &mut Ui,
    session: &mut Session,
    zoom: &mut Zoom,
    axes: &[Named; 2],
    frame: Rect,
) {
    let room = ui.max_rect();
    let below = room.bottom() - frame.bottom();
    // With the word for the time there are two lines, and the unit is on the left.
    let is_beside_word = below > 26.0;
    let size = vec2(28.0, (below - 1.0).min(18.0));
    let x = match is_beside_word {
        true => room.right() - size.x - 1.0,
        false => room.left(),
    };
    let at = Rect::from_min_size(pos2(x, room.bottom() - size.y - 1.0), size);
    let mut corner = ui.new_child(UiBuilder::new().max_rect(at));
    corner.spacing_mut().interact_size.y = size.y;
    corner.spacing_mut().button_padding.y = 0.0;
    button(&mut corner, session, zoom, axes);
}

fn menu(ui: &mut Ui, session: &mut Session, zoom: &mut Zoom, names: &[Named; 2]) {
    ui.set_width(236.0);
    if let Some(why) = session.why_no_limits() {
        ui.label(why);
        return;
    }
    // Menus take the frames away, but then nobody can tell the boxes and buttons from words.
    let frame = Stroke::new(1.0, palette(ui).weak);
    ui.visuals_mut().widgets.inactive.bg_stroke = frame;
    ui.visuals_mut().widgets.hovered.bg_stroke = frame;
    ui.spacing_mut().button_padding.x = 6.0;
    for (axis, name) in names.iter().enumerate() {
        ends(ui, session, zoom, (axis, name));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (name, by) in [("Zoom in", ZOOM), ("Zoom out", 1.0 / ZOOM)] {
            if ui.button(name).clicked() {
                zoom.zoom(ui, session, by);
            }
        }
        let is_all = session.limits_of(&zoom.graph).is_none();
        if ui.add_enabled(!is_all, Button::new("All points")).clicked() {
            zoom.show_all(ui, session);
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label("Move");
        for (name, by) in [
            ("Left", [-MOVE, 0.0]),
            ("Right", [MOVE, 0.0]),
            ("Up", [0.0, MOVE]),
            ("Down", [0.0, -MOVE]),
        ] {
            let button = ui.button(name);
            if button.clicked() {
                zoom.step(ui, session, by);
            }
            button.accessible_name(format!("Move {}", name.to_lowercase()));
        }
    });
    let keys = format!(
        "Over the graph, use the wheel, two fingers, + and −, or 0 for all points. {} and an \
         arrow moves the graph. Curves and numbers still use every point.",
        command(ui)
    );
    ui.label(RichText::new(keys).small());
}

/// Two boxes for the ends of an axis.
fn ends(
    ui: &mut Ui,
    session: &mut Session,
    zoom: &mut Zoom,
    (axis, (name, along)): (usize, &Named),
) {
    let Some((now, _)) = zoom.ends else {
        return;
    };
    let kept = session.limits_of(&zoom.graph);
    let kept = [kept.x, kept.y][axis];
    let now = kept.unwrap_or(now[axis]);
    let apart = along.shown(now[1]) - along.shown(now[0]);
    let places = (2.0 - apart.log10().floor()).clamp(0.0, 17.0) as usize;
    let written = |end: f64| along.end(end, kept.is_none().then_some(places));
    ui.label(name);
    let (mut is_done, mut is_typing) = (false, false);
    ui.horizontal(|ui| {
        for (end, word) in ["from", "to"].into_iter().enumerate() {
            let field = Id::unique(("limits", axis, end));
            let typed = &mut zoom.typed[axis][end];
            let mut text = typed.clone().unwrap_or_else(|| written(now[end]));
            ui.label(word);
            let edit = TextEdit::singleline(&mut text)
                .id(field)
                .align(Align2::LEFT_CENTER)
                .desired_width(76.0);
            let edit = ui.add(edit);
            if edit.changed() {
                *typed = Some(text);
            }
            is_typing |= edit.has_focus();
            is_done |= edit.lost_focus() && typed.is_some();
            let axis = ["Time", "Value"][axis];
            edit.accessible_name(format!("{axis} {word}"));
        }
    });
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        zoom.typed[axis] = Default::default();
        zoom.wrong[axis] = None;
    } else if is_done {
        match read(&zoom.typed[axis], now, along) {
            Ok(ends) => {
                let limits = with(session.limits_of(&zoom.graph), axis, ends);
                let done = session.set_limits(&zoom.graph, limits);
                zoom.wrong[axis] = done.err();
                zoom.typed[axis] = Default::default();
                zoom.last = None;
                ui.ctx().request_repaint();
            }
            Err(why) => zoom.wrong[axis] = Some(why),
        }
    }
    // The other number may still be coming.
    if let Some(why) = zoom.wrong[axis].as_ref().filter(|_| !is_typing) {
        ui.label(RichText::new(why).color(palette(ui).on_alert));
    }
}

fn read(typed: &[Option<String>; 2], now: Range, along: &Along) -> Result<Range, String> {
    let end = |end: usize| match typed[end].as_deref() {
        Some(text) => read_end(text).map(|end| along.back(end)),
        None => Ok(now[end]),
    };
    let ends = [end(0)?, end(1)?];
    match ends[0] < ends[1] {
        true => Ok(ends),
        false => Err("The first number has to be smaller than the second.".into()),
    }
}

/// Which axes the pointer means at a place: both on the graph, or the one whose numbers it
/// is on.
fn axes_at(ui: &Ui, frame: Rect, at: Pos2) -> Option<Axes> {
    if ui.ctx().layer_id_at(at) != Some(ui.layer_id()) {
        return None;
    }
    let areas = [(frame, BOTH)].into_iter();
    let mut areas = areas.chain(beside(ui, frame).map(|(area, axes, _)| (area, axes)));
    areas.find_map(|(area, axes)| area.contains(at).then_some(axes))
}

/// Where the numbers of the axes are.
fn beside(ui: &Ui, frame: Rect) -> [(Rect, Axes, CursorIcon); 2] {
    let room = ui.max_rect();
    let below = Rect::from_min_max(frame.left_bottom(), pos2(frame.right(), room.bottom()));
    let left = Rect::from_min_max(pos2(room.left(), frame.top()), frame.left_bottom());
    [
        (below, ACROSS, CursorIcon::ResizeHorizontal),
        (left, UP, CursorIcon::ResizeVertical),
    ]
}

/// Take what the wheel, the fingers and the keys mean for the graph. Call this once it is
/// drawn.
pub fn act(
    ui: &Ui,
    session: &mut Session,
    zoom: &mut Zoom,
    plot: &PlotResponse<()>,
    places: &Places,
) {
    let (transform, frame) = (&plot.transform, *plot.transform.frame());
    let bounds = transform.bounds();
    let across = [bounds.min()[0], bounds.max()[0]];
    zoom.ends = Some(([across, [bounds.min()[1], bounds.max()[1]]], places.all));
    if !session.is_settled() {
        return;
    }
    drags(ui, session, zoom, plot);
    let touch = ui.input(|i| i.multi_touch());
    let at = match &touch {
        Some(touch) => Some(touch.center_pos),
        None => ui.input(|i| i.pointer.hover_pos()),
    };
    if let Some(at) = at
        && let Some(axes) = axes_at(ui, frame, at)
    {
        let middle = transform.value_from_position(at);
        let around = [middle.x, middle.y];
        let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta_2d()));
        let is_sideways = wheel.x.abs() > wheel.y.abs();
        let turned = match is_sideways {
            true => 1.0,
            false => (-wheel.y / WHEEL).exp(),
        };
        let by = [turned / pinch.x, turned / pinch.y].map(f64::from);
        if by.iter().all(|by| by.is_finite()) && by != [1.0; 2] {
            zoom.change(ui, session, axes, false, |axis, ends, all| {
                zoomed(ends, by[axis], around[axis], all)
            });
        }
        let slide = match touch {
            Some(touch) => touch.translation_delta,
            None if is_sideways => vec2(wheel.x, 0.0),
            None => Vec2::ZERO,
        };
        slid(ui, session, zoom, (frame, slide, axes), false);
        if wheel != Vec2::ZERO {
            // Nothing around the graph may scroll as well.
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
    }
    let is_over = at.is_some_and(|at| axes_at(ui, frame, at).is_some());
    let is_here = is_over || has_keyboard(ui, zoom);
    keys(ui, session, zoom, is_here);
}

/// Whether the keyboard is on the graph, on something in it or on its sign.
fn has_keyboard(ui: &Ui, zoom: &Zoom) -> bool {
    let ctx = ui.ctx();
    let Some(id) = ctx.memory(|memory| memory.focused()) else {
        return false;
    };
    let is_inside = |rect: Rect| ui.max_rect().contains(rect.center());
    let place = ctx.read_response(id).map(|response| response.rect);
    zoom.has_keyboard_on_sign(ctx) || place.is_some_and(is_inside)
}

/// Move the graph along with a drag.
fn slid(
    ui: &Ui,
    session: &mut Session,
    zoom: &mut Zoom,
    (frame, by, axes): (Rect, Vec2, Axes),
    goes_on: bool,
) {
    let by = [-by.x / frame.width(), by.y / frame.height()].map(f64::from);
    let axes = [axes[0] && by[0] != 0.0, axes[1] && by[1] != 0.0];
    if axes != [false; 2] {
        zoom.change(ui, session, axes, goes_on, |axis, ends, all| {
            moved(ends, by[axis], all)
        });
    }
}

/// The main button belongs to the points and to the tools, except on the numbers.
fn drags(ui: &Ui, session: &mut Session, zoom: &mut Zoom, plot: &PlotResponse<()>) {
    let frame = *plot.transform.frame();
    let others = [PointerButton::Secondary, PointerButton::Middle];
    let mut drags = Vec::new();
    if others.iter().any(|b| plot.response.dragged_by(*b)) {
        drags.push((plot.response.clone(), BOTH));
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    for (area, axes, cursor) in beside(ui, frame) {
        let id = ui.scope_id().with(("limits", axes));
        // The keys do the same, so it needs no place of its own for the keyboard.
        let response = ui.interact(area, id, Sense::DRAG);
        let response = response.on_hover_and_drag_cursor(cursor);
        if response.dragged() {
            drags.push((response, axes));
        }
    }
    for (response, axes) in drags {
        let begins = response.drag_started();
        if begins {
            zoom.last = None;
            session.settle();
        }
        slid(
            ui,
            session,
            zoom,
            (frame, response.drag_delta(), axes),
            true,
        );
    }
}

/// None works in a text box, a menu or a dialog. Those with Ctrl and a sign or a number make
/// the whole window larger, so these are without. They are only for the graph if the pointer
/// or the keyboard `is_here`, as the video can be made larger too.
fn keys(ui: &Ui, session: &mut Session, zoom: &mut Zoom, is_here: bool) {
    let ctx = ui.ctx();
    if zoom.is_passed_over || ctx.text_edit_focused() || is_covered(ctx) {
        return;
    }
    let count = |held, key| ctx.input_mut(|i| i.count_and_consume_key(held, key)) as f64;
    let plain = Modifiers::NONE;
    if is_here {
        let closer = count(plain, Key::Plus) + count(plain, Key::Equals) - count(plain, Key::Minus);
        if closer != 0.0 {
            zoom.zoom(ui, session, ZOOM.powf(closer));
        }
        if count(plain, Key::Num0) > 0.0 && !session.limits_of(&zoom.graph).is_none() {
            zoom.show_all(ui, session);
        }
    }
    let along = |on, back| MOVE * (count(Modifiers::COMMAND, on) - count(Modifiers::COMMAND, back));
    let by = [
        along(Key::ArrowRight, Key::ArrowLeft),
        along(Key::ArrowUp, Key::ArrowDown),
    ];
    zoom.step(ui, session, by);
}

/// Says on a graph with limits how many points are in view, with a button for all of them. It
/// is in the corner that hides the fewest points, clear of `taken`.
pub fn note(
    ui: &mut Ui,
    session: &mut Session,
    zoom: &mut Zoom,
    transform: &PlotTransform,
    places: &Places,
    taken: Option<Rect>,
) {
    let limits = session.limits_of(&zoom.graph);
    // The chosen graph says it of the times, which are the same for all.
    if limits.is_none() || (zoom.is_beside && limits.y.is_none()) {
        return;
    }
    let seen = places.points.iter().filter(|at| limits.hold(**at));
    let count = format!("{} of {}", seen.count(), places.points.len());
    let font = FontId::proportional(13.0);
    let p = palette(ui);
    let laid = |text: String| {
        ui.painter()
            .layout_no_wrap(text, font.clone(), p.ink)
            .size()
    };
    let room = transform.frame().shrink(4.0);
    let all = [
        (format!("{count} points in view"), "Show all"),
        (format!("{count} in view"), "All"),
        (count.clone(), "All"),
    ];
    let widths = |(text, button): &(String, &str)| {
        let [text, button] = [text.clone(), (*button).to_owned()].map(|t| laid(t).x);
        [text + 10.0, button + 12.0]
    };
    let fits = all
        .iter()
        .find(|it| widths(it).iter().sum::<f32>() <= room.width());
    let (text, name) = fits.unwrap_or(&all[2]);
    let [left, right] = widths(&(text.clone(), name));
    let size = vec2(left + right, 22.0);

    let (x, y) = (room.right() - size.x, room.bottom() - size.y);
    // Below the handles of a part of the motion.
    let top = (room.top() + 18.0).min(y);
    let highest = room.top().min(y);
    let corners = [
        (x, top),
        (room.left(), top),
        (x, y),
        (room.left(), y),
        (x, highest),
        (room.left(), highest),
    ];
    let corners = corners.map(|(x, y)| Rect::from_min_size(pos2(x, y), size));
    let hides = |(corner, rect): &(usize, &Rect)| {
        let covered = rect.expand(4.0);
        let points = places.points.iter().map(|at| PlotPoint::from(*at));
        let points = points.map(|at| transform.position_from_point(&at));
        let points = points.filter(|at| covered.contains(*at)).count();
        let is_taken = taken.is_some_and(|taken| taken.intersects(rect.expand(1.0)));
        // Nobody can press a button that jumps to and fro.
        let jumps = if *corner == zoom.corner { 0 } else { 2 };
        // A low graph may have no other place.
        let is_over_handles = *corner >= 4;
        (is_taken, is_over_handles, points + jumps)
    };
    let Some((corner, rect)) = corners.iter().enumerate().min_by_key(hides) else {
        return;
    };
    zoom.corner = corner;
    // The graph below would take a press beside the button as one on a point.
    ui.interact(
        *rect,
        ui.scope_id().with("in view"),
        Sense::CLICK | Sense::DRAG,
    );
    ui.painter()
        .rect_filled(*rect, 3.0, p.panel.gamma_multiply(0.95));
    ui.painter().rect_stroke(
        *rect,
        3.0,
        Stroke::new(1.0, p.line),
        eframe::egui::StrokeKind::Inside,
    );
    let (words, button) = rect.split_left_right_at_x(rect.left() + left);
    let text = RichText::new(text).font(font.clone()).color(p.ink);
    ui.put(words, Label::new(text).selectable(false).extend());
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(4.0, 0.0);
        ui.spacing_mut().interact_size.y = 18.0;
        let button = button.shrink(2.0);
        let all = Button::new(RichText::new(*name).font(font)).min_size(button.size());
        let all = ui.put(button, all);
        let is_clicked = all.clicked();
        all.accessible_name(match zoom.is_beside {
            true => format!("Show all points of {}", zoom.graph),
            false => "Show all points".into(),
        });
        if is_clicked {
            zoom.show_all(ui, session);
        }
    });
}
