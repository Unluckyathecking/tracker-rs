//! The names of the objects above the graph, and what can be done with each.

use super::looks;
use super::signs::Sign;
use super::theme::palette;
use super::to_check;
use super::widgets::sign_button;
use crate::model::{LOOKS, Listed, Session};
use eframe::egui::{
    Button, Id, Popup, PopupCloseBehavior, Response, RichText, Role, ScrollArea, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, vec2,
};

const ADD: &str = "Add another object";

/// Letters of a name that are shown in a place that is not all its own.
const SHORT: usize = 24;

/// Something chosen for an object, done once all of them have been drawn.
enum Act {
    Choose,
    Look(usize),
    Hide(bool),
    Restart,
    Remove,
}

/// Whether the first line of the graph has no room for a button with words on it.
pub fn is_narrow(ui: &Ui) -> bool {
    ui.available_width() < 480.0
}

/// As much of a name as fits in a sentence or on a button.
pub fn short_name(name: &str) -> String {
    if name.chars().count() <= SHORT {
        return name.into();
    }
    let start: String = name.chars().take(SHORT - 1).collect();
    format!("{}…", start.trim_end())
}

/// Beside the first graph, while there is only one object.
pub fn add_to_one(ui: &mut Ui, session: &mut Session, in_words: bool) {
    if !session.has_several() {
        add(ui, session, in_words);
    }
}

fn add(ui: &mut Ui, session: &mut Session, in_words: bool) {
    let hint = if session.is_settled() {
        "Add another object, to follow both and compare them or study how they collide."
    } else {
        "Wait until tracking has finished, or stop it first."
    };
    let can = session.can_add_object();
    let button = if in_words {
        let button = ui.add_enabled(can, Button::new(ADD));
        button.on_hover_text(hint).on_disabled_hover_text(hint)
    } else {
        sign_button(ui, can, Sign::Plus, ADD, hint)
    };
    if button.clicked() {
        session.add_object();
    }
}

/// The objects, from the second one on.
pub fn row(ui: &mut Ui, session: &mut Session) {
    if !session.has_several() {
        return;
    }
    let objects = session.objects().to_vec();
    let chosen = session.chosen_object().place;
    let mut done = None;
    ScrollArea::horizontal().id_salt("objects").show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for object in &objects {
                ui.push_id(object.number, |ui| {
                    if let Some(act) = one(ui, session, object, object.place == chosen) {
                        done = Some((object.place, act));
                    }
                });
            }
            add(ui, session, false);
        });
    });
    if let Some((place, act)) = done {
        match act {
            Act::Choose => session.choose_object(place),
            Act::Look(look) => session.set_look(place, look),
            Act::Hide(hidden) => session.hide_object(place, hidden),
            Act::Restart => session.restart_object(place),
            Act::Remove => session.remove_object(place),
        }
    }
}

/// The name of an object, and its menu, which a click with the other button opens too.
fn one(ui: &mut Ui, session: &mut Session, object: &Listed, chosen: bool) -> Option<Act> {
    let settled = session.is_settled();
    let name = name(ui, object, chosen, settled);
    let menu = ui.add_enabled(settled, Button::new("…"));
    let said = format!("Change {}", object.name);
    menu.widget_info(|| WidgetInfo::labeled(Role::Button, settled, &said));
    let mut act = name.clicked().then_some(Act::Choose);
    for popup in [Popup::menu(&menu), Popup::context_menu(&name)] {
        let popup = popup.close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let shown = popup.show(|ui| change(ui, session, object));
        act = shown.and_then(|shown| shown.inner).or(act);
    }
    menu.on_hover_text("Name, colour and more");
    act
}

