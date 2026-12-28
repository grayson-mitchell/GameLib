//! Handlers for the `dialog_message` rustInvoke channel (including its error/warning branches) and the in-process
//! `dialog_open` the app-shell native router calls, plus `two_button_choice` (Phase 71 D-04/D-07). The `dialog_open` and
//! `dialog_save` rustInvoke channels were retired in 98-13: nothing in the sidecar called them, and `dialog_save` had no
//! in-process caller either, so its handler went with it.

use super::*;
use serde::Deserialize;

/// Which button of a two-button `dialog_message` was chosen: `Some(0)`, `Some(1)`, or `None`
/// when the dialog was dismissed (Esc / window close) without one. See the `dialog_message`
/// arm for why this reads rfd's raw result rather than the dialog plugin's.
///
/// rfd's Windows backend reports a click on an `OkCancelCustom` button as `Custom(<its label>)`;
/// `Ok` is also accepted as buttons[0] in case a backend reports the first button generically.
/// Everything else -- `Cancel` above all, which is what a dismissal yields -- is `None`, so the
/// caller falls back to its declared `cancelId` instead of guessing a button. rfd's GTK3 backend
/// cannot be read this way (its async path returns plain `Ok` or `Cancel`, and `Cancel` for the
/// second button as well as for Esc), which is why Linux shows its own dialog
/// (`show_button_dialog_linux`).
// rfd message-box path on Windows only (macOS shows an NSAlert, Linux a GTK dialog of its own).
// Still unit-tested on every OS, so unused (not dead) on macOS and Linux.
#[cfg_attr(any(target_os = "macos", target_os = "linux"), allow(dead_code))]
pub(crate) fn two_button_choice(
    result: &rfd::MessageDialogResult,
    label0: &str,
    label1: &str,
) -> Option<u8> {
    match result {
        rfd::MessageDialogResult::Custom(s) if s == label0 => Some(0),
        rfd::MessageDialogResult::Custom(s) if s == label1 => Some(1),
        rfd::MessageDialogResult::Ok => Some(0),
        _ => None,
    }
}

/// Which button of a three-button `dialog_message` was chosen: `Some(0..=2)`, or `None` for a
/// dismissal or any result that is not a recognised click. `Yes`/`No` are accepted as buttons
/// 0/1 for backends that report standard variants for custom buttons. `Ok` is deliberately NOT
/// mapped: on a three-button box it can only come from a fallback, and a fallback must never
/// pick a button for the user -- the TS host maps `None` to the caller's `cancelId`. rfd's GTK3
/// async path gives its third custom button the same `Cancel` it gives Esc, so Linux does not
/// use rfd for this box either (`show_button_dialog_linux`).
// rfd message-box path on Windows only. Still unit-tested on every OS, so unused (not dead)
// on macOS and Linux.
#[cfg_attr(any(target_os = "macos", target_os = "linux"), allow(dead_code))]
pub(crate) fn three_button_choice(
    result: &rfd::MessageDialogResult,
    labels: &[String; 3],
) -> Option<u8> {
    match result {
        rfd::MessageDialogResult::Custom(s) => labels.iter().position(|l| l == s).map(|i| i as u8),
        rfd::MessageDialogResult::Yes => Some(0),
        rfd::MessageDialogResult::No => Some(1),
        _ => None,
    }
}

/// Maps an `NSAlert.runModal()` response code to a button index. 1000/1001/1002 are
/// `NSAlertFirstButtonReturn` / `NSAlertSecondButtonReturn` / `NSAlertThirdButtonReturn`.
/// Everything else -- `NSModalResponseCancel` (0, what the Esc monitor stops the modal with),
/// `NSModalResponseAbort` and any unknown code -- is a dismissal (`None`), never a button.
// macOS NSAlert path only; still unit-tested on every OS, so unused (not dead) elsewhere.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn alert_response_choice(code: isize) -> Option<u8> {
    match code {
        1000 => Some(0),
        1001 => Some(1),
        1002 => Some(2),
        _ => None,
    }
}

