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
    if let Some(body) = body {
        builder = builder.body(body);
    }
    builder.show().map_err(|e| e.to_string())?;
    // Resolve the backend label, not null: it makes delivery observable, and the
    // plugin's Ok does not mean delivered (52-UAT item 30).
    Ok(
        notification_backend::backend_label(notification_backend::NotificationBackend::Plugin)
            .to_string(),
    )
}
