//! Places where following may have been wrong: the sign for them, and a bar to look
//! through them.

use super::remarks::say;
use super::screen::Screen;
use super::theme::{is_short, is_small, palette};
use super::widgets::is_meant;
use crate::model::{Dot, Session, Tool};
use eframe::egui::{
    Button, FontId, Frame, Margin, Painter, Panel, Pos2, Rect, Role, ScrollArea, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, containers::menu::MenuButton, pos2, vec2,
};
use egui_plot::{PlotPoint, PlotTransform};

/// Room for the controls beside the list, and for each place in it.
const CONTROLS: f32 = 680.0;
const PLACE: f32 = 84.0;
/// Beside the last button in a small window, which gives the graph the height of a line.
const IN_SHORT: &str = "Is the ring on the middle of the object?";
/// How many buttons the controls are.
const BUTTONS: usize = 4;

/// A hollow triangle, which no other point has, so that nobody needs to see its colour.
pub fn sign(painter: &Painter, at: Pos2, radius: f32, stroke: Stroke) {
    let corners = [-90.0_f32, 30.0, 150.0].map(|a| at + radius * Vec2::angled(a.to_radians()));
    painter.add(Shape::closed_line(corners.to_vec(), stroke));
}

fn how_many(count: usize) -> String {
    format!("To check ({count})")
}

/// Says on the graph what the sign means, in the corner that hides the fewest points.
/// The count is of the chosen object, so with several there is none here. Returns where.
pub fn key(ui: &Ui, dots: &[Dot], transform: &PlotTransform, has_several: bool) -> Option<Rect> {
    let count = dots.iter().filter(|dot| dot.to_check).count();
    if count == 0 {
        return None;
    }
    let p = palette(ui);
    let painter = ui.painter();
    let text = match has_several {
        true => "To check".into(),
        false => how_many(count),
    };
    let text = painter.layout_no_wrap(text, FontId::proportional(13.0), p.ink);
    let size = text.size() + vec2(28.0, 6.0);
    let room = transform.frame().shrink(4.0);
    let (right, bottom) = (room.right() - size.x, room.bottom() - size.y);
    // Below the handles of the fitted part.
    let top = room.top() + 18.0;
    let corners = [
        (right, bottom),
        (room.left(), bottom),
        (right, top),
        (room.left(), top),
    ];
    let hides = |(x, y): &(f32, f32)| {
        let covered = Rect::from_min_size(pos2(*x, *y), size).expand(4.0);
        let dots = dots.iter().map(|dot| [dot.time, dot.value]);
        let dots = dots.map(|at| transform.position_from_point(&PlotPoint::from(at)));
        dots.filter(|at| covered.contains(*at)).count()
    };
    let (x, y) = corners.into_iter().min_by_key(hides)?;
    let rect = Rect::from_min_size(pos2(x, y), size);
    painter.rect_filled(rect, 3.0, p.panel.gamma_multiply(0.9));
    let at = rect.left_center() + vec2(13.0, 1.0);
    sign(painter, at, 5.0, Stroke::new(1.5, p.data));
    painter.galley(rect.min + vec2(23.0, 3.0), text, p.ink);
    Some(rect)
}

/// In a short window the graph needs the room of the bar. Where nothing worse is known than
/// that the object moved fast, the bar waits to be asked for.
fn is_optional(ui: &Ui, session: &Session) -> bool {
    is_short(ui) && session.is_check_advice() && session.can_check()
}

/// The key of the graph is the button for the bar, where that is optional.
pub fn on_key(ui: &Ui, key: Rect, session: &Session, screen: &mut Screen) {
    // They may all be of another object.
    if session.to_check().is_empty() || !is_optional(ui, session) {
        return;
    }
    // The graph below would take the press as a drag, and go to another moment.
    let sense = Sense::click_and_drag();
    let button = ui.interact(key, ui.scope_id().with("look at places"), sense);
    let name = "Show the places to check";
    button.widget_info(|| WidgetInfo::selected(Role::Button, true, screen.checks, name));
    let look = ui.style().interact_selectable(&button, screen.checks);
    let edge = Stroke::new(look.bg_stroke.width.max(1.0), look.fg_stroke.color);
    ui.painter().rect_stroke(key, 3.0, edge, StrokeKind::Inside);
    if button.on_hover_text(name).clicked() {
        screen.checks = !screen.checks;
    }
}