/// True for an Esc key-down (macOS virtual keyCode 53) with no Shift/Control/Option/Command held.
/// `modifier_bits` is `NSEventModifierFlags` raw bits: Shift 1<<17, Control 1<<18, Option 1<<19,
/// Command 1<<20 (mask 0x1E0000). CapsLock/Fn/numeric-pad bits are ignored.
// macOS NSAlert path only; still unit-tested on every OS, so unused (not dead) elsewhere.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn is_bare_escape(key_code: u16, modifier_bits: usize) -> bool {
    const CHORD_MASK: usize = 0x1E_0000;
    key_code == 53 && modifier_bits & CHORD_MASK == 0
}

/// Maps a GTK dialog response id to a button index. The Linux box adds its buttons with the index
/// as the response id (`ResponseType::Other(index)`), so a click answers `0..count`. Every GTK
/// built-in response is negative (`DELETE_EVENT` -4 for Esc and the close button, `CANCEL` -6,
/// `NONE` -1, `OK` -5, ...): those and an id at or past the button count are a dismissal
/// (`None`), never a button.
// Linux GTK dialog path only; still unit-tested on every OS, so unused (not dead) elsewhere.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn gtk_response_choice(response: i32, count: usize) -> Option<u8> {
    let index = usize::try_from(response).ok()?;
    if index < count {
        u8::try_from(index).ok()
    } else {
        None
    }
}

/// Linux two- or three-button prompt as an in-process `gtk::MessageDialog` (see
/// `rpc_dialog_message`). Must run on the main (GTK) thread. Not `run()`: that nests a main loop;
/// the response handler answers over `tx`, then destroys the dialog, and the box is shown at once.
/// `labels` is the buttons in order, each added with its index as the response id, so Esc and the
/// close button (`DELETE_EVENT`) answer `None` and a click answers its own index. Returns the
/// dialog so a test can drive it.
///
/// The dialog has no parent and is modal, as rfd's was. The title is the primary text and the
/// window title, the message the secondary text, and the message-area labels are selectable, as
/// rfd made them. Both texts are set as GObject properties (`text`, `secondary-text`), so they
/// are data and never a printf format (a `%` in a game title shows as typed).
#[cfg(target_os = "linux")]
fn show_button_dialog_linux(
    title: &str,
    message: &str,
    level: rfd::MessageLevel,
    labels: &[String],
    tx: std::sync::mpsc::Sender<Option<u8>>,
) -> gtk::MessageDialog {
    use gtk::glib::translate::IntoGlib;
    use gtk::prelude::*;

    let message_type = match level {
        rfd::MessageLevel::Info => gtk::MessageType::Info,
        rfd::MessageLevel::Warning => gtk::MessageType::Warning,
        rfd::MessageLevel::Error => gtk::MessageType::Error,
    };
    let dialog = gtk::MessageDialog::builder()
        .modal(true)
        .message_type(message_type)
        .buttons(gtk::ButtonsType::None)
        .text(title)
        .secondary_text(message)
        .title(title)
        .build();
    if let Ok(area) = dialog.message_area().downcast::<gtk::Container>() {
        for child in area.children() {
            if let Ok(label) = child.downcast::<gtk::Label>() {
                label.set_selectable(true);
            }
        }
    }
    for (index, label) in labels.iter().enumerate() {
        let id = u16::try_from(index).unwrap_or(u16::MAX);
        dialog.add_button(label, gtk::ResponseType::Other(id));
    }
    let count = labels.len();
    dialog.connect_response(move |dialog, response| {
        let _ = tx.send(gtk_response_choice(response.into_glib(), count));
        // SAFETY: the dialog is this handler's own and nothing uses it after its answer. `destroy`
        // does not emit `delete-event`, so the handler is not entered a second time.
        unsafe { dialog.destroy() };
    });
    dialog.show_all();
    dialog
}

