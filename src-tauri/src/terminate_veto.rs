use super::*;

/// Menu id of the custom macOS app-menu Quit item that replaces the predefined one. Deliberately
/// NOT `"quit"`: Tauri 2 delivers every menu event app-wide to every `on_menu_event` handler, and
/// the tray handler's `"quit"` arm would fire a second time for the same click.
#[cfg(target_os = "macos")]
pub(crate) const APP_MENU_QUIT_ID: &str = "app_menu_quit";

/// macOS Cmd+Q: swap the default app menu's predefined Quit for a custom item that runs
/// `quit_native::quit_from_app` (todo 2026-10-05 cmd-q-and-red-x-quit-bypass-the-pending-operations-confirm).
///
/// Why a menu item and not an `ExitRequested` interceptor. `main()` never calls `.menu(...)`, so
/// macOS gets Tauri's `Menu::default`, whose app submenu ends in `PredefinedMenuItem::quit` -- the
/// item that carries Cmd+Q. muda maps it to the AppKit selector `terminate:`. tao 0.35.3's app
/// delegate implements NO `applicationShouldTerminate:` (only `applicationWillTerminate:`, which
/// goes straight to `Event::LoopDestroyed` -> `RunEvent::Exit`), so Cmd+Q never emits
/// `RunEvent::ExitRequested` and there is nothing to intercept; it bypassed the quit prompt and
/// `shutdown_child()` killed a running download with no confirm. A custom item with the same
/// label and `CmdOrCtrl+Q` accelerator turns the gesture into an ordinary menu event instead.
///
/// Dock-menu Quit also sends `terminate:`; `macos_terminate_veto` covers it (todo 2026-10-08
/// dock-quit-and-logout-bypass-...), and lets a logout/shutdown through unasked.
///
/// Every failure (no menu, first item not a submenu, no Quit item, remove/insert error) logs a
/// WARN and leaves the default menu untouched: the fallback is the old unrouted Cmd+Q, never a
/// broken menu and never a panic inside `.setup()`.
#[cfg(target_os = "macos")]
pub(crate) fn route_app_menu_quit(app: &AppHandle) {
    use tauri::menu::{MenuItem, MenuItemKind};

    let Some(menu) = app.menu() else {
        shell_log("WARN: app menu: no app-wide menu -- Cmd+Q stays unrouted");
        return;
    };
    let items = match menu.items() {
        Ok(items) => items,
        Err(e) => {
            shell_log_detail(
                "WARN: app menu: could not list the menu -- Cmd+Q stays unrouted",
                &e,
            );
            return;
        }
    };
    let Some(app_submenu) = items.first().and_then(|item| item.as_submenu()) else {
        shell_log("WARN: app menu: first item is not the app submenu -- Cmd+Q stays unrouted");
        return;
    };
    let sub_items = match app_submenu.items() {
        Ok(items) => items,
        Err(e) => {
            shell_log_detail(
                "WARN: app menu: could not list the app submenu -- Cmd+Q stays unrouted",
                &e,
            );
            return;
        }
    };
    let found = sub_items
        .iter()
        .enumerate()
        .find_map(|(index, item)| match item {
            MenuItemKind::Predefined(predefined) => match predefined.text() {
                Ok(label) if label.starts_with("Quit") => Some((index, label)),
                _ => None,
            },
            _ => None,
        });
    let Some((index, label)) = found else {
        shell_log("WARN: app menu: no predefined Quit item found -- Cmd+Q stays unrouted");
        return;
    };
    let custom = match MenuItem::with_id(app, APP_MENU_QUIT_ID, &label, true, Some("CmdOrCtrl+Q")) {
        Ok(item) => item,
        Err(e) => {
            shell_log_detail(
                "WARN: app menu: could not build the custom Quit item -- Cmd+Q stays unrouted",
                &e,
            );
            return;
        }
    };
    // Build the replacement BEFORE removing the original, so a failure above can never leave the
    // menu without a Quit. If the insert fails after the remove, put the predefined item back.
    let removed = match app_submenu.remove_at(index) {
        Ok(removed) => removed,
        Err(e) => {
            shell_log_detail(
                "WARN: app menu: could not remove the predefined Quit -- Cmd+Q stays unrouted",
                &e,
            );
            return;
        }
    };
    if let Err(e) = app_submenu.insert(&custom, index) {
        shell_log_detail(
            "WARN: app menu: could not insert the custom Quit -- restoring the predefined item",
            &e,
        );
        if let Some(original) = removed {
            let _ = app_submenu.insert(&original, index);
        }
        return;
    }
    app.on_menu_event(|app_handle, event| {
        if event.id().as_ref() == APP_MENU_QUIT_ID {
            crate::quit_native::quit_from_app(app_handle, "Cmd+Q");
        }
    });
    shell_log(&format!(
        "app menu: Quit (Cmd+Q) runs the Rust quit (id={APP_MENU_QUIT_ID})"
    ));
}

/// What `applicationShouldTerminate:` should answer for a `terminate:` that did not come from
/// the app menu. `NSTerminateNow` lets AppKit proceed to `applicationWillTerminate:` (the
/// pre-existing unrouted exit); `NSTerminateCancel` swallows the request so the Rust quit
/// (`quit_native::quit_from_app`) can ask first and exit itself.
///
/// Two reasons to let it through unasked. A system power-off (logout, restart, shutdown) must
/// never be blocked behind a modal: macOS would show "application canceled logout". And once the
/// shell is already exiting (`exiting`), a second veto would turn the confirmed quit into a no-op.
#[cfg(target_os = "macos")]
#[derive(Debug, PartialEq, Eq)]
enum TerminateReply {
    Now,
    Cancel,
}

