//! Makes the window fit the screen it opens on.

use eframe::egui::{Context, Vec2, ViewportCommand, vec2};

/// The size that the window opens with.
pub const OPENING_SIZE: Vec2 = vec2(1200.0, 720.0);

/// Room for the title bar and the taskbar, and for how far from the corner Windows may
/// put a new window.
const AROUND: Vec2 = vec2(240.0, 280.0);

/// Fill the screen if part of the window could be off its edge. Returns whether the size
/// of the screen is known yet.
pub fn fit(ctx: &Context) -> bool {
    let Some(screen) = ctx.input(|i| i.viewport().monitor_size) else {
        return false;
    };
    // macOS keeps new windows on the screen by itself.
    if !cfg!(target_os = "macos") && is_tight(screen) {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
    }
    true
}

fn is_tight(screen: Vec2) -> bool {
    let needed = OPENING_SIZE + AROUND;
    screen.x < needed.x || screen.y < needed.y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_screens_are_filled_and_large_ones_are_not() {
        // The last two are 1920 by 1080 pixels at 125 % and at 100 %.
        for (width, height, tight) in [
            (1024.0, 768.0, true),
            (1366.0, 768.0, true),
            (1536.0, 864.0, true),
            (1920.0, 1080.0, false),
        ] {
            assert_eq!(is_tight(vec2(width, height)), tight, "{width} by {height}");
        }
    }

    #[test]
    fn it_waits_until_the_size_of_the_screen_is_known() {
        let asks = |size| {
            let ctx = Context::default();
            let mut input = eframe::egui::RawInput::default();
            let id = input.viewport_id;
            input.viewports.entry(id).or_default().monitor_size = size;
            let mut known = false;
            let mut out = ctx.run_ui(input, |ui| known = fit(ui.ctx()));
            // Nothing draws here, and egui wants that said.
            out.textures_delta.clear();
            let commands = out.viewport_output[&id].commands.clone();
            (known, commands.contains(&ViewportCommand::Maximized(true)))
        };
        assert_eq!(asks(None), (false, false));
        let fills = !cfg!(target_os = "macos");
        assert_eq!(asks(Some(vec2(1366.0, 768.0))), (true, fills));
        assert_eq!(asks(Some(vec2(1920.0, 1080.0))), (true, false));
    }
}