/// macOS two- or three-button prompt as an in-process `NSAlert` (see `rpc_dialog_message`). Must
/// run on the main thread. A scoped local key monitor turns a bare Esc into a dismissal; it is
/// removed before this returns. `labels` is the buttons in order: the first is the default
/// (Return), and an `NSAlert` binds Esc only to a button titled "Cancel", never to custom labels,
/// which is why the monitor is needed for every box this shows.
#[cfg(target_os = "macos")]
fn show_button_alert_macos(
    mtm: objc2::MainThreadMarker,
    title: &str,
    message: &str,
    level: rfd::MessageLevel,
    labels: &[String],
) -> Option<u8> {
    use objc2_app_kit::{NSAlert, NSAlertStyle, NSApplication, NSEvent, NSEventMask};
    use objc2_foundation::NSString;

    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(match level {
        rfd::MessageLevel::Info => NSAlertStyle::Informational,
        rfd::MessageLevel::Warning => NSAlertStyle::Warning,
        rfd::MessageLevel::Error => NSAlertStyle::Critical,
    });
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(message));
    for label in labels {
        alert.addButtonWithTitle(&NSString::from_str(label));
    }
    let alert_window = alert.window();
    let handler_window = alert_window.clone();
    // Reads ONLY keyCode() and modifierFlags() -- never characters() (T-74-88).
    let handler = block2::RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit hands local monitor handlers a valid, live NSEvent for this call.
        let event_ref = unsafe { event.as_ref() };
        if !is_bare_escape(event_ref.keyCode(), event_ref.modifierFlags().0) {
            return event.as_ptr();
        }
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return event.as_ptr();
        };
        let app = NSApplication::sharedApplication(mtm);
        match app.modalWindow() {
            Some(w) if std::ptr::eq(&*w, &*handler_window) => {
                app.stopModalWithCode(objc2_app_kit::NSModalResponseCancel);
                std::ptr::null_mut()
            }
            _ => event.as_ptr(),
        }
    });
    // SAFETY: the handler is a valid block; AppKit copies it when registering.
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
    };
    if monitor.is_none() {
        shell_eprintln!("[shell] WARN: launch-prompt esc monitor: addLocalMonitorForEventsMatchingMask failed -- Esc will not dismiss");
    }
    let code = alert.runModal();
    if let Some(token) = monitor {
        // SAFETY: `token` is the object the add call returned; this is its only removal.
        unsafe { NSEvent::removeMonitor(&token) };
    }
    alert_response_choice(code)
}