/// The chosen one has a line under it, as its background shows its colour best.
fn name(ui: &mut Ui, object: &Listed, chosen: bool, settled: bool) -> Response {
    let p = palette(ui);
    let has_doubts = object.to_check > 0;
    // Room for the shape in front, and for the sign behind.
    let behind = if has_doubts { "    " } else { "" };
    let text = RichText::new(format!("     {}{behind}", short_name(&object.name)));
    let mut button = Button::new(if object.is_hidden {
        text.color(p.weak).strikethrough()
    } else {
        text
    });
    if chosen {
        button = button.fill(p.button_hovered);
    }
    let response = ui.add_enabled(settled, button);
    let mut said = object.name.clone();
    if object.is_hidden {
        said += ", hidden";
    }
    if has_doubts {
        said += &format!(", {} to check", object.to_check);
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, settled, chosen, &said));
    let (rect, colour) = (response.rect, looks::colour(ui, object.look));
    let at = rect.left_center() + vec2(15.0, 0.0);
    looks::paint(ui.painter(), object.look, at, 5.0, colour);
    if has_doubts {
        let at = rect.right_center() + vec2(-14.0, 1.0);
        to_check::sign(ui.painter(), at, 6.0, Stroke::new(1.5, colour));
    }
    if chosen {
        let line = rect.x_range().shrink(4.0);
        let under = Stroke::new(3.0, colour);
        ui.painter().hline(line, rect.bottom() - 2.5, under);
    }
    let is_whole = short_name(&object.name) == object.name && !has_doubts;
    match is_whole {
        true => response,
        false => response.on_hover_text(said),
    }
}

/// The menu of an object.
fn change(ui: &mut Ui, session: &mut Session, object: &Listed) -> Option<Act> {
    ui.set_max_width(230.0);
    ui.scope(|ui| {
        // Menus take the frame away, but then nobody can tell that this is a box.
        let frame = Stroke::new(1.0, palette(ui).weak);
        ui.visuals_mut().widgets.inactive.bg_stroke = frame;
        ui.visuals_mut().widgets.hovered.bg_stroke = frame;
        rename(ui, session, object);
    });
    let mut act = colours(ui, object).map(Act::Look);
    let (words, hint) = if object.is_hidden {
        ("Show it again", "On the graph and on the video.")
    } else {
        (
            "Hide it",
            "Leave it out of the graph and the video. The table still has it.",
        )
    };
    let can = object.is_hidden || session.can_hide(object.place);
    let hide = ui.add_enabled(can, Button::new(words)).on_hover_text(hint);
    let hide = hide.on_disabled_hover_text("There is no other object to show.");
    if hide.clicked() {
        act = Some(Act::Hide(!object.is_hidden));
    }
    let restart = ui.add_enabled(object.has_marks, Button::new("Start this object again"));
    let hint = "Take away all its points and click it again.";
    if restart.on_hover_text(hint).clicked() {
        act = Some(Act::Restart);
    }
    let remove = ui.button("Remove object");
    if remove.on_hover_text("With all its points.").clicked() {
        act = Some(Act::Remove);
    }
    if act.as_ref().is_some_and(|act| !matches!(act, Act::Look(_))) {
        ui.close();
    }
    act
}

/// What is typed counts from letter to letter, unless it cannot be a name.
fn rename(ui: &mut Ui, session: &mut Session, object: &Listed) {
    let field = Id::unique(("name of object", object.number));
    let typing = ui.memory(|m| m.has_focus(field));
    let typed = ui.data(|d| d.get_temp::<String>(field));
    let mut text = typed
        .filter(|_| typing)
        .unwrap_or_else(|| object.name.clone());
    let label = ui.label("Name");
    let edit = TextEdit::singleline(&mut text).id(field).char_limit(255);
    let edit = ui.add(edit.desired_width(200.0)).labelled_by(label.id);
    if edit.gained_focus() {
        session.settle();
    }
    if edit.changed() {
        session.name_object(object.place, &text);
    }
    if edit.has_focus() {
        if let Err(why) = session.check_name(object.place, &text) {
            ui.label(RichText::new(why).small().color(palette(ui).on_alert));
        }
        ui.data_mut(|d| d.insert_temp(field, text));
    }
    if edit.lost_focus() {
        session.settle();
    }
}

fn colours(ui: &mut Ui, object: &Listed) -> Option<usize> {
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for look in 0..LOOKS {
            let size = Vec2::splat(28.0);
            let button = ui.add(Button::new("").min_size(size));
            let now = look == object.look;
            let said = looks::NAMES[look];
            button.widget_info(|| WidgetInfo::selected(Role::Button, true, now, said));
            let colour = looks::colour(ui, look);
            looks::paint(ui.painter(), look, button.rect.center(), 6.0, colour);
            if now {
                let ring = Stroke::new(2.0, palette(ui).ink);
                let around = button.rect;
                ui.painter()
                    .rect_stroke(around, 5.0, ring, StrokeKind::Inside);
            }
            if button.on_hover_text(said).clicked() {
                chosen = Some(look);
            }
        }
    });
    chosen
}
