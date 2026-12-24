//! Places where following may have been wrong: the sign for them, and a bar to look
//! through them.

use super::remarks::say;
use super::screen::Screen;
use super::theme::{is_short, palette};
use crate::model::{Dot, Session, Tool};
use eframe::egui::{
    Button, FontId, Frame, Margin, Painter, Panel, Pos2, Rect, ScrollArea, Sense, Shape, Stroke,
    Ui, Vec2, containers::menu::MenuButton, pos2, vec2,
};
use egui_plot::{PlotPoint, PlotTransform};

/// Room for the controls beside the list, and for each place in it.
const CONTROLS: f32 = 640.0;
const PLACE: f32 = 84.0;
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
/// The count is of the chosen object, so with several there is none here.
pub fn key(ui: &Ui, dots: &[Dot], transform: &PlotTransform, has_several: bool) {
    let count = dots.iter().filter(|dot| dot.to_check).count();
    if count == 0 {
        return;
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
    let Some((x, y)) = corners.into_iter().min_by_key(hides) else {
        return;
    };
    let rect = Rect::from_min_size(pos2(x, y), size);
    painter.rect_filled(rect, 3.0, p.panel.gamma_multiply(0.9));
    let at = rect.left_center() + vec2(13.0, 1.0);
    sign(painter, at, 5.0, Stroke::new(1.5, p.data));
    painter.galley(rect.min + vec2(23.0, 3.0), text, p.ink);
}

/// How many there are, where they are, and what to do with the one on show. The buttons come
/// before the list, as the keyboard would move to the next button when a place goes.
pub fn bar(ui: &mut Ui, session: &mut Session, screen: &Screen) {
    let places = session.to_check();
    if places.is_empty() || !session.can_check() {
        return;
    }
    let short = is_short(ui);
    let margin = Margin::symmetric(12, if short { 2 } else { 6 });
    let frame = Frame::new().fill(palette(ui).alert).inner_margin(margin);
    Panel::bottom("to check")
        .frame(frame)
        .show_separator_line(false)
        .show(ui, |ui| {
            let words = session.about_to_check();
            if short && !places.contains(&session.frame()) {
                return brief(ui, session, &places, &words);
            }
            say(ui, &words, true);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = if short { 3.0 } else { 5.0 };
                next(ui, session);
                controls(ui, session, screen, &places);
                list(ui, session, &places);
            });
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
        ui.vertical(|ui| say(ui, words, true));
    });
}

/// Every place by its time. They go into a menu if they would not fit.
fn list(ui: &mut Ui, session: &mut Session, places: &[usize]) {
    let ink = palette(ui).on_alert;
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    let at = rect.center() + vec2(0.0, 1.0);
    sign(ui.painter(), at, 6.0, Stroke::new(1.5, ink));
    let name = how_many(places.len());
    if places.len() as f32 * PLACE < ui.available_width() - CONTROLS {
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
    let here = session.frame();
    let has_no_picture = screen.is_ready(here) && screen.is_blank();
    let can_judge = places.contains(&here) && !has_no_picture;
    // Nobody can judge a place before its picture is on show. Two of these go on to the next
    // place, which the same press may not settle as well. A button that is greyed out would
    // lose the keyboard, so they only ignore a press that comes too soon.
    let is_meant = screen.takes_answers(here);
    let hint = "Go to a place to check first.";
    let mut button = |name: &str, does: &str| {
        let button = ui.add_enabled(can_judge, Button::new(name));
        let button = button.on_hover_text(does).on_disabled_hover_text(hint);
        button.clicked() && is_meant
    };
    if button("This is right", "Keep this place, and go to the next one.") {
        session.confirm(&[here]);
        session.check_after(here);
    }
    if button("Move", "Then click the middle of the object.") {
        session.use_tool(Some(Tool::Mark));
    }
    if button("Remove", "Take this place away, and go to the next one.") {
        session.remove_point();
        session.check_after(here);
    }
    let all = ui.button("All are right");
    if all
        .on_hover_text("Keep all of them. Look at each one first.")
        .clicked()
    {
        session.confirm(places);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{FRAMES, followed};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    #[test]
    fn nobody_can_judge_a_place_without_its_picture() {
        let mut session = followed(20..FRAMES);
        assert!(session.check_after(20));
        let (project, at) = (session.project().clone(), session.frame());
        let mut window = Harness::builder()
            .with_size([1366.0, 768.0])
            .build_ui_state(|ui, session| bar(ui, session, &Screen::default()), session);
        for name in ["This is right", "Move", "Remove"] {
            window.get_by_label(name).click();
            window.run();
            let session = window.state();
            assert_eq!((session.project(), session.frame()), (&project, at));
            assert!(session.tool().is_none(), "{name}");
        }
        // Elsewhere there is nothing to judge.
        window.state_mut().show(0);
        window.run();
        for name in ["This is right", "Move", "Remove"] {
            let button = window.get_by_label(name);
            assert!(button.accesskit_node().is_disabled(), "{name}");
        }
        let next = window.get_by_label("Next place to check");
        assert!(!next.accesskit_node().is_disabled());
    }
}
