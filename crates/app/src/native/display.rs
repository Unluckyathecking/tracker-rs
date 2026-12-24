//! Showing the window on Linux, which has two ways to do it: X11 and Wayland.

use crate::NAME;
use eframe::{Error, EventLoopBuilderHook};

/// Ask for X11, which desktops with Wayland offer too, through XWayland. The window
/// would choose Wayland if it is there, but only X11's graphics are built in.
#[cfg(target_os = "linux")]
pub fn ask_for_x11() -> Option<EventLoopBuilderHook> {
    use winit::platform::x11::EventLoopBuilderExtX11;
    Some(Box::new(|builder| {
        builder.with_x11();
    }))
}

/// Other systems have one way.
#[cfg(not(target_os = "linux"))]
pub fn ask_for_x11() -> Option<EventLoopBuilderHook> {
    None
}

/// What to tell the user after an error. `was_open` is whether there was a window.
pub fn what_went_wrong(was_open: bool, why: &Error) -> String {
    let what = match why {
        _ if was_open => format!("{NAME} had to stop."),
        Error::WinitEventLoop(_) if cfg!(target_os = "linux") => format!(
            "{NAME} cannot open its window, because it cannot reach X11, the part of Linux \
             that shows it.\n\nIf your desktop uses Wayland, install XWayland, log out and \
             in again, then open {NAME} again."
        ),
        _ => format!("{NAME} could not open its window on this computer."),
    };
    format!("{what}\n\nDetails: {why}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_was_open_had_to_stop() {
        let why = Error::AppCreation("no reason".into());
        let after = what_went_wrong(true, &why);
        let before = what_went_wrong(false, &why);
        assert!(after.contains("had to stop") && after.ends_with("no reason"));
        assert!(before.contains("could not open") && before.ends_with("no reason"));
    }
}