#[cfg(target_os = "macos")]
fn terminate_reply(power_off: bool, exiting: bool) -> TerminateReply {
    if power_off || exiting {
        TerminateReply::Now
    } else {
        TerminateReply::Cancel
    }
}

#[cfg(target_os = "macos")]
pub(crate) mod macos_terminate_veto {
    use super::{shell_log, terminate_reply, TerminateReply};
    use crate::quit_native::quit_from_app;
    use objc2::ffi::class_addMethod;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{class, msg_send, sel, MainThreadMarker};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSString};
    use std::ffi::c_char;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;
    use tauri::AppHandle;

    static APP: OnceLock<AppHandle> = OnceLock::new();
    /// Set by the `NSWorkspaceWillPowerOffNotification` observer, which macOS posts before it asks
    /// applications to quit for a logout, restart or shutdown.
    static POWER_OFF: AtomicBool = AtomicBool::new(false);
    /// Set once the shell has begun its own exit (`RunEvent::ExitRequested { code: Some(_) }`).
    static EXITING: AtomicBool = AtomicBool::new(false);

    pub fn mark_exiting() {
        EXITING.store(true, Ordering::SeqCst);
    }

    const NS_TERMINATE_NOW: usize = 1;
    const NS_TERMINATE_CANCEL: usize = 0;

    extern "C-unwind" fn should_terminate(
        _this: &AnyObject,
        _cmd: Sel,
        _sender: *mut AnyObject,
    ) -> usize {
        let reply = terminate_reply(
            POWER_OFF.load(Ordering::SeqCst),
            EXITING.load(Ordering::SeqCst),
        );
        match (reply, APP.get()) {
            (TerminateReply::Cancel, Some(app)) => {
                quit_from_app(app, "Dock Quit");
                NS_TERMINATE_CANCEL
            }
            // No handle to route with: never cancel what cannot be re-issued.
            _ => NS_TERMINATE_NOW,
        }
    }

    /// Add `applicationShouldTerminate:` to the class of tao's app delegate (tao 0.35.3 implements
    /// only `applicationWillTerminate:`) and watch for a system power-off. Every failure logs a
    /// WARN and leaves Dock Quit on the old unrouted exit; never a panic inside `.setup()`.
    pub fn install(app: &AppHandle) {
        let _ = APP.set(app.clone());
        let Some(mtm) = MainThreadMarker::new() else {
            shell_log("WARN: terminate veto: not on the main thread -- Dock Quit stays unrouted");
            return;
        };
        let Some(delegate) = NSApplication::sharedApplication(mtm).delegate() else {
            shell_log("WARN: terminate veto: no app delegate yet -- Dock Quit stays unrouted");
            return;
        };
        let delegate_obj: &AnyObject = unsafe { &*(&*delegate as *const _ as *const AnyObject) };
        let class: &AnyClass = delegate_obj.class();
        // SAFETY: `should_terminate` matches `-(NSApplicationTerminateReply)applicationShouldTerminate:(id)`
        // (encoding `Q@:@`); the class is registered and the selector is not yet implemented on it.
        let added = unsafe {
            class_addMethod(
                class as *const AnyClass as *mut AnyClass,
                sel!(applicationShouldTerminate:),
                std::mem::transmute::<
                    extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize,
                    Imp,
                >(should_terminate),
                c"Q@:@".as_ptr() as *const c_char,
            )
        };
        if !added.as_bool() {
            shell_log(&format!(
                "WARN: terminate veto: class_addMethod refused on {} -- Dock Quit stays unrouted",
                class.name().to_string_lossy()
            ));
            return;
        }
        // Power-off observer. The token must outlive the process, so it is leaked on purpose.
        let workspace: Retained<AnyObject> =
            unsafe { msg_send![class!(NSWorkspace), sharedWorkspace] };
        let center: Retained<NSNotificationCenter> =
            unsafe { msg_send![&*workspace, notificationCenter] };
        let name = NSString::from_str("NSWorkspaceWillPowerOffNotification");
        let block = block2::RcBlock::new(|_: std::ptr::NonNull<NSNotification>| {
            POWER_OFF.store(true, Ordering::SeqCst);
        });
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block)
        };
        std::mem::forget(token);
        shell_log(&format!(
            "terminate veto: applicationShouldTerminate: added to {} (Dock Quit runs the Rust quit)",
            class.name().to_string_lossy()
        ));
    }
}

#[cfg(all(test, target_os = "macos"))]
mod terminate_reply_tests {
    use super::{terminate_reply, TerminateReply};

    #[test]
    fn a_plain_terminate_is_cancelled_so_the_quit_can_ask() {
        assert_eq!(terminate_reply(false, false), TerminateReply::Cancel);
    }

    #[test]
    fn a_power_off_is_never_blocked() {
        assert_eq!(terminate_reply(true, false), TerminateReply::Now);
    }

    #[test]
    fn a_quit_already_in_progress_is_never_vetoed_again() {
        assert_eq!(terminate_reply(false, true), TerminateReply::Now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_routing_the_app_menu_quit_id_cannot_collide_with_a_tray_arm() {
        // The tray handler's `"quit"` arm and its `recent:` prefix both see every app-wide menu
        // event; the custom Cmd+Q item's id must match neither.
        #[cfg(target_os = "macos")]
        {
            assert_ne!(APP_MENU_QUIT_ID, "quit");
            assert!(!APP_MENU_QUIT_ID.starts_with(TRAY_RECENT_ID_PREFIX));
            assert_eq!(tray_recent_app_name(APP_MENU_QUIT_ID), None);
        }
    }
}
