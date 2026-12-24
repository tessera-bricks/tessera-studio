//! macOS: « Quit » (Cmd+Q) of the application menu ends the process without telling the application,
//! so unsaved changes would be lost. It is made to close the window instead, which asks first.
//! « Quit » from the Dock icon and a log out are not covered.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{declare_class, msg_send_id, mutability, sel, ClassType, DeclaredClass};
use objc2_app_kit::NSApplication;
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSProcessInfo, NSString};
use std::sync::atomic::{AtomicBool, Ordering};

static ABOUT: AtomicBool = AtomicBool::new(false);

declare_class!(
    /// The target of « About » in the application menu: it only notes the request, the window shows the studio's own page.
    struct AboutTarget;

    unsafe impl ClassType for AboutTarget {
        type Super = NSObject;
        type Mutability = mutability::InteriorMutable;
        const NAME: &'static str = "TesseraAboutTarget";
    }

    impl DeclaredClass for AboutTarget {}

    unsafe impl NSObjectProtocol for AboutTarget {}

    unsafe impl AboutTarget {
        #[method(showAbout:)]
        fn show_about(&self, _sender: Option<&AnyObject>) {
            ABOUT.store(true, Ordering::Relaxed);
        }
    }
);

/// True once when « About » of the application menu was chosen.
pub fn take_about_request() -> bool {
    ABOUT.swap(false, Ordering::Relaxed)
}

/// The name the menu bar shows for the application (a program run outside a bundle is known by its file name).
pub fn set_app_name(name: &str) {
    unsafe { NSProcessInfo::processInfo().setProcessName(&NSString::from_str(name)) };
}

pub fn ask_before_quitting() {
    own_about_item();
    let Some(mtm) = MainThreadMarker::new() else { return };
    // winit's default menu: the first entry is the application menu
    let Some(menu) = (unsafe { NSApplication::sharedApplication(mtm).mainMenu() }) else { return };
    let Some(application) = (unsafe { menu.itemAtIndex(0).and_then(|item| item.submenu()) }) else { return };
    for index in 0..unsafe { application.numberOfItems() } {
        if let Some(item) = unsafe { application.itemAtIndex(index) } {
            if unsafe { item.keyEquivalent() }.to_string() == "q" {
                unsafe { item.setAction(Some(sel!(performClose:))) };
            }
        }
    }
}

/// « About » of the application menu opens the studio's About window instead of the system's plain panel.
fn own_about_item() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(menu) = (unsafe { NSApplication::sharedApplication(mtm).mainMenu() }) else { return };
    let Some(application) = (unsafe { menu.itemAtIndex(0).and_then(|item| item.submenu()) }) else { return };
    let Some(item) = (unsafe { application.itemAtIndex(0) }) else { return };
    // a target is not owned by the menu: kept for the life of the process
    let target: Retained<AboutTarget> = unsafe { msg_send_id![AboutTarget::alloc(), init] };
    unsafe {
        item.setTarget(Some(&target));
        item.setAction(Some(sel!(showAbout:)));
    }
    std::mem::forget(target);
}
