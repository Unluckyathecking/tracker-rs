//! Colours, sizes and spacing. Text has a contrast of at least 4.5 against what it
//! stands on, and marks at least 3.

use eframe::egui::{
    Color32, Context, CornerRadius, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke,
    Style, TextStyle, Theme, Ui, Vec2, Visuals, style::WidgetVisuals, vec2,
};

/// Colours that egui's own style has no place for.
pub struct Palette {
    pub header: Color32,
    pub header_ink: Color32,
    pub header_weak: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub ink: Color32,
    pub weak: Color32,
    pub line: Color32,
    pub button: Color32,
    pub button_hovered: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    /// Where the user is now: the step, the frame, the end of a line.
    pub now: Color32,
    pub on_now: Color32,
    /// Tracked points and the fitted curve. Blue and orange stay apart for people
    /// with any of the common kinds of colour blindness.
    pub data: Color32,
    pub fit: Color32,
    pub alert: Color32,
    pub on_alert: Color32,
    pub tape: Color32,
}

const LIGHT: Palette = Palette {
    header: Color32::from_rgb(0x0B, 0x3C, 0x44),
    header_ink: Color32::from_rgb(0xEA, 0xF6, 0xF6),
    header_weak: Color32::from_rgb(0xA9, 0xC8, 0xCC),
    panel: Color32::from_rgb(0xEE, 0xF3, 0xF3),
    card: Color32::WHITE,
    ink: Color32::from_rgb(0x17, 0x29, 0x2D),
    weak: Color32::from_rgb(0x46, 0x60, 0x67),
    line: Color32::from_rgb(0xC3, 0xD0, 0xD2),
    button: Color32::WHITE,
    button_hovered: Color32::from_rgb(0xDD, 0xEC, 0xEC),
    accent: Color32::from_rgb(0x00, 0x70, 0x7A),
    on_accent: Color32::WHITE,
    now: Color32::from_rgb(0xF2, 0xA9, 0x3B),
    on_now: Color32::from_rgb(0x2A, 0x1B, 0x00),
    data: Color32::from_rgb(0x00, 0x72, 0xB2),
    fit: Color32::from_rgb(0xD5, 0x5E, 0x00),
    alert: Color32::from_rgb(0xFF, 0xF3, 0xDC),
    on_alert: Color32::from_rgb(0x8A, 0x4B, 0x00),
    tape: Color32::from_rgb(0xF3, 0xEB, 0xD8),
};

const DARK: Palette = Palette {
    header: Color32::from_rgb(0x0A, 0x23, 0x27),
    header_ink: Color32::from_rgb(0xEA, 0xF6, 0xF6),
    header_weak: Color32::from_rgb(0xA9, 0xC8, 0xCC),
    panel: Color32::from_rgb(0x12, 0x19, 0x1B),
    card: Color32::from_rgb(0x1B, 0x25, 0x28),
    ink: Color32::from_rgb(0xE3, 0xEC, 0xED),
    weak: Color32::from_rgb(0x9D, 0xB0, 0xB4),
    line: Color32::from_rgb(0x35, 0x47, 0x4C),
    button: Color32::from_rgb(0x24, 0x32, 0x36),
    button_hovered: Color32::from_rgb(0x2F, 0x42, 0x47),
    accent: Color32::from_rgb(0x3C, 0xC0, 0xC8),
    on_accent: Color32::from_rgb(0x04, 0x28, 0x2B),
    now: Color32::from_rgb(0xF2, 0xA9, 0x3B),
    on_now: Color32::from_rgb(0x2A, 0x1B, 0x00),
    data: Color32::from_rgb(0x56, 0xB4, 0xE9),
    fit: Color32::from_rgb(0xE6, 0x9F, 0x00),
    alert: Color32::from_rgb(0x3A, 0x2C, 0x12),
    on_alert: Color32::from_rgb(0xFF, 0xD8, 0x9B),
    tape: Color32::from_rgb(0x33, 0x35, 0x2F),
};

pub fn palette(ui: &Ui) -> &'static Palette {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

