//! Opens the window.

// Without this Windows opens a console beside the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{IconData, ViewportBuilder};
use std::path::PathBuf;
use tracker_app::{NAME, native::Shell};

/// macOS takes the icon of the app's own bundle, if none is given here.
fn icon() -> IconData {
    if cfg!(target_os = "macos") {
        return IconData::default();
    }
    // Without its icon the program is as useful as with it.
    eframe::icon_data::from_png_bytes(include_bytes!("icon.png")).unwrap_or_default()
}

/// The menu that comes with a window on macOS ends the program at once on Cmd Q,
/// without asking about unsaved work. Without it the key comes to the window.
#[cfg(target_os = "macos")]
fn without_menu(options: &mut eframe::NativeOptions) {
    use winit::platform::macos::EventLoopBuilderExtMacOS;
    options.event_loop_builder = Some(Box::new(|builder| {
        builder.with_default_menu(false);
    }));
}

fn main() -> eframe::Result {
    #[cfg_attr(not(target_os = "macos"), expect(unused_mut))]
    let mut options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon())
            .with_inner_size([1200.0, 720.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    without_menu(&mut options);
    let file = std::env::args_os().nth(1).map(PathBuf::from);
    eframe::run_native(
        NAME,
        options,
        Box::new(|cc| Ok(Box::new(Shell::new(&cc.egui_ctx, file)))),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_can_be_read() {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!("icon.png")).unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
    }
}
