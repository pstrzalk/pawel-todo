//! AppKit glue: accessory app (no Dock icon), floating panel that follows the
//! current Space / full-screen app, show/hide like Spotlight.

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSWindowCollectionBehavior,
};

/// Our board window(s) — skips the menu-bar status item window, which also
/// lives in `NSApp.windows`.
fn board_windows() -> Vec<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    let Some(app) = app() else { return vec![] };
    app.windows().iter().filter(|w| w.canBecomeMainWindow()).collect()
}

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
    for w in board_windows() {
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
    for w in board_windows() {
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

thread_local! {
    /// Frame to restore when leaving "fill screen".
    static RESTORE_FRAME: std::cell::Cell<Option<objc2_foundation::NSRect>> =
        const { std::cell::Cell::new(None) };
}

/// Fill the visible area of the current screen (like Window → Fill, fn⌃F),
/// or restore the previous frame.
pub fn set_filled(fill: bool) {
    for w in board_windows() {
        if fill {
            let Some(screen) = w.screen() else { continue };
            let target = screen.visibleFrame();
            let cur = w.frame();
            if cur != target {
                RESTORE_FRAME.with(|r| r.set(Some(cur)));
            }
            w.setFrame_display_animate(target, true, false);
        } else if let Some(prev) = RESTORE_FRAME.with(|r| r.take()) {
            w.setFrame_display_animate(prev, true, false);
        } else if let Some(screen) = w.screen() {
            // Nothing to restore (started filled): use a centered 70% frame.
            let s = screen.visibleFrame();
            let size = objc2_foundation::NSSize::new(s.size.width * 0.7, s.size.height * 0.75);
            let origin = objc2_foundation::NSPoint::new(
                s.origin.x + (s.size.width - size.width) / 2.0,
                s.origin.y + (s.size.height - size.height) / 2.0,
            );
            w.setFrame_display_animate(objc2_foundation::NSRect::new(origin, size), true, false);
        }
    }
}
