//! The in-app store embed's renderer channels, answered by the Rust native router (Phase 98, 98-07).
//!
//! The embed itself (URL policy, layout, history, the webview) is `store_embed/`, unchanged. These handlers are the courier the
//! Node sidecar used to be: validate the renderer's positional args, repack them into the wire object the embed's entry points read
//! (`gamelib_app::store_embed::repack`), call the entry point through the host's closed [`AppOp::StoreEmbed`] on the blocking pool,
//! and shape the answer into the reply the renderer reads (`gamelib_app::store_embed::answer`). Every repack and reply rule is
//! pinned to goldens recorded from the TypeScript (`crates/gamelib-app/tests/golden_store_embed.rs`).
//!
//! D-07: the Rust positional args type is the schema authority for a native channel. Its shape is described, and its accept/reject
//! vectors are pinned, in `src/common/types/ipc/nativeChannels.json`.
//!
//! T-98-17: the embed's URL policy (`store_embed/policy.rs`, `store_embed_navigate_args`) stays the only gate on a renderer-supplied
//! URL and runs unchanged inside the entry points; the checks here are the shape the sidecar's zod schema checked (a string of at
//! most 8192 UTF-16 units that parses as a URL), nothing more.
//!
//! T-98-18: an error string the embed answers is a fixed prefix plus the platform library's own message (a `url` parse error names
//! the failure, never the input), so none carries a renderer-supplied URL; a refusal of the args names the argument's path and the
//! zod code, never the value.

use crate::launch_dispatch::launch_ctx;
use crate::native_router::{invalid_args, AppOp, NativeCtx, NativeFuture, NativeHost, SendPayload};
use gamelib_app::store_embed::{self, Channel};
use gamelib_log::{Level, Prefix};
use serde_json::Value;
use std::sync::Arc;

/// The longest URL argument, in UTF-16 code units (the sidecar's zod `urlArg` counted string length).
const URL_MAX_UTF16: usize = 8192;

/// The longest `storeKey`, in UTF-16 code units (the sidecar's zod `nonEmptyString(64)`).
const STORE_KEY_MAX_UTF16: usize = 64;

/// The longest failure text written to the log, in characters.
const LOG_FAILURE_MAX_CHARS: usize = 256;

