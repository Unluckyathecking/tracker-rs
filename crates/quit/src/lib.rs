//! Lets the program answer when macOS wants to end it, so that no work is lost.
//!
//! Cmd Q, Quit in the menu or the Dock, and logging out do not close the window. They
//! ask the app's delegate, and end the program at once if it has no answer. winit's
//! has none. Its documentation says that a program may set a delegate of its own, but
//! its source (0.30, `ApplicationDelegate::get`) panics on any other than its own. So
//! the missing method is added to the class of the one it has set.

#![cfg(target_os = "macos")]

use objc2::encode::{Encode, Encoding};
use objc2::ffi::class_addMethod;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply as Reply};
use std::cell::RefCell;
use std::panic::catch_unwind;
use std::rc::Rc;

type MayQuit = Rc<dyn Fn() -> bool>;

thread_local! {
    /// Of the main thread, where AppKit asks. Set once the method is in place.
    static MAY_QUIT: RefCell<Option<MayQuit>> = const { RefCell::new(None) };
}

/// From now on macOS ends the program only if `may_quit` says so. If not, the window
/// comes to the front, where the program can say why. Call this on the main thread
/// once there is an event loop. Calling it again replaces `may_quit`.
///
/// # Errors
///
/// Says why macOS will not ask. Everything else works as before.
pub fn ask_first(may_quit: impl Fn() -> bool + 'static) -> Result<(), &'static str> {
    let main = MainThreadMarker::new().ok_or("this is not the main thread")?;
    let app = NSApplication::sharedApplication(main);
    let delegate = app.delegate().ok_or("the app has no delegate")?;
    let object: &AnyObject = (*delegate).as_ref();
    let class = object.class();
    let is_in_place = MAY_QUIT.with_borrow(Option::is_some);
    if !(is_in_place && class.responds_to(sel!(applicationShouldTerminate:))) {
        add_answer(class)?;
    }
    MAY_QUIT.set(Some(Rc::new(may_quit)));
    // AppKit may look at what its delegate can answer only when it is set.
    app.setDelegate(Some(&delegate));
    Ok(())
}

type Answer = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> Reply;

fn add_answer(class: &'static AnyClass) -> Result<(), &'static str> {
    // `Q` for the reply, then the object, the selector and the sender.
    const { assert!(matches!(Reply::ENCODING, Encoding::ULongLong)) };
    let types = c"Q@:@";
    let answer: Answer = should_terminate;
    // SAFETY: Both are pointers to functions. The runtime calls this one only as the
    // method below, whose arguments and reply are those of `Answer`.
    let answer: Imp = unsafe { std::mem::transmute::<Answer, Imp>(answer) };
    // SAFETY: The class is registered and is never freed, methods may be added to it at
    // any time, the types describe `answer`, and the runtime copies them.
    let added = unsafe {
        class_addMethod(
            std::ptr::from_ref(class).cast_mut(),
            sel!(applicationShouldTerminate:),
            answer,
            types.as_ptr(),
        )
    };
    if added.as_bool() {
        Ok(())
    } else {
        Err("the app's delegate has an answer of its own")
    }
}

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _sender: *mut AnyObject) -> Reply {
    // A panic must not reach AppKit. Going on loses no work.
    match catch_unwind(answer) {
        Ok(true) => Reply::TerminateNow,
        Ok(false) | Err(_) => Reply::TerminateCancel,
    }
}

fn answer() -> bool {
    // Taken out first, so that it may call `ask_first` itself.
    let may_quit = MAY_QUIT.with_borrow(Clone::clone);
    let quits = may_quit.is_none_or(|may_quit| may_quit());
    if !quits {
        show_window();
    }
    quits
}

/// Somebody logging out may be looking at another program, or have put this one away.
fn show_window() {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(main);
    app.unhide(None);
    for window in app.windows().to_vec() {
        if window.isMiniaturized() {
            window.deminiaturize(None);
        } else if window.isVisible() && window.canBecomeMainWindow() {
            window.makeKeyAndOrderFront(None);
        }
    }
    // `activate` only asks, and other programs may refuse.
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
}
