use super::*;
use crate::shell_open::open_with_system;

// ---- The four relay commands (names mirror the transport contract constants) ----

/// Longest channel-name prefix echoed into a relay error or log line (T-67-61).
const RELAY_CHANNEL_ECHO_MAX: usize = 64;

/// A channel name made safe to echo: cut to 64 characters and anything that is not printable
/// ASCII replaced by `?`, so a hostile name can neither flood nor forge a log line.
pub(crate) fn echo_channel(channel: &str) -> String {
    channel
        .chars()
        .take(RELAY_CHANNEL_ECHO_MAX)
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .collect()
}

/// D-14: the renderer may name only channels on the generated allow-list. Checked before anything
/// else; arguments are validated by the native handler.
pub(crate) fn relay_channel_verdict(channel: &str) -> Result<(), String> {
    if is_renderer_channel(channel) {
        Ok(())
    } else {
        Err(format!(
            "{IPC_INVALID_CHANNEL_MARKER} channel not allowed: {}",
            echo_channel(channel)
        ))
    }
}

/// Only the main page may call the relay commands. Tauri checks a page's address, not which webview
/// it is in, and the `main` capability covers every webview of that window, so a page the store embed
/// had moved onto one of the app's own addresses would otherwise be let through.
pub(crate) fn relay_caller_verdict(webview_label: &str) -> Result<(), String> {
    if webview_label == MAIN_WINDOW_LABEL {
        return Ok(());
    }
    shell_eprintln!(
        "[shell] relay refused a call from webview '{}'",
        echo_channel(webview_label)
    );
    Err(format!(
        "{IPC_INVALID_CHANNEL_MARKER} caller not allowed: {}",
        echo_channel(webview_label)
    ))
}

/// The refusal both relay commands return for an allow-listed channel no native handler owns. There
/// is nothing to fall back to and nothing is queued (T-98.5-01), so the renderer classifies it as it
/// does a channel that is not allowed.
pub(crate) fn no_native_handler(channel: &str) -> String {
    format!(
        "{IPC_INVALID_CHANNEL_MARKER} no native handler: {}",
        echo_channel(channel)
    )
}

/// ipcRenderer.invoke parity: req/resp, answered by the Rust native router (Phase 83, D-01).
///
/// D-04: there is no fallback. The handler's `Err` is the invoke's `Err`. Rejections use the
/// `IPC_INVALID_CHANNEL_MARKER` (above) and `IPC_INVALID_ARGS_MARKER` (the handler) per D-03 as
/// refined by research F3.
#[tauri::command]
pub(crate) async fn sidecar_invoke(
    webview: tauri::Webview,
    channel: String,
    args: Vec<Value>,
    router: State<'_, NativeRouter>,
) -> Result<Value, String> {
    relay_caller_verdict(webview.label())?;
    relay_channel_verdict(&channel)?;
    match router.invoke_handler(&channel) {
        // Awaited, not parked on the blocking pool (Phase 84): a handler that waits on a file or
        // the network moves that work onto `spawn_blocking` or an async client itself.
        Some(handler) => handler(router.ctx(), args).await,
        None => Err(no_native_handler(&channel)),
    }
}

/// ipcRenderer.send parity: fire-and-forget, no response awaited.
///
/// MAIN THREAD (todo 2026-10-05 tauri-rpc-transport-minor-defects, defect 2): a non-`async`
/// command runs on the main thread in Tauri v2, so nothing here may block. The router only
/// validates and enqueues onto its slice's one FIFO worker, and this returns on any outcome
/// (Phase 83, D-01/D-02).
///
/// T-28-04: a refusal logs the channel NAME only, never `args`.
#[tauri::command]
pub(crate) fn sidecar_send(
    webview: tauri::Webview,
    channel: String,
    args: Vec<Value>,
    router: State<'_, NativeRouter>,
) -> Result<(), String> {
    relay_caller_verdict(webview.label())?;
    if let Err(e) = relay_channel_verdict(&channel) {
        shell_eprintln!("[shell] relay rejected send: {}", echo_channel(&channel));
        return Err(e);
    }
    if let Some(outcome) = router.route_send(&channel, &args) {
        return outcome;
    }
    shell_eprintln!(
        "[shell] relay refused send, no native handler: {}",
        echo_channel(&channel)
    );
    Err(no_native_handler(&channel))
}

