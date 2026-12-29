//! OS notification delivery (Phase 71 D-07). A separate flat sibling
//! because `notification_backend.rs` is AppHandle-free and excluded from the combined shell
//! source (71-RESEARCH Pitfall 10); a pin over this body must still see it.

use super::*;

/// The one delivery path for an OS notification; the Rust steampoll host (Phase 80 D-03) and the
/// native callers come through here.
/// Resolves the backend label (see below), never null.
pub(crate) fn show_notification(
    app: &AppHandle,
    title: Option<&str>,
    body: Option<&str>,
) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    if macos_notifications::backend()
        == notification_backend::NotificationBackend::UserNotifications
    {
        // Resolves `user-notifications;auth=..;alert=..;style=..`
        // (`notification_backend::user_notifications_label`): acceptance by UN* is not
        // proof of a banner, so the settings that decide that travel with it (52-REVIEW
        // WR-01).
        return macos_notifications::deliver(title, body);
    }
    let mut builder = app.notification().builder();
    if let Some(title) = title {
        builder = builder.title(title);
    }
    #[cfg(target_os = "linux")]
    {
        // Off the caller's thread, because asking the server what it can do is a D-Bus round trip. Like the
        // plugin's own send, which is a detached task, this holds no shutdown registrant: an exit must not
        // wait for a notification server that does not answer.
        let body = body.map(str::to_string);
        tauri::async_runtime::spawn_blocking(move || {
            if let Some(body) = body {
                // A server that cannot be asked gets the text as it is.
                let capabilities = notify_rust::get_capabilities().unwrap_or_default();
                let server = notify_rust::get_server_information()
                    .map(|info| info.name)
                    .unwrap_or_default();
                builder = builder.body(notification_backend::freedesktop_body(
                    &body,
                    &server,
                    &capabilities,
                ));
            }
            if let Err(e) = builder.show() {
                shell_log_detail("notification: could not be shown", &e);
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Some(body) = body {
            builder = builder.body(body);
        }
        builder.show().map_err(|e| e.to_string())?;
    }
    // Resolve the backend label, not null: it makes delivery observable, and the
    // plugin's Ok does not mean delivered (52-UAT item 30).
    Ok(
        notification_backend::backend_label(notification_backend::NotificationBackend::Plugin)
            .to_string(),
    )
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// Shows a real notification, to be read by a person: the body must show `&`, `<b>` and `&amp;` as typed,
    /// with nothing bold, all the way to `end`. On COSMIC each `<` is the lookalike `\u{2039}`. Run it with
    /// `cargo test -p gamelib-shell a_real_server_shows_markup_characters_as_typed -- --ignored`.
    #[test]
    #[ignore = "needs a desktop with a notification server"]
    fn a_real_server_shows_markup_characters_as_typed() {
        let capabilities = notify_rust::get_capabilities().expect("a notification server");
        let server = notify_rust::get_server_information().expect("a notification server");
        println!("server: {server:?}, capabilities: {capabilities:?}");
        let body = "Tom & Jerry <b>not bold</b> 1 < 2 > 0 &amp; end";
        notify_rust::Notification::new()
            .summary("GameLib markup check")
            .body(&notification_backend::freedesktop_body(
                body,
                &server.name,
                &capabilities,
            ))
            .show()
            .expect("shown");
    }
}