/// One failed check: the zod-style path of the argument and the code. Never the value.
type Refusal = (String, &'static str);

/// Logs one fixed-shape line under the backend prefix through the installed launch path; a shell with none logs nothing.
fn log_backend(level: Level, line: &str) {
    if let Some(launch) = launch_ctx() {
        launch.log_sink.general(Prefix::Backend, level, line);
    }
}

/// A URL argument: a string of at most 8192 UTF-16 units that parses as a URL (the sidecar's `urlArg`).
fn check_url(value: &Value, path: &str) -> Result<(), Refusal> {
    match value {
        Value::String(text) => {
            if text.encode_utf16().count() > URL_MAX_UTF16 {
                Err((path.to_string(), "too_big"))
            } else if tauri::Url::parse(text).is_err() {
                Err((path.to_string(), "custom"))
            } else {
                Ok(())
            }
        }
        _ => Err((path.to_string(), "invalid_type")),
    }
}

/// The renderer's `{ x, y, w, h }` rect (the sidecar's strict object): four numbers, a size that is not negative, no other key. JSON
/// carries no `NaN` or `Infinity`, so a number is finite.
fn check_bounds(value: &Value, path: &str) -> Result<(), Refusal> {
    let Value::Object(object) = value else {
        return Err((path.to_string(), "invalid_type"));
    };
    for key in ["x", "y", "w", "h"] {
        match object.get(key) {
            Some(Value::Number(number)) => {
                let size = key == "w" || key == "h";
                if size && number.as_f64().is_some_and(|n| n < 0.0) {
                    return Err((format!("{path}.{key}"), "too_small"));
                }
            }
            _ => return Err((format!("{path}.{key}"), "invalid_type")),
        }
    }
    if object
        .keys()
        .any(|key| !matches!(key.as_str(), "x" | "y" | "w" | "h"))
    {
        return Err((path.to_string(), "unrecognized_keys"));
    }
    Ok(())
}

/// The store key: a non-empty string of at most 64 UTF-16 units.
fn check_store_key(value: &Value, path: &str) -> Result<(), Refusal> {
    match value {
        Value::String(text) if text.is_empty() => Err((path.to_string(), "too_small")),
        Value::String(text) if text.encode_utf16().count() > STORE_KEY_MAX_UTF16 => {
            Err((path.to_string(), "too_big"))
        }
        Value::String(_) => Ok(()),
        _ => Err((path.to_string(), "invalid_type")),
    }
}

/// The positional-count check of a zod tuple: at most `max`, and at least `min` (the first missing one named by index).
fn check_arity(args: &[Value], min: usize, max: usize) -> Result<(), Refusal> {
    if args.len() > max {
        return Err(("(args)".to_string(), "too_big"));
    }
    if args.len() < min {
        return Err((args.len().to_string(), "invalid_type"));
    }
    Ok(())
}

/// `storeEmbedOpen(url, bounds, storeKey, homeUrl?)`: the optional last argument may be missing or `null`.
fn check_open(args: &[Value]) -> Result<(), Refusal> {
    check_arity(args, 3, 4)?;
    check_url(&args[0], "0")?;
    check_bounds(&args[1], "1")?;
    check_store_key(&args[2], "2")?;
    match args.get(3) {
        None | Some(Value::Null) => Ok(()),
        Some(home_url) => check_url(home_url, "3"),
    }
}

/// `storeEmbedNavigate(url)`.
fn check_navigate(args: &[Value]) -> Result<(), Refusal> {
    check_arity(args, 1, 1)?;
    check_url(&args[0], "0")
}

/// The no-argument channels.
fn check_no_args(args: &[Value]) -> Result<(), Refusal> {
    check_arity(args, 0, 0)
}

/// Validates the renderer's args for the invoke `channel`. A refusal is the fixed invalid-args marker naming the argument's path and the
/// zod code, never the value.
fn validate(channel: Channel, args: &[Value]) -> Result<(), String> {
    let checked = match channel {
        Channel::Open => check_open(args),
        Channel::Navigate => check_navigate(args),
        _ => check_no_args(args),
    };
    checked.map_err(|(path, code)| invalid_args(channel.renderer_name(), &[path.as_str()], &[code]))
}

/// Writes the failure of a call to the log: the channel and the clipped text (see the module's T-98-18 note).
fn log_failure(channel: Channel, failure: &str) {
    let clipped: String = failure.chars().take(LOG_FAILURE_MAX_CHARS).collect();
    log_backend(
        Level::Warning,
        &format!("{} failed: {clipped}", channel.renderer_name()),
    );
}

/// The renderer's reply for the embed's `outcome`, logging a failure. A failure is a value in the reply, never a rejection.
fn finish(channel: Channel, outcome: Result<Value, String>) -> Value {
    let answered = store_embed::answer(channel, outcome);
    if let Some(failure) = &answered.failure {
        log_failure(channel, failure);
    }
    answered.value
}

/// The body of an invoke over a given host: validate, repack, run the embed's entry point on the blocking pool (it reaches the
/// webview and the main window, so it must not block the router's runtime), and shape the answer. The only rejection is invalid args.
async fn run_channel(
    host: Arc<dyn NativeHost>,
    channel: Channel,
    args: Vec<Value>,
) -> Result<Value, String> {
    validate(channel, &args)?;
    let wire = match store_embed::repack(channel, &args) {
        Ok(wire) => wire,
        Err(refusal) => return Ok(finish(channel, Err(refusal.0))),
    };
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        host.app_call(AppOp::StoreEmbed(channel), wire)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|answer| answer);
    Ok(finish(channel, outcome))
}

