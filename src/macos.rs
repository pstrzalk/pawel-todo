//! AppKit glue: accessory app (no Dock icon), floating panel that follows the
//! current Space / full-screen app, show/hide like Spotlight.

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSWindowCollectionBehavior,
};

fn app() -> Option<objc2::rc::Retained<NSApplication>> {
    let mtm = MainThreadMarker::new()?;
    Some(NSApplication::sharedApplication(mtm))
}

/// No Dock icon, no app menu — lives in the menu bar only.
pub fn set_accessory() {
    if let Some(app) = app() {
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    }
}

/// Make our windows float above other apps, appear on every Space and
/// over full-screen apps.
pub fn configure_windows() {
    let Some(app) = app() else { return };
    for w in app.windows().iter() {
        w.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Transient,
        );
        // NSFloatingWindowLevel
        w.setLevel(3);
        w.setHidesOnDeactivate(false);
    }
}

#[allow(deprecated)]
pub fn show() {
    let Some(app) = app() else { return };
    app.unhide(None);
    app.activateIgnoringOtherApps(true);
    for w in app.windows().iter() {
        w.makeKeyAndOrderFront(None);
    }
}

/// Hides the app; macOS gives focus back to the previously active app.
pub fn hide() {
    if let Some(app) = app() {
        app.hide(None);
    }
}

pub fn is_active() -> bool {
    app().map(|a| a.isActive() && !a.isHidden()).unwrap_or(false)
}