/// What the bar has no room for in a small window. It is told under the video there.
pub fn words_beside_graph(ui: &Ui, session: &Session, screen: &Screen) -> Option<String> {
    let places = session.to_check();
    let is_on_show = !places.is_empty() && session.can_check();
    let is_wanted = screen.checks || !is_optional(ui, session);
    let is_general = !places.contains(&session.frame());
    (is_on_show && is_wanted && is_general).then(|| session.about_to_check())
}

/// How many there are, where they are, and what to do with the one on show. The buttons come
/// before the list, as the keyboard would move to the next button when a place goes.
pub fn bar(ui: &mut Ui, session: &mut Session, screen: &Screen) {
    let places = session.to_check();
    if places.is_empty() || !session.can_check() {
        return;
    }
    if is_optional(ui, session) && !screen.checks {
        return;
    }
    let short = is_short(ui);
    let margin = if short {
        Margin::symmetric(6, 2)
    } else {
        Margin::symmetric(12, 6)
    };
    let (p, warns) = (palette(ui), !session.is_check_advice());
    let fill = if warns { p.alert } else { p.card };
    let frame = Frame::new().fill(fill).inner_margin(margin);
    Panel::bottom("to check")
        .frame(frame)
        .show_separator_line(false)
        .show(ui, |ui| {
            let words = session.about_to_check();
            if short && !places.contains(&session.frame()) {
                return brief(ui, session, &places, &words);
            }
            if is_small(ui) {
                return two_rows(ui, session, screen, &places);
            }
            say(ui, &words, warns);
            ui.horizontal_wrapped(|ui| {
                let spacing = ui.spacing_mut();
                spacing.item_spacing.x = 5.0;
                if short {
                    // They only just fit in one row, and a second would take from the graph.
                    spacing.item_spacing.x = 3.0;
                    spacing.button_padding.x = 4.0;
                }
                next(ui, session);
                controls(ui, session, screen, &places);
                list(ui, session, &places);
            });
        });
}

fn two_rows(ui: &mut Ui, session: &mut Session, screen: &Screen, places: &[usize]) {
    // In place of the words above, as in the row without them.
    ui.skip_ahead_auto_ids(1);
    ui.spacing_mut().item_spacing.x = 3.0;
    ui.spacing_mut().button_padding.x = 4.0;
    ui.horizontal(|ui| {
        next(ui, session);
        judge(ui, session, screen, places);
        list(ui, session, places);
    });
    ui.horizontal(|ui| {
        by_hand(ui, session, screen, places);
        ui.add_space(4.0);
        say(ui, IN_SHORT, !session.is_check_advice());
    });
}

/// While there is nothing to judge, the graph needs the room more than the other buttons.
fn brief(ui: &mut Ui, session: &mut Session, places: &[usize], words: &str) {
    // In place of the words above, so that the keyboard stays on the button.
    ui.skip_ahead_auto_ids(1);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        next(ui, session);
        // Nor may it go from a place in the list to one of those buttons.
        ui.skip_ahead_auto_ids(BUTTONS);
        list(ui, session, places);
        let warns = !session.is_check_advice();
        if !is_small(ui) {
            ui.vertical(|ui| say(ui, words, warns));
        }
    });
}

/// Every place by its time. They go into a menu if they would not fit.
fn list(ui: &mut Ui, session: &mut Session, places: &[usize]) {
    let p = palette(ui);
    let ink = if session.is_check_advice() {
        p.ink
    } else {
        p.on_alert
    };
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    let at = rect.center() + vec2(0.0, 1.0);
    sign(ui.painter(), at, 6.0, Stroke::new(1.5, ink));
    let name = how_many(places.len());
    // Of the whole row, so that the list stays as it is when the other buttons come and go.
    if places.len() as f32 * PLACE < ui.max_rect().width() - CONTROLS {
        ui.colored_label(ink, name);
        for frame in places {
            place(ui, session, *frame);
        }
        return;
    }
    let button = Button::new(name);
    MenuButton::from_button(button).ui(ui, |ui| {
        let height = ui.spacing().interact_size.y;
        ScrollArea::vertical().max_height(7.0 * height).show_rows(
            ui,
            height,
            places.len(),
            |ui, rows| {
                for frame in &places[rows] {
                    place(ui, session, *frame);
                }
            },
        );
    });
}

fn place(ui: &mut Ui, session: &mut Session, frame: usize) {
    let time = session.clock(frame);
    let button =
        Button::selectable(session.frame() == frame, time.as_str()).frame_when_inactive(true);
    let button = ui.add(button);
    if button.clicked() {
        session.pause();
        session.show(frame);
    }
    button.accessible_name(format!("Place to check at {time}"));
}