/// One invoke handler per channel: the shared body with the channel fixed. `NativeFuture` handlers are plain `fn` pointers, so each
/// channel names its own.
macro_rules! invoke_handler {
    ($(#[$doc:meta])* $name:ident, $channel:expr) => {
        $(#[$doc])*
        pub(crate) fn $name(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
            let host = Arc::clone(&ctx.host);
            Box::pin(run_channel(host, $channel, args))
        }
    };
}

invoke_handler!(
    /// `storeEmbedOpen` (invoke, slice `app-shell`): opens the embed on a URL at a rect, or re-points one already open. The reply is
    /// `{ status: "ok" }` or `{ status: "error", error }`.
    store_embed_open,
    Channel::Open
);
invoke_handler!(
    /// `storeEmbedHide` (invoke, slice `app-shell`): hides the embed without destroying it (its history survives). `{ status: "ok" }`,
    /// or `{ status: "error", error }`.
    store_embed_hide,
    Channel::Hide
);
invoke_handler!(
    /// `storeEmbedShow` (invoke, slice `app-shell`): shows a hidden embed again.
    store_embed_show,
    Channel::Show
);
invoke_handler!(
    /// `storeEmbedClose` (invoke, slice `app-shell`): closes the embed and clears its history.
    store_embed_close,
    Channel::Close
);
invoke_handler!(
    /// `storeEmbedBack` (invoke, slice `app-shell`): moves the history cursor back one entry; answers `{ status: "ok", navState }`.
    store_embed_back,
    Channel::Back
);
invoke_handler!(
    /// `storeEmbedForward` (invoke, slice `app-shell`): the mirror of back.
    store_embed_forward,
    Channel::Forward
);
invoke_handler!(
    /// `storeEmbedReload` (invoke, slice `app-shell`): reloads the current page; the cursor does not move.
    store_embed_reload,
    Channel::Reload
);
invoke_handler!(
    /// `storeEmbedNavigate` (invoke, slice `app-shell`): navigates to a URL, pushing it onto the history; answers the nav state.
    store_embed_navigate,
    Channel::Navigate
);
invoke_handler!(
    /// `storeEmbedTakeNavEvents` (invoke, slice `app-shell`): drains the navigation states the page itself caused. `[]` on any failure.
    store_embed_take_nav_events,
    Channel::TakeNavEvents
);

/// `storeEmbedSetBounds` (send, slice `app-shell`): validates the one `{ x, y, w, h }` rect and carries it, repacked, to the slice
/// worker. The args check is pure and bounded, so it runs on the caller's thread. The category is a fixed literal, never the value.
pub(crate) fn parse_set_bounds(args: &[Value]) -> Result<SendPayload, &'static str> {
    check_arity(args, 1, 1).map_err(|_| "bad-args")?;
    check_bounds(&args[0], "0").map_err(|_| "bad-bounds")?;
    let wire = store_embed::repack(Channel::SetBounds, args).map_err(|_| "bad-bounds")?;
    Ok(SendPayload::StoreEmbedSetBounds(wire))
}

/// The prefix of the embed's answer to a rect sent while no embed is open (`store_embed/layout.rs`): the slot's `ResizeObserver` ticks
/// before the first open and after a close, which is a quiet no-op and not a failure worth a log line per tick.
const NO_EMBED_OPEN_PREFIX: &str = "store_embed_set_bounds:no-webview:";

/// Runs one validated `storeEmbedSetBounds` on the `app-shell` slice worker: the embed's bounds entry point through the host. A send
/// has no reply, so a failure is logged and nothing more; a rect sent with no embed open, and one the embed ignores (a zero-area slot),
/// are not failures.
pub(crate) fn run_set_bounds(host: &Arc<dyn NativeHost>, wire: Vec<Value>) -> Result<(), String> {
    let outcome = host.app_call(AppOp::StoreEmbed(Channel::SetBounds), wire);
    if let Some(failure) = store_embed::answer(Channel::SetBounds, outcome).failure {
        if !failure.starts_with(NO_EMBED_OPEN_PREFIX) {
            log_failure(Channel::SetBounds, &failure);
        }
    }
    Ok(())
}

/// Runs the embed's own entry point for `op` over the real app: the existing `rpc_store_embed_*` body, unchanged.
pub(crate) fn run_op(op: Channel, args: &[Value], app: &tauri::AppHandle) -> Result<Value, String> {
    match op {
        Channel::Open => crate::store_embed::rpc_store_embed_open(args, app),
        Channel::SetBounds => crate::store_embed::rpc_store_embed_set_bounds(args, app),
        Channel::Hide => crate::store_embed::rpc_store_embed_hide(args, app),
        Channel::Show => crate::store_embed::rpc_store_embed_show(args, app),
        Channel::Close => crate::store_embed::rpc_store_embed_close(args, app),
        Channel::Back => crate::store_embed::rpc_store_embed_back(args, app),
        Channel::Forward => crate::store_embed::rpc_store_embed_forward(args, app),
        Channel::Reload => crate::store_embed::rpc_store_embed_reload(args, app),
        Channel::Navigate => crate::store_embed::rpc_store_embed_navigate(args, app),
        Channel::TakeNavEvents => crate::store_embed::rpc_store_embed_take_nav_events(args, app),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    /// A host that records each app call and answers a scripted outcome.
    struct FakeHost {
        reply: Result<Value, String>,
        calls: Mutex<Vec<(AppOp, Vec<Value>)>>,
    }

    impl FakeHost {
        fn answering(reply: Result<Value, String>) -> Arc<Self> {
            Arc::new(Self {
                reply,
                calls: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<(AppOp, Vec<Value>)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl NativeHost for FakeHost {
        fn open_url(&self, _url: String) {}

        fn reveal_path(&self, _path: String) {}

        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            self.calls.lock().unwrap().push((op, args));
            self.reply.clone()
        }
    }

    fn run(host: &Arc<FakeHost>, channel: Channel, args: Vec<Value>) -> Result<Value, String> {
        let host: Arc<dyn NativeHost> = host.clone();
        tauri::async_runtime::block_on(run_channel(host, channel, args))
    }

    const BOUNDS: fn() -> Value = || json!({ "x": 1, "y": 2.5, "w": 3, "h": 4 });

    #[test]
    fn hide_with_a_host_answering_null_replies_ok_and_calls_the_hide_op_with_no_args() {
        let host = FakeHost::answering(Ok(Value::Null));
        assert_eq!(
            run(&host, Channel::Hide, vec![]),
            Ok(json!({ "status": "ok" }))
        );
        assert_eq!(
            host.calls(),
            vec![(AppOp::StoreEmbed(Channel::Hide), vec![])]
        );
    }

    #[test]
    fn hide_with_a_host_error_replies_the_error_string_unwrapped() {
        let host = FakeHost::answering(Err("x".to_string()));
        assert_eq!(
            run(&host, Channel::Hide, vec![]),
            Ok(json!({ "status": "error", "error": "x" }))
        );
    }

    #[test]
    fn a_host_that_cannot_reach_the_app_replies_the_not_ready_error_and_never_rejects() {
        struct NoApp;
        impl NativeHost for NoApp {
            fn open_url(&self, _url: String) {}
            fn reveal_path(&self, _path: String) {}
        }
        let host: Arc<dyn NativeHost> = Arc::new(NoApp);
        assert_eq!(
            tauri::async_runtime::block_on(run_channel(host, Channel::Hide, vec![])),
            Ok(json!({ "status": "error", "error": "app:not-ready" }))
        );
    }

    #[test]
    fn hide_refuses_any_extra_argument_before_calling_the_host() {
        let host = FakeHost::answering(Ok(Value::Null));
        let err = run(&host, Channel::Hide, vec![json!("extra")]).unwrap_err();
        assert!(err.contains("storeEmbedHide"), "{err}");
        assert!(host.calls().is_empty());
    }

    #[test]
    fn open_repacks_the_positional_args_into_the_one_wire_object_the_embed_reads() {
        let host = FakeHost::answering(Ok(Value::Null));
        let reply = run(
            &host,
            Channel::Open,
            vec![
                json!("https://store.steampowered.com/"),
                BOUNDS(),
                json!("steam"),
                json!("https://store.steampowered.com/home"),
            ],
        );
        assert_eq!(reply, Ok(json!({ "status": "ok" })));
        assert_eq!(
            host.calls(),
            vec![(
                AppOp::StoreEmbed(Channel::Open),
                vec![json!({
                    "url": "https://store.steampowered.com/",
                    "x": 1, "y": 2.5, "w": 3, "h": 4,
                    "storeKey": "steam",
                    "homeUrl": "https://store.steampowered.com/home"
                })]
            )]
        );
    }

    #[test]
    fn navigate_answers_the_nav_state_beside_the_status() {
        let state = json!({ "url": "https://a.test/", "host": "a.test", "canGoBack": true, "canGoForward": false });
        let host = FakeHost::answering(Ok(state.clone()));
        assert_eq!(
            run(&host, Channel::Navigate, vec![json!("https://a.test/")]),
            Ok(json!({ "status": "ok", "navState": state }))
        );
        assert_eq!(
            host.calls(),
            vec![(
                AppOp::StoreEmbed(Channel::Navigate),
                vec![json!({ "url": "https://a.test/" })]
            )]
        );
    }

    #[test]
    fn open_validation_accepts_the_shapes_the_sidecar_accepted() {
        let url = json!("https://store.steampowered.com/");
        assert_eq!(check_open(&[url.clone(), BOUNDS(), json!("steam")]), Ok(()));
        assert_eq!(
            check_open(&[url.clone(), BOUNDS(), json!("steam"), Value::Null]),
            Ok(())
        );
        assert_eq!(
            check_open(&[
                url.clone(),
                BOUNDS(),
                json!("steam"),
                json!("https://x.test/")
            ]),
            Ok(())
        );
        // A zero rect and a negative origin are valid (a scrolled-off slot).
        assert_eq!(
            check_open(&[
                url,
                json!({ "x": -4.5, "y": 0, "w": 0, "h": 0 }),
                json!("gog")
            ]),
            Ok(())
        );
    }

    #[test]
    fn open_validation_refuses_what_the_sidecar_refused_naming_the_path_and_never_the_value() {
        let url = json!("https://x.test/");
        let refused = |args: Vec<Value>| check_open(&args).unwrap_err();
        assert_eq!(
            refused(vec![json!("not a url"), BOUNDS(), json!("s")]),
            ("0".into(), "custom")
        );
        assert_eq!(
            refused(vec![
                url.clone(),
                json!({ "x": 1, "y": 2, "w": -2, "h": 4 }),
                json!("s")
            ]),
            ("1.w".into(), "too_small")
        );
        assert_eq!(
            refused(vec![url.clone(), BOUNDS(), json!("")]),
            ("2".into(), "too_small")
        );
        assert_eq!(
            refused(vec![url.clone(), BOUNDS(), json!("x".repeat(65))]),
            ("2".into(), "too_big")
        );
        assert_eq!(
            refused(vec![url.clone(), BOUNDS(), json!("s"), json!("not a url")]),
            ("3".into(), "custom")
        );
        assert_eq!(
            refused(vec![url.clone(), BOUNDS()]),
            ("2".into(), "invalid_type")
        );
        assert_eq!(refused(vec![]), ("0".into(), "invalid_type"));
        assert_eq!(
            refused(vec![
                url.clone(),
                BOUNDS(),
                json!("s"),
                Value::Null,
                json!(1)
            ]),
            ("(args)".into(), "too_big")
        );
        assert_eq!(
            refused(vec![
                url.clone(),
                json!({ "x": 1, "y": 2, "w": 3, "h": 4, "extra": 1 }),
                json!("s")
            ]),
            ("1".into(), "unrecognized_keys")
        );
        assert_eq!(
            refused(vec![
                url,
                json!({ "x": null, "y": 2, "w": 3, "h": 4 }),
                json!("s")
            ]),
            ("1.x".into(), "invalid_type")
        );
        let too_long = format!("https://x.test/{}", "a".repeat(URL_MAX_UTF16));
        assert_eq!(
            refused(vec![json!(too_long), BOUNDS(), json!("s")]),
            ("0".into(), "too_big")
        );
    }

    #[test]
    fn set_bounds_validation_accepts_a_rect_and_carries_it_unchanged() {
        let rect = json!({ "x": -4.5, "y": 0, "w": 760.25, "h": 0 });
        assert_eq!(
            parse_set_bounds(std::slice::from_ref(&rect)),
            Ok(SendPayload::StoreEmbedSetBounds(vec![rect.clone()]))
        );
    }

    #[test]
    fn set_bounds_validation_refuses_what_the_sidecar_refused() {
        let good = json!({ "x": 0, "y": 48, "w": 1280, "h": 720 });
        for bad in [
            vec![json!({ "x": 0, "y": 48, "w": -1, "h": 720 })],
            vec![json!({ "x": 0, "y": 48, "w": 1280, "h": -0.5 })],
            vec![json!({ "x": 0, "y": 0, "w": 1 })],
            vec![json!({ "x": 0, "y": 48, "w": 1280, "h": 720, "extra": 1 })],
            vec![json!({ "x": null, "y": 48, "w": 1280, "h": 720 })],
            vec![json!({ "x": "a", "y": 48, "w": 1280, "h": 720 })],
            vec![],
            vec![good.clone(), good],
            vec![json!(5)],
        ] {
            assert!(parse_set_bounds(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_rect_reaches_the_bounds_op_as_the_one_wire_object() {
        let host = FakeHost::answering(Ok(Value::Null));
        let rect = json!({ "x": 1, "y": 2.5, "w": 3, "h": 4 });
        let as_host: Arc<dyn NativeHost> = host.clone();
        assert_eq!(run_set_bounds(&as_host, vec![rect.clone()]), Ok(()));
        assert_eq!(
            host.calls(),
            vec![(AppOp::StoreEmbed(Channel::SetBounds), vec![rect])]
        );
    }

    #[test]
    fn a_bounds_failure_is_swallowed_and_never_rejects_the_send() {
        for reply in [
            Err("store_embed_set_bounds:set_size-failed:boom".to_string()),
            Err("store_embed_set_bounds:no-webview:store-embed".to_string()),
            Ok(json!(true)),
        ] {
            let host = FakeHost::answering(reply);
            let as_host: Arc<dyn NativeHost> = host.clone();
            assert_eq!(
                run_set_bounds(&as_host, vec![json!({ "x": 0, "y": 0, "w": 1, "h": 1 })]),
                Ok(())
            );
        }
    }

    #[test]
    fn a_rect_with_no_embed_open_is_a_quiet_no_op_and_other_failures_are_not() {
        // The prefix is the one `store_embed/layout.rs` answers when `get_webview` finds no embed; pin it against the source so a
        // rename there cannot silently turn every tick into a log line.
        assert!(include_str!("store_embed/layout.rs").contains(&format!(
            "format!(\"{NO_EMBED_OPEN_PREFIX}{{STORE_EMBED_LABEL}}\")"
        )));
    }

    #[test]
    fn take_nav_events_answers_an_empty_array_when_the_embed_fails() {
        let host = FakeHost::answering(Err("boom".to_string()));
        assert_eq!(run(&host, Channel::TakeNavEvents, vec![]), Ok(json!([])));
    }

    #[test]
    fn take_nav_events_rebuilds_each_event_and_refuses_the_drain_on_a_bad_one() {
        let event = json!({ "url": "https://a.test/", "host": "a.test", "canGoBack": false, "canGoForward": false, "junk": 1 });
        let host = FakeHost::answering(Ok(json!([event])));
        assert_eq!(
            run(&host, Channel::TakeNavEvents, vec![]),
            Ok(
                json!([{ "url": "https://a.test/", "host": "a.test", "canGoBack": false, "canGoForward": false }])
            )
        );
        let bad = FakeHost::answering(Ok(json!([{ "surface": "banana" }])));
        assert_eq!(run(&bad, Channel::TakeNavEvents, vec![]), Ok(json!([])));
    }

    #[test]
    fn show_close_back_forward_reload_each_call_their_own_op_with_no_args() {
        for (channel, reply) in [
            (Channel::Show, Ok(Value::Null)),
            (Channel::Close, Ok(Value::Null)),
            (
                Channel::Back,
                Ok(
                    json!({ "url": "https://a.test/", "host": "a.test", "canGoBack": false, "canGoForward": true }),
                ),
            ),
            (
                Channel::Forward,
                Ok(
                    json!({ "url": "https://a.test/", "host": "a.test", "canGoBack": true, "canGoForward": false }),
                ),
            ),
            (
                Channel::Reload,
                Ok(
                    json!({ "url": "https://a.test/", "host": "a.test", "canGoBack": true, "canGoForward": false }),
                ),
            ),
        ] {
            let host = FakeHost::answering(reply);
            let answered = run(&host, channel, vec![]).expect("answers");
            assert_eq!(answered["status"], "ok", "{channel:?}");
            assert_eq!(host.calls(), vec![(AppOp::StoreEmbed(channel), vec![])]);
        }
    }

    #[test]
    fn every_channel_refuses_a_surplus_argument_before_calling_the_host() {
        for channel in [
            Channel::Show,
            Channel::Close,
            Channel::Back,
            Channel::Forward,
            Channel::Reload,
            Channel::TakeNavEvents,
        ] {
            let host = FakeHost::answering(Ok(Value::Null));
            let err = run(&host, channel, vec![json!(1)]).unwrap_err();
            assert!(err.contains(channel.renderer_name()), "{err}");
            assert!(host.calls().is_empty());
        }
    }

    #[test]
    fn navigate_validation_wants_exactly_one_url() {
        assert_eq!(check_navigate(&[json!("https://a.test/app/220")]), Ok(()));
        for bad in [
            vec![json!("")],
            vec![json!(42)],
            vec![],
            vec![json!("https://a.test/"), json!("extra")],
        ] {
            assert!(check_navigate(&bad).is_err(), "{bad:?}");
        }
    }

    /// The wire contract between the repack and the embed's own parser (the boundary a green TypeScript and a green Rust each missed
    /// on 2026-09-05): what `repack` produces is what `store_embed_open_args` reads.
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn the_repacked_open_args_parse_through_the_embeds_own_parser() {
        let wire = store_embed::repack(
            Channel::Open,
            &[
                json!("https://store.steampowered.com/"),
                json!({ "x": 12.5, "y": 64.0, "w": 1280.25, "h": 800.0 }),
                json!("steam"),
                json!("https://store.steampowered.com/home"),
            ],
        )
        .unwrap();
        let (url, x, y, w, h, store_key, home_url) =
            crate::store_embed::store_embed_open_args(&wire).expect("the repacked args parse");
        assert_eq!(url.as_str(), "https://store.steampowered.com/");
        assert_eq!((x, y, w, h), (12.5, 64.0, 1280.25, 800.0));
        assert_eq!(store_key, "steam");
        assert_eq!(
            home_url.as_ref().map(tauri::Url::as_str),
            Some("https://store.steampowered.com/home")
        );
        // A null home url (the renderer's positional `undefined`) parses as none.
        let wire = store_embed::repack(
            Channel::Open,
            &[
                json!("https://a.test/"),
                BOUNDS(),
                json!("gog"),
                Value::Null,
            ],
        )
        .unwrap();
        assert!(crate::store_embed::store_embed_open_args(&wire)
            .unwrap()
            .6
            .is_none());
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn the_repacked_navigate_args_parse_through_the_embeds_own_parser() {
        let wire = store_embed::repack(Channel::Navigate, &[json!("https://a.test/x")]).unwrap();
        let url = crate::store_embed::store_embed_navigate_args(&wire).expect("the args parse");
        assert_eq!(url.as_str(), "https://a.test/x");
    }
}