/// The only schemes the shell hands to the OS opener (CR-01, `35-REVIEW.md`). `steam:` is the
/// reason this list exists at all -- the `opener` plugin's own `allow-default-urls` scope
/// (`capabilities/default.json`) excludes it, so a call through `plugin:opener|open_url`
/// directly would never reach Steam. The other four mirror that same plugin scope exactly, so
/// this Rust-side check is never WIDER than the plugin arm the capability file already
/// restricts. Rust-side plugin calls bypass capabilities, so this const is the only allow-list
/// they have. Its users: the native `openExternalUrl` check (`native_handlers.rs`) and the
/// shell-internal `open_external` helper below.
pub(crate) const OPEN_EXTERNAL_ALLOWED_SCHEMES: &[&str] =
    &["https", "http", "mailto", "tel", "steam"];

/// Exact URLs allowed in addition to the scheme list (quick 261026-b9r, T-b9r-01). The macOS
/// App Management deep link is allowed byte-for-byte and case-sensitively; the
/// `x-apple.systempreferences` scheme is deliberately NOT in `OPEN_EXTERNAL_ALLOWED_SCHEMES`,
/// because that would let a forged renderer call open any System Settings pane.
const OPEN_EXTERNAL_ALLOWED_EXACT_URLS: &[&str] =
    &["x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles"];

/// Pure scheme-validation half of `open_external` (CR-01), extracted so it can be proven by
/// `#[cfg(test)] mod tests` without constructing an `AppHandle`. Splits on the FIRST `:` only
/// and lowercases ASCII-wise before comparing, so `STEAM://…` and `Steam://…` are accepted
/// exactly like `steam://…`. Returns a scheme-only error string in both rejection branches --
/// never the URL (T-28-04) -- because the URL is renderer-controlled and this string can reach
/// a log a user attaches to a public bug report.
pub(crate) fn open_external_scheme_check(url: &str) -> Result<(), String> {
    if OPEN_EXTERNAL_ALLOWED_EXACT_URLS.contains(&url) {
        return Ok(());
    }
    let scheme = url
        .split_once(':')
        .map(|(s, _)| s.to_ascii_lowercase())
        .ok_or_else(|| "open_external: rejected a URL with no scheme".to_string())?;
    if !OPEN_EXTERNAL_ALLOWED_SCHEMES.contains(&scheme.as_str()) {
        // Scheme name only, never the URL (T-28-04 convention).
        shell_eprintln!("[shell] open_external: rejected scheme '{scheme}'");
        return Err("open_external: scheme not allowed".to_string());
    }
    Ok(())
}

/// Opens `url` (e.g. steam://rungameid/<appId>) through `open_with_system` (tauri-plugin-opener off Linux: /usr/bin/open →
/// Steam.app, the registered steam:// handler), after `open_external_scheme_check`.
///
/// Phase 83 plan 06 (D-17): this is no longer a Tauri command. It used to be listed in
/// `generate_handler!`, which made it a second path the renderer could reach through the
/// `__TAURI_INTERNALS__` invoke bridge (`withGlobalTauri` is false since Phase 72 D-10, but the
/// bridge is still reachable from the page) and nothing in the renderer called it. The renderer's
/// URL opens now go through the native `openExternalUrl` channel. This function stays only as the
/// shell-internal hand-off the store/wiki embed (`store_embed/open.rs`, `macos_epic_embed`) calls
/// for popups and downloads, where `url` is page-controlled and so is validated here too (CR-01).
pub(crate) fn open_external(url: String, app: AppHandle) -> Result<(), String> {
    open_external_scheme_check(&url)?;
    open_with_system(&app, &url)
}