fn next(ui: &mut Ui, session: &mut Session) {
    let next = ui.button("Next place to check");
    if next.on_hover_text("Go to the next one.").clicked() {
        session.check_after(session.frame());
    }
}

fn controls(ui: &mut Ui, session: &mut Session, screen: &Screen, places: &[usize]) {
    judge(ui, session, screen, places);
    by_hand(ui, session, screen, places);
}

/// A button for the place on show. Returns whether it was meant.
fn button(
    ui: &mut Ui,
    session: &Session,
    screen: &Screen,
    places: &[usize],
    (name, does): (&str, &str),
) -> bool {
    let here = session.frame();
    let has_no_picture = screen.is_ready(here) && screen.is_blank();
    let can_judge = places.contains(&here) && !has_no_picture;
    let button = ui.add_enabled(can_judge, Button::new(name));
    let button = button.on_hover_text(does);
    let button = button.on_disabled_hover_text("First go to a place to check.");
    // Nobody can judge a place before its picture is on show. Two of these go on to the next
    // place, which the same press may not settle as well. A button that is greyed out would
    // lose the keyboard, so they only ignore a press that comes too soon.
    is_meant(&button) && screen.takes_answers(here)
}

fn judge(ui: &mut Ui, session: &mut Session, screen: &Screen, places: &[usize]) {
    let here = session.frame();
    let mut button =
        |session: &Session, name, does| button(ui, session, screen, places, (name, does));
    if button(
        session,
        "This is right",
        "Keep this place, and go to the next one.",
    ) {
        session.confirm();
        session.check_after(here);
    }
    if button(session, "Move", "Then click the middle of the object.") {
        session.use_tool(Some(Tool::Mark));
    }
    let does = "Take this place away, and go to the next one.";
    if button(session, "Remove", does) {
        session.remove_point();
        session.check_after(here);
    }
}

fn by_hand(ui: &mut Ui, session: &mut Session, screen: &Screen, places: &[usize]) {
    let name = "Remove these and mark by hand";
    let does = "Take away the places to check, from this one on, and click the object in one frame after another.";
    if button(ui, session, screen, places, (name, does)) {
        session.mark_to_check();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{FRAMES, followed};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    /// What only makes sense at a place to check.
    const JUDGE: [&str; 4] = [
        "This is right",
        "Move",
        "Remove",
        "Remove these and mark by hand",
    ];

    #[test]
    fn nobody_can_judge_a_place_without_its_picture() {
        let mut session = followed(20..FRAMES);
        assert!(session.check_after(20));
        let (project, at) = (session.project().clone(), session.frame());
        let mut window = Harness::builder()
            .with_size([1366.0, 768.0])
            .build_ui_state(|ui, session| bar(ui, session, &Screen::default()), session);
        for name in JUDGE {
            window.get_by_label(name).click();
            window.run();
            let session = window.state();
            assert_eq!((session.project(), session.frame()), (&project, at));
            assert!(session.tool().is_none(), "{name}");
        }
        // Elsewhere there is nothing to judge.
        window.state_mut().show(0);
        window.run();
        for name in JUDGE {
            let button = window.get_by_label(name);
            assert!(button.accesskit_node().is_disabled(), "{name}");
        }
        let next = window.get_by_label("Next place to check");
        assert!(!next.accesskit_node().is_disabled());
    }

    #[test]
    fn a_long_list_scrolls_and_leaves_room_for_the_buttons() {
        let size = [683.0, 384.0];
        let mut window = Harness::builder().with_size(size).build_ui_state(
            |ui, session| bar(ui, session, &Screen::default()),
            followed(1..2),
        );
        let all = window.state().to_check();
        assert_eq!(all.len(), FRAMES - 2);
        window.state_mut().check_after(0);
        window.run();
        window.get_by_label("To check (58)").click();
        window.run();
        let places = window.query_all_by_label_contains("Place to check at");
        let rects: Vec<Rect> = places.map(|place| place.rect()).collect();
        assert!((3..12).contains(&rects.len()), "{rects:?}");
        let whole = Rect::from_min_size(Pos2::ZERO, size.into());
        let button = window.get_by_label("Remove these and mark by hand").rect();
        assert!(whole.contains_rect(button), "{button:?}");
        // All of them are in one row.
        for name in ["Next place to check", "To check (58)"] {
            let other = window.get_by_label(name).rect();
            assert!((other.center().y - button.center().y).abs() < 1.0, "{name}");
        }
        let third = window.state().clock(all[2]);
        window
            .get_by_label(&format!("Place to check at {third}"))
            .click();
        window.run();
        assert_eq!(window.state().frame(), all[2]);
    }
}