// Native folder picker (Phase 30 Plan 03, D-09/REQ-30-07): blocks the calling thread
// until the user picks or cancels, so callers MUST dispatch this on a spawned worker
// thread, never the main thread (T-30-13:
// a modal OS prompt must not head-of-line block other pending work). Returns the
// picked path as a string, or `Value::Null` on cancel — never an error on cancel, which
// is a normal user choice, not a failure.
// WR-01: honor the forwarded Electron `OpenDialogOptions.properties`. The options
// object crosses the wire as `args[0]` and used to be ignored entirely, so EVERY
// caller got a directory picker — including the `properties: ['openFile']` call
// sites (Settings/CustomWineProton's Wine/Proton binary, SideloadDialog's exe +
// cover images, GameSubMenu) which then received a path that can never be a valid
// binary/image. Default stays "folder" so the plan-30-03 install-location path is
// unchanged when no properties are supplied.
//
// Quick task 260902-8wc (closes item 2 of the folded todo
// `2026-08-24-opendialog-is-missing-from-long-running-channels-...`): `properties` used
// to be the ONLY key read here, so `title`, `defaultPath` and `filters` crossed the wire
// and were dropped on the floor. That made this the one dialog arm in this file that
// discards its caller's options -- the retired `dialog_save` honoured defaultPath and
// filters, and `dialog_message` already honours title and buttons.
//
// It was also an aggravating factor for the timeout bug that todo was filed for: with no
// start directory the picker opens wherever macOS last left it, so the user must navigate
// manually, which is exactly what pushed the interaction past the (since-removed) 60s
// bound on the outer `openDialog` channel.
//
// `buttonLabel` is received and still cannot be honoured: tauri-plugin-dialog 2.7.2's
// `FileDialogBuilder` exposes add_filter / set_directory / set_file_name / set_title /
// set_can_create_directories and NO confirm-button-label setter. Recorded here so the
// next reader does not re-derive it -- the callers that send it (PathSelectionBox,
// SideloadDialog, Tools, GameSubMenu) get the OS default label.
//
// G-100-20: the picker's parent is explicit (`parent_to_main_window`). Left without one, rfd
// 0.16 on macOS presents it as a sheet on `NSApp.mainWindow`, falling back to
// `NSApp.windows.firstObject`. A hidden login webview, or whatever took over from a main window
// that had resigned main, then received a sheet that was never shown, so its completion never
// ran. `blocking_pick_folder` has no timeout by design (a person may keep a picker open as long
// as they like), so the caller hung with nothing on screen and nothing in the log.
pub(crate) fn rpc_dialog_open(args: &[Value], app: &AppHandle) -> Result<Value, String> {
    let options = DialogOpenArgs::from_args(args)?;
    let wants_file = options
        .properties
        .as_ref()
        .map(|props| {
            let has_dir = props.iter().any(|p| p == "openDirectory");
            let has_file = props.iter().any(|p| p == "openFile");
            has_file && !has_dir
        })
        .unwrap_or(false);
    let mut builder = app.dialog().file();
    if let Some(title) = options.title.as_deref().filter(|s| !s.is_empty()) {
        builder = builder.set_title(title);
    }
    // Electron's `defaultPath` may name either a directory or a file; AppKit/rfd only
    // accepts a DIRECTORY as the start location. Resolve to the nearest existing
    // directory and pass nothing when there isn't one -- handing the panel a path that
    // does not exist is worse than handing it none, because rfd then falls back
    // inconsistently across platforms rather than to the OS's last-used location.
    if let Some(default_path) = options.default_path.as_deref().filter(|s| !s.is_empty()) {
        let candidate = std::path::Path::new(default_path);
        let start_dir = if candidate.is_dir() {
            Some(candidate)
        } else {
            candidate.parent().filter(|parent| parent.is_dir())
        };
        if let Some(start_dir) = start_dir {
            builder = builder.set_directory(start_dir);
        }
    }
    // File pickers only. A folder picker ignores extension filters, so forwarding them
    // there would be noise. The parse mirrors the retired `dialog_save`'s -- same
    // wire shape, same `name`/`extensions` keys.
    if wants_file {
        if let Some(filters) = options.filters.as_ref() {
            for filter in filters {
                let name = filter.name.as_deref().unwrap_or("");
                let extensions: Vec<&str> = filter
                    .extensions
                    .as_ref()
                    .map(|arr| arr.iter().map(String::as_str).collect())
                    .unwrap_or_default();
                builder = builder.add_filter(name, &extensions);
            }
        }
    }
    builder = parent_to_main_window(builder, app);
    let picked = if wants_file {
        builder.blocking_pick_file()
    } else {
        builder.blocking_pick_folder()
    };
    match picked {
        Some(path) => {
            shell_log("dialog_open: picker returned a path");
            Ok(Value::String(path.to_string()))
        }
        None => {
            shell_log("dialog_open: picker cancelled");
            Ok(Value::Null)
        }
    }
}

/// Parents the file picker to GameLib's main window, bringing that window back first if it is
/// minimised or hidden (G-100-20, see [`rpc_dialog_open`]). The lookup is `get_window`: tauri
/// 2.11.5 answers `None` from the webview-window lookup while the window holds a second webview,
/// which the store embed does (`store_embed/open.rs`). The window calls are best-effort, and with
/// no main window the picker is presented without a parent.
fn parent_to_main_window(
    builder: tauri_plugin_dialog::FileDialogBuilder<tauri::Wry>,
    app: &AppHandle,
) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    let Some(window) = app.get_window(MAIN_WINDOW_LABEL) else {
        shell_log("WARN: dialog_open: no main window, presenting the picker without a parent");
        return builder;
    };
    if matches!(window.is_minimized(), Ok(true)) {
        if let Err(e) = window.unminimize() {
            shell_log_detail(
                "WARN: dialog_open: could not unminimize the main window",
                &e,
            );
        }
    }
    if matches!(window.is_visible(), Ok(false)) {
        if let Err(e) = window.show() {
            shell_log_detail("WARN: dialog_open: could not show the main window", &e);
        }
        if let Err(e) = window.set_focus() {
            shell_log_detail("WARN: dialog_open: could not focus the main window", &e);
        }
        // The window is shown again, so a launch's hide no longer applies to it.
        hidden_by_gamelib().clear();
    }
    shell_log("dialog_open: presenting the picker on the main window");
    builder.set_parent(&window)
}

