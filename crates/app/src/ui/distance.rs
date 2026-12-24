//! Asks whether the known length was as far from the camera as the motion.

use crate::model::{Distance, FARTHEST, Session};
use eframe::egui::{
    Button, DragValue, PopupCloseBehavior, RichText, Ui,
    containers::menu::{MenuButton, MenuConfig},
};

const QUESTION: &str = "Was this as far from the camera as the motion? Nearer things look larger, so if it was not, every length comes out wrong.";

/// Nobody has to answer. Returns whether that is done with a "Yes".
pub fn ask(ui: &mut Ui, session: &mut Session) -> Result<bool, String> {
    let face = match session.distance() {
        Distance::Unknown => "Same distance away?",
        Distance::Same => "Same distance away",
        Distance::Other { .. } => "Other distance away",
    };
    let button = Button::new(RichText::new(face).small());
    // A "No" is followed by the distances.
    let stay = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let (_, menu) = MenuButton::from_button(button)
        .config(stay)
        .ui(ui, |ui| answers(ui, session));
    menu.map_or(Ok(false), |menu| menu.inner)
}

fn answers(ui: &mut Ui, session: &mut Session) -> Result<bool, String> {
    ui.set_max_width(260.0);
    // Outside the menu's own layout, which stretches the lines.
    ui.vertical(|ui| ui.label(QUESTION));
    let now = session.distance();
    let is_other = matches!(now, Distance::Other { .. });
    let (yes, no) = ui
        .horizontal(|ui| {
            let yes = ui.selectable_label(now == Distance::Same, "Yes");
            (yes.clicked(), ui.selectable_label(is_other, "No").clicked())
        })
        .inner;
    if yes {
        session.set_distance(Distance::Same)?;
        session.settle();
        ui.close();
    } else if no && !is_other {
        let (line, motion) = (0.0, 0.0);
        session.set_distance(Distance::Other { line, motion })?;
        session.settle();
    }
    if let Distance::Other { line, motion } = now {
        let line = metres(ui, session, "Camera to the line", line);
        let motion = metres(ui, session, "Camera to the motion", motion);
        let typed = Distance::Other { line, motion };
        if typed != now && !yes {
            session.set_distance(typed)?;
        }
        if let Some(doubt) = typed.doubt() {
            ui.vertical(|ui| ui.label(RichText::new(doubt).small()));
        }
    }
    Ok(yes)
}

/// A distance in metres to type or drag, where 0 is one that is not known.
fn metres(ui: &mut Ui, session: &mut Session, name: &str, far: f64) -> f64 {
    let mut now = far;
    ui.horizontal(|ui| {
        ui.label(name);
        let field = DragValue::new(&mut now)
            .range(0.0..=FARTHEST)
            .speed(0.02)
            .suffix(" m")
            .custom_formatter(|far, _| match far {
                0.0 => "?".into(),
                far => far.to_string(),
            });
        let field = ui.add(field).accessible_name(format!("{name}, in metres"));
        if field.drag_stopped() || field.lost_focus() {
            session.settle();
        }
    });
    // Nobody measures it to less than a centimetre.
    (100.0 * now).round() / 100.0
}