/// The boot store snapshot for the renderer's synchronous store bridge (every `bootSetStores`
/// store). Phase 85 (85-16): built from the Rust `StoreHost`, each store filtered with its rev
/// (`store_native::snapshot_blocking`).
#[tauri::command]
pub(crate) async fn sidecar_store_snapshot(
    webview: tauri::Webview,
    router: State<'_, NativeRouter>,
) -> Result<Value, String> {
    relay_caller_verdict(webview.label())?;
    let ctx = router.ctx();
    tauri::async_runtime::spawn_blocking(move || {
        crate::store_native::snapshot_blocking(&ctx.store_host, &ctx.store_reads)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod relay_allow_list_tests {
    use super::*;

    #[test]
    fn relay_answers_only_the_main_page() {
        assert!(relay_caller_verdict("main").is_ok());
        for label in ["store-embed", "store-embed-link-popup", "loginwin-1-a", ""] {
            let e = relay_caller_verdict(label).unwrap_err();
            assert!(e.starts_with(IPC_INVALID_CHANNEL_MARKER), "{label}");
        }
    }

    #[test]
    fn ipc_contract_relay_allows_renderer_channel() {
        assert!(relay_channel_verdict("pathExists").is_ok());
    }

    #[test]
    fn ipc_contract_relay_rejects_shell_only_channel() {
        let e = relay_channel_verdict("health").unwrap_err();
        assert!(e.starts_with(IPC_INVALID_CHANNEL_MARKER));
        assert!(e.contains("health"));
    }

    #[test]
    fn ipc_contract_relay_rejects_unknown_channel() {
        assert!(relay_channel_verdict("definitelyNotAChannel").is_err());
        assert!(relay_channel_verdict("").is_err());
    }

    #[test]
    fn ipc_contract_relay_truncates_hostile_channel_name() {
        let hostile = "\u{1b}[31m\n\u{e9}".repeat(2000) + &"x".repeat(10_240);
        let e = relay_channel_verdict(&hostile).unwrap_err();
        assert!(e.len() < 200, "error was {} bytes", e.len());
        assert!(!e.contains('\n') && !e.contains('\u{1b}'));
        assert!(echo_channel(&hostile).len() <= RELAY_CHANNEL_ECHO_MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- open_external scheme allow-list (35-21, CR-01) ----
    //
    // `open_external` itself needs a live `AppHandle` (`app.opener()`), so these tests drive
    // `open_external_scheme_check` -- the pure half `open_external` calls before touching the
    // plugin. RED direction: an implementation that used a substring/`.contains()` match
    // instead of an exact allow-list comparison, or one that skipped `to_ascii_lowercase()`,
    // would flip one or more of the rejection/case-insensitivity cases below to `Ok`.

    #[test]
    fn open_external_allowed_schemes_are_exactly_the_five_member_set() {
        // Pins the const's membership so a future silent widening (e.g. adding `file` to
        // "fix" an unrelated bug) fails THIS test rather than passing review unnoticed.
        assert_eq!(
            OPEN_EXTERNAL_ALLOWED_SCHEMES,
            &["https", "http", "mailto", "tel", "steam"]
        );
    }

    #[test]
    fn open_external_scheme_check_rejects_file_scheme() {
        assert!(open_external_scheme_check("file:///Applications/Some.app").is_err());
    }

    #[test]
    fn open_external_scheme_check_rejects_smb_scheme() {
        assert!(open_external_scheme_check("smb://evil.example/share").is_err());
    }

    #[test]
    fn open_external_scheme_check_rejects_javascript_scheme() {
        assert!(open_external_scheme_check("javascript:alert(1)").is_err());
    }

    #[test]
    fn open_external_scheme_check_rejects_a_url_with_no_scheme() {
        assert!(open_external_scheme_check("not-a-url-at-all").is_err());
    }

    #[test]
    fn open_external_scheme_check_accepts_steam_rungameid() {
        assert_eq!(open_external_scheme_check("steam://rungameid/440"), Ok(()));
    }

    #[test]
    fn open_external_scheme_check_accepts_only_the_exact_app_management_url() {
        assert_eq!(
            open_external_scheme_check(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles"
            ),
            Ok(())
        );
        assert!(open_external_scheme_check(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera"
        )
        .is_err());
        assert!(open_external_scheme_check("x-apple.systempreferences:").is_err());
        assert!(open_external_scheme_check(
            "X-APPLE.SYSTEMPREFERENCES:com.apple.preference.security?Privacy_AppBundles&x"
        )
        .is_err());
    }

    #[test]
    fn open_external_scheme_check_accepts_https() {
        assert_eq!(open_external_scheme_check("https://example.com"), Ok(()));
    }

    #[test]
    fn open_external_scheme_check_accepts_mailto() {
        assert_eq!(open_external_scheme_check("mailto:a@b.c"), Ok(()));
    }

    #[test]
    fn open_external_scheme_check_is_case_insensitive() {
        assert_eq!(
            open_external_scheme_check("STEAM://rungameid/440"),
            Ok(()),
            "uppercase scheme must be accepted exactly like lowercase"
        );
        assert!(
            open_external_scheme_check("FILE:///etc/passwd").is_err(),
            "uppercase rejected scheme must still be rejected"
        );
    }
}