// Native message/error dialog (Phase 31 Plan 02, D-03/REQ-31-03/REQ-31-05): backs both
// `dialog.showMessageBox` and `dialog.showErrorBox` on the platformApi side. Default
// kind is Info when unspecified; the showErrorBox caller always sends `kind:"error"`.
// Runs on the existing spawned worker thread (same
// modal-dialog-must-not-block-the-reader-thread reasoning as `dialog_open` above).
//
// Phase 33 Plan 03 (D-06): an optional 2-element `buttons` array renders a real
// two-button confirm (`OkCancelCustom`) instead of the OK-only default. A 3-element array
// renders `YesNoCancelCustom` (Phase 74 gap closure); a dismissal or unrecognised result is
// `null`, never index 0. On macOS the two- and three-button prompts are an in-process NSAlert
// (rfd's parentless macOS path is an out-of-process CFUserNotification with no Esc for custom
// labels, which left Esc beeping on the two-button quit confirm until it joined the three-button
// launch prompt on the NSAlert path); on Linux they are an in-process GTK dialog; Esc is a
// dismissal (null), never an index.
//
// Returns the chosen button's index (`0` / `1`), or `null` when the dialog was
// DISMISSED (Esc / window close) without a button -- platformApi maps `null` to the
// caller's `cancelId`, Electron's own dismissal semantics. Todo 2026-10-05
// dialog-dismiss: this used to return `blocking_show()`'s bool, which is `false` for a
// dismissal AND for buttons[1], so Esc on Windows/Linux resolved as buttons[1] -- the
// destructive "Yes" for `askForceUninstall` and `handleExit`.
//
// Three desktop paths, one per OS, all answering the same thing (the index of the clicked button, or
// `null` for a dismissal):
//   - macOS: an in-process `NSAlert` (`show_button_alert_macos`).
//   - Linux: an in-process `gtk::MessageDialog` (`show_button_dialog_linux`), buttons added with their
//     index as the response id. rfd cannot do this on Linux: rfd 0.16.1's GTK3 async path
//     (`backend/gtk3/message_dialog.rs`) gives the second button of `OkCancelCustom` and the third
//     of `YesNoCancelCustom` the response `GTK_RESPONSE_CANCEL`, and maps both that and
//     `GTK_RESPONSE_DELETE_EVENT` (Esc, the close button) to plain `Cancel`, so no rfd custom-label
//     form tells the last button from a dismissal (and the plain `Ok`, `Cancel`, `Yes`, `No` it
//     returns never carry the label). `YesNoCancelCustom` for two buttons would need a visible third
//     button. Before this the last button of every two- and three-button box read as a dismissal.
//   - Windows: rfd, called directly and NOT through the plugin's `blocking_show_with_result()`:
//     tauri-plugin-dialog 2.7.2's `desktop::show_message_dialog` unconditionally remaps rfd's
//     `Cancel` to `Custom(<second label>)` for `OkCancelCustom` (a workaround for GTK), so through
//     the plugin a dismissal is indistinguishable from buttons[1] on every API it offers. rfd's
//     Windows backend reports `Custom(label)` for a click and `Cancel` for a dismissal. The dialog
//     is shown the way the plugin shows it: built and `show()`n on the main thread, awaited on a
//     spawned thread, with the plugin's default title (the package name).
// Single-button / no-`buttons` calls keep the plugin's OK-only dialog on every OS.
//
// The message text is data on every path. The OK-only `app.dialog().message(..)` and the Windows
// `AsyncMessageDialog` hand it to rfd's `set_description`, which on Linux's GTK3 backend (the OK-only
// box still goes through it) shows it through `gtk_message_dialog_format_secondary_text` with a "%s"
// format since rfd 0.16.1 (0.16.0 passed it as the printf format). Cargo.toml floors rfd there, and
// `cargoFeatures.test.ts` pins the lockfile (quick 261204-djh). The Linux box above sets it as a
// GObject property. Do not percent-escape the text here: every path shows it as given, so an escape
// would show doubled percent signs.
pub(crate) fn rpc_dialog_message(args: &[Value], app: &AppHandle) -> Result<Value, String> {
    let opts = DialogMessageArgs::from_args(args)?;
    let message = opts.message.clone().unwrap_or_default();
    let kind = opts
        .kind
        .as_deref()
        .map(|s| match s {
            "error" => MessageDialogKind::Error,
            "warning" => MessageDialogKind::Warning,
            _ => MessageDialogKind::Info,
        })
        .unwrap_or(MessageDialogKind::Info);
    let title = opts.title.clone();
    if let Some(btns) = opts
        .buttons
        .as_ref()
        .filter(|b| b.len() == 2 || b.len() == 3)
    {
        let label0 = btns[0].clone();
        let label1 = btns[1].clone();
        let label2 = btns.get(2).cloned();
        let title = title.unwrap_or_else(|| app.package_info().name.clone());
        // The plugin's own `From<MessageDialogKind> for rfd::MessageLevel`, so the
        // level matches what the OK-only path below renders.
        let level: rfd::MessageLevel = kind.into();
        // rfd's parentless macOS path is an out-of-process CFUserNotification with no Esc for
        // custom labels, so on macOS every custom-label prompt, two buttons (the quit confirm)
        // as much as three (the launch prompt), is an in-process NSAlert with a scoped Esc
        // monitor. rfd's GTK3 backend cannot tell the last button from a dismissal, so on Linux every
        // custom-label prompt is an in-process GTK dialog. rfd's custom-label box is reached only on
        // Windows.
        #[cfg(target_os = "macos")]
        let choice = {
            let mut labels = vec![label0, label1];
            labels.extend(label2);
            let (tx, rx) = mpsc_channel::<Option<u8>>();
            app.run_on_main_thread(move || {
                let choice = match objc2::MainThreadMarker::new() {
                    Some(mtm) => show_button_alert_macos(mtm, &title, &message, level, &labels),
                    None => None,
                };
                let _ = tx.send(choice);
            })
            .map_err(|e| e.to_string())?;
            rx.recv().map_err(|e| e.to_string())?
        };
        #[cfg(target_os = "linux")]
        let choice = {
            let mut labels = vec![label0, label1];
            labels.extend(label2);
            let (tx, rx) = mpsc_channel::<Option<u8>>();
            // The answer comes from the dialog's response handler on the GTK thread; `tx` is dropped
            // with the dialog if it is destroyed unanswered, which ends the wait below as an error.
            app.run_on_main_thread(move || {
                show_button_dialog_linux(&title, &message, level, &labels, tx);
            })
            .map_err(|e| e.to_string())?;
            rx.recv().map_err(|e| e.to_string())?
        };
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let choice = {
            let buttons = match &label2 {
                Some(l2) => rfd::MessageButtons::YesNoCancelCustom(
                    label0.clone(),
                    label1.clone(),
                    l2.clone(),
                ),
                None => rfd::MessageButtons::OkCancelCustom(label0.clone(), label1.clone()),
            };
            let (tx, rx) = mpsc_channel::<rfd::MessageDialogResult>();
            app.run_on_main_thread(move || {
                let shown = rfd::AsyncMessageDialog::new()
                    .set_title(&title)
                    .set_description(&message)
                    .set_level(level)
                    .set_buttons(buttons)
                    .show();
                thread::spawn(move || {
                    let _ = tx.send(tauri::async_runtime::block_on(shown));
                });
            })
            .map_err(|e| e.to_string())?;
            let result = rx.recv().map_err(|e| e.to_string())?;
            match label2 {
                Some(l2) => three_button_choice(&result, &[label0, label1, l2]),
                None => two_button_choice(&result, &label0, &label1),
            }
        };
        return Ok(choice.map_or(Value::Null, Value::from));
    }
    let mut builder = app.dialog().message(message).kind(kind);
    if let Some(title) = title {
        builder = builder.title(title);
    }
    // OK-only: `true` is its one button; anything else is a dismissal.
    Ok(if builder.blocking_show() {
        Value::from(0)
    } else {
        Value::Null
    })
}