/// Style the whole window, in light and dark.
pub fn apply(ctx: &Context) {
    ctx.set_fonts(fonts());
    ctx.set_visuals_of(Theme::Light, visuals(Visuals::light(), &LIGHT));
    ctx.set_visuals_of(Theme::Dark, visuals(Visuals::dark(), &DARK));
    ctx.all_styles_mut(sizes);
}

/// The text font has no raised minus, as in m s⁻². The fixed-width one has.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let text = fonts.families.entry(FontFamily::Proportional).or_default();
    text.push("Hack".into());
    fonts
}

fn sizes(style: &mut Style) {
    use FontFamily::{Monospace, Proportional};
    style.text_styles = [
        (TextStyle::Small, FontId::new(12.5, Proportional)),
        (TextStyle::Body, FontId::new(14.5, Proportional)),
        (TextStyle::Button, FontId::new(14.5, Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, Monospace)),
        (TextStyle::Heading, FontId::new(18.0, Proportional)),
    ]
    .into();
    let spacing = &mut style.spacing;
    spacing.item_spacing = vec2(8.0, 6.0);
    spacing.button_padding = vec2(10.0, 4.0);
    // Big enough to hit without care.
    spacing.interact_size = vec2(32.0, 28.0);
    spacing.window_margin = Margin::same(20);
    spacing.menu_margin = Margin::same(8);
    spacing.combo_width = 60.0;
}

fn visuals(base: Visuals, p: &Palette) -> Visuals {
    let mut v = base;
    let widget = |fill, edge: Stroke, ink| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: edge,
        corner_radius: CornerRadius::same(5),
        fg_stroke: Stroke::new(1.2, ink),
        expansion: 0.0,
    };
    let edge = Stroke::new(1.0, p.line);
    // The active look is also the look of whatever has the keyboard.
    let focus = Stroke::new(2.0, p.accent);
    v.widgets.noninteractive = widget(p.card, edge, p.ink);
    v.widgets.inactive = widget(p.button, edge, p.ink);
    v.widgets.hovered = widget(p.button_hovered, Stroke::new(1.0, p.accent), p.ink);
    v.widgets.active = widget(p.button_hovered, focus, p.ink);
    v.widgets.open = widget(p.button_hovered, Stroke::new(1.0, p.accent), p.ink);
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0, p.on_accent);
    v.weak_text_color = Some(p.weak);
    v.panel_fill = p.panel;
    v.window_fill = p.card;
    v.window_stroke = edge;
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = p.card;
    v.hyperlink_color = p.accent;
    let shadow = Shadow {
        offset: [0, 4],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(60),
    };
    v.window_shadow = shadow;
    v.popup_shadow = shadow;
    v
}

/// Widgets on the dark header, whatever the theme.
pub fn on_header(ui: &mut Ui) {
    let p = palette(ui);
    let v = ui.visuals_mut();
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke.color = p.header_ink;
    v.widgets.noninteractive.fg_stroke.color = p.header_ink;
    let lit = Color32::from_white_alpha(28);
    for w in [
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.weak_bg_fill = lit;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke.color = p.header_ink;
    }
    v.widgets.active.bg_stroke = Stroke::new(2.0, p.now);
    v.weak_text_color = Some(p.header_weak);
    v.disabled_alpha = 0.55;
}

/// Below this height the bars are thinner, so that the graph has room. A laptop with
/// 768 pixels and larger text is this short.
const SHORT: f32 = 640.0;

/// Lower rows for a short window. Its text is mostly enlarged, so they are still
/// easy to hit.
pub fn tighten(ui: &mut Ui) {
    let spacing = ui.spacing_mut();
    spacing.interact_size.y = 23.0;
    spacing.button_padding.y = 2.0;
    spacing.item_spacing.y = 3.0;
}

pub fn is_short(ui: &Ui) -> bool {
    ui.ctx().content_rect().height() < SHORT
}

/// Whether the window is short, and too narrow for words beside a row of buttons as well.
pub fn is_small(ui: &Ui) -> bool {
    is_short(ui) && ui.ctx().content_rect().width() < 600.0
}

/// The size of a button that matters.
pub const BIG_BUTTON: Vec2 = vec2(0.0, 34.0);
