//! Whether macOS really asks, with a real window. It fails if a new winit or macOS
//! needs another way.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    if std::env::args().any(|arg| arg == mac::CHILD) {
        mac::child();
    }
    mac::parent();
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, msg_send, sel};
    use objc2_app_kit::NSApplication;
    use std::cell::Cell;
    use std::process::{Command, exit};
    use std::thread;
    use std::time::Duration;
    use tracker_quit::ask_first;
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};

    pub const CHILD: &str = "--child";

    /// The program is asked three times and must live on after the first two.
    pub fn parent() {
        let this = std::env::current_exe().unwrap();
        let child = Command::new(this).arg(CHILD).output().unwrap();
        let said = String::from_utf8_lossy(&child.stdout);
        let said: Vec<&str> = said.lines().collect();
        let errors = String::from_utf8_lossy(&child.stderr);
        let expected = ["asked: no", "asked: panic", "asked: yes", "ending"];
        assert_eq!(said, expected, "{}: {errors}", child.status);
        assert!(child.status.success(), "{}: {errors}", child.status);
        println!("macOS asks before it ends the program");
    }

    #[derive(Default)]
    struct App(Option<Window>);

    impl ApplicationHandler for App {
        fn resumed(&mut self, events: &ActiveEventLoop) {
            let window = events.create_window(Window::default_attributes());
            self.0 = Some(window.unwrap());
        }

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}

        fn exiting(&mut self, _: &ActiveEventLoop) {
            println!("ending");
        }
    }

    pub fn child() -> ! {
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(30));
            eprintln!("still running");
            exit(3);
        });
        assert!(ask_first(|| true).is_err(), "nobody can ask yet");
        let events = EventLoop::new().unwrap();
        ask_first(|| unreachable!("this one is replaced")).unwrap();
        let asked = Cell::new(0);
        ask_first(move || {
            asked.set(asked.get() + 1);
            match asked.get() {
                1 => println!("asked: no"),
                2 => {
                    println!("asked: panic");
                    panic!("on purpose");
                }
                _ => println!("asked: yes"),
            }
            asked.get() > 1
        })
        .unwrap();

        let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
        for seconds in [1.0_f64, 2.0, 3.0] {
            let nobody = None::<&AnyObject>;
            // SAFETY: The app has a method `terminate:` that takes an object or none.
            let () = unsafe {
                msg_send![&*app, performSelector: sel!(terminate:), withObject: nobody, afterDelay: seconds]
            };
        }
        events.run_app(&mut App::default()).unwrap();
        eprintln!("the event loop came back");
        exit(4);
    }
}