// Argument decoders moved here from the generated contract, unchanged (98.5-10): the `rustInvoke` wire that
// shared them is gone and this handler still calls the same op in process.

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct DialogMessageArgs {
    #[serde(default)]
    pub(crate) message: Option<String>,
    #[serde(default)]
    pub(crate) title: Option<String>,
    #[serde(default)]
    pub(crate) kind: Option<String>,
    #[serde(default)]
    pub(crate) buttons: Option<Vec<String>>,
}

impl DialogMessageArgs {
    pub(crate) fn from_args(args: &[Value]) -> Result<Self, String> {
        let first = args
            .first()
            .ok_or_else(|| "dialog_message:bad-args".to_string())?;
        serde_json::from_value(first.clone()).map_err(|_| "dialog_message:bad-args".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gtk_response_choice_answers_the_index_of_an_added_button() {
        assert_eq!(gtk_response_choice(0, 2), Some(0));
        assert_eq!(gtk_response_choice(1, 2), Some(1));
        assert_eq!(gtk_response_choice(2, 3), Some(2));
    }

    #[test]
    fn gtk_response_choice_reads_every_builtin_response_and_a_stray_index_as_a_dismissal() {
        // GTK_RESPONSE_NONE, REJECT, ACCEPT, DELETE_EVENT, OK, CANCEL, CLOSE, YES, NO, APPLY, HELP.
        for builtin in [-1, -2, -3, -4, -5, -6, -7, -8, -9, -10, -11] {
            assert_eq!(gtk_response_choice(builtin, 3), None, "{builtin}");
        }
        assert_eq!(gtk_response_choice(2, 2), None);
        assert_eq!(gtk_response_choice(3, 3), None);
        assert_eq!(gtk_response_choice(i32::MAX, 3), None);
        assert_eq!(gtk_response_choice(0, 0), None);
    }

    /// Drives the real dialog, which needs a display, and shows a box on it for a moment. Ignored by
    /// default; run it with `cargo test -p gamelib-shell dialogs -- --ignored --test-threads=1`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "needs a display"]
    fn the_linux_dialog_answers_the_clicked_button_and_none_when_closed() {
        use gtk::prelude::*;
        gtk::init().expect("a display to show the box on");
        let labels = vec!["First".to_string(), "Second".to_string()];
        // `%s` and `%d` in the texts must show as typed, never be read as a format.
        let show = |tx| {
            show_button_dialog_linux(
                "Title 100% %s",
                "Message %d %n",
                rfd::MessageLevel::Warning,
                &labels,
                tx,
            )
        };
        for (response, want) in [
            (gtk::ResponseType::Other(1), Some(1)),
            (gtk::ResponseType::Other(0), Some(0)),
            (gtk::ResponseType::DeleteEvent, None),
            (gtk::ResponseType::Cancel, None),
        ] {
            let (tx, rx) = mpsc_channel::<Option<u8>>();
            let dialog = show(tx);
            assert!(dialog.is_visible(), "the box is on screen");
            let shown: Vec<String> = dialog
                .message_area()
                .downcast::<gtk::Container>()
                .expect("the message area holds the labels")
                .children()
                .into_iter()
                .filter_map(|child| child.downcast::<gtk::Label>().ok())
                .map(|label| label.text().to_string())
                .collect();
            assert_eq!(shown, ["Title 100% %s", "Message %d %n"]);
            dialog.response(response);
            assert_eq!(
                rx.recv_timeout(std::time::Duration::from_secs(2))
                    .expect("an answer"),
                want,
                "{response:?}"
            );
            assert!(rx.try_recv().is_err(), "one answer only: {response:?}");
        }
    }
}
